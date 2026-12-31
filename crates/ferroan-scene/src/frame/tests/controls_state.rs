// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q475's controls and permission key on the frame's own request channel: the
//! three scene calls the bindings carry (`TAKE_CONTROLS` 47500,
//! `RELEASE_CONTROLS` 47501, `GET_PERMISSIONS_KEY` 47502) driven through
//! `Request::ScriptScene`, the entry the bridge's part owner serves (D39),
//! against a stored part carrying a granted script item and a logged-in root
//! agent.
//!
//! The cases: the refusal's shout over an empty mask, the three
//! `SendTakeControls` packets a granted take writes and the two a release
//! writes, the grant-bit end on the stored item, the key answer, the
//! control-word mapping an agent update leaves on the presence, the
//! `control` event end to end — a region-start script that takes the
//! controls, an agent update, and the event the fan-out posts reaching the
//! script's handler with the pin's held and changed words — and the
//! call-site gates the review round added: a dropped (child, in-transit or
//! stale-sequence), a camera-only and a repeatedly-held update each post
//! exactly what `LLClientView.HandleAgentUpdate`'s gate lets them (8833-8893),
//! and the record's own lifetime — a stop keeps it, and a group's removal ends
//! it with the item, as the pin's instance state ends (Q799's review FIX).
//! The pin's bodies are `LSLSystemAPI.cs` 3406-3449 and `ScenePresence.cs`
//! 6455-6741, `LLClientView.SendTakeControls` 2948-2964 and
//! `LLClientView.HandleAgentUpdate` 8784-8893 at Pin10 7dbaf74dd6.
//!
//! The row's stated pass — this row's script-oracle recording at the pin,
//! matched by Ferroan, and the live bot comparison — has landed its first
//! half: the recording drives a real Phlox engine, and the sibling
//! `controls_replay.rs` replays it through the frame's own call site, so
//! the oracle's generate run is done (docs/found/Q475.md carries the
//! landed entry, superseding its deferral). The live bot comparison
//! remains the follow-on. The end-to-end control case here observes the
//! same delivery on the frame's own region-start path, the entry the
//! production region start runs.
//!
//! Q930's last three cases are the viewer's "Release Keys" button, which this
//! row left out and `docs/found/Q475.md` names as the row waiting for it:
//! `ScenePresence.HandleForceReleaseControls` (6542-6576) driven through the
//! frame's own door, over a stored part carrying a granted script item and a
//! second item granted to an avatar the case is not about.

use super::*;
use crate::motion::{CONTROL_AT_NEG, CONTROL_AT_POS, clock_ms};
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, SceneArgs, ScriptThread, SessionId};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The longest the replay waits for a frame answer.
const CTRL_WAIT: Duration = Duration::from_secs(30);

/// The recorded part, item and agent of the tests, distinct from every other
/// set's.
const CTRL_PART: u128 = 0x4750_0001;
const CTRL_ITEM: u128 = 0x4750_0011;
const CTRL_AGENT: u128 = 0x4750_0021;
/// The owner every part carries (Program.cs `Owner`).
const CTRL_OWNER: u128 = 0x2222;

/// `SlConst.PERMISSION_TAKE_CONTROLS` (SlConst.cs 218, Q475).
const PERM_TAKE: i32 = 4;

/// The exact text the pin's `ShoutError` speaks for the take-controls
/// refusal: the whole line on DEBUG_CHANNEL, `"Script error: "` prefixed and
/// cut to the chat's 1024 bytes (`LSLSystemAPI.cs` 3427 through `ShoutError`
/// 658-663 at Pin10 7dbaf74dd6). The body is 53 bytes, the prefixed line 67,
/// so the 1024-byte cut (`CapChatBytes`, 1570-1582) leaves it whole; the
/// assertion is on the full prefixed string, not on the body alone, so a
/// dropped prefix or a reworded body goes red.
const REFUSAL_SHOUT: &str = "Script error: llTakeControls: PERMISSION_TAKE_CONTROLS not granted.";

/// `ScriptControlled.CONTROL_FWD` (49) — the direction word
/// `AGENT_CONTROL_AT_POS` (1 << 0) maps onto unchanged.
const CONTROL_FWD: u32 = 1;

/// `ScriptControlled.CONTROL_RIGHT` (52), 8 — the word the pass-on cases take,
/// distinct from `CONTROL_FWD` so a re-take's replacement is observable.
const CONTROL_RIGHT: u32 = 8;

fn part_uuid() -> Uuid {
    Uuid::from_u128(CTRL_PART)
}

fn item_uuid() -> Uuid {
    Uuid::from_u128(CTRL_ITEM)
}

fn agent_uuid() -> Uuid {
    Uuid::from_u128(CTRL_AGENT)
}

/// One stored part holding the script item under the test's id, with the
/// grant the case names — the pin's `ApiCallRig.Grant` writes the two words
/// the same way (ApiCallRig.cs 59-64), and Q476's replay injects them here.
fn ctrl_part(granter: Uuid, mask: i32) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = part_uuid();
    part.owner_id = Uuid::from_u128(CTRL_OWNER);
    let mut script = crate::xml::blank_item(1);
    script.item_id = item_uuid();
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    // The pin's `GetInventorySelf` admits only the `AssetType.LSLText` row
    // (LSLSystemAPI.cs 527-554), and `part_item_grant` reads the grant off
    // that row alone, so the item carries the script asset type as Q476's
    // replay's does.
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    script.perms_granter = granter;
    script.perms_mask = mask;
    part.items.push(script);
    part
}

fn ctrl_frame(mask: i32) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![ctrl_part(agent_uuid(), mask)],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// Attach, log in and arrive the test's agent as a root, and drain the
/// arrival's packets so the controls packets are the only ones a case reads.
fn rooted(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame
        .attach(agent, link)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the viewer attached");
    seeds.store(true, Ordering::Release);
    frame.handshake_reply(agent, 0x7).expect("the handshake");
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
    reuse(frame, agent);
    wait_frames(frame, 2);
    feed.take_avatar_packets(usize::MAX);
    feed
}

/// One scene call against the test's part and item.
fn ctrl_call(func: i32, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(item_uuid()),
        owner: SceneOwner::Part(part_uuid()),
        item: Some(item_uuid()),
        args,
    }
}

/// The answer the frame's loop gave, the way the bridge's part owner takes it.
fn ctrl_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(CTRL_WAIT)
        .expect("the frame did not answer")
}

/// The presence's control state, read back on the frame thread after the
/// calls and the viewer updates landed in frame order.
fn ctrl_state(frame: &TerrainFrame, agent: Uuid) -> Option<AgentControlState> {
    frame
        .control_state(agent)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the state was read")
}

/// The `ScriptControlChange` packets the feed holds, in queue order, as
/// `(take_controls, controls, pass_to_agent)` — the pin's one DataBlock per
/// packet (`LLClientView.cs` 2951-2960).
fn ctrl_packets(feed: &ViewerFeed) -> Vec<(bool, u32, bool)> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ScriptControlChange(packet) => Some(packet),
            _ => None,
        })
        .map(|packet| {
            let block = packet
                .data
                .into_iter()
                .next()
                .expect("a SendTakeControls packet carries one DataBlock");
            (block.take_controls, block.controls, block.pass_to_agent)
        })
        .collect()
}

/// The stored item's grant, read back after a write.
fn ctrl_grant(frame: &TerrainFrame) -> (Uuid, i32) {
    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    frame
        .objects
        .part_item_grant(local, item_uuid())
        .expect("the item carries a grant row")
}

/// An empty mask refuses with the pin's shout, writes no registration and
/// sends no packet (LSLSystemAPI.cs 3425-3430).
#[test]
fn a_take_without_the_grant_refuses_with_the_pins_shout() {
    let frame = ctrl_frame(0);
    let agent = agent_uuid();
    rooted(&frame, agent);

    let answer = ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    match answer {
        SceneAnswer::ValueDelayed { value, shout, .. } => {
            assert!(matches!(value, SceneValue::Void));
            let shout = shout.expect("the refusal shouts");
            assert_eq!(
                shout, REFUSAL_SHOUT,
                "the refusal is the pin's whole ShoutError line, prefixed and cut as chat is, got {shout:?}"
            );
        }
        other => panic!("an empty mask refuses with the shout, got {other:?}"),
    }
    assert!(
        ctrl_state(&frame, agent)
            .and_then(|state| state.registrations.into_iter().next())
            .is_none(),
        "a refused take registers nothing"
    );
}

/// A grant that holds a different permission bit but not
/// `PERMISSION_TAKE_CONTROLS` refuses exactly as the empty mask does: the
/// gate names the take-controls bit (`LSLSystemAPI.cs` 3426, `mask &
/// PERMISSION_TAKE_CONTROLS`), so any other word is refused and nothing is
/// written. The word here is `SlConst.PERMISSION_TRIGGER_ANIMATION`
/// (`SlConst.cs` 221), 16 — a real script permission that is not the
/// take-controls bit (4), and not a value the empty-mask case above can
/// stand in for: a gate that tested "any bit set" or the viewer wiki's
/// object-permission 0x10 would let this word through, and this case would go
/// red where the empty mask stays green.
#[test]
fn a_take_granted_only_another_permission_bit_refuses() {
    // SlConst.PERMISSION_TRIGGER_ANIMATION (SlConst.cs 221): 16, a permission
    // bit that is not PERMISSION_TAKE_CONTROLS (SlConst.cs 218, 4).
    const PERM_TRIGGER_ANIMATION: i32 = 16;
    let frame = ctrl_frame(PERM_TRIGGER_ANIMATION);
    let agent = agent_uuid();
    rooted(&frame, agent);

    let answer = ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    match answer {
        SceneAnswer::ValueDelayed { value, shout, .. } => {
            assert!(matches!(value, SceneValue::Void));
            let shout = shout.expect("the refusal shouts");
            assert_eq!(
                shout, REFUSAL_SHOUT,
                "the refusal is the pin's whole ShoutError line, prefixed and cut as chat is, got {shout:?}"
            );
        }
        other => {
            panic!("a grant without the take-controls bit refuses with the shout, got {other:?}")
        }
    }
    assert!(
        ctrl_state(&frame, agent)
            .and_then(|state| state.registrations.into_iter().next())
            .is_none(),
        "a refused take registers nothing"
    );
}

/// A granted take registers the script and wraps the registration in the
/// pin's three packets (ScenePresence.cs 6461-6510).
#[test]
fn a_granted_take_registers_the_script_and_sends_the_three_packets() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    // (accept 1, pass_on 0): the wiki's default take — ignore and event.
    let answer = ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "a granted take answers nothing, got {answer:?}"
    );

    let state = ctrl_state(&frame, agent).expect("the agent is logged in");
    assert_eq!(
        state.registrations,
        vec![(item_uuid(), CONTROL_FWD, CONTROL_FWD)],
        "the registration carries the item and the two words (6464-6503)"
    );
    assert_eq!(state.ignored_controls, CONTROL_FWD);

    let packets = ctrl_packets(&feed);
    assert_eq!(
        packets,
        vec![
            (false, CONTROL_FWD, false),
            (false, CONTROL_FWD, true),
            (true, CONTROL_FWD, false),
        ],
        "the three SendTakeControls packets — (pass_on 0, take false), \
         (pass true, take false), (pass pass_on, take true) (6461, 6462, 6510)"
    );
}

/// A release clears the registration, ends the grant bit on the stored item
/// and sends the pin's two packets (LSLSystemAPI.cs 3472-3500,
/// ScenePresence.cs 6651-6677).
#[test]
fn a_granted_release_clears_the_registration_and_the_grant_bit() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    feed.take_avatar_packets(usize::MAX);

    let answer = ctrl_answer(
        &frame,
        ctrl_call(SCENE_RELEASE_CONTROLS, SceneArgs::default()),
    );
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "a release answers nothing, got {answer:?}"
    );

    let state = ctrl_state(&frame, agent).expect("the agent is logged in");
    assert!(
        state.registrations.is_empty(),
        "the release unregisters the item (6660-6672)"
    );
    assert_eq!(
        state.ignored_controls, 0,
        "the ignore union recomputes empty"
    );

    // The grant end: the mask loses the bit and the granter goes zero with
    // it, the pin's `PermsChange` write (3495-3499).
    let (granter, mask) = ctrl_grant(&frame);
    assert_eq!(mask, 0, "the release ends the take-controls bit");
    assert_eq!(granter, Uuid::nil(), "the granter goes zero with the mask");

    let packets = ctrl_packets(&feed);
    assert_eq!(
        packets,
        vec![(false, CONTROL_FWD, false), (false, CONTROL_FWD, true)],
        "the two SendTakeControls packets carry the removed event word (6663-6664)"
    );
}

/// `llGetPermissionsKey` answers the item's granter as the hyphenated key
/// text (LSLSystemAPI.cs 3406-3411).
#[test]
fn the_permission_key_answers_the_granter() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    rooted(&frame, agent);

    let answer = ctrl_answer(
        &frame,
        ctrl_call(SCENE_GET_PERMISSIONS_KEY, SceneArgs::default()),
    );
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            key,
            agent_uuid().to_string().into_bytes(),
            "the key is the granter, hyphenated"
        ),
        other => panic!("the key answers the granter, got {other:?}"),
    }
}

/// An agent update maps the control words onto the presence and leaves them
/// in `LastCommands`, the way `SendControlsToScripts` does (6679-6741). The
/// post itself the next test drives through a real session; the mapping and
/// the word the presence keeps are the frame's half.
#[test]
fn the_agent_update_maps_the_control_words_onto_the_presence() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    rooted(&frame, agent);

    ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );

    // `AGENT_CONTROL_AT_POS` maps onto `CONTROL_FWD` unchanged through the
    // norm mask (6703-6704).
    frame
        .agent_update(
            agent,
            walking_update(clock_ms(Instant::now()), 2, CONTROL_AT_POS),
        )
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        ctrl_state(&frame, agent).expect("the state").last_commands,
        CONTROL_FWD,
        "the forward word rides onto LastCommands"
    );

    // A zero update recovers the last mouse state and writes the word back
    // (6712-6713): no button is held, so the word falls to the direction bits
    // alone, which are zero here.
    frame
        .agent_update(agent, walking_update(clock_ms(Instant::now()), 3, 0))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        ctrl_state(&frame, agent).expect("the state").last_commands,
        0,
        "a zero update clears the direction word"
    );
}

