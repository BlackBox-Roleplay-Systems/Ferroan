// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q858 (P5.105): the four gates [`Scene::apply_request_godlike_powers`]
//! stands in front of, and the two answers it can give past them.
//!
//! The level arithmetic itself is `crate::god_mode`'s own tests, the pinned
//! C# datagram is `circuit_tests`' and the production conversion is
//! `ferroan-region`'s `main.rs`; what is here is the handler's own refusals,
//! each read off the feeds it leaves empty or full. `GodsModule.cs` 157-171
//! reaches `ScenePresence.GrantGodlikePowers` (5122-5131) only past a
//! `GetScenePresence` that returns null for a stranger, an `IsDeleted` test,
//! and an `IsNPC` test the presence repeats at 5124-5125; the viewer's own
//! controller then answers with `GodController.RequestGodMode` (213-222).
//!
//! The scene is hand-built the way Q653's ban cases build one
//! (`ban_enforcement.rs` 263-292): `open_viewer_god` attaches with the rights
//! level and the automatic-gods key both on, `open_viewer_flags` attaches
//! with neither, and `arrive_in` seats the presence the pin's
//! `GetScenePresence` would have found. Nothing here runs a frame thread;
//! `answer` is the frame's own dispatch and the feeds are read once the call
//! returns.

use super::*;
use crate::npc::PresenceType;
use ferroan_scripting::SceneArgs;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// `GodsModule.cs` 170's text, which the denial alert carries and which
/// `DialogModule.SendAlertToUser` (94-98) hands to
/// `LLClientView.SendAgentAlertMessage` (3237-3238) with its "/" prefix.
const DENIED: &str = "Request for god powers denied";

/// One drain of a feed, split into the two answers this row sends. Taking the
/// two apart with two calls would empty the feed on the first and leave the
/// second assertion true whatever the handler did.
fn answers(feed: &ViewerFeed) -> (Vec<i32>, Vec<String>) {
    let mut levels = Vec::new();
    let mut alerts = Vec::new();
    for packet in feed.take_avatar_packets(usize::MAX) {
        match packet {
            AvatarPacket::GrantGodlikePowers { level } => levels.push(level),
            AvatarPacket::AgentAlert(text) => alerts.push(text),
            _ => {}
        }
    }
    (levels, alerts)
}

/// One drain of a feed, split the three ways a toggle step here is read: the
/// packets the sweep sent, the (258) levels the controller answered and the
/// denial alerts.
///
/// It exists because `packet_kinds` drops the (258) at `frame.rs` 61129 — the
/// arm whose comment at 61125-61128 names this row — and drops the alert at
/// 61036, while `answers` above keeps only those two. Reading one feed with
/// both empties it on the first call and leaves the second assertion true
/// whatever the handler did. That is the trap `answers`' own comment names, and
/// the first cut of the sweep row below walked into it: its kill assertion read
/// `[]` against `[('K', …)]` because `answers` had already taken the kill.
///
/// The four letters the sweep can produce are `packet_kinds`' own and mean the
/// same things. Anything else on the feed is reported under `?` rather than
/// filtered out, so a send neither the controller nor the sweep explains fails
/// an assertion here instead of disappearing from it.
fn toggle_step(feed: &ViewerFeed) -> (Vec<(char, u128)>, Vec<i32>, Vec<String>) {
    let mut kinds = Vec::new();
    let mut levels = Vec::new();
    let mut alerts = Vec::new();
    for packet in feed.take_avatar_packets(usize::MAX) {
        match packet {
            AvatarPacket::GrantGodlikePowers { level } => levels.push(level),
            AvatarPacket::AgentAlert(text) => alerts.push(text),
            AvatarPacket::Full(full) => kinds.push(('F', full.agent.as_u128())),
            AvatarPacket::Appearance { agent, .. } => kinds.push(('A', agent.as_u128())),
            AvatarPacket::Animations { agent, .. } => kinds.push(('M', agent.as_u128())),
            AvatarPacket::Kill(ids) => kinds.push(('K', u128::from(ids[0]))),
            _ => kinds.push(('?', u128::MAX)),
        }
    }
    (kinds, levels, alerts)
}

/// A viewer attached with no rights level and neither key, landed the same
/// way: the shape the pin's shipped `[Permissions]` defaults leave.
fn mortal_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    let (feed, _) = open_viewer_flags(scene, agent, true, 1 << 7);
    arrive_in(scene, agent, [128.0, 128.0, 100.0]);
    feed.take_avatar_packets(usize::MAX);
    feed
}

