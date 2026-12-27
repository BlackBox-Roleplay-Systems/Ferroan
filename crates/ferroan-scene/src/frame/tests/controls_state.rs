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
//! exactly what `LLClientView.HandleAgentUpdate`'s gate lets them (8833-8893).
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

use super::*;
use crate::motion::{CONTROL_AT_NEG, CONTROL_AT_POS, clock_ms};
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, SceneArgs, ScriptThread, SessionId};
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
        teleport_flags: 1 << 7,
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