/// The ignored-control filter's wiring into the agent-update path — the
/// mutation this reddens is the filter itself, which now runs inside the
/// movement half (`motion.rs`'s `handle_movement`, fed the presence's ignore
/// word by the `Inbound::Agent` handler). A take with `accept` puts the word
/// in the ignore union (`ScenePresence.RegisterControlEventsToScript`
/// 6474-6503 at Pin10 7dbaf74dd6), and the filter over the update's flags
/// (`RemoveIgnoredControls` 6743-6765, run by `HandleAgentUpdate` 2847) drops
/// it before the movement half reads them. The first update, with nothing
/// registered, rides the forward word onto the presence; once FORWARD is
/// taken, the same `AGENT_CONTROL_AT_POS` update 25 ms later leaves the
/// presence's control flags clear, so the avatar gets no forward movement
/// from it. The second update's significance comes from the raw held-key rule
/// (`LLClientView.cs` 8784-8790): the raw word is unchanged and no change
/// rule fires, so a gate that read the filtered word — the pre-fix shape —
/// would skip the movement half and leave the stale forward word on the
/// presence.
#[test]
fn the_ignored_filter_clears_the_taken_forward_before_the_movement_half() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    rooted(&frame, agent);

    // The negative control: nothing is registered yet, so nothing is ignored
    // and the forward word rides through. This is also the frame's first agent
    // update — login and arrival post a pose, not an update — so the force gap
    // keeps it significant whatever the words are.
    let base = clock_ms(Instant::now());
    frame
        .agent_update(agent, walking_update(base, 1, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .pose_control_flags,
        CONTROL_AT_POS,
        "with no registration the forward word is not ignored"
    );

    // Taking FORWARD with `accept` adds it to the ignore union. The next
    // update, 25 ms later and carrying the same raw word: the raw held-key
    // rule keeps it significant, the movement half runs on the filtered word,
    // and the presence's control flags go clear.
    ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    frame
        .agent_update(agent, walking_update(base + 25, 2, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .pose_control_flags,
        0,
        "the ignored forward word is cleared before the movement half reads it"
    );
}

/// Every note the sink has already handed over, the changed replay's read: a
/// synchronous drive leaves its notes in the channel before its reply.
fn drain_ready_notes(rx: &std::sync::mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
    let mut says = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(batch) => says.extend(batch),
            RegionNote::Ran(_) => {}
            other => panic!("the sink got {other:?}"),
        }
    }
    says
}

/// The control event the registration delivers, observed end to end on the
/// frame's region-start path — the entry the production region start runs. A
/// hand-written script takes the controls inside `state_entry` (so the scene
/// call routes through the bridge to `scene_take_controls` and the
/// registration lands on the logged-in granter), an agent update carrying
/// `AGENT_CONTROL_AT_POS` maps onto the registration's `CONTROL_FWD` event
/// word, and the `control` event `SendControlsToScripts` fans out
/// (`ScenePresence.cs` 6679-6741) posts through Q432d's
/// `ScriptThread::post_control` to the session held by the item id, where the
/// script's `control` handler says the agent key and the held and changed
/// words it was handed. A second, zero-flag update drives the released edge
/// through the same session, so both the held and the released word the row
/// names are observed end to end. This is the post the recording replay drives
/// through the engine; the hand-written script and the hand-driven agent
/// update observe the same delivery, with the pin's agent key and
/// `held`/`changed` fields the handler reads.
#[test]
fn the_control_event_reaches_the_taking_scripts_handler() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    rooted(&frame, agent);

    // `llTakeControls(0x01, TRUE, FALSE)` is the wiki's default take: the
    // (pass_on 0, accept 1) leg writes the ignore and the event word
    // (6481-6485), so the forward bit is the event word the fan-out matches.
    let source = concat!(
        "default\n",
        "{\n",
        "    state_entry()\n",
        "    {\n",
        "        llTakeControls(0x00000001, TRUE, FALSE);\n",
        "        llSay(0, \"took\");\n",
        "    }\n",
        "    control(key id, integer held, integer chg)\n",
        "    {\n",
        "        llSay(0, \"control \" + (string)id + \" \" + (string)held + \" \" + (string)chg);\n",
        "    }\n",
        "}\n",
    );
    let item = RegionScriptItem {
        item_id: item_uuid(),
        part_id: part_uuid(),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the script started");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the script did not start: {outcome:?}"
    );

    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle was read")
        .expect("the frame's worker started no script thread");
    let mut says = drain_ready_notes(&rx);
    let report = thread.set_region_clock(None).expect("the clock was set");
    assert!(!report.capped, "the drain hit a cap after the start");
    says.extend(drain_ready_notes(&rx));

    assert!(
        says.iter()
            .any(|say| say.channel == 0 && say.message == b"took"),
        "the script never said it took the controls: {says:?}"
    );

    // The held edge: the agent update the registration waits for. The frame
    // posts the control event to the item's session; the script thread runs
    // the handler, which says the agent key and the two words, and the pump
    // hands the say over.
    frame
        .agent_update(
            agent,
            walking_update(clock_ms(Instant::now()), 2, CONTROL_AT_POS),
        )
        .expect("the frame is running");
    wait_frames(&frame, 2);
    let report = thread.set_region_clock(None).expect("the clock was set");
    assert!(!report.capped, "the pump hit a cap after the held update");
    says.extend(drain_ready_notes(&rx));

    // The released edge: a zero-flag update recovers the last mouse state
    // (none held), so the forward word falls and the fan-out posts the
    // release — held 0, changed 1 — through the same session, the edge the
    // held-only update above cannot witness.
    frame
        .agent_update(agent, walking_update(clock_ms(Instant::now()), 3, 0))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    let report = thread.set_region_clock(None).expect("the clock was set");
    assert!(
        !report.capped,
        "the pump hit a cap after the release update"
    );
    says.extend(drain_ready_notes(&rx));

    // Both edges reach the handler in order, each carrying the granter's key
    // (the agent the fan-out built the post over, `frame.rs` `send_controls_
    // to_scripts`) and the pin's held and changed words (6717-6735).
    let control: Vec<String> = says
        .iter()
        .filter(|say| {
            say.channel == 0 && String::from_utf8_lossy(&say.message).starts_with("control ")
        })
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();
    assert_eq!(
        control,
        vec![
            format!("control {} 1 1", agent),
            format!("control {} 0 1", agent),
        ],
        "the held and released edges each reach the handler with the granter's key and the pin's words"
    );
}

/// The region-start script the call-site cases drive: it takes FORWARD with
/// accept inside `state_entry` — the wiki's default take, the
/// (pass_on 0, accept 1) leg that writes the ignore and the event word
/// (`ScenePresence.cs` 6481-6485) — and its `control` handler says the agent
/// key and the held and changed words of every event the fan-out posts to it.
/// Returns the note channel and the script thread the cases pump after each
/// update; the same start [`the_control_event_reaches_the_taking_scripts_handler`]
/// runs inline.
fn held_forward_script(
    frame: &TerrainFrame,
) -> (std::sync::mpsc::Receiver<RegionNote>, Arc<ScriptThread>) {
    let source = concat!(
        "default\n",
        "{\n",
        "    state_entry()\n",
        "    {\n",
        "        llTakeControls(0x00000001, TRUE, FALSE);\n",
        "        llSay(0, \"took\");\n",
        "    }\n",
        "    control(key id, integer held, integer chg)\n",
        "    {\n",
        "        llSay(0, \"control \" + (string)id + \" \" + (string)held + \" \" + (string)chg);\n",
        "    }\n",
        "}\n",
    );
    let item = RegionScriptItem {
        item_id: item_uuid(),
        part_id: part_uuid(),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the script started");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the script did not start: {outcome:?}"
    );
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle was read")
        .expect("the frame's worker started no script thread");
    (rx, thread)
}

/// Pump the script thread and collect the channel-0 `control` says the
/// handler made, in order.
fn control_says(thread: &ScriptThread, rx: &std::sync::mpsc::Receiver<RegionNote>) -> Vec<String> {
    let mut says = drain_ready_notes(rx);
    let report = thread.set_region_clock(None).expect("the clock was set");
    assert!(!report.capped, "the pump hit a cap");
    says.extend(drain_ready_notes(rx));
    says.iter()
        .filter(|say| {
            say.channel == 0 && String::from_utf8_lossy(&say.message).starts_with("control ")
        })
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect()
}