/// The three recorded steps of one case, as the levels `SendAdminResponse`
/// carried in the order the pin sent them: the arrival's `SyncViewerState`,
/// then the viewer's own request on and off.
///
/// `grid-god-mode-on` is the case this row's viewer is: `allow_grid_gods`
/// with an account level of 200, `automatic_gods` on, `implicit_gods` off, no
/// estate owner and no attachment — which is what `open_viewer_god` builds
/// with `GodController::new(GOD_LEVEL, false, true)`. The token every recorded
/// answer carries is the zero UUID both senders pass (`GodController.cs` 210
/// and 219), so it is checked here rather than assumed.
fn recorded_toggle(name: &str) -> Vec<Vec<i32>> {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/permissions/objects.json"
    ))
    .unwrap();
    assert_eq!(fixture["cases"].as_array().unwrap().len(), 97);
    let case = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["input"]["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the fixture carries {name}"));
    let god = &case["expected"]["god"];
    ["arrival", "on", "off"]
        .iter()
        .map(|step| {
            god[step]["sent"]
                .as_array()
                .unwrap()
                .iter()
                .map(|answer| {
                    assert_eq!(
                        answer["token"].as_str().unwrap(),
                        "00000000-0000-0000-0000-000000000000",
                        "{name}: {step} token"
                    );
                    answer["level"].as_i64().unwrap() as i32
                })
                .collect()
        })
        .collect()
}

/// 5128's controller answers the level it settled on, and 217's guard makes a
/// request that lands where the viewer already is silent. The viewer here starts
/// as a god — `automatic_gods` filled `m_viewergodlevel` at the constructor
/// (121-125) — and Q858 FIX 1's arrival `SyncViewerState` (`ScenePresence.cs`
/// 2478) tells it that level first and moves `m_lastLevelToViewer` to 200, so
/// the first "on" below is already the level it was told.
///
/// The first three steps are compared with the recording rather than with
/// literals, which is the point of the row: a recording that starts at the
/// toggle assigns the level to "on", and a port that never syncs at arrival
/// matches it. What follows the recording is the port's own repeat behaviour,
/// which no single arrival witnesses: each level is answered once and then not
/// again, on, off, on.
#[test]
fn the_toggle_answers_each_level_once_and_is_silent_after() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0001);
    let recorded = recorded_toggle("grid-god-mode-on");
    // Attached and arrived without a drain of the arrival's own packets, so
    // the arrival arm's answer is read rather than thrown away.
    let (feed, _) = open_viewer_god(&mut scene, agent, true);
    arrive_in(&mut scene, agent, [128.0, 128.0, 100.0]);
    let (levels, alerts) = answers(&feed);
    assert_eq!(
        levels, recorded[0],
        "FIX 1: SyncViewerState at CompleteMovement tells an automatic-gods viewer the level it arrived at"
    );
    assert_eq!(
        levels,
        vec![crate::god_mode::GOD_LEVEL],
        "and the recorded arrival level is the god level"
    );
    assert!(alerts.is_empty(), "and the arrival is not a denial");

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert_eq!(levels, recorded[1], "the recorded on step");
    assert!(
        levels.is_empty(),
        "217: the arrival already told it 200, so the first on moves nothing"
    );
    assert!(
        alerts.is_empty(),
        "a viewer who became a god is not told no"
    );

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert!(
        levels.is_empty(),
        "217: already at the level it was told, and nothing else either"
    );
    assert!(alerts.is_empty());

    scene.apply_request_godlike_powers(agent, false);
    let (levels, alerts) = answers(&feed);
    assert_eq!(levels, recorded[2], "the recorded off step");
    assert_eq!(levels, vec![0], "the off step answers zero");
    assert!(alerts.is_empty(), "and is not a denial");

    scene.apply_request_godlike_powers(agent, false);
    let (levels, alerts) = answers(&feed);
    assert!(levels.is_empty(), "and is silent again");
    assert!(alerts.is_empty());

    // Back on: the off step moved `m_lastLevelToViewer` to zero, so 200 is a
    // level the viewer has not been told since and 217 lets it through once.
    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert_eq!(
        levels,
        vec![crate::god_mode::GOD_LEVEL],
        "and on again after an off"
    );
    assert!(alerts.is_empty());

    scene.apply_request_godlike_powers(agent, true);
    let (levels, _alerts) = answers(&feed);
    assert!(levels.is_empty(), "217: and silent after that");
}

