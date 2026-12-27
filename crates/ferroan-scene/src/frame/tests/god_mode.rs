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

/// A viewer attached with the rights level and `automatic_gods` on, landed and
/// its feed emptied of the arrival's own packets.
fn god_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    let (feed, _) = open_viewer_god(scene, agent, true);
    arrive_in(scene, agent, [128.0, 128.0, 100.0]);
    feed.take_avatar_packets(usize::MAX);
    feed
}

/// A viewer attached with no rights level and neither key, landed the same
/// way: the shape the pin's shipped `[Permissions]` defaults leave.
fn mortal_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    let (feed, _) = open_viewer_flags(scene, agent, true, 1 << 7);
    arrive_in(scene, agent, [128.0, 128.0, 100.0]);
    feed.take_avatar_packets(usize::MAX);
    feed
}

/// 5128's controller answers the level it settled on, and 217's guard makes a
/// request that lands where the viewer already is silent. The viewer here starts
/// as a god — `automatic_gods` filled `m_viewergodlevel` at the constructor
/// (121-125) — and Q858 FIX 1's arrival `SyncViewerState` (`ScenePresence.cs`
/// 2478) tells it that level first and moves `m_lastLevelToViewer` to 200, so
/// the first "on" below is already the level it was told. Each level is
/// answered once and then not again: on, off, on.
#[test]
fn the_toggle_answers_each_level_once_and_is_silent_after() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0001);
    // Attached and arrived without the drain [`god_viewer`] does, so the
    // arrival arm's own answer is read rather than thrown away with it.
    let (feed, _) = open_viewer_god(&mut scene, agent, true);
    arrive_in(&mut scene, agent, [128.0, 128.0, 100.0]);
    let (levels, alerts) = answers(&feed);
    assert_eq!(
        levels,
        vec![crate::god_mode::GOD_LEVEL],
        "FIX 1: SyncViewerState at CompleteMovement tells an automatic-gods viewer the level it arrived at"
    );
    assert!(alerts.is_empty(), "and the arrival is not a denial");

    scene.apply_request_godlike_powers(agent, true);
    let (levels, alerts) = answers(&feed);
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
/// here is attached with the rights level, which is the state that would
/// answer 200 if the gate were gone — so the empty feed below is the gate and
/// not the level.
#[test]
fn an_npc_is_refused_before_the_controller_moves() {
    let mut scene = bare_scene();
    let agent = Uuid::from_u128(0x858_0004);
    let feed = god_viewer(&mut scene, agent);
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