/// `LLClientView.HandleAgentUpdate` (8833-8844) returns with no scene call
/// for a child, an agent in transit, or a sequence that is not newer, so
/// neither half runs and `SendControlsToScripts` is not reached: a late older
/// packet cannot move `LastCommands` and post a press or a release while the
/// movement half ignores it (the call-site round's FIX). The kept update
/// before each dropped shape posts the held word onto the presence; each
/// dropped one leaves `LastCommands` and the movement half's word exactly as
/// it found them. A drop gate that let any of the three shapes through would
/// move `LastCommands` to the back word, because the dropped packets all
/// carry `AGENT_CONTROL_AT_NEG` and the raw change alone keeps them
/// significant.
#[test]
fn a_dropped_update_moves_nothing_and_posts_nothing() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    rooted(&frame, agent);

    ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );

    let base = clock_ms(Instant::now());
    // The kept update: the presence's first, so the force gap keeps it, and
    // the raw word changes from the stored zero. It posts the held forward
    // word, and the movement half stores the filtered zero.
    frame
        .agent_update(agent, walking_update(base, 1, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    let state = ctrl_state(&frame, agent).expect("the state");
    assert_eq!(state.last_commands, CONTROL_FWD, "the kept update posts");
    assert_eq!(
        state.pose_control_flags, 0,
        "the ignored forward is filtered before the movement half"
    );

    // A late older packet: the sequence is not newer (1 <= the stored 1).
    let stale = walking_update(base + 30, 1, CONTROL_AT_NEG);
    frame
        .agent_update(agent, stale)
        .expect("the frame is running");
    wait_frames(&frame, 2);
    let state = ctrl_state(&frame, agent).expect("the state");
    assert_eq!(
        state.last_commands, CONTROL_FWD,
        "the stale packet moved no LastCommands"
    );
    assert_eq!(
        state.pose_control_flags, 0,
        "the stale packet ran no movement half"
    );

    // A child agent's update: the pin's child check (8838-8841) runs before
    // the sequence one, and the packet carries a newer sequence, so only the
    // child drop can refuse it.
    let mut child = walking_update(base + 40, 2, CONTROL_AT_NEG);
    child.child = true;
    frame
        .agent_update(agent, child)
        .expect("the frame is running");
    wait_frames(&frame, 2);
    let state = ctrl_state(&frame, agent).expect("the state");
    assert_eq!(
        state.last_commands, CONTROL_FWD,
        "the child packet posted nothing"
    );

    // An agent in transit.
    let mut transit = walking_update(base + 50, 3, CONTROL_AT_NEG);
    transit.in_transit = true;
    frame
        .agent_update(agent, transit)
        .expect("the frame is running");
    wait_frames(&frame, 2);
    let state = ctrl_state(&frame, agent).expect("the state");
    assert_eq!(
        state.last_commands, CONTROL_FWD,
        "the in-transit packet posted nothing"
    );
    assert_eq!(
        state.pose_control_flags, 0,
        "the dropped packets ran no movement half"
    );
}

/// A camera-only update runs the camera half alone at the pin
/// (`LLClientView.cs` 8884-8893 reaches `OnAgentCameraUpdate`, and
/// `SendControlsToScripts` lives behind `OnAgentUpdate`'s `if (movement)` at
/// 8867-8880), and a dropped packet reaches neither exit — so neither posts a
/// control event. The handler's say is the post's only observable: the
/// camera-only update carries the same held raw word, so a send that ran
/// would post the held repeat (`localHeld != 0`, 6722-6733) exactly like the
/// kept update's, and the stale packet's different word would post a release
/// edge. Exactly one control say — the held edge — is the pin's shape; an
/// ungated send goes red here.
#[test]
fn a_camera_only_and_stale_update_send_no_control_event() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    rooted(&frame, agent);
    let (rx, thread) = held_forward_script(&frame);

    let base = clock_ms(Instant::now());
    // The held edge: the first update is forced, the movement half runs, and
    // the fan-out posts held 1 changed 1 (6717-6735).
    frame
        .agent_update(agent, walking_update(base, 1, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        control_says(&thread, &rx),
        vec![format!("control {agent} 1 1")],
        "the held edge posts"
    );

    // The camera-only update 5 ms later: the same raw word held — within the
    // 20 ms window, so the held-key rule does not fire — with the camera
    // center moved past VDELTA (0.01, 8808-8819). The movement half does not
    // run, so the send does not either.
    let mut camera = walking_update(base + 5, 2, CONTROL_AT_POS);
    camera.camera_center = [128.5, 128.0, 26.0];
    frame
        .agent_update(agent, camera)
        .expect("the frame is running");
    wait_frames(&frame, 2);
    let says = control_says(&thread, &rx);
    assert!(says.is_empty(), "the camera-only update posted {says:?}");

    // A late older packet carrying a different word: dropped before either
    // half (8833-8844), so it posts no release edge either.
    let stale = walking_update(base + 10, 2, CONTROL_AT_NEG);
    frame
        .agent_update(agent, stale)
        .expect("the frame is running");
    wait_frames(&frame, 2);
    let says = control_says(&thread, &rx);
    assert!(says.is_empty(), "the stale packet posted {says:?}");
}

/// While a key is held, the pin's rate is the significance gate: the raw
/// held-key rule (`LLClientView.cs` 8784-8790, 20 ms) keeps the movement half
/// running, and `SendControlsToScripts` posts on every such call while
/// anything interesting is held (6722-6733) — including for a script that
/// took the only held direction bit, whose filtered word stays zero and whose
/// raw word never changes. The repeat posts held 1 changed 0: the word is
/// still held and nothing changed since the last call. An implementation that
/// gated the send on the movement half while the ignore filter sat in front
/// of the significance gate would stop after the first post — the filtered
/// word neither changes nor holds, so the half stops, and the post stops with
/// it; this case is the call-site round's named trap.
#[test]
fn a_held_ignored_key_keeps_posting_while_the_movement_half_filters_it() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    rooted(&frame, agent);
    let (rx, thread) = held_forward_script(&frame);

    let base = clock_ms(Instant::now());
    frame
        .agent_update(agent, walking_update(base, 1, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        control_says(&thread, &rx),
        vec![format!("control {agent} 1 1")],
        "the held edge posts"
    );

    // The same raw word, still held, 25 ms later: past the 20 ms window the
    // held-key rule fires on the raw flags, the movement half runs — and the
    // ignored forward still filters to zero on the presence — and the send
    // posts the held repeat.
    frame
        .agent_update(agent, walking_update(base + 25, 2, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        control_says(&thread, &rx),
        vec![format!("control {agent} 1 0")],
        "the held repeat posts while the ignored key stays held"
    );

    // And again 25 ms after that: the pin posts on every such call, not once.
    frame
        .agent_update(agent, walking_update(base + 50, 3, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        control_says(&thread, &rx),
        vec![format!("control {agent} 1 0")],
        "every significant call while the key is held posts"
    );

    let state = ctrl_state(&frame, agent).expect("the state");
    assert_eq!(
        state.pose_control_flags, 0,
        "the movement half ran on the filtered word the whole time"
    );
}

/// Start one region script over the test's item and part, pump it once and
/// collect the says the engine handed over. The script's `state_entry` runs to
/// completion inside the pump, so every say it made — its own `llSay` and any
/// DEBUG_CHANNEL shout a scene call raised — is in the batch. This is the same
/// start the control-event case above runs, factored out for the two cases
/// whose script needs no agent update between its calls.
fn run_region_script(frame: &TerrainFrame, source: &str) -> Vec<HostSay> {
    let item = RegionScriptItem {
        item_id: item_uuid(),
        part_id: part_uuid(),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the script started");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the script did not start: {outcome:?}"
    );
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle was read")
        .expect("the frame's worker started no script thread");
    let mut says = drain_ready_notes(&rx);
    let report = thread.set_region_clock(None).expect("the clock was set");
    assert!(!report.capped, "the pump hit a cap after the start");
    says.extend(drain_ready_notes(&rx));
    says
}

/// The refusal the pin's `ShoutError` raises for a take without
/// `PERMISSION_TAKE_CONTROLS`, observed end to end on the frame's region-start
/// path. The raw `Request::ScriptScene` answer above carries the refusal's
/// text but not the channel it is spoken on, so this drives the same refusal
/// through a real script: the frame answers `ValueDelayed` with the shout, the
/// shim speaks it with `ll.Say` on DEBUG_CHANNEL (`executor.cpp`
/// `scene_answer_pause`, 3115-3151), and the say reaches the sink on
/// DEBUG_CHANNEL — `SlConst.cs` 77, 2147483647 — carrying the pin's whole
/// prefixed line (`LSLSystemAPI.cs` 3427 through `ShoutError` 658-663), not
/// the body alone and not on channel 0. A refusal routed to channel 0, or
/// spoken without the `"Script error: "` prefix, goes red here.
#[test]
fn a_region_script_refusal_shouts_the_exact_line_on_the_debug_channel() {
    // No grant: the part carries mask 0, so the take refuses (3425-3429).
    let frame = ctrl_frame(0);
    let agent = agent_uuid();
    rooted(&frame, agent);

    let source = concat!(
        "default\n",
        "{\n",
        "    state_entry()\n",
        "    {\n",
        "        llTakeControls(0x00000001, TRUE, FALSE);\n",
        "        llSay(0, \"after\");\n",
        "    }\n",
        "}\n",
    );
    let says = run_region_script(&frame, source);

    let shouts: Vec<String> = says
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();
    assert_eq!(
        shouts,
        vec![REFUSAL_SHOUT.to_string()],
        "the one DEBUG_CHANNEL shout is the pin's exact prefixed line, got {says:?}"
    );
    assert!(
        says.iter()
            .any(|say| say.channel == 0 && say.message == b"after"),
        "the script ran past the refusal on channel 0: {says:?}"
    );
    assert!(
        ctrl_state(&frame, agent)
            .and_then(|state| state.registrations.into_iter().next())
            .is_none(),
        "a refused take registers nothing"
    );
}

/// `llGetPermissionsKey` and `llReleaseControls` driven end to end through a
/// real region-start script — the binding's `result=key` marshalling and its
/// `scene=write` registration the raw `Request::ScriptScene` channel cannot
/// exercise, since that channel hand-builds the `SceneCall` and no script ever
/// calls the two. The script reads the granter's key before it takes
/// (`before <agent>`), takes the controls, releases them, and reads the key
/// again: the release ends the grant (`LSLSystemAPI.cs` 3472-3501,
/// `PermsChange` writing the mask without the bit and the granter zero with
/// it), so the second read answers the zero key (`after 00000000-…`). The key
/// answers come back through the engine as key results the script stringifies;
/// the released registration and the ended grant are the frame's read-back
/// after the script's release call ran through it.
#[test]
fn a_region_script_reads_the_key_and_releases_the_controls() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    rooted(&frame, agent);

    let source = concat!(
        "default\n",
        "{\n",
        "    state_entry()\n",
        "    {\n",
        "        llSay(0, \"before \" + (string)llGetPermissionsKey());\n",
        "        llTakeControls(0x00000001, TRUE, FALSE);\n",
        "        llReleaseControls();\n",
        "        llSay(0, \"after \" + (string)llGetPermissionsKey());\n",
        "    }\n",
        "}\n",
    );
    let says = run_region_script(&frame, source);

    let spoken: Vec<String> = says
        .iter()
        .filter(|say| say.channel == 0)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();
    assert!(
        spoken.contains(&format!("before {}", agent)),
        "the key answer reaches the script as the granter, got {spoken:?}"
    );
    assert!(
        spoken.contains(&format!("after {}", Uuid::nil())),
        "the release ended the grant, so the second key answer is the zero key, got {spoken:?}"
    );

    let state = ctrl_state(&frame, agent).expect("the agent is logged in");
    assert!(
        state.registrations.is_empty(),
        "the release unregistered the item through the engine (6660-6672)"
    );
    let (granter, mask) = ctrl_grant(&frame);
    assert_eq!(mask, 0, "the release ended the take-controls bit");
    assert_eq!(granter, Uuid::nil(), "the granter goes zero with the mask");
}

/// The row's oracle spec names the pass-on case, and every frame take above
/// drives `pass_on = 0`, so the third `SendTakeControls` packet's
/// `pass_to_agent` flag — `pass_on == 1` (`ScenePresence.cs` 6510) — and the
/// `pass_on 1, accept 1` leg that clears the whole ignore word (6487) would go
/// unobserved through the frame. This re-takes a live item with
/// `pass_on = 1, accept = 1` and asserts the ignore word is cleared, the
/// registration carries the event word with no ignore, and the third packet
/// carries `pass_to_agent`. A third packet written with the wrong comparison —
/// always false, say — goes red here where the `pass_on = 0` cases stay green.
#[test]
fn a_pass_on_with_accept_take_clears_the_ignore_word_and_marks_the_third_packet() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    // An accept 0 / pass_on 0 take first, so the ignore word holds FORWARD and
    // the pass-on-with-accept leg's clearing of the whole word is observable.
    ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 0, 0],
                ..SceneArgs::default()
            },
        ),
    );
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .ignored_controls,
        CONTROL_FWD
    );
    feed.take_avatar_packets(usize::MAX);

    // The pass_on 1 / accept 1 re-take of the same item (6485-6490).
    let answer = ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_RIGHT as i32, 1, 1],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "a pass-on take answers nothing, got {answer:?}"
    );
    let state = ctrl_state(&frame, agent).expect("the state");
    assert_eq!(
        state.ignored_controls, 0,
        "the pass_on 1 / accept 1 leg clears the whole ignore word (6487)"
    );
    assert_eq!(
        state.registrations,
        vec![(item_uuid(), 0, CONTROL_RIGHT)],
        "the re-take left the event word at RIGHT with no ignore (6488-6489)"
    );
    let packets = ctrl_packets(&feed);
    assert_eq!(
        packets.last(),
        Some(&(true, CONTROL_RIGHT, true)),
        "the third packet carries pass_to_agent for pass_on 1 (6510), got {packets:?}"
    );
}

/// The `pass_on 1, accept 0` re-take over a live registration — the removal leg
/// (6495-6503), which the `pass_on = 0` cases never reach. It releases the
/// registration, clears those bits from the ignore word, and still marks the
/// third packet's `pass_to_agent`.
#[test]
fn a_pass_on_without_accept_retake_releases_the_live_registration() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    // A granted take with accept 1 / pass_on 0 leaves a live registration and
    // an ignore word holding FORWARD.
    ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(
        !ctrl_state(&frame, agent)
            .expect("the state")
            .registrations
            .is_empty(),
        "the granted take registered the item"
    );
    feed.take_avatar_packets(usize::MAX);

    // The pass_on 1 / accept 0 re-take of the same item releases it.
    ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 0, 1],
                ..SceneArgs::default()
            },
        ),
    );
    let state = ctrl_state(&frame, agent).expect("the state");
    assert!(
        state.registrations.is_empty(),
        "the pass_on 1 / accept 0 re-take released the live registration (6498-6501)"
    );
    assert_eq!(
        state.ignored_controls, 0,
        "the release leg cleared FORWARD from the ignore word (6497)"
    );
    let packets = ctrl_packets(&feed);
    assert_eq!(
        packets.last(),
        Some(&(true, CONTROL_FWD, true)),
        "the release's third packet carries pass_to_agent for pass_on 1 (6510), got {packets:?}"
    );
}