/// `GodsModule.cs` 169-170: a request for god mode from a viewer whose rights
/// level is below the threshold gets no level — `UpdateGodLevels` 163-170
/// zeroes both and `RequestGodMode` 217 finds nothing moved — and hears why.
/// The alert is the only answer, so a handler that sent the level anyway, or
/// that skipped the alert, reads differently here.
#[test]
fn a_viewer_who_cannot_be_god_hears_the_denial_and_no_level() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0002);
    let feed = mortal_viewer(&mut scene, agent);

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert!(levels.is_empty(), "163-170: nothing moved");
    assert_eq!(alerts, vec![DENIED.to_owned()], "GodsModule.cs 169-170");

    // Asking to leave is not a request for god mode, so the second arm's
    // `godlike` test leaves it silent even though the viewer is not a god.
    scene.apply_request_godlike_powers(agent, false);
    let (levels, alerts) = answers(&feed);
    assert!(levels.is_empty(), "and asking off answers nothing");
    assert!(alerts.is_empty(), "and is not denied");
}

/// 160-162: `GetScenePresence` returns null for an agent the region holds no
/// presence for, and the method returns before the controller is reached. A
/// stranger's packet therefore leaves the feed empty rather than answering a
/// level to nobody.
#[test]
fn an_agent_with_no_presence_is_answered_nothing() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0003);
    let (feed, _) = open_viewer_flags(&mut scene, agent, true, 1 << 7);

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert!(levels.is_empty(), "no presence, no answer");
    assert!(alerts.is_empty(), "and no denial either");
}

/// 5124-5125: `GrantGodlikePowers` tests `IsNPC` and returns before moving the
/// controller, so an NPC that somehow sent the packet is refused. The viewer
/// here is attached with the rights level and both mode keys off, so the
/// constructor's fold (`GodController.cs` 116-128) leaves both levels at
/// zero: no arrival packet has told it a level, `m_lastLevelToViewer` still
/// reads zero, and 217's guard stands open. If the gate were gone the first
/// "on" below would answer 200 down this very feed and move all three levels
/// and flags at once, so the empty feed and the unmoved controller below are
/// the gate and not the level.
#[test]
fn an_npc_is_refused_before_the_controller_moves() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0004);
    let (feed, _) = open_viewer_flags(&mut scene, agent, true, 1 << 7);
    // The attach `serve_agent` makes in `circuit_dispatch.rs`, with both keys
    // off: the fold at 116-128 leaves both levels at zero, so the arrival's
    // `SyncViewerState` is silent (202: 0 == 0) and this is the shape whose
    // first toggle is the one that would answer.
    scene.viewers.get_mut(&agent).unwrap().link.god =
        crate::GodController::new(crate::god_mode::GOD_LEVEL, false, false);
    arrive_in(&mut scene, agent, [128.0, 128.0, 100.0]);
    scene.presences.get_mut(&agent).unwrap().presence = PresenceType::Npc;
    feed.take_avatar_packets(usize::MAX);

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert!(
        levels.is_empty(),
        "5124: an NPC's controller never moves, so nothing answers"
    );
    assert!(
        alerts.is_empty(),
        "and 169's arm needs the toggle to have run"
    );
    let god = scene.viewers.get(&agent).unwrap().link.god;
    assert!(
        !god.viewer_ui_god() && !god.is_god() && god.last_level_to_viewer() == 0,
        "5124: the controller never moved — with the gate gone this shape \
         answers 200 and moves both flags and the level together"
    );
}

/// One `iwGetAgentList`/`llGetAgentList` call, the region scope and the inert
/// zero box the bound replays send, so the walk reads no land and charges no
/// detail. The two ids take the two handlers the frame routes them to.
fn agent_list_call(func: i32) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::nil()),
        item: None,
        args: SceneArgs {
            ints: vec![Scene::AGENT_LIST_REGION],
            vectors: vec![[0.0; 3], [0.0; 3]],
            lists: vec![Vec::new()],
            ..SceneArgs::default()
        },
    }
}