/// Pump the script thread until two consecutive passes are quiet, so a request
/// the stop or the start raised has been applied on the frame before the read
/// that follows. Both control calls are blocking round trips the frame answers on
/// its own thread (D39), so a quiet pass is a landed call and not an argument
/// about the channel's ordering.
fn pump_quiet(thread: &ScriptThread) {
    let deadline = Instant::now() + CTRL_WAIT;
    let mut quiet_rounds = 0;
    loop {
        let report = thread.set_region_clock(None).expect("the clock was set");
        assert!(!report.capped, "the pump hit a cap");
        quiet_rounds = if report.drives == 0 {
            quiet_rounds + 1
        } else {
            0
        };
        if quiet_rounds >= 2 {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the script thread never settled after {} passes",
            report.passes
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Pump until the started script's `llTakeControls` has written its
/// registration, and answer the presence's control state once it has.
fn wait_taken(frame: &TerrainFrame, agent: Uuid, thread: &ScriptThread) -> AgentControlState {
    let deadline = Instant::now() + CTRL_WAIT;
    loop {
        pump_quiet(thread);
        let state = ctrl_state(frame, agent).expect("the agent is logged in");
        if !state.registrations.is_empty() {
            return state;
        }
        assert!(
            Instant::now() < deadline,
            "the started script never took its controls"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The frame's own answer to a control request, raised the way the script
/// thread's bridge raises it (Q799's review FIX 3) and waited for the way the
/// frame answers it. The two cases below reach the frame this way because the
/// guards they hold — the record's absence, a grant already ended — are not ones
/// a started region script can be put in without a second item.
fn ctrl_control_request(frame: &TerrainFrame, item: Option<Uuid>, release: bool) {
    let (tx, rx) = std::sync::mpsc::channel();
    let request = if release {
        Request::ControlsRelease { item, reply: tx }
    } else {
        Request::ControlsRetake {
            owner: SceneOwner::Part(part_uuid()),
            item,
            reply: tx,
        }
    };
    frame.request(request).expect("the frame is running");
    rx.recv_timeout(CTRL_WAIT)
        .expect("the frame did not answer");
}

/// Q799's review FIX 3, end to end over the real path: a started region
/// script's `llTakeControls` registration is let go at the owner's stop and
/// taken again at its start, and the observable is the avatar's movement — the
/// ignored word the movement filter subtracts, and the presence's control flags
/// it leaves.
///
/// The route is the owner's checkbox, not a hand-raised request:
/// `region_set_enabled` posts the request, the frame's own script thread applies
/// it through `ProcessEnableDisable` → `ApplyEnableDisable`
/// (`PhloxExecutionScheduler.cs` 2038-2075 at Pin10 `7dbaf74dd6`), whose disable
/// arm runs `api.OnScriptStopped` (2071) → `ReleaseControlsOnUnload`
/// (`LSLSystemAPI.cs` 720-725, 761-773), and whose start arm runs `StartAfterStop`
/// (2104-2135) ending in `OnScriptInjected(false)` (2133) → `TakeControlsInternal`
/// (1323-1340). The bridge between them is the frame's own `FrameBridge`, so the
/// registration, the ignore union, the record and the grant are all the real
/// ones.
///
/// The harm the review names is the first half: with passing disabled the take
/// puts FORWARD into the holder's ignored word, and a stop that left the
/// registration standing suppressed the avatar's movement for as long as the
/// script stayed stopped. The second half is the pair's other door — without the
/// retake, a script the owner stopped and started again would have lost the
/// capture until it called `llTakeControls` once more.
#[test]
fn a_stopped_scripts_take_is_released_and_its_start_takes_it_again() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);
    let (rx, thread) = held_forward_script(&frame);

    // The script's `state_entry` took FORWARD with accept and no pass-on, so
    // FORWARD is in the ignore union and the registration is live.
    let state = wait_taken(&frame, agent, &thread);
    assert_eq!(
        state.registrations,
        vec![(item_uuid(), CONTROL_FWD, CONTROL_FWD)],
        "the started script's take registered (6464-6503)"
    );
    assert_eq!(state.ignored_controls, CONTROL_FWD);
    // The negative control the movement half is read against: with the word
    // ignored the presence's control flags go clear on the same raw update.
    let base = clock_ms(Instant::now());
    frame
        .agent_update(agent, walking_update(base, 1, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .pose_control_flags,
        0,
        "the taken forward is ignored while the script runs: the avatar's movement is suppressed"
    );
    control_says(&thread, &rx);
    feed.take_avatar_packets(usize::MAX);

    // The owner's stop, through the frame's own script thread.
    assert!(
        thread.region_set_enabled(item_uuid(), false).unwrap(),
        "the frame held no session for the started script"
    );
    pump_quiet(&thread);

    let state = ctrl_state(&frame, agent).expect("the state");
    assert!(
        state.registrations.is_empty(),
        "the stop released the take (761-773 unregisters at 766-771)"
    );
    assert_eq!(
        state.ignored_controls, 0,
        "the ignore union recomputed empty (6660-6672), which is what un-suppresses the avatar"
    );
    // The grant survives the stop, which is what separates this from
    // `llReleaseControls`: the start's retake gates on it (1324-1332).
    assert_eq!(
        ctrl_grant(&frame),
        (agent_uuid(), PERM_TAKE),
        "a stop ends no permission (761-773 touches neither word)"
    );
    assert_eq!(
        ctrl_packets(&feed),
        vec![(false, CONTROL_FWD, false), (false, CONTROL_FWD, true)],
        "the release sent the pin's two packets with the removed event word (6663-6664)"
    );
    // The record the review's other half asks about, read off the frame's own
    // map: an ordinary stop keeps it, `ReleaseControlsOnUnload` (761-773)
    // removing no `MiscAttributes`, and the start below is what reads it back.
    assert_eq!(
        ctrl_record(&frame),
        Some((CONTROL_FWD, 1, 0)),
        "the stop kept the record the script's own `llTakeControls` wrote (3439-3440)"
    );

    // The stopped script's take no longer suppresses the avatar: the same raw
    // forward word now rides through to the presence.
    frame
        .agent_update(agent, walking_update(base + 25, 2, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .pose_control_flags,
        CONTROL_AT_POS,
        "the stopped script's take leaves the avatar's movement free"
    );
    feed.take_avatar_packets(usize::MAX);

    // And the owner's start takes the three words back from the record the
    // release kept — no second `llTakeControls`, the script's handler never ran.
    assert!(
        thread.region_set_enabled(item_uuid(), true).unwrap(),
        "the frame held no session for the stopped script"
    );
    pump_quiet(&thread);

    let state = ctrl_state(&frame, agent).expect("the state");
    assert_eq!(
        state.registrations,
        vec![(item_uuid(), CONTROL_FWD, CONTROL_FWD)],
        "the start retakes the record's three words (910-936, 1323-1340)"
    );
    assert_eq!(
        state.ignored_controls, CONTROL_FWD,
        "the retake's ignore word is the take's own"
    );
    assert_eq!(
        ctrl_packets(&feed),
        vec![
            (false, CONTROL_FWD, false),
            (false, CONTROL_FWD, true),
            (true, CONTROL_FWD, false),
        ],
        "the retake sent the pin's three packets, pass_on 0 marking the third false (6461-6462, 6510)"
    );

    // And the suppression is back, which is the whole point of the pair.
    frame
        .agent_update(agent, walking_update(base + 50, 3, CONTROL_AT_POS))
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .pose_control_flags,
        0,
        "the retaken forward is ignored again"
    );
}

/// The record is the gate both new requests read, and the two guards it gives
/// are the pin's: nothing to release and nothing to take for an item that never
/// took, and nothing to take once `EndPermissions` has forgotten the record
/// (3479-3485) — which is the case a started script cannot be put in, since the
/// pin's own `llReleaseControls` (3449) is the door that ends the grant and the
/// record together.
///
/// What this test witnesses is the answer: no registration, no ignore bit, no
/// packet and no grant written, before a take and after the permission end. It
/// does not witness the record's part in the second half, and the reason is
/// worth writing because the drop looks load-bearing: `EndPermissions` clears
/// the take-controls bit in the same call that drops the record, and
/// `scene_controls_retake` reads the grant itself and refuses on it, so a start
/// takes nothing back with or without it. Dropping the removal leaves this test
/// green. It stays because the pin has it (3479-3485), and because a route that
/// moved the record away from the grant would leave it the only thing standing.
///
/// The release's gate is the other half and is witnessed: a registration is
/// written at one place only (`Scene::register_taken_controls`), which writes
/// the record beside it, so the holder scan finds nothing to release with or
/// without the record everywhere except a pruned item —
/// `the_restart_prune_drops_the_record_and_the_release_then_answers_nothing`
/// holds that case. What a test does witness of the record itself is its three
/// words reaching the retake:
/// `a_pass_on_without_accept_retake_releases_the_live_registration` and
/// `a_stopped_scripts_take_is_released_and_its_start_takes_it_again` carry
/// that, and so does the script thread's own
/// `a_stop_releases_the_taking_scripts_controls_and_a_start_retakes_them`.
#[test]
fn a_control_request_for_an_item_with_no_record_does_nothing() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    // An item the part holds no row for, and no item at all: the pin's
    // `MiscAttributes` has no entry for either (762-763, 912-913).
    let absent = Uuid::from_u128(0x4750_0099);
    for item in [Some(absent), None] {
        ctrl_control_request(&frame, item, true);
        ctrl_control_request(&frame, item, false);
    }
    let state = ctrl_state(&frame, agent).expect("the state");
    assert!(
        state.registrations.is_empty(),
        "a request with no record registered something"
    );
    assert_eq!(
        ctrl_packets(&feed),
        Vec::<(bool, u32, bool)>::new(),
        "a request with no record sent a packet"
    );

    // The granted take writes the record, and `llReleaseControls` ends the grant
    // and forgets it (3449, 3472-3502).
    ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .ignored_controls,
        CONTROL_FWD,
        "the granted take registered the item"
    );
    feed.take_avatar_packets(usize::MAX);
    ctrl_answer(
        &frame,
        ctrl_call(SCENE_RELEASE_CONTROLS, SceneArgs::default()),
    );
    assert_eq!(
        ctrl_grant(&frame),
        (Uuid::nil(), 0),
        "the release ended the grant"
    );
    feed.take_avatar_packets(usize::MAX);

    // The stop's release then finds no registration to unregister, and the
    // start's retake finds no record to read: the permission end forgot it.
    ctrl_control_request(&frame, Some(item_uuid()), true);
    ctrl_control_request(&frame, Some(item_uuid()), false);
    let state = ctrl_state(&frame, agent).expect("the state");
    assert!(
        state.registrations.is_empty(),
        "a retake after the permission end registered controls whose grant ended"
    );
    assert_eq!(state.ignored_controls, 0);
    assert_eq!(
        ctrl_packets(&feed),
        Vec::<(bool, u32, bool)>::new(),
        "a request after the permission end sent a packet"
    );
    assert_eq!(
        ctrl_grant(&frame),
        (Uuid::nil(), 0),
        "the requests after the permission end wrote the grant"
    );
}

/// The granted take the call route writes: FORWARD, accept and no pass-on.
fn ctrl_take_forward(frame: &TerrainFrame) {
    ctrl_answer(
        frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
}

/// The restart walk's own prune, raised the way the walk raises it
/// (`region_scripts.rs`'s closing call), and its answer: how many saved rows
/// went. No store is installed in this module, so the answer is zero and the
/// rows are Q802's; what the retain beside it does to the record is this row's.
fn ctrl_prune(frame: &TerrainFrame, keep: HashSet<Uuid>) -> usize {
    frame
        .prune_saved_scripts(keep)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the prune answered")
}

/// The restart walk's prune is the record's bound between restarts, and the
/// state it leaves is the one state that separates the record from the
/// registration: an item the region no longer holds keeps its registration on
/// the avatar and loses its record, because `Request::PruneSavedScripts` drops
/// the record and touches no presence.
///
/// Every other case here writes and removes the two together —
/// `Scene::register_taken_controls` is the one place a registration is written
/// and it writes the record beside it — so the release's holder scan finds
/// nothing to release with or without the record, and taking either the gate
/// or the retain leaves them green. This is the case that does not: with the
/// record gone the release answers nothing and the registration stands, and
/// with the retain gone, or the gate gone, the two packets ride and the
/// registration is cleared.
#[test]
fn the_restart_prune_drops_the_record_and_the_release_then_answers_nothing() {
    let frame = ctrl_frame(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    // The granted take writes the record and the registration beside it, and a
    // prune that keeps the item leaves the record standing: the stop's release
    // still finds the holder and sends the pin's two packets (6651-6677). The
    // grant survives a stop's release, which is what lets the second take below
    // go through the same door (1324-1332).
    ctrl_take_forward(&frame);
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .ignored_controls,
        CONTROL_FWD,
        "the granted take registered the item"
    );
    feed.take_avatar_packets(usize::MAX);
    assert_eq!(
        ctrl_prune(&frame, HashSet::from([item_uuid()])),
        0,
        "no store is installed, so the prune drops no row"
    );
    ctrl_control_request(&frame, Some(item_uuid()), true);
    assert_eq!(
        ctrl_packets(&feed),
        vec![(false, CONTROL_FWD, false), (false, CONTROL_FWD, true)],
        "the release with the record standing sent the pin's two packets"
    );
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .ignored_controls,
        0,
        "the release unregistered the item and recomputed the union"
    );
    feed.take_avatar_packets(usize::MAX);

    // A take for an item the region no longer holds, and the prune the walk
    // raises for it: the record goes and the registration stays. The release
    // then has the pin's answer for an item with no record (762-763) — nothing
    // at all, and the registration untouched.
    ctrl_take_forward(&frame);
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .ignored_controls,
        CONTROL_FWD,
        "the second take registered the item again"
    );
    feed.take_avatar_packets(usize::MAX);
    assert_eq!(ctrl_prune(&frame, HashSet::new()), 0, "no row to drop");
    ctrl_control_request(&frame, Some(item_uuid()), true);
    assert_eq!(
        ctrl_packets(&feed),
        Vec::<(bool, u32, bool)>::new(),
        "a release with no record answers nothing (762-763)"
    );
    assert_eq!(
        ctrl_state(&frame, agent)
            .expect("the state")
            .ignored_controls,
        CONTROL_FWD,
        "the prune left the registration standing and the release did not touch it"
    );
}

/// The stored part with the test's own agent as its owner, which is what
/// `CanDeleteObject`'s owner rule admits without god mode
/// (`PermissionsModule.CanDeleteObject` 1269-1270, the attachment refusal at
/// 1266 the check never reaches; `ActionPermissions::allows`'s `own`). Nothing
/// else differs from [`ctrl_frame`], so the two cases below turn on the one word
/// the delete and the take gate read and not on a privilege.
fn ctrl_frame_owned(mask: i32) -> TerrainFrame {
    let mut part = ctrl_part(agent_uuid(), mask);
    part.owner_id = agent_uuid();
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// One item's `Control` record read off the frame's own map: the three words
/// `register_taken_controls` writes beside the registration — `controls`,
/// `accept`, `pass_on` — or `None` for an item the region holds no record for.
/// The frame answers the map's own `ControlTake`; the helper unpacks it so a
/// case compares the record against the bare triple its assertions spell.
fn ctrl_record(frame: &TerrainFrame) -> Option<(u32, i32, i32)> {
    let take = frame
        .control_record(item_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the record was read");
    take.map(|take| (take.controls, take.accept, take.pass_on))
}

/// Q799's review FIX, at the door the review names second: the viewer's delete
/// with trash off. The record's lifetime is its item's, as the pin's is — a word
/// of the script instance's own runtime state (`LSLSystemAPI.cs` 3439 at Pin10
/// `7dbaf74dd6`, over the dictionary the instance's constructor opens at
/// `RuntimeState.cs` 401), ended by `DeleteSceneObject(group, silent,
/// removeScripts: true)` (`Scene.cs` 2934-2940, whose 2939 passes the flag as
/// `sceneObjectBeingDeleted`) through `RemoveScriptInstances` →
/// `RemoveScriptInstance` (`SceneObjectPartInventory.cs` 782-800) → the
/// engine's `OnRemoveScript`. Ferroan keeps the record per item on the scene
/// instead, so the removal ends it here; before the fix the record of the
/// deleted item stood until the restart's `PruneSavedScripts` swept it, one
/// entry per departed item for as long as the region ran.
///
/// The witness is the record itself plus what it gates, and the registration is
/// read rather than assumed either way. It does not stand, and that is the pin's
/// own doing and not a Ferroan one: a removal leaves the holds the core does not
/// release itself to the engine, `ReleaseCoreHoldsOnRemove`'s doc naming
/// "taken controls" first among "what the core keeps for a script by its item id
/// and the region's removal does not release itself" (`PhloxEngine.cs`
/// 909-914), and its body walking every root presence that has the item's
/// controls to unregister it (915-927). The pin's two engine bodies disagree on
/// that walk — `XMREngine.OnRemoveScript` (1550-1602) releases nothing — and
/// Phlox is the reading carried, being the engine Ferroan's own thread runs
/// (`ferroan-scripting` links Linden's SLua engine, which Phlox drives, obtained
/// under D151) and the one `docs/found/Q448.md` records for this same pair.
/// `Scene::scene_script_end` is Ferroan's walk of it:
/// `tests/script_end_releases.rs` drives the multi-holder case and this run the
/// door that writes what the walk releases.
///
/// The record is read directly, not inferred from a later request: the retake
/// refuses on the grant, which the delete never ends, so a retake takes nothing
/// back with or without the record — the reason
/// `a_control_request_for_an_item_with_no_record_does_nothing` gives for the same
/// gap. The release's two `ScriptControlChange` packets are drained above and not
/// asserted here: their shape against the pin's `OwnControlChange()` (920) is
/// unverified, and asserting it would bless that shape.
#[test]
fn a_deleted_group_retires_the_record_of_its_scripts() {
    let frame = ctrl_frame_owned(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    ctrl_take_forward(&frame);
    assert_eq!(
        ctrl_record(&frame),
        Some((CONTROL_FWD, 1, 0)),
        "the granted take wrote the record beside the registration (3439-3440)"
    );
    feed.take_avatar_packets(usize::MAX);

    // The owner's own delete through the door the region's `DeRezObject` arm
    // reaches, trash off so the group is removed at once and not queued for the
    // copy worker (`Scene.m_useTrashOnDelete`, `Scene.cs` 1069).
    frame
        .set_use_trash_on_delete(false)
        .expect("the setting takes");
    wait_frames(&frame, 3);
    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    frame
        .derez_delete(agent, Uuid::nil(), vec![local])
        .expect("the frame is running");
    wait_frames(&frame, 3);
    assert!(
        frame.objects.view(local).is_none(),
        "the delete left the group in the scene, so nothing below witnesses a removal"
    );
    assert!(
        frame.objects.is_removed(local),
        "the group carries no IsDeleted mark"
    );
    feed.take_avatar_packets(usize::MAX);

    assert_eq!(
        ctrl_record(&frame),
        None,
        "the record retired with the item the group carried (`Scene.cs` 2938-2939)"
    );

    // The two readers of the record then answer the pin's nothing for an item
    // with no record (762-763, 912-913): no packet and no registration.
    ctrl_control_request(&frame, Some(item_uuid()), true);
    ctrl_control_request(&frame, Some(item_uuid()), false);
    assert_eq!(
        ctrl_packets(&feed),
        Vec::<(bool, u32, bool)>::new(),
        "a release and a retake of a removed item's record sent a packet"
    );
    let state = ctrl_state(&frame, agent).expect("the state");
    assert_eq!(
        state.registrations,
        Vec::<(Uuid, u32, u32)>::new(),
        "the release ended the registration with the record, `ReleaseCoreHoldsOnRemove` (`PhloxEngine.cs` 915-927) unregistering every root presence that holds the item's controls and `Scene::scene_script_end` being that walk"
    );
    assert_eq!(
        state.ignored_controls,
        crate::controls::CONTROL_ZERO,
        "the ignore union recomputed over the registrations that stand, and none stands"
    );
}

/// The same end at the door the review names first: taking the object into
/// inventory. `DeRezObject` with Take and no copy admits through
/// `CanTakeObject` and removes the group in the copy job's own loop
/// (`enqueue_derez_copies`), the pin's `DeleteToInventory` →
/// `DeleteGroupFromScene` order (`AsyncSceneObjectGroupDeleter.cs` 84-88), and
/// the record goes with it. The trashed delete reaches this same loop by the
/// trash branch of the same call, so one case covers both routes through it.
///
/// What makes the case a witness of the retirement and not of the removal is
/// the record read after it: the group leaving is what both this case and
/// `a_deleted_group_retires_the_record_of_its_scripts` already assert, and only
/// the record's absence separates the fix from its absence.
#[test]
fn a_taken_group_retires_the_record_of_its_scripts() {
    let frame = ctrl_frame_owned(PERM_TAKE);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    ctrl_take_forward(&frame);
    assert_eq!(
        ctrl_record(&frame),
        Some((CONTROL_FWD, 1, 0)),
        "the granted take wrote the record beside the registration (3439-3440)"
    );
    feed.take_avatar_packets(usize::MAX);

    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    frame
        .derez_take(agent, false, Uuid::nil(), vec![local])
        .expect("the frame is running");
    wait_frames(&frame, 3);
    assert!(
        frame.objects.view(local).is_none(),
        "the take left the group in the scene, so nothing below witnesses a removal"
    );
    feed.take_avatar_packets(usize::MAX);

    assert_eq!(
        ctrl_record(&frame),
        None,
        "the record retired with the item the taken group carried"
    );
    ctrl_control_request(&frame, Some(item_uuid()), true);
    assert_eq!(
        ctrl_packets(&feed),
        Vec::<(bool, u32, bool)>::new(),
        "a release of a taken item's record sent a packet"
    );
}

/// Q799's review FIX, the second round: the record ends with the **item** when
/// one item leaves a prim that stays in the region.
///
/// The pin's `RemoveInventoryItem` (`SceneObjectPartInventory.cs` 1472-1514 at
/// Pin10 `7dbaf74dd6`) drops the item's own script instance at 1482 and raises
/// `TriggerRemoveScript` for an LSL row at 1497, into `XMREngine.OnRemoveScript`
/// (1550-1602), which disposes the instance and the runtime state its
/// `MiscAttributes[Control]` words live on (`LSLSystemAPI.cs` 3439-3440). Five
/// doors take one item out of a prim that survives — `osRemoveLinkInventory`
/// (`LSLSystemAPI.cs` 12184, the door this review names), `llRemoveInventory`
/// (5689), `iwRemoveLinkInventory` (6061, Q558), the buy worker's contents move
/// through `RemoveNonCopyTaskItemFromPrim` (`Scene.Inventory.cs` 2044 under
/// 2271) and the exclusive removal inside `llRemoteLoadScriptPin` (Q452,
/// `SceneObjectPartInventory.cs` 1053) — and each carries its own case below.
/// Ferroan's group doors cannot end what one of those took: `leaving_group_items`
/// enumerates the scripts the group **still holds**, and this item is no longer
/// one of them, so the entry stood until the restart's prune — one entry per
/// removed script while the live item count stayed bounded.
///
/// What makes the case a witness of the retirement and not of the group doors:
/// the record is read after the removal and **before** any delete, with the prim
/// still in the scene and carrying zero scripts. A change that retired the
/// record only when the group leaves leaves the assertion red, and so does one
/// that retires nothing.
///
/// The caller is the item itself, which upstream `OSSL_Api.cs` refuses with a
/// `ScriptDeleteException` and the Phlox port this row follows does not carry
/// (`docs/found/Q536.md`); the handler reads no caller and answers the removal
/// either way, which is why this case can drive it over one item.
#[test]
fn a_removed_script_item_retires_its_record_while_its_prim_stays() {
    let frame = ctrl_frame_with_items(PERM_TAKE, &[]);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    ctrl_take_forward(&frame);
    assert_eq!(
        ctrl_record(&frame),
        Some((CONTROL_FWD, 1, 0)),
        "the granted take wrote the record beside the registration (3439-3440)"
    );
    feed.take_avatar_packets(usize::MAX);

    let answer = ctrl_remove_link_inventory(&frame, item_uuid(), SCRIPT_ITEM_NAME);
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "the pin answers nothing for a removal that took, got {answer:?}"
    );
    wait_frames(&frame, 2);
    feed.take_avatar_packets(usize::MAX);

    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    let view = frame
        .objects
        .view(local)
        .expect("the prim stays in the region, so no group door can be what retired the record");
    assert_eq!(
        view.part
            .items
            .iter()
            .filter(|item| item.inv_type == crate::region_start::INV_TYPE_LSL)
            .count(),
        0,
        "the removal left the prim with zero scripts, the state the review reproduces"
    );
    assert_eq!(
        ctrl_record(&frame),
        None,
        "the record ended with the item the removal took (`SceneObjectPartInventory.cs` 1482, 1497)"
    );

    // The review's second step, the prim's own delete afterwards. The group
    // doors enumerate the scripts the group still holds, so they find nothing
    // here: the record stays ended rather than coming back, and the case below
    // is the one that says the two ends are not the same end.
    frame
        .set_use_trash_on_delete(false)
        .expect("the setting takes");
    wait_frames(&frame, 3);
    frame
        .derez_delete(agent, Uuid::nil(), vec![local])
        .expect("the frame is running");
    wait_frames(&frame, 3);
    assert!(
        frame.objects.view(local).is_none(),
        "the delete left the group in the scene"
    );
    feed.take_avatar_packets(usize::MAX);
    assert_eq!(
        ctrl_record(&frame),
        None,
        "the delete found no script to retire and left the ended record ended"
    );
}

/// The same door over two script items in one prim: the removal ends the record
/// of the item it took and leaves its sibling's. This is the case that tells
/// "retire the removed item" apart from "retire the group", which the case above
/// cannot — one item in one prim makes the two answers identical — and the
/// ordinary shape of the call, one script removing another's item.
#[test]
fn a_removed_script_item_leaves_its_sibling_s_record() {
    let frame = ctrl_frame_with_items(PERM_TAKE, &[(SCRIPT_ITEM2_NAME, CTRL_ITEM2)]);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    ctrl_take_forward(&frame);
    ctrl_answer(
        &frame,
        ctrl_call_on(
            item2_uuid(),
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_RIGHT as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    assert_eq!(
        ctrl_record_of(&frame, item_uuid()),
        Some((CONTROL_FWD, 1, 0)),
        "the first item's take wrote its own record"
    );
    assert_eq!(
        ctrl_record_of(&frame, item2_uuid()),
        Some((CONTROL_RIGHT, 1, 0)),
        "the second item's take wrote its own record, the word `CONTROL_RIGHT` carries apart from the first"
    );
    feed.take_avatar_packets(usize::MAX);

    let answer = ctrl_remove_link_inventory(&frame, item_uuid(), SCRIPT_ITEM2_NAME);
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "the pin answers nothing for a removal that took, got {answer:?}"
    );
    wait_frames(&frame, 2);
    feed.take_avatar_packets(usize::MAX);

    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    assert_eq!(
        frame
            .objects
            .view(local)
            .expect("the prim stays")
            .part
            .items
            .iter()
            .filter(|item| item.inv_type == crate::region_start::INV_TYPE_LSL)
            .count(),
        1,
        "the removal took one of the two scripts and left the other"
    );
    assert_eq!(
        ctrl_record_of(&frame, item2_uuid()),
        None,
        "the removed item's record ended"
    );
    assert_eq!(
        ctrl_record_of(&frame, item_uuid()),
        Some((CONTROL_FWD, 1, 0)),
        "the sibling that stayed keeps its record, which a group-wide retire would have taken"
    );

    // The sibling's own record still serves its two readers: a stop's release
    // finds the holder and sends the pin's two packets (762-773), which is what
    // separates a record that stayed from one that merely was not touched.
    ctrl_control_request(&frame, Some(item_uuid()), true);
    assert_eq!(
        ctrl_packets(&feed),
        vec![(false, CONTROL_FWD, false), (false, CONTROL_FWD, true)],
        "the sibling's release still found its record and its holder"
    );
}

/// The script item's name in the removal cases: `osRemoveLinkInventory` selects
/// the item by name (`LSLSystemAPI.cs` 12183 over
/// `TaskInventory.GetInventoryItem(name)`), so the fixture's row has to carry
/// one. [`ctrl_part`]'s blank name would answer a lookup for the empty text and
/// nothing else, which makes a case a witness of an empty name rather than of a
/// script.
const SCRIPT_ITEM_NAME: &str = "ctrl-script1";

/// The second script item's id and name, for the case that removes one of two.
const CTRL_ITEM2: u128 = 0x4750_0012;
const SCRIPT_ITEM2_NAME: &str = "ctrl-script2";

/// The link number the removal cases select: `LINK_ROOT` (1), the engine's own
/// number, which [`crate::frame::scene_link_inventory`]'s `scene_link_part`
/// resolves to the group's root.
const CTRL_LINK_ROOT: i32 = 1;

fn item2_uuid() -> Uuid {
    Uuid::from_u128(CTRL_ITEM2)
}

/// The test's stored part with its script item named and, for the two-item
/// case, a sibling beside it — every field the grant and the script's asset type
/// need written the way [`ctrl_part`] writes it, the sibling a clone of it with
/// its own id and name. The owner is the test's agent, as [`ctrl_frame_owned`]
/// makes it, so the delete is the owner's own.
fn ctrl_frame_with_items(mask: i32, extra: &[(&str, u128)]) -> TerrainFrame {
    let mut part = ctrl_part(agent_uuid(), mask);
    part.items[0].name = SCRIPT_ITEM_NAME.to_string();
    for (name, id) in extra {
        let mut sibling = part.items[0].clone();
        sibling.item_id = Uuid::from_u128(*id);
        sibling.name = (*name).to_string();
        part.items.push(sibling);
    }
    part.owner_id = agent_uuid();
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// One scene call against the test's part and an item other than the test's
/// first, which [`ctrl_call`] hardcodes.
fn ctrl_call_on(item: Uuid, func: i32, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(item),
        owner: SceneOwner::Part(part_uuid()),
        item: Some(item),
        args,
    }
}

/// `osRemoveLinkInventory` over the test's part: the root link number and the
/// item's name, the two arguments the generated arm decodes
/// (`os_remove_link_inventory.cpp` 44-47), raised by the script `caller`.
fn ctrl_remove_link_inventory(frame: &TerrainFrame, caller: Uuid, name: &str) -> SceneAnswer {
    ctrl_answer(
        frame,
        ctrl_call_on(
            caller,
            SCENE_OS_REMOVE_LINK_INVENTORY,
            SceneArgs {
                ints: vec![CTRL_LINK_ROOT],
                texts: vec![name.as_bytes().to_vec()],
                ..SceneArgs::default()
            },
        ),
    )
}

/// One item's `Control` record read off the frame's map, as [`ctrl_record`]
/// reads the test's first item and for any other.
fn ctrl_record_of(frame: &TerrainFrame, item: Uuid) -> Option<(u32, i32, i32)> {
    let take = frame
        .control_record(item)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the record was read");
    take.map(|take| (take.controls, take.accept, take.pass_on))
}

/// The same end at the second door that reaches `RemoveInventoryItem`:
/// `llRemoveInventory` (Q448), `LSLSystemAPI.cs` 5689, whose name walk and
/// null-host answers [`crate::frame::scene_inventory_edits`]'s handler ports.
/// Q448's own replay covers what that call sends; this is the record's end,
/// which the review's FIX names for the removal family and which
/// [docs/found/Q452.md](../../../../../docs/found/Q452.md) lists among the
/// effects that path had no counterpart for. The prim stays and the sibling
/// case above is what tells this door's retire apart from a group-wide one.
#[test]
fn the_ll_remove_inventory_door_retires_the_record_too() {
    let frame = ctrl_frame_with_items(PERM_TAKE, &[]);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    ctrl_take_forward(&frame);
    assert_eq!(
        ctrl_record(&frame),
        Some((CONTROL_FWD, 1, 0)),
        "the granted take wrote the record beside the registration (3439-3440)"
    );
    feed.take_avatar_packets(usize::MAX);

    let answer = ctrl_answer(
        &frame,
        ctrl_call(
            SCENE_REMOVE_INVENTORY,
            SceneArgs {
                texts: vec![SCRIPT_ITEM_NAME.as_bytes().to_vec()],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "the pin answers nothing for a removal that took, got {answer:?}"
    );
    wait_frames(&frame, 2);
    feed.take_avatar_packets(usize::MAX);

    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    let view = frame.objects.view(local).expect("the prim stays");
    assert_eq!(
        view.part
            .items
            .iter()
            .filter(|item| item.inv_type == crate::region_start::INV_TYPE_LSL)
            .count(),
        0,
        "the removal left the prim with zero scripts"
    );
    assert_eq!(
        ctrl_record(&frame),
        None,
        "the record ended with the item on this door too (`LSLSystemAPI.cs` 5689 over `SceneObjectPartInventory.cs` 1482)"
    );
}

/// The third door, and the one no other row reaches: the buy worker's
/// contents move (`RemoveNonCopyTaskItemFromPrim`, `Scene.Inventory.cs`
/// 2028-2047 over the per-item loop at 2264-2277), whose `RemoveInventoryItem`
/// at 2044 drops a non-copy task item's script instance as the other two do.
/// `buy_drive.rs` posts the move only for items the snapshot's prim holds, so
/// an id the store skips is one that already left, and retiring the request's
/// ids leaves no record a surviving prim could still be waiting on.
#[test]
fn the_buy_move_door_retires_the_record_too() {
    let frame = ctrl_frame_with_items(PERM_TAKE, &[]);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    ctrl_take_forward(&frame);
    assert_eq!(
        ctrl_record(&frame),
        Some((CONTROL_FWD, 1, 0)),
        "the granted take wrote the record beside the registration (3439-3440)"
    );
    feed.take_avatar_packets(usize::MAX);

    let root = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    frame
        .buy_remove_task_items(root, vec![item_uuid()])
        .expect("the frame is running");
    wait_frames(&frame, 2);
    feed.take_avatar_packets(usize::MAX);

    let view = frame.objects.view(root).expect("the prim stays");
    assert_eq!(
        view.part
            .items
            .iter()
            .filter(|item| item.inv_type == crate::region_start::INV_TYPE_LSL)
            .count(),
        0,
        "the move left the prim with zero scripts"
    );
    assert_eq!(
        ctrl_record(&frame),
        None,
        "the record ended with the item on this door too (`Scene.Inventory.cs` 2044 over `SceneObjectPartInventory.cs` 1482)"
    );
}

/// One further door, and the one the review's own text does not name: the `iw`
/// table's removal, `iwRemoveLinkInventory` (`LSLSystemAPI.cs` 6043-6063 at
/// Pin10, Q558), whose 6061 call is the same `RemoveInventoryItem` and whose
/// selection keeps every prim it empties. A sweep of the store's two ports is
/// what found it, and the sweep is why the entry names every door the store's
/// ports reach and not only the three this row's FIX text lists.
#[test]
fn the_iw_remove_link_inventory_door_retires_the_record_too() {
    let frame = ctrl_frame_with_items(PERM_TAKE, &[]);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    ctrl_take_forward(&frame);
    assert_eq!(
        ctrl_record(&frame),
        Some((CONTROL_FWD, 1, 0)),
        "the granted take wrote the record beside the registration (3439-3440)"
    );
    feed.take_avatar_packets(usize::MAX);

    let answer = ctrl_answer(
        &frame,
        ctrl_call_on(
            item_uuid(),
            SCENE_REMOVE_LINK_INVENTORY,
            SceneArgs {
                ints: vec![CTRL_LINK_ROOT],
                texts: vec![SCRIPT_ITEM_NAME.as_bytes().to_vec()],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Void)),
        "the pin answers nothing for a removal that took, got {answer:?}"
    );
    wait_frames(&frame, 2);
    feed.take_avatar_packets(usize::MAX);

    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    let view = frame.objects.view(local).expect("the prim stays");
    assert_eq!(
        view.part
            .items
            .iter()
            .filter(|item| item.inv_type == crate::region_start::INV_TYPE_LSL)
            .count(),
        0,
        "the removal left the prim with zero scripts"
    );
    assert_eq!(
        ctrl_record(&frame),
        None,
        "the record ended with the item on this door too (`LSLSystemAPI.cs` 6061 over `SceneObjectPartInventory.cs` 1482)"
    );
}

/// The remote-load door's two parts and the destination's item (Q799's review
/// FIX, the second round). `llRemoteLoadScriptPin` reads the caller's own part
/// as the source and the destination the call's text names, and the store's
/// exclusive removal takes the destination's first item of the script's name
/// before its add (`SceneObjectPartInventory.cs` 1046-1056 at Pin10). The two
/// parts share [`CTRL_OWNER`], which is the pin's strict ownership gate
/// (3003-3008), and the destination carries the Modify bit and a pin the call
/// names.
const CTRL_REMOTE_SRC: u128 = 0x4750_0031;
const CTRL_REMOTE_DEST: u128 = 0x4750_0032;
const CTRL_REMOTE_ITEM: u128 = 0x4750_0033;
const REMOTE_SCRIPT_NAME: &str = "ctrl-loader";
const CTRL_REMOTE_PIN: i32 = 99;

/// The remote-load door's scene: the source part holding the script of the name
/// the call asks for, and the destination holding an item of that same name —
/// the one the exclusive removal takes — under the grant the destination's
/// record is written with. Each part is its own root, the shape
/// [`crate::frame::tests::remote_load_replay`]'s two-part sections build.
fn ctrl_remote_frame(mask: i32) -> TerrainFrame {
    let mut src = ctrl_part(agent_uuid(), mask);
    src.uuid = Uuid::from_u128(CTRL_REMOTE_SRC);
    src.items[0].name = REMOTE_SCRIPT_NAME.to_string();
    let mut dest = ctrl_part(agent_uuid(), mask);
    dest.uuid = Uuid::from_u128(CTRL_REMOTE_DEST);
    dest.script_access_pin = CTRL_REMOTE_PIN;
    dest.owner_mask |= ferroan_types::PERM_MODIFY;
    dest.items[0].item_id = Uuid::from_u128(CTRL_REMOTE_ITEM);
    dest.items[0].name = REMOTE_SCRIPT_NAME.to_string();
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame starts")
}

/// The granted take on a part other than the test's first, which [`ctrl_call`]
/// and [`ctrl_call_on`] both hardcode: this door's record is the destination
/// item's, and the destination is not [`part_uuid`]'s part.
fn ctrl_take_on(frame: &TerrainFrame, part: Uuid, item: Uuid) {
    ctrl_answer(
        frame,
        SceneCall {
            func: SCENE_TAKE_CONTROLS,
            session: SessionId::Item(item),
            owner: SceneOwner::Part(part),
            item: Some(item),
            args: SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        },
    );
}

/// `llRemoteLoadScriptPin` over the test's source part: the pin, the running
/// flag and the start parameter the generated arm decodes (`remote_load_script_pin.cpp`'s
/// `ksiii` marker), the destination's text and the script's
/// name as the two texts, and the source part as the call's owner — the pin
/// reads the caller's own part as `m_host` (`LSLSystemAPI.cs` 2996-3002), so
/// the owner is what its ownership gate compares.
fn ctrl_remote_load(frame: &TerrainFrame, dest: Uuid, name: &str) -> SceneAnswer {
    ctrl_answer(
        frame,
        SceneCall {
            func: SCENE_REMOTE_LOAD_SCRIPT_PIN,
            session: SessionId::Item(item_uuid()),
            owner: SceneOwner::Part(Uuid::from_u128(CTRL_REMOTE_SRC)),
            item: Some(item_uuid()),
            args: SceneArgs {
                texts: vec![
                    dest.as_hyphenated().to_string().into_bytes(),
                    name.as_bytes().to_vec(),
                ],
                ints: vec![CTRL_REMOTE_PIN, 1, 424242],
                ..SceneArgs::default()
            },
        },
    )
}

/// The fifth door, and the one the review's own text does not reach: the store's
/// exclusive removal inside `llRemoteLoadScriptPin` (Q452), the pin's
/// `AddInventoryItemExclusive` (`SceneObjectPartInventory.cs` 1041-1108 at
/// Pin10), whose own `RemoveInventoryItem` (1053) takes the destination's first
/// item of the script's name before the add. The removal commits on all three
/// of the store's answers — the cap's refusal, the pin's silent no-add and the
/// landing — so the record ends on all three, and this case is the landing's;
/// the store reports the id on each, which is what lets the frame end it. The
/// growth this closes is the shape the review's FIX names: repeated loads over
/// one name churn item ids while the part's item count stays put.
#[test]
fn the_remote_load_exclusive_removal_retires_the_record_too() {
    let frame = ctrl_remote_frame(PERM_TAKE);
    let agent = agent_uuid();
    let dest_part = Uuid::from_u128(CTRL_REMOTE_DEST);
    let dest_item = Uuid::from_u128(CTRL_REMOTE_ITEM);
    let feed = rooted(&frame, agent);

    ctrl_take_on(&frame, dest_part, dest_item);
    assert_eq!(
        ctrl_record_of(&frame, dest_item),
        Some((CONTROL_FWD, 1, 0)),
        "the granted take wrote the record on the destination's own item (3439-3440)"
    );
    feed.take_avatar_packets(usize::MAX);

    let answer = ctrl_remote_load(&frame, dest_part, REMOTE_SCRIPT_NAME);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the load did not answer the pin's success over the copy that landed"
    );
    wait_frames(&frame, 2);
    feed.take_avatar_packets(usize::MAX);

    let local = frame
        .local_id_of_uuid(dest_part)
        .expect("the destination resolved");
    let view = frame.objects.view(local).expect("the destination stays");
    assert!(
        view.part.items.iter().all(|item| item.item_id != dest_item),
        "the load left the replaced item in the destination"
    );
    assert_eq!(
        view.part.items.len(),
        1,
        "the exclusive removal did not leave the destination with the one copy"
    );
    assert_eq!(
        ctrl_record_of(&frame, dest_item),
        None,
        "the record ended with the replaced item on this door too (`SceneObjectPartInventory.cs` 1053 over 1482)"
    );
}

// --- the viewer's "Release Keys" (Q930) -------------------------------------
//
// `ScenePresence.HandleForceReleaseControls` (6542-6576 at Pin10
// `7dbaf74dd6`) over `SceneObjectPartInventory.RemoveScriptsPermissions(sp,
// permissions)` (926-968) and `SceneObjectGroup.Inventory.cs` 118-123, reached
// through the frame's own door and not through a script call: Q475 left the
// inbound out and `docs/found/Q475.md` names it as the row it waited for.
//
// `int.MaxValue`, the controls word 6562 sends. The packet's `controls` field is
// unsigned and the two words are the same 31 bits.
const FORCE_RELEASE_ALL: u32 = i32::MAX as u32;

/// The avatar a second item is granted to, so the granter filter has somebody
/// to spare.
const FORCE_STRANGER: u128 = 0x4750_0031;

/// A second script item on the same part, granted to [`FORCE_STRANGER`] with
/// the take bit on. `SceneObjectPartInventory.cs` 943-944 continues on
/// `grant != item.PermsGranter`, so this is the row a granter-blind clear
/// would take and the forced release must not.
fn stranger_item() -> InventoryItem {
    let mut item = crate::xml::blank_item(2);
    item.item_id = Uuid::from_u128(FORCE_STRANGER_ITEM);
    item.inv_type = crate::region_start::INV_TYPE_LSL;
    item.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    item.running = true;
    item.perms_granter = Uuid::from_u128(FORCE_STRANGER);
    item.perms_mask = PERM_TAKE;
    item
}

const FORCE_STRANGER_ITEM: u128 = 0x4750_0041;

/// The frame this section's cases drive: the recorded part carrying both the
/// test's own item and the stranger's.
fn force_frame() -> TerrainFrame {
    let mut part = ctrl_part(agent_uuid(), PERM_TAKE);
    part.items.push(stranger_item());
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// Drive the door and wait for the frame thread to run it, the way `rooted`
/// waits for an arrival: the post rides the inbound queue and the read rides
/// the request channel, so the frame counter is the only ordering both share.
fn force_release(frame: &TerrainFrame, agent: Uuid) {
    frame
        .force_script_control_release(agent)
        .expect("the frame is running");
    wait_frames(frame, 2);
}

/// A granted take, then the drain that leaves the forced release's packets the
/// only ones a case reads (ScenePresence.cs 6461-6510).
fn take_forward(frame: &TerrainFrame) {
    ctrl_answer(
        frame,
        ctrl_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
}

/// The stranger item's grant, read back after a write.
fn stranger_grant(frame: &TerrainFrame) -> (Uuid, i32) {
    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    frame
        .objects
        .part_item_grant(local, Uuid::from_u128(FORCE_STRANGER_ITEM))
        .expect("the stranger's item carries a grant row")
}

/// The button empties the dictionary, zeroes the ignored word, clears this
/// presence's own take-controls grant and sends exactly one packet — the
/// `int.MaxValue` send at 6562, and not the two the unregister leg at
/// `SceneObjectPartInventory.cs` 958-965 would add, because
/// `TakeAllScriptControls` (6623-6634) has already emptied the dictionary.
#[test]
fn a_forced_release_empties_the_dictionary_and_sends_the_one_maxvalue_packet() {
    let frame = force_frame();
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);
    take_forward(&frame);
    feed.take_avatar_packets(usize::MAX);

    force_release(&frame, agent);

    let state = ctrl_state(&frame, agent).expect("the agent is logged in");
    assert!(
        state.registrations.is_empty(),
        "the release drops every registration (6560)"
    );
    assert_eq!(state.ignored_controls, 0, "the ignored word goes to zero");

    let (granter, mask) = ctrl_grant(&frame);
    assert_eq!(
        mask & PERM_TAKE,
        0,
        "the take-controls bit leaves the item this presence granted (6566-6567)"
    );
    assert_eq!(granter, Uuid::nil(), "the granter goes zero with the mask");

    let packets = ctrl_packets(&feed);
    assert_eq!(
        packets,
        vec![(false, FORCE_RELEASE_ALL, false)],
        "one `SendTakeControls(int.MaxValue, false, false)` (6562), and the \
         unregister leg's two packets are not there because the dictionary is \
         already empty"
    );
}

/// The clear is this presence's and no other's: an item another avatar granted
/// keeps both its mask and its granter, which is the whole difference between
/// the filtered overload (926-968) and the unfiltered one (879-924) the ground
/// detach runs.
#[test]
fn a_forced_release_leaves_a_script_item_another_avatar_granted_alone() {
    let frame = force_frame();
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);
    take_forward(&frame);
    feed.take_avatar_packets(usize::MAX);

    force_release(&frame, agent);
    ctrl_state(&frame, agent).expect("the agent is logged in");

    let (granter, mask) = stranger_grant(&frame);
    assert_eq!(
        granter,
        Uuid::from_u128(FORCE_STRANGER),
        "943-944 skips an item this presence did not grant"
    );
    assert_eq!(
        mask, PERM_TAKE,
        "the stranger's take-controls bit survives the release"
    );

    let (own_granter, own_mask) = ctrl_grant(&frame);
    assert_eq!(own_mask & PERM_TAKE, 0, "the asker's own bit does not");
    assert_eq!(own_granter, Uuid::nil(), "and its granter goes with it");
}

/// With nothing taken the path still speaks: 6562 sits outside every guard, so
/// an avatar who never called `llTakeControls` is told the same word, and with
/// no registration there is no holder and no grant is touched (6546-6558 finds
/// an empty dictionary).
#[test]
fn a_forced_release_with_nothing_taken_still_tells_the_viewer() {
    let frame = force_frame();
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);

    force_release(&frame, agent);
    ctrl_state(&frame, agent).expect("the agent is logged in");

    let packets = ctrl_packets(&feed);
    assert_eq!(
        packets,
        vec![(false, FORCE_RELEASE_ALL, false)],
        "the send at 6562 is unconditional"
    );

    let (granter, mask) = ctrl_grant(&frame);
    assert_eq!(
        (granter, mask),
        (agent, PERM_TAKE),
        "no holder means no permission clear, and the stranger's goes too"
    );
    assert_eq!(
        stranger_grant(&frame),
        (Uuid::from_u128(FORCE_STRANGER), PERM_TAKE)
    );
}

/// `SlConst.PERMISSION_CONTROL_CAMERA` (`SlConst.cs` 213 at Pin10): the second
/// of the two bits `LSLSystemAPI.ControlsReleasedByCore` (3539-3540) ends, and
/// the one the core's own strip at `ScenePresence.cs` 6567 leaves standing.
const PERM_CAMERA: i32 = 2048;
/// `SlConst.PERMISSION_TRIGGER_ANIMATION` (`SlConst.cs` 221 at Pin10): the bit
/// the pin's own release-key case leaves on the item, and the reason a surviving
/// mask is observable as a word rather than as a zero.
const PERM_ANIM: i32 = 16;

/// Q930 FIX 1, over the pin's own case: `PermissionLifecycleTests.cs` 534-546
/// (`ReleaseKeysRevokesTakeControlsAndCamera`) arms a script with `SEAT_PERMS`
/// (`TAKE_CONTROLS | TRIGGER_ANIMATION | CONTROL_CAMERA`, 37-38), takes the
/// controls, fires the client's `OnForceReleaseControls` and asserts four
/// figures — the presence no longer holds the item, its mask is
/// `TRIGGER_ANIMATION` alone, its `Control` record is gone, and the script's own
/// `report` reads `"now perms=16 key=<the avatar>"`.
///
/// The first three are the core's half and the engine's half of one press, which
/// Ferroan runs in one place: 6567's strip takes bit 4 and nothing else, and
/// `PhloxEngine.OnScriptControlsReleased` (1379-1393) hands the released ids to
/// `LSLSystemAPI.ControlsReleasedByCore` (3530-3541), whose three guards are the
/// granter, the record and "taken again since", and whose act is
/// `EndPermissions(TAKE_CONTROLS | CONTROL_CAMERA, releaseControls: true,
/// forgetControls: true)`. The fourth is `EndPermissions`' own granter rule
/// (3500-3501): a non-zero mask keeps the granter, and the granter is what
/// `llGetPermissionsKey` reads.
///
/// The packet figure is the one that says the engine leg added nothing. The
/// registration is already gone when the leg runs, so `EndPermissions`' holder
/// scan (3505-3521) finds none, and the path still emits one packet.
#[test]
fn a_forced_release_ends_the_camera_bit_and_the_record_the_core_strip_leaves() {
    let frame = ctrl_frame(PERM_TAKE | PERM_CAMERA | PERM_ANIM);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);
    take_forward(&frame);
    assert_eq!(
        ctrl_record(&frame),
        Some((CONTROL_FWD, 1, 0)),
        "the take wrote the record the engine leg reads and then forgets"
    );
    feed.take_avatar_packets(usize::MAX);

    force_release(&frame, agent);

    let (granter, mask) = ctrl_grant(&frame);
    assert_eq!(
        mask, PERM_ANIM,
        "3539-3540 ends both bits and keeps the third, the figure the pin's own \
         case asserts"
    );
    assert_eq!(
        granter, agent,
        "3500-3501 keeps the granter while the mask is non-zero, so the key the \
         pin's script reads is the avatar's"
    );
    assert_eq!(
        ctrl_record(&frame),
        None,
        "3535-3536 reads the record before it acts and 3479-3485 forgets it"
    );
    assert_eq!(
        ctrl_packets(&feed),
        vec![(false, FORCE_RELEASE_ALL, false)],
        "the engine leg sends nothing: its holder scan finds no registration"
    );
}

/// The same leg over the figure the FIX names: a grant of bits 4 and 2048 with
/// the controls taken leaves 2048 standing after 6567's strip, and
/// `ControlsReleasedByCore` takes it to zero — and with it the granter,
/// `SceneObjectPartInventory.cs` 951-952 reached through
/// `LSLSystemAPI.cs` 3500-3501. The pin's own case keeps a third bit so the
/// mask cannot be read as a zero; this one is the zero half of the same rule.
#[test]
fn a_forced_release_takes_a_camera_only_remainder_to_zero_with_its_granter() {
    let frame = ctrl_frame(PERM_TAKE | PERM_CAMERA);
    let agent = agent_uuid();
    let feed = rooted(&frame, agent);
    take_forward(&frame);
    feed.take_avatar_packets(usize::MAX);

    force_release(&frame, agent);

    assert_eq!(
        ctrl_grant(&frame),
        (Uuid::nil(), 0),
        "3539-3540 ends the camera bit, and 3500-3501 zeroes the granter with \
         the mask that reached zero"
    );
    assert_eq!(ctrl_record(&frame), None, "the record went with it");
    assert_eq!(
        ctrl_packets(&feed),
        vec![(false, FORCE_RELEASE_ALL, false)],
        "one packet, as on every row of the recording"
    );
}

/// A second object to link the first under, and its own idle script: the row a
/// granter-blind group clear takes and the pin's group resolution must not.
const FORCE_LINK_CHILD: u128 = 0x4750_0111;
const FORCE_LINK_CHILD_ITEM: u128 = 0x4750_0112;

/// Q930 FIX 3. `ScenePresence.cs` 6550 resolves the recorded UUID through
/// `Scene.cs` 5823-5826 into `SceneGraph.cs` 1228-1233, which answers only when
/// the entity behind it *is* a `SceneObjectGroup`; `SceneObjectGroup.cs`
/// 4467-4469 removes the old group when its parts are linked under a new root
/// and disposes it. A registration recorded while its object stood alone — the
/// group id 6468 writes is `part.ParentGroup.UUID`, the root's own — therefore
/// names a UUID that resolves to nothing once that object is a child, and 6566-6567
/// never reaches the group that object belongs to now. The scripts *in* that
/// group keep every grant, the take bit an unrelated clear would have taken.
///
/// The relinked holder's own script is a different matter and still ends: 6569-6570
/// hands the engine every released id, and `LSLSystemAPI.ControlsReleasedByCore`
/// (3532) resolves each through the script's own host inventory and not through
/// the group, so `EndPermissions` (3540-3541) takes its bit 4 as well. The two
/// legs are why the case below reads one row zeroed and the other untouched, and
/// why the FIX's own figure is the idle script in the new root.
///
/// The world is built the way the pin's is. Two objects stand alone, the
/// registration is placed through `llTakeControls` while the first is still a
/// root — so its recorded group id is the first's own UUID — and the link then
/// runs through `StoredScene::commit_link`, the commit the pin's
/// `LinkToNewRoot` ends with and the one `frame/tests/bot_actions_replay.rs`'s
/// `link_pair` drives over a scene. Before the fix the lookup at 6550 accepted
/// the part UUID and [`StoredScene::remove_scripts_permissions_for`] expanded it
/// into its *current* group, so the new root's idle row lost the bit too.
#[test]
fn a_forced_release_skips_a_holder_linked_beneath_another_object() {
    let mut first = crate::xml::blank_part();
    first.uuid = part_uuid();
    first.owner_id = Uuid::from_u128(CTRL_OWNER);
    first.items.push(granted_item(1, item_uuid(), PERM_TAKE));
    let mut second = crate::xml::blank_part();
    second.uuid = Uuid::from_u128(FORCE_LINK_CHILD);
    second.owner_id = Uuid::from_u128(CTRL_OWNER);
    second.items.push(granted_item(
        2,
        Uuid::from_u128(FORCE_LINK_CHILD_ITEM),
        PERM_TAKE,
    ));
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![first],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![second],
            },
        ]),
        None,
    )
    .expect("the frame starts");

    let agent = agent_uuid();
    let feed = rooted(&frame, agent);
    // The registration, while the first object is still a root: 6468 records
    // `part.ParentGroup.UUID`, which is its own.
    force_recorded_take(
        &frame,
        part_uuid(),
        &serde_json::json!({
            "item": item_uuid().to_string(),
            "controls": 5,
            "accept": true,
            "passOn": false,
        }),
    );
    assert!(
        !ctrl_state(&frame, agent)
            .expect("the agent is logged in")
            .registrations
            .is_empty(),
        "the registration landed, so the press has a holder to skip"
    );

    // The link: the second object becomes the root and the first a member.
    let second_local = frame
        .local_id_of_uuid(Uuid::from_u128(FORCE_LINK_CHILD))
        .expect("the second object resolved");
    let member = |id: u32| {
        let view = frame.objects.view(id).expect("the live view");
        LinkMember {
            part: (*view.part).clone(),
            update: Arc::clone(&view.update),
            flags: FULL_UPDATE,
        }
    };
    assert!(
        frame.objects.commit_link(
            vec![member(second_local), member(part_local(&frame))],
            (Uuid::nil(), None)
        ),
        "the link committed"
    );
    assert_ne!(
        frame.objects.root_local(part_local(&frame)),
        Some(part_local(&frame)),
        "the recorded holder is now a child, which is the state 6550 must skip"
    );
    feed.take_avatar_packets(usize::MAX);

    force_release(&frame, agent);

    assert_eq!(
        force_recorded_grant(&frame, part_uuid(), item_uuid()),
        (Uuid::nil(), 0),
        "the relinked holder's own script still ends, through 3540-3541 and not \
         through the strip 6566-6567 skipped"
    );
    assert_eq!(
        ctrl_record(&frame),
        None,
        "3479-3485 forgot the record beside it"
    );
    assert_eq!(
        force_recorded_grant(
            &frame,
            Uuid::from_u128(FORCE_LINK_CHILD),
            Uuid::from_u128(FORCE_LINK_CHILD_ITEM)
        ),
        (agent, PERM_TAKE),
        "the new root's idle script keeps the grant an unrelated clear would have \
         taken: 6550's group resolution answered null and 6566-6567 never reached \
         the group the part belongs to now"
    );
}

/// A child prim to delink out of the linkset, and its own granted script.
const FORCE_DELINK_CHILD: u128 = 0x4750_0121;
const FORCE_DELINK_CHILD_ITEM: u128 = 0x4750_0122;

/// Q930's review FIX, over the review's own scenario and the pin's own figures.
/// Two prims are linked, the child's script takes the controls under
/// `SEAT_PERMS` (`PermissionLifecycleTests.cs` 37, `TAKE_CONTROLS |
/// TRIGGER_ANIMATION | CONTROL_CAMERA`, 2068), the child is delinked — which
/// `SceneObjectGroup.cs` 4630 does by wrapping that same part in a *new* group
/// — and the button is pressed with the registration still standing. The pin
/// leaves `TRIGGER_ANIMATION` (16) on the item and forgets the record
/// (`ReleaseKeysRevokesTakeControlsAndCamera`, 534-546), because 6569-6570 hands
/// the engine the released *item ids* and the scheduler resolves each by its id
/// (`PhloxExecutionScheduler.cs` 2661, `m_Apis.TryGetValue(req.ItemId, …)`),
/// the script then reads its own host inventory (`LSLSystemAPI.cs` 531,
/// `GetInventorySelf`) and ends both bits (3540).
///
/// The group id 6468 recorded beside the item names the group the part has
/// *left*, so a resolution that walks the recorded group's current members finds
/// nothing for a delinked child and the leg skips it: the item keeps all three
/// bits. The case is the delinked half of the relink above, and the two differ
/// in what the recorded UUID resolves to — a relink leaves the part's own UUID
/// in the store, pointing at the group it now belongs to, while a delink leaves
/// the *old root's* UUID pointing at a group the part is no longer in.
#[test]
fn a_forced_release_ends_a_delinked_child_script_permission() {
    let mut root = crate::xml::blank_part();
    root.uuid = part_uuid();
    root.owner_id = Uuid::from_u128(CTRL_OWNER);
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(FORCE_DELINK_CHILD);
    child.owner_id = Uuid::from_u128(CTRL_OWNER);
    child.items.push(granted_item(
        1,
        Uuid::from_u128(FORCE_DELINK_CHILD_ITEM),
        PERM_TAKE | PERM_CAMERA | PERM_ANIM,
    ));
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![child],
            },
        ]),
        None,
    )
    .expect("the frame starts");

    let agent = agent_uuid();
    let feed = rooted(&frame, agent);
    let child_local = frame
        .local_id_of_uuid(Uuid::from_u128(FORCE_DELINK_CHILD))
        .expect("the child resolved");
    let member = |id: u32| {
        let view = frame.objects.view(id).expect("the live view");
        LinkMember {
            part: (*view.part).clone(),
            update: Arc::clone(&view.update),
            flags: FULL_UPDATE,
        }
    };
    // The link and the delink below commit through the store's own two calls,
    // the way the case above's link does, and not through the frame's inbound
    // door: this fixture carries no parcel and no limits reservation, and the
    // two calls are what that door ends in.
    assert!(
        frame.objects.commit_link(
            vec![member(part_local(&frame)), member(child_local)],
            (Uuid::nil(), None)
        ),
        "the link committed"
    );
    assert_eq!(
        frame.objects.group_local_ids(child_local),
        Some(vec![part_local(&frame), child_local]),
        "the child is a member, so the take records the root's group id"
    );

    // The registration, placed through the script's own call while the part is
    // still a member: 6468 records `part.ParentGroup.UUID`, the root's own.
    force_recorded_take(
        &frame,
        Uuid::from_u128(FORCE_DELINK_CHILD),
        &serde_json::json!({
            "item": Uuid::from_u128(FORCE_DELINK_CHILD_ITEM).to_string(),
            "controls": 5,
            "accept": true,
            "passOn": false,
        }),
    );
    assert!(
        !ctrl_state(&frame, agent)
            .expect("the agent is logged in")
            .registrations
            .is_empty(),
        "the registration landed, so the press has an item to release"
    );
    feed.take_avatar_packets(usize::MAX);

    // The delink: the part leaves the group and stands as a solo of its own —
    // `commit_solo` is the store's answer to `DelinkFromGroup` wrapping that
    // same part in a new group — and the registration stands with it.
    assert!(
        frame
            .objects
            .commit_solo(member(child_local), (Uuid::nil(), None)),
        "the delink committed"
    );
    assert_eq!(
        frame.objects.group_local_ids(child_local),
        Some(vec![child_local]),
        "the part left the group the registration recorded"
    );
    assert_eq!(
        frame.objects.local_of_uuid(part_uuid()),
        Some(part_local(&frame)),
        "the recorded UUID still resolves, to a root whose group no longer holds the \
         item: the fast path is reached and answers nothing"
    );
    assert!(
        !ctrl_state(&frame, agent)
            .expect("the agent is logged in")
            .registrations
            .is_empty(),
        "the registration survived the delink, which is the state the FIX names"
    );
    feed.take_avatar_packets(usize::MAX);

    force_release(&frame, agent);

    let (granter, mask) = force_recorded_grant(
        &frame,
        Uuid::from_u128(FORCE_DELINK_CHILD),
        Uuid::from_u128(FORCE_DELINK_CHILD_ITEM),
    );
    assert_eq!(
        mask, PERM_ANIM,
        "3540 ends both bits of the delinked child's item and keeps the third, \
         the figure the pin's own case asserts"
    );
    assert_eq!(
        granter, agent,
        "3500-3501 keeps the granter while the mask is non-zero"
    );
    assert_eq!(
        ctrl_record_of(&frame, Uuid::from_u128(FORCE_DELINK_CHILD_ITEM)),
        None,
        "3479-3485 forgot the record beside it"
    );
    assert_eq!(
        ctrl_packets(&feed),
        vec![(false, FORCE_RELEASE_ALL, false)],
        "one packet: the engine leg's holder scan finds no registration"
    );
}