/// The text keys one of the two agent-list walks answered.
fn agent_list_keys(answer: SceneAnswer) -> Vec<String> {
    let SceneAnswer::Value(SceneValue::List(items)) = answer else {
        panic!("the walk answered something other than a list");
    };
    items
        .into_iter()
        .map(|item| match item {
            ListValue::Text(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            other => panic!("the list carried {other:?}"),
        })
        .collect()
}

/// The frame's four reads of `IsViewerUIGod`, every one of them off the
/// viewer's link and none of them the controller's own answer: the
/// `Request::ViewerGod` arm behind `Scene::viewer_god` and `viewer_is_god`,
/// which is the hide checks' predicate; `llGetAgentList`'s nil key for a god
/// (`scene_agent_information.rs`'s `scene_get_agent_list`); and
/// `iwGetAgentList`'s filter, which leaves a god out of the answer whole
/// (`scene_agent_queries.rs`'s `query_agent_list`).
fn assert_live_reads(scene: &mut Scene, agent: Uuid, god: bool) {
    let (reply, mut answered) = oneshot::channel();
    assert!(answer(
        Request::ViewerGod { agent, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    assert_eq!(answered.try_recv(), Ok(Some(god)), "Request::ViewerGod");
    assert_eq!(scene.viewer_is_god(agent), god, "viewer_is_god");
    let mine = agent.to_string();
    let listed =
        agent_list_keys(scene.scene_get_agent_list(&agent_list_call(SCENE_GET_AGENT_LIST)));
    assert_eq!(
        listed,
        vec![if god {
            Uuid::nil().to_string()
        } else {
            mine.clone()
        }],
        "llGetAgentList's key"
    );
    let iw = agent_list_keys(scene.scene_agent_queries(&agent_list_call(SCENE_GET_AGENT_LIST_IW)));
    assert_eq!(iw, if god { vec![] } else { vec![mine] }, "iwGetAgentList");
}

/// The four reads above, which no test in this file reached until now: they
/// ask the scene what the viewer is and not what the toggle sent, so a port
/// that stored the constructor's value and answered from it would pass every
/// other case here while the frame went on hiding parcels from a viewer that
/// had left god mode.
///
/// The viewer is attached the way `grid-god-implicit` is attached in
/// `fixtures/permissions/objects.json`: the rights level with `implicit_gods`
/// on and `automatic_gods` off, which is the one shape where the
/// constructor's two writes part company — `IsGod` true and `IsViewerUIGod`
/// false (`GodController.cs` 116-120) — and part again on the way down, the
/// off step clearing the viewer's half and leaving the god's at the rights
/// level (173-181). Every read below therefore has to be the viewer's half:
/// one that read `IsGod` instead would answer true at the premise and true
/// after the off step.
#[test]
fn the_toggle_moves_the_frame_s_own_reads_of_the_flag() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0005);
    let (feed, _) = open_viewer_flags(&mut scene, agent, true, 1 << 7);
    // The attach `serve_agent` makes in `circuit_dispatch.rs`.
    scene.viewers.get_mut(&agent).unwrap().link.god =
        crate::GodController::new(crate::god_mode::GOD_LEVEL, true, false);
    arrive_in(&mut scene, agent, [128.0, 128.0, 100.0]);
    feed.take_avatar_packets(usize::MAX);

    let controller = scene.viewers.get(&agent).unwrap().link.god;
    assert!(
        controller.is_god() && !controller.viewer_ui_god(),
        "the premise: 116-120 left IsGod true and IsViewerUIGod false"
    );
    assert!(
        !scene.viewer_is_god(agent),
        "so the frame's own read answers false before the toggle"
    );

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
    assert_eq!(levels, vec![crate::god_mode::GOD_LEVEL], "the on step");
    assert!(alerts.is_empty());
    assert_live_reads(&mut scene, agent, true);

    scene.apply_request_godlike_powers(agent, false);
    let (levels, alerts) = answers(&feed);
    assert_eq!(levels, vec![0], "the off step");
    assert!(alerts.is_empty());
    assert!(
        scene.viewers.get(&agent).unwrap().link.god.is_god(),
        "173-181: the off step left IsGod at the rights level"
    );
    assert_live_reads(&mut scene, agent, false);
}

/// FIX 2's sweep, and the only case here that seats more than one presence:
/// `GrantGodlikePowers` 5129-5130's `parcelGodCheck` (7396-7413) walks every
/// presence and, for the ones that hide the toggler on another parcel, sends
/// the toggler a view of the subject or a kill of it, decided by the flag the
/// toggle just moved. Every other case in this file seats one viewer, so none
/// of the four selection terms at 7402-7405 was witnessed — a sweep that sent
/// to every presence, or to none, would have passed all of them.
///
/// Two feeds are read and the subject's is read to be empty, because 7408's
/// `SendViewTo(this)` and 7410's `SendKillTo(this)` both name the toggler and
/// a sweep that sent to the subject as well would leave a copy the toggler's
/// own feed cannot show. The parcels are the region fixture's and the two
/// fields the sweep reads are stamped from them by their production writer,
/// `stamp_arrival_parcel` (`frame.rs` 21402-21417), at arrival — nothing here
/// writes `parcel` or `parcel_hide` by hand. The child is the one state the
/// door produces rather than the map: `Request::MakeChild` is the pin's
/// `MakeChildAgent`, which zeroes both fields (`ScenePresence.cs` 1796-1800),
/// and that is why 7402's `IsChildAgent` term has no counterpart in the sweep
/// and needs none.
///
/// `packet_kinds` drops the (258) and the alert and `answers` keeps only those
/// two, so each of the three steps below reads its one drain with
/// [`toggle_step`], which splits all three off the same call.
#[tokio::test]
async fn the_toggle_sweeps_only_the_presences_that_hide_the_toggler_elsewhere() {
    let parcels = Arc::new(region_parcel_map().await);
    // The geography the case rests on, asserted rather than assumed: the
    // fixture's two claimed parcels hide avatars and the generated one does
    // not (`parcels.rs` 227's `see_avs: true` against the fixture's `SeeAVs`
    // of 0), and the two claimed parcels are two parcels.
    let west = parcels.at_metres(6.0, 2.0).unwrap();
    let east = parcels.at_metres(10.0, 2.0).unwrap();
    let yours = parcels.at_metres(128.0, 128.0).unwrap();
    assert!(!west.see_avs && !east.see_avs, "the fixture hides avatars");
    assert!(yours.see_avs, "and the generated parcel does not");
    assert_ne!(west.id, east.id, "the two claimed parcels are distinct");
    assert_ne!(west.id, yours.id, "and neither is the generated one");
    let (west_id, east_id, yours_id) = (west.id, east.id, yours.id);

    let mut scene = scene_with(&parcels);
    let toggler = Uuid::from_u128(0x858_0006);
    let elsewhere = Uuid::from_u128(0x858_0007);
    let here = Uuid::from_u128(0x858_0008);
    let unhidden = Uuid::from_u128(0x858_0009);
    let shut = Uuid::from_u128(0x858_000a);
    let child = Uuid::from_u128(0x858_000b);

    // An automatic-gods viewer, so 5127's `wasgod` is true at the premise and
    // the first toggle moves the flag down. FIX 1's arrival sync has already
    // told it 200, which is why the last step below is silent.
    let (toggler_feed, _) = open_viewer_god(&mut scene, toggler, true);
    // 7402's two client terms read the *subject's* circuit, so every subject
    // needs one of its own attached before it arrives. Without these the sweep
    // would reach nobody whatever 7405 said, and the two assertions that read
    // a send off the toggler's feed would fail for the wrong reason.
    let (elsewhere_feed, _elsewhere_open) = open_viewer(&mut scene, elsewhere, true);
    let (_here_feed, _here_open) = open_viewer(&mut scene, here, true);
    let (_unhidden_feed, _unhidden_open) = open_viewer(&mut scene, unhidden, true);
    let (_shut_feed, shut_open) = open_viewer(&mut scene, shut, true);
    let (_child_feed, _child_open) = open_viewer(&mut scene, child, true);
    arrive_in(&mut scene, toggler, [6.0, 2.0, 25.0]);
    // Hides the toggler and stands on another parcel: 7405's two terms are
    // both true, so this is the one subject the sweep reaches.
    arrive_in(&mut scene, elsewhere, [10.0, 2.0, 25.0]);
    // Hides, but on the toggler's own parcel: 7405's second term refuses it.
    arrive_in(&mut scene, here, [6.0, 2.0, 25.0]);
    // On another parcel but not hidden: 7405's first term refuses it.
    arrive_in(&mut scene, unhidden, [128.0, 128.0, 25.0]);
    // Hidden on another parcel with its circuit open at arrival, then shut:
    // 7402's two client terms refuse it. `Scene::send` does not gate on the
    // circuit, so without the sweep's own `is_open` test this subject's view
    // would still land.
    arrive_in(&mut scene, shut, [10.0, 2.0, 25.0]);
    shut_open.store(false, Ordering::Release);
    // A root on another parcel that hides, then made a child.
    arrive_in(&mut scene, child, [10.0, 2.0, 25.0]);

    // West hides avatars as much as East does, so the toggler's own hide bit is
    // true and the sweep never reads it: 7405 asks the *subject* whether it
    // hides and asks the toggler only for the parcel id it stands on.
    assert_eq!(scene.presences[&toggler].parcel, Some(west_id));
    assert!(scene.presences[&toggler].parcel_hide);
    for agent in [elsewhere, here, shut, child] {
        assert!(
            scene.presences[&agent].parcel_hide,
            "{agent:#x} hides on the parcel it arrived on"
        );
    }
    assert_eq!(scene.presences[&here].parcel, Some(west_id));
    for agent in [elsewhere, shut, child] {
        assert_eq!(
            scene.presences[&agent].parcel,
            Some(east_id),
            "{agent:#x} stands on East, the parcel beside the toggler's"
        );
    }
    assert_eq!(scene.presences[&unhidden].parcel, Some(yours_id));
    assert!(
        !scene.presences[&unhidden].parcel_hide,
        "the generated parcel shows avatars"
    );
    // The gated subject is attached and reads closed, so what the sweep refuses
    // is the gate and not an absent viewer.
    assert!(scene.viewers.contains_key(&shut), "the viewer is attached");
    assert!(!scene.is_open(&shut), "and its circuit is shut");
    let elsewhere_local = u128::from(scene.viewers[&elsewhere].local_id);

    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::MakeChild {
            agent: child,
            reply
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    assert!(
        scene.presences[&child].body.is_child(),
        "the door made it a child"
    );
    assert!(
        scene.presences[&child].parcel.is_none() && !scene.presences[&child].parcel_hide,
        "1796-1800: a child carries no land information, which is the whole \
         reason 7402's IsChildAgent term needs no counterpart here"
    );

    // Everything the seating itself left on the two feeds, dropped. The
    // subject's feed is read again after each step: 7410's `SendKillTo(this)`
    // and 7408's `SendViewTo(this)` both name the toggler, so a sweep that
    // sent to the subject as well would leave this one holding a copy the
    // toggler's feed cannot show.
    let _ = packet_kinds(&toggler_feed);
    let _ = packet_kinds(&elsewhere_feed);

    // 5129-5130 with the flag moving down: `SendKillTo(this)` for the one
    // subject that hides on another parcel, and the (258) carrying 0 that
    // 219 sends first. One drain, because the two readers each take the feed.
    scene.apply_request_godlike_powers(toggler, false);
    let (kinds, levels, alerts) = toggle_step(&toggler_feed);
    assert_eq!(levels, vec![0], "the off step answers zero");
    assert!(alerts.is_empty(), "and a god leaving is not denied");
    assert_eq!(
        kinds,
        vec![('K', elsewhere_local)],
        "7410: the kill lands on the toggler, for that subject and no other"
    );
    assert!(
        packet_kinds(&elsewhere_feed).is_empty(),
        "7410: and not to the subject, which is where the kill would land if \
         the sweep had the two arguments the wrong way round"
    );

    // And with the flag moving up: `SendViewTo(this)`, which is the full
    // update, the appearance and the animation pack, in that order.
    scene.apply_request_godlike_powers(toggler, true);
    let (kinds, levels, alerts) = toggle_step(&toggler_feed);
    assert_eq!(
        levels,
        vec![crate::god_mode::GOD_LEVEL],
        "the on step answers 200"
    );
    assert!(alerts.is_empty());
    assert_eq!(
        kinds,
        vec![
            ('F', elsewhere.as_u128()),
            ('A', elsewhere.as_u128()),
            ('M', elsewhere.as_u128()),
        ],
        "7408: the view goes to the toggler for that subject and no other"
    );
    assert!(
        packet_kinds(&elsewhere_feed).is_empty(),
        "7408: and the subject's own feed holds neither the view nor a copy \
         of it"
    );

    // 5129: `wasgod != IsViewerUIGod`. The viewer is already a god, so the
    // flag does not move, the controller's own 217 guard answers nothing, and
    // the sweep does not run — a handler that swept on every request would
    // send the view a second time here.
    scene.apply_request_godlike_powers(toggler, true);
    let (kinds, levels, alerts) = toggle_step(&toggler_feed);
    assert!(levels.is_empty(), "217: the level it was already told");
    assert!(alerts.is_empty());
    assert!(
        kinds.is_empty(),
        "5129: the flag did not move, so nothing was swept"
    );
}