/// One granted script row on a part built by hand, the way
/// `ScenePresenceSitTests.cs` 447-458's `AddGrantedScript` writes it.
fn granted_item(serial: u32, item: Uuid, mask: i32) -> InventoryItem {
    let mut row = crate::xml::blank_item(serial);
    row.item_id = item;
    row.inv_type = crate::region_start::INV_TYPE_LSL;
    row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    row.running = true;
    row.perms_granter = agent_uuid();
    row.perms_mask = mask;
    row
}

/// The first object's local id.
fn part_local(frame: &TerrainFrame) -> u32 {
    frame
        .local_id_of_uuid(part_uuid())
        .expect("the first object resolved")
}

// --- the pin's own recording of the release (Q930) ---------------------------
//
// `fixtures/permissions/force-release.json`, recorded by
// `tools/permissions-oracle` from the pinned assemblies at Pin10
// `7dbaf74dd6` and verified by `cargo xtask permissions verify`. It holds
// nineteen rows: twelve `forceRelease` and seven `revokePermissions`, the
// latter the next row of P5.112 and not built here.
//
// Six of the twelve are driven below. The other six place their registration
// through the pin's public `RegisterControlEventsToScript` (6455-6514) and not
// through `llTakeControls`, and Ferroan's one door to a registration is that
// script call, which refuses an item whose grant lacks `PERMISSION_TAKE_CONTROLS`
// or whose granter is not the asker (`LSLSystemAPI.cs` 3420-3443). So
// `release-grant-to-another-agent`, `release-grant-without-the-take-control-bit`
// and `release-holder-without-scripts` cannot be set up the way the pin set them
// up, and `release-pass-on-only-registers-nothing` is the `pass_on == 1 &&
// accept == 0` pair `ControlState::register` drops on purpose, so a Ferroan round
// trip of it would compare a deviation this file already names.
// `release-deleted-holder` and `release-unlinked-holder` need the group gone or
// unlinked while its registration stands, and what the recording claims of them
// is the skipped object's mask and granter — which a group the region no longer
// holds has nothing left to answer with.
//
// Three recorded expectations are named rather than compared. Of the two
// `EventManager` triggers, `scriptPermissionsRemoved`
// (`SceneObjectPartInventory.cs` 967 over 974-983) still has no Ferroan
// counterpart and `scriptControlsReleased` (6569-6570) has had one since Q930's
// review round — `Scene::controls_released_by_core` runs
// `PhloxEngine.OnScriptControlsReleased` (1379-1393) over
// `LSLSystemAPI.ControlsReleasedByCore` (3530-3541) — but neither is compared as
// a field, so the replay compares what they describe, the dictionary and the
// grant, which the `items` rows below read. The released leg's own two figures
// are pinned by the two cases above, which read the mask and the `Control`
// record it leaves. The third named expectation is `isSatOnObject`, false on all
// nineteen rows: the oracle cannot seat a presence, so no recorded case drives
// the stand-up at 6574-6575. The cases here post at a `TerrainFrame` and cannot
// seat one; `force_release_stand_up.rs` beside this file holds a `&mut Scene`
// and drives the button over both sit pipelines and the ground sit the guard
// refuses. The entry file beside `scene_force_release.rs` carries the figures.

/// The recorded rows this file drives, and the six it does not. Both lists are
/// checked against the fixture, so a recording that gains or loses a row reddens
/// here rather than being silently skipped.
const FORCE_RELEASE_DRIVEN: [&str; 6] = [
    "release-no-registrations",
    "release-one-grant-take-control",
    "release-grant-keeps-its-other-bits",
    "release-two-objects",
    "release-two-registrations-one-object",
    "release-registration-with-pass-on",
];

const FORCE_RELEASE_UNDRIVEN: [&str; 6] = [
    "release-grant-to-another-agent",
    "release-grant-without-the-take-control-bit",
    "release-holder-without-scripts",
    "release-pass-on-only-registers-nothing",
    "release-deleted-holder",
    "release-unlinked-holder",
];

/// The presence the recording calls `agent`: the id `tools/permissions-oracle`
/// logs in as, and the one its `scriptControlsReleased` rows name. This file
/// logs its own presence in, so a recorded grant is read against this and not
/// against the recording's literal.
const FORCE_ORACLE_AGENT: &str = "00000000-0000-4000-8000-000000000001";

/// The grant a recorded row's `after` expects. The pin zeroes the granter with
/// the mask (`SceneObjectPartInventory.cs` 951-952), so the recorded granter is
/// either nil, or the asker's — and the asker is this file's presence, not the
/// recording's literal id.
fn force_expected_grant(row: &serde_json::Value, agent: Uuid) -> (Uuid, i32) {
    let mask = row["after"]["permsMask"].as_i64().expect("a mask") as i32;
    let recorded: Uuid = row["after"]["permsGranter"]
        .as_str()
        .expect("a granter")
        .parse()
        .expect("a UUID");
    let granter = if recorded == Uuid::nil() {
        Uuid::nil()
    } else {
        assert_eq!(
            row["before"]["permsGranter"].as_str().expect("a granter"),
            FORCE_ORACLE_AGENT,
            "a recorded granter this file has no presence for"
        );
        agent
    };
    (granter, mask)
}

/// The second recorded object's part. The fixture names its objects and gives no
/// part id, so this file names the part each name stands for.
const FORCE_SECONDARY_PART: u128 = 0x4750_0102;

fn force_release_fixture() -> serde_json::Value {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/permissions/force-release.json"
    ))
    .expect("the force-release recording parses");
    assert_eq!(
        fixture["revision"].as_str().expect("a revision"),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the recording stands at the pin"
    );
    let cases = fixture["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 19, "the recording holds nineteen rows");
    let mut releases: Vec<&str> = cases
        .iter()
        .filter(|case| case["input"]["action"].as_str().expect("an action") == "forceRelease")
        .map(|case| case["input"]["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(releases.len(), 12, "twelve of them are the forced release");
    releases.sort_unstable();
    let mut expected: Vec<&str> = FORCE_RELEASE_DRIVEN.to_vec();
    expected.extend_from_slice(&FORCE_RELEASE_UNDRIVEN);
    expected.sort_unstable();
    assert_eq!(releases, expected, "every recorded row is named here");
    fixture
}

/// One recorded item as a stored script row: the recording's own id, its mask
/// and, for the six rows driven below, its grant to the asker — the name
/// `agent` the recording gives the acting presence.
fn force_recorded_item(row: &serde_json::Value, agent: Uuid, serial: u32) -> InventoryItem {
    let mut item = crate::xml::blank_item(serial);
    item.item_id = row["item"]
        .as_str()
        .expect("an item id")
        .parse()
        .expect("a UUID");
    item.inv_type = crate::region_start::INV_TYPE_LSL;
    item.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    item.running = true;
    item.perms_mask = row["permsMask"].as_i64().expect("a mask") as i32;
    let granter = row["granter"].as_str().expect("a granter");
    assert_eq!(
        granter, "agent",
        "only the asker's own grant reaches a door this file can open"
    );
    item.perms_granter = agent;
    item
}

/// One recorded array, empty when the row does not carry it.
fn force_rows<'a>(case: &'a serde_json::Value, key: &str) -> &'a [serde_json::Value] {
    case["input"][key]
        .as_array()
        .map_or(&[], |rows| rows.as_slice())
}

/// One recorded part: the part the object name stands for, holding the rows the
/// recording places on it and nothing else.
fn force_recorded_part(object: &str, case: &serde_json::Value, agent: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = match object {
        "primary" => part_uuid(),
        "secondary" => Uuid::from_u128(FORCE_SECONDARY_PART),
        other => panic!("the recording names an object this file has no part for: {other}"),
    };
    part.owner_id = Uuid::from_u128(CTRL_OWNER);
    let rows = force_rows(case, "items");
    for (serial, row) in rows
        .iter()
        .filter(|row| row["objectName"].as_str().expect("an object name") == object)
        .enumerate()
    {
        part.items
            .push(force_recorded_item(row, agent, (serial + 1) as u32));
    }
    part
}

/// The recorded world: one group per object the case names.
fn force_recorded_frame(case: &serde_json::Value, agent: Uuid) -> TerrainFrame {
    let mut groups = Vec::new();
    for object in ["primary", "secondary"] {
        let named = force_rows(case, "items")
            .iter()
            .any(|row| row["objectName"].as_str().expect("an object name") == object);
        let has_registration = force_rows(case, "registrations")
            .iter()
            .any(|row| row["objectName"].as_str().expect("an object name") == object);
        if !named && !has_registration {
            continue;
        }
        groups.push(ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![force_recorded_part(object, case, agent)],
        });
    }
    TerrainFrame::with_objects(None, Arc::new(groups), None).expect("the frame starts")
}

/// One recorded registration through Ferroan's real door, `llTakeControls`
/// (`LSLSystemAPI.cs` 3420-3443), on the part and item the recording names.
fn force_recorded_take(frame: &TerrainFrame, part: Uuid, row: &serde_json::Value) -> SceneAnswer {
    let item = row["item"]
        .as_str()
        .expect("an item id")
        .parse()
        .expect("a UUID");
    ctrl_answer(
        frame,
        SceneCall {
            func: SCENE_TAKE_CONTROLS,
            session: SessionId::Item(item),
            owner: SceneOwner::Part(part),
            item: Some(item),
            args: SceneArgs {
                ints: vec![
                    row["controls"].as_i64().expect("controls") as i32,
                    row["accept"].as_bool().expect("accept") as i32,
                    row["passOn"].as_bool().expect("passOn") as i32,
                ],
                ..SceneArgs::default()
            },
        },
    )
}

/// The grant a recorded item carries after the release, read off the store.
fn force_recorded_grant(frame: &TerrainFrame, part: Uuid, item: Uuid) -> (Uuid, i32) {
    let local = frame
        .local_id_of_uuid(part)
        .expect("the stored part resolved");
    frame
        .objects
        .part_item_grant(local, item)
        .expect("the recorded item carries a grant row")
}

/// The pin's own recording of the forced release, matched by Ferroan over the
/// whole way: the recorded world built from the fixture, the recorded
/// registrations placed through the script's own call, the button driven through
/// the frame's door, and the recording's four figures compared — the
/// dictionary and ignored word the takes left, the packets the viewer is told,
/// the dictionary and ignored word the release left, and the grant each
/// recorded item keeps. The first is the setup the other three are read
/// against, and it is the pin's own `controlsBefore` and not a re-derivation
/// from the row's input.
#[test]
fn the_recorded_force_release_rows_match_ferroan() {
    let fixture = force_release_fixture();
    let cases = fixture["cases"].as_array().expect("cases");
    let mut driven = 0;
    for case in cases {
        let name = case["input"]["name"].as_str().expect("a name");
        if case["input"]["action"].as_str().expect("an action") != "forceRelease" {
            continue;
        }
        if !FORCE_RELEASE_DRIVEN.contains(&name) {
            continue;
        }
        driven += 1;
        let agent = agent_uuid();
        let frame = force_recorded_frame(case, agent);
        let feed = rooted(&frame, agent);

        // The setup: every recorded registration placed through the door a real
        // script reaches, and the dictionary and ignore word read back before the
        // button. This is what makes the run non-vacuous — a row whose
        // registration did not land would pass the "after" half by having nothing
        // to release — and both words are read off the recording's own
        // `controlsBefore` and not re-derived from the row's input, so what the
        // pin held is what Ferroan is matched against.
        for row in force_rows(case, "registrations") {
            let object = row["objectName"].as_str().expect("an object name");
            let part = match object {
                "primary" => part_uuid(),
                "secondary" => Uuid::from_u128(FORCE_SECONDARY_PART),
                other => panic!("the recording names an object this file has no part for: {other}"),
            };
            force_recorded_take(&frame, part, row);
        }
        let state = ctrl_state(&frame, agent).expect("the agent is logged in");
        let placed: Vec<Uuid> = state
            .registrations
            .iter()
            .map(|(item, _, _)| *item)
            .collect();
        let recorded_before: Vec<Uuid> = case["expected"]["controlsBefore"]["keys"]
            .as_array()
            .expect("controlsBefore.keys")
            .iter()
            .map(|key| key.as_str().expect("a key").parse().expect("a UUID"))
            .collect();
        assert_eq!(
            placed, recorded_before,
            "{name}: the recorded registrations landed, in the pin's enumeration order"
        );
        // 6474-6503: the ignore word the takes left, which is not the union of
        // their controls on every row. `release-registration-with-pass-on` takes
        // with `pass_on == 1 && accept == 1`, the leg that clears the whole word
        // (6487), so the recording holds 0 there and not the 5 the take carried.
        assert_eq!(
            state.ignored_controls,
            case["expected"]["controlsBefore"]["ignoredControls"]
                .as_u64()
                .expect("ignoredControls") as u32,
            "{name}: the ignored word the recorded takes left"
        );
        feed.take_avatar_packets(usize::MAX);

        force_release(&frame, agent);

        // 6562: the one packet, with the recording's own three arguments.
        let recorded_calls: Vec<(bool, u32, bool)> = case["expected"]["clientCalls"]
            .as_array()
            .expect("clientCalls")
            .iter()
            .map(|call| {
                assert_eq!(
                    call["method"].as_str().expect("a method"),
                    "SendTakeControls",
                    "{name}: the recording holds no other call"
                );
                (
                    call["takeControls"].as_bool().expect("takeControls"),
                    call["controls"].as_i64().expect("controls") as u32,
                    call["passToAgent"].as_bool().expect("passToAgent"),
                )
            })
            .collect();
        assert_eq!(
            ctrl_packets(&feed),
            recorded_calls,
            "{name}: the viewer is told exactly what the pin told it"
        );

        // 6559-6560: the ignored word and the dictionary the release left.
        let state = ctrl_state(&frame, agent).expect("the agent is logged in");
        let keys: Vec<Uuid> = state
            .registrations
            .iter()
            .map(|(item, _, _)| *item)
            .collect();
        let recorded_keys: Vec<Uuid> = case["expected"]["controlsAfter"]["keys"]
            .as_array()
            .expect("keys")
            .iter()
            .map(|key| key.as_str().expect("a key").parse().expect("a UUID"))
            .collect();
        assert_eq!(
            keys, recorded_keys,
            "{name}: the dictionary after the release"
        );
        assert_eq!(
            state.ignored_controls,
            case["expected"]["controlsAfter"]["ignoredControls"]
                .as_u64()
                .expect("ignoredControls") as u32,
            "{name}: the ignored word after the release"
        );

        // 943-952: the grant each recorded item keeps, mask and granter both.
        let expected_items: &[serde_json::Value] = case["expected"]["items"]
            .as_array()
            .map_or(&[], |rows| rows.as_slice());
        for row in expected_items {
            let object = row["objectName"].as_str().expect("an object name");
            let part = match object {
                "primary" => part_uuid(),
                "secondary" => Uuid::from_u128(FORCE_SECONDARY_PART),
                other => panic!("the recording names an object this file has no part for: {other}"),
            };
            let item = row["item"]
                .as_str()
                .expect("an item id")
                .parse()
                .expect("a UUID");
            assert_eq!(
                force_recorded_grant(&frame, part, item),
                force_expected_grant(row, agent),
                "{name}: the grant {object} keeps"
            );
        }
    }
    assert_eq!(driven, FORCE_RELEASE_DRIVEN.len(), "every named row ran");
}
