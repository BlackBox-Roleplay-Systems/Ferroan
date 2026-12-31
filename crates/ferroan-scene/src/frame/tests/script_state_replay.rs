// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q509a's name-taking script calls recording against the pin:
//! `fixtures/script-oracle/script-state-by-name.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin and
//! replayed here on the Ferroan frame through the region-start path — the entry
//! the production region start runs and the entry the bridge's part owner serves
//! (D39: the frame owns the scene state, and the script thread blocks for the
//! answer while this frame thread answers its own request loop).
//!
//! One part, two scripts, fifteen lines. The three calls the row ports —
//! `llResetOtherScript`, `llGetScriptState` and `llSetScriptState`
//! (`LSLSystemAPI.cs` 2837-2853, 2922-2939 and 2941-2960 at Pin10
//! `7dbaf74dd6`) — take a **name** and not the engine's item id, and the name is
//! the whole subject: the scan is `FindInventoryItem` (19519-19527) over the
//! calling script's own part, matching the name and `AssetType.LSLText`. So the
//! part here holds the callee and the caller side by side in the pin's own order
//! and both rows are named off the recording rather than from a literal, and the
//! run starts the callee first and waits for it exactly as the oracle's run does
//! (`Sets/ScriptStateByName.cs` rez's it and pumps to `Waiting` before the
//! caller's), so the caller's first drive reads a script the engine holds a
//! session for and not a stored flag alone. The two asset ids are the
//! recording's, which is what the pin's loader keys its bytecode cache on, so
//! the replay holds the same session keys the recording was taken under.
//!
//! The clock is frozen before the start and stepped by hand, as
//! `bot_create_remove_identity_replay.rs` steps it, and that is what makes the
//! three sleeps' figures deterministic. `llSleep(0.5)` is 500 ms: the caller parks
//! on the scheduler's sleep heap, the start answers with the entry handler
//! unfinished and `sleep` at 0.5, and `step_to` is the only thing that serves the
//! wake. Nothing else on this machine moves a figure here — no wall clock, no
//! thread interleaving between the two calls of a stage — so a run that does not
//! reach a line fails on the line and not on a timeout, and the applied figures
//! after each sleep are the same on every host.
//!
//! The fifteen lines, in the order the script says them: the target's own first
//! entry; that a second script which is running answers 1; that the caller's own
//! name answers 1 through the same scan; that the stop answers 0 inside the drive
//! that asked for it, the pin's `m_PendingEnable` window
//! (`PhloxExecutionScheduler.cs` 134-138, read ahead of the owner's flag by
//! `GetScriptRunning` 924-939); that a reset of the script just stopped is gated
//! and the figure stays 0 (`LSLSystemAPI.cs` 2846-2851, the SL wiki's caveat the pin
//! carries in its own comment above the body); that the figure after the engine
//! took the request up is still 0; that the start answers 1 inside its own drive
//! and 1 after the sleep; then the three misses, each shouting on DEBUG_CHANNEL
//! where its call stood — the read answering 0 beside its shout, the other two
//! shouting and answering nothing; then the target's second entry; and the
//! caller's figure after the running reset.
//!
//! The target's two lines are the review's fourth finding, and they are the
//! recording's only witness that a reset that is *not* declined reaches the
//! engine. Both resets the earlier recording carried were ones the gate declines
//! — the target was stopped, and the second named a script no inventory holds —
//! so neither reached the engine and neither could fail: cutting the successful
//! reset dispatch out of `scene_script_state.rs` still passed the replay, and the
//! rig's counter case exercises the same dispatch through a call it builds rather
//! than through a recording. The callee now counts a global it says on channel 1,
//! away from the caller's answers, and a reset clears that global while a stop
//! and a start leave it: the entry counts from 1 again, so the pair of `up 1`
//! lines is a restart and not a re-entry, and a re-entry would say `up 2`.
//!
//! What the pair then witnesses is two things, and the second is the one the
//! earlier recording could not carry at all. The second `up 1` is the running
//! reset at 2852's far side — the target running there, the gate letting the call
//! through, the engine restarting it and its entry running again — and cutting the
//! successful reset dispatch out of `scene_script_state.rs` removes it. The
//! emptiness between `ss_pending_start` and `ss_applied_start` is the stopped
//! reset at 2852's near side: the gate declines it, and the start that follows
//! resumes a stopped script rather than re-entering it, which is
//! `StoppedScriptResetTests.cs` 192-205 at the pin with a posted touch and a
//! harness read of the global, and which is held here by the entry's own figure.
//!
//! Which line a wrong implementation fails was measured by applying each of the
//! seven mutations the row's battery carries and re-running both modules here,
//! not assumed. Three of the seven fail here.
//!
//! `ss_pending_stop 0` is the pin's `m_PendingEnable` window
//! (`PhloxExecutionScheduler.cs` 134-138, read ahead of the owner's flag by
//! `GetScriptRunning` 924-939), and cutting the publication from
//! `Scene::script_enabled` (`scene_script_control.rs`) fails it in five runs of
//! five: the read then answers the lifecycle the start published and the thread
//! has not republished, which is the running 1, where the pin answers the state
//! asked for. `ss_gate` reads the same stale 1 and `ss_pending_start` the stale
//! 0 reversed, and the cut lets the gate admit the reset it should decline as
//! well, so the run reaches the comparison's head with sixteen lines against
//! fifteen and the count is what fails; the per-line comparison behind it is what
//! names the figure. That is the deterministic witness the rig's hand-built case
//! is not —
//! `script_state.rs`'s `the_published_figure_answers_ahead_of_the_stored_flag`
//! holds the same window by building a published lifecycle that differs from the
//! stored flag on purpose, but its rig settles between the two calls and the
//! thread applies the request in the gap, so the same mutation was caught in one
//! run of five in the earlier battery and in none of the five run alongside this
//! one. Here there is no gap: one drive, one frozen clock, and no pump between
//! the stop and the read that follows it. Ferroan writes the stored
//! `ScriptRunning` flag in the same handler too (`LSLSystemAPI.cs` 2959 over
//! `SetItemRunningFlag`, `PhloxEngine.cs` 999-1008, ported at `stored_scene.rs`
//! 8621-8659), and the two routes agree on every figure this run reaches — which
//! is why the publication has to be the one that answers.
//!
//! The three misses' shouts are the second. A miss text that names one call for
//! all three fails the byte comparison, each shout standing where its call stood.
//!
//! Four the recording does not carry, each with the case that does. The read
//! answering the stored flag alone passes every line here, because the flag and
//! the published figure agree in a run this replay drives, and the rig's crash
//! and published-figure cases fail it. The write dropping the stored flag passes
//! here for the same reason and the rig's two flag cases fail it. The scan
//! dropping its type test passes here because the part holds two scripts and
//! nothing that is not one, and the rig's notecard case fails it. The write
//! dropping its terminated gate passes here because no script crashes in a run
//! whose callee's first figure is the running 1 every later line reads against,
//! and the rig's crash case fails it — that gate needs a script killed by
//! `llModPow(1, 1, 0)`, the call the pin's own capture ends one with.
//!
//! The reset's stopped gate (`LSLSystemAPI.cs` 2851) is the third, and it was
//! the one mutation the earlier recording could not see: cut it then and every
//! test passed — the eight the review counted, the rig's seven cases and this
//! replay, before its second and third findings gave the rig two more — because
//! the thread's `ResetNow` `wasStopped` arm declines the re-queue and the target
//! said nothing either way. It does not pass now. Cut the gate and Ferroan says
//! sixteen lines where the pin says fifteen, the extra one between
//! `ss_pending_start 1` and `ss_applied_start 1`: the frame's refusal was the
//! only thing stopping the reset's engine half from running, and this replay is
//! one drive with no gap, so the stop is still only recorded when the reset
//! reaches the thread — the owner's flag is on, neither of `ResetNow`'s two arms
//! runs and `joined` is true, so the fresh `state_entry` is re-queued. The stop
//! is applied behind it and takes the session off the lists with that entry
//! queued, and the start the caller makes next puts it back on the lists and
//! runs it. Every read figure the recording carries is still correct in that run
//! and the extra line is the only defect. The gate is therefore installed on a
//! witness now and not on the C# alone, and [docs/found/Q509a.md] carries the
//! measurement that said otherwise beside the one that replaces it.
//!
//! Two stances the recording carries are not carried here. The chat throttle is
//! off in the ini, as the oracle's config turns it off, so a miss's `ChatSleep`
//! (`LSLSystemAPI.cs` 258-261) is zero and the script's own sleeps are the only
//! pauses; `script_state.rs` builds both stances and holds both figures. And no
//! `queue` line is compared, because the recording carries none: a rez posts no
//! object event and the only stimulus is the load itself.
//!
//! `script-state-by-name.lsl` and `script-state-by-name-callee.lsl` are the two
//! sources and the recording's `callee` and `caller` lines tie each to its file;
//! `script-state-by-name.sha256` covers the recording.
//!
//! [docs/found/Q509a.md]: ../../../../../docs/found/Q509a.md

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, RegionSink};
use std::sync::mpsc::{self, Receiver};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const STATE_BY_NAME_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The bound a wait gets. Every wait here is a drain of notes the frame has
/// already handed over or a pump that serves a wake the test has already passed,
/// so a run that reaches the bound is a failure to report and not a slow host.
const STATE_BY_NAME_WAIT: Duration = Duration::from_secs(60);
const STATE_BY_NAME_TICK: Duration = Duration::from_millis(2);

/// The frozen clock's base, as the bot-create replay and the notecard replay
/// keep it: nonzero, so a wake reads as a number past it.
const STATE_BY_NAME_T0: u64 = 5_000;

/// The ini the replay runs on: the shipped one with the throttle off, which is
/// the stance the oracle's own config takes
/// (`Sets/ScriptStateByName.cs` `cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false")`).
const STATE_BY_NAME_INI: &str =
    "[Startup]\nphysics = Jolt\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The part the replay holds, on this row's own id block. The recording names
/// the two items and their two assets and never the part's uuid, so the uuid is
/// this side's.
const STATE_BY_NAME_PART: u128 = 0x509a;

/// The part's owner, in the two forms a stored part carries it. Nothing the
/// recording reads comes off the owner — the calls name items in the caller's own
/// part — but the region start takes the scene context from it.
const STATE_BY_NAME_OWNER: u128 = 0x509b;
const STATE_BY_NAME_OWNER_TEXT: &str = "00000000-0000-0000-0000-00000000509b";

/// What each of the recording's lines is. The caller answers on channel 0 and the
/// target speaks on channel 1, away from those answers
/// (`Sets/ScriptStateByName.cs` `ScriptStateByNameAnswerChannel` and
/// `ScriptStateByNameTargetChannel`), so the channel says which of the two scripts
/// said a line and the design carries it rather than leaving it to the byte
/// comparison below.
enum StateByNameLine {
    /// One of the caller's answers, by the label it opens with.
    Answer(&'static str),
    /// One of the three misses' shouts, whose text the shout check below holds
    /// instead of a label.
    Miss,
    /// One of the target's two entry lines, by the text it carries whole. The
    /// figure in it is the subject: a reset clears the callee's global and a stop
    /// and a start leave it, so `up 1` twice is a restart and `up 2` would be a
    /// re-entry.
    Target(&'static str),
}

const STATE_BY_NAME_ANSWER_CHANNEL: i32 = 0;
const STATE_BY_NAME_TARGET_CHANNEL: i32 = 1;

/// The shape the recording carries, in the order the two scripts say them.
/// `DEBUG_CHANNEL` is `i32::MAX` (`SlConst.cs` 77), which is the channel the
/// recording's three miss lines name.
const STATE_BY_NAME_SHAPE: [StateByNameLine; 15] = [
    StateByNameLine::Target("up 1"),
    StateByNameLine::Answer("ss_run"),
    StateByNameLine::Answer("ss_self"),
    StateByNameLine::Answer("ss_pending_stop"),
    StateByNameLine::Answer("ss_gate"),
    StateByNameLine::Answer("ss_applied_stop"),
    StateByNameLine::Answer("ss_pending_start"),
    StateByNameLine::Answer("ss_applied_start"),
    StateByNameLine::Miss,
    StateByNameLine::Answer("ss_miss_read"),
    StateByNameLine::Miss,
    StateByNameLine::Miss,
    StateByNameLine::Answer("ss_miss_done"),
    StateByNameLine::Target("up 1"),
    StateByNameLine::Answer("ss_reset_running"),
];

/// The three misses' shouts, in the order the script raises them, each the pin's
/// `"<call>: script '<name>' not found"` cut and prefixed by `ShoutError`
/// (`LSLSystemAPI.cs` 269-273 over 658-663) and naming the name the source's
/// `MISSING` carries. Held against the recording rather than against Ferroan's
/// output, so a recording that reordered or retexted them fails here and not
/// only in the byte comparison.
const STATE_BY_NAME_SHOUTS: [&str; 3] = [
    "Script error: llGetScriptState: script 'nosuch' not found",
    "Script error: llResetOtherScript: script 'nosuch' not found",
    "Script error: llSetScriptState: script 'nosuch' not found",
];

/// The recording: every said line with its channel and its bytes in order, the
/// two scripts' two keys each, and the two inventory names the calls take.
struct StateByNameRecording {
    says: Vec<(i32, Vec<u8>)>,
    callee_asset: Uuid,
    callee_item: Uuid,
    caller_asset: Uuid,
    caller_item: Uuid,
    callee_name: String,
    caller_name: String,
}

/// The recording and its digest, every tie checked: the digest over the
/// recording, the pin, the engine, each script's hash against the file the
/// recording names, the four keys distinct because the loader's bytecode cache
/// keys on the asset id, the two names present and different because they are
/// the subject, and the fifteen lines in the design's order.
fn state_by_name_recording() -> StateByNameRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/script-state-by-name.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/script-state-by-name.sha256");
    assert_eq!(
        state_by_name_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut says: Vec<(i32, Vec<u8>)> = Vec::new();
    let mut callee_asset: Option<Uuid> = None;
    let mut callee_item: Option<Uuid> = None;
    let mut caller_asset: Option<Uuid> = None;
    let mut caller_item: Option<Uuid> = None;
    let mut callee_name: Option<String> = None;
    let mut caller_name: Option<String> = None;
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words.first().copied() {
            Some("pin") => {
                state_by_name_only(words.as_slice(), 1, "a pin line");
                assert_eq!(
                    words[1], STATE_BY_NAME_PIN,
                    "script-state-by-name.txt is not the recording at the pin"
                );
            }
            Some("engine") => {
                state_by_name_only(words.as_slice(), 1, "an engine line");
                assert_eq!(
                    words[1], "InWorldz.Phlox",
                    "script-state-by-name.txt was not recorded on the pinned Phlox engine"
                );
            }
            Some("callee") => {
                state_by_name_only(words.as_slice(), 1, "a callee line");
                assert_eq!(
                    words[1],
                    state_by_name_sha256(state_by_name_callee().as_bytes()),
                    "script-state-by-name.txt is not the recording of \
                     script-state-by-name-callee.lsl"
                );
            }
            Some("caller") => {
                state_by_name_only(words.as_slice(), 1, "a caller line");
                assert_eq!(
                    words[1],
                    state_by_name_sha256(state_by_name_caller().as_bytes()),
                    "script-state-by-name.txt is not the recording of \
                     script-state-by-name.lsl"
                );
            }
            Some("callee-asset") => {
                let (asset, item) = state_by_name_pair(words.as_slice(), "callee", "callee-asset");
                callee_asset = Some(asset);
                callee_item = Some(item);
            }
            Some("caller-asset") => {
                let (asset, item) = state_by_name_pair(words.as_slice(), "caller", "caller-asset");
                caller_asset = Some(asset);
                caller_item = Some(item);
            }
            Some("callee-name") => {
                state_by_name_only(words.as_slice(), 1, "a callee-name line");
                callee_name = Some(words[1].to_owned());
            }
            Some("caller-name") => {
                state_by_name_only(words.as_slice(), 1, "a caller-name line");
                caller_name = Some(words[1].to_owned());
            }
            Some("said") => {
                state_by_name_only(words.as_slice(), 2, "a said line");
                let channel: i32 = words[1].parse().unwrap_or_else(|_| {
                    panic!("the said line's channel is not a number: {}", words[1])
                });
                says.push((channel, state_by_name_hex_decode(words[2])));
            }
            other => panic!(
                "script-state-by-name.txt holds an unexpected line beginning {:?}",
                other.unwrap_or("<empty>")
            ),
        }
    }

    let callee_asset = callee_asset.expect("the recording names no callee asset");
    let callee_item = callee_item.expect("the recording names no callee item");
    let caller_asset = caller_asset.expect("the recording names no caller asset");
    let caller_item = caller_item.expect("the recording names no caller item");
    // The four keys distinct: the loader's bytecode cache is keyed on the asset
    // id under a folder every harness of the assembly shares
    // (`SchedulerHarness.BytecodeDirForCaller`, `PhloxScriptLoader.TryStartFromDiskCache`),
    // so two scripts under one key would make the second load run the first's
    // compilation, and the recording's figures would be the wrong script's.
    let keys = [callee_asset, callee_item, caller_asset, caller_item];
    for (index, key) in keys.iter().enumerate() {
        for other in &keys[index + 1..] {
            assert_ne!(key, other, "the recording rez's two scripts under one key");
        }
    }
    let callee_name = callee_name.expect("the recording names no callee name");
    let caller_name = caller_name.expect("the recording names no caller name");
    assert!(
        !callee_name.is_empty() && callee_name != caller_name,
        "the recording's two names are {callee_name:?} and {caller_name:?}"
    );

    // The shape: every line, its channel and its label or text in the design's
    // order, and the three misses' texts in the order the script raises them.
    assert_eq!(
        says.len(),
        STATE_BY_NAME_SHAPE.len(),
        "the recording holds {} said lines, the design carries {}",
        says.len(),
        STATE_BY_NAME_SHAPE.len()
    );
    let mut shouted: Vec<String> = Vec::new();
    for (index, ((channel, bytes), want)) in says.iter().zip(STATE_BY_NAME_SHAPE).enumerate() {
        let text = String::from_utf8_lossy(bytes);
        match want {
            StateByNameLine::Answer(label) => {
                assert_eq!(
                    *channel, STATE_BY_NAME_ANSWER_CHANNEL,
                    "line {index} is on channel {channel}, the design carries it \
                     among the caller's answers"
                );
                assert_eq!(
                    text.split(' ').next(),
                    Some(label),
                    "line {index} does not open with the design's label: {text:?}"
                );
            }
            StateByNameLine::Miss => {
                assert_eq!(
                    *channel, DEBUG_CHANNEL,
                    "line {index} is a miss on channel {channel}, not DEBUG_CHANNEL"
                );
                shouted.push(text.into_owned());
            }
            StateByNameLine::Target(line) => {
                assert_eq!(
                    *channel, STATE_BY_NAME_TARGET_CHANNEL,
                    "line {index} is on channel {channel}, the design carries it as \
                     the target's own"
                );
                assert_eq!(
                    text.as_ref(),
                    line,
                    "line {index} is the target's {text:?}, the design carries {line:?}"
                );
            }
        }
    }
    assert_eq!(
        shouted.len(),
        STATE_BY_NAME_SHOUTS.len(),
        "the recording carries {} misses, the design carries {}",
        shouted.len(),
        STATE_BY_NAME_SHOUTS.len()
    );
    for (index, (got, want)) in shouted.iter().zip(STATE_BY_NAME_SHOUTS).enumerate() {
        assert_eq!(
            got.as_str(),
            want,
            "miss {index} is not the call the design puts there"
        );
    }

    StateByNameRecording {
        says,
        callee_asset,
        callee_item,
        caller_asset,
        caller_item,
        callee_name,
        caller_name,
    }
}

/// A line's word count, so a recording that gained a field on a line this parser
/// reads fails here rather than reading the fields it knows and dropping the
/// rest. `tail` is the number of words after the key.
fn state_by_name_only(words: &[&str], tail: usize, what: &str) {
    assert_eq!(
        words.len(),
        tail + 1,
        "{what} carries {} words, this parser reads {}",
        words.len(),
        tail + 1
    );
}

/// One `<prefix>-asset <uuid> <prefix>-item <uuid>` line, all four words checked
/// against the design's shape, so a recording that renamed, reordered or dropped
/// a pair fails here rather than reading the wrong key as the right one.
fn state_by_name_pair(words: &[&str], prefix: &str, asset: &str) -> (Uuid, Uuid) {
    let item = format!("{prefix}-item");
    assert_eq!(
        words.len(),
        4,
        "the {asset} line carries {} words, not 4",
        words.len()
    );
    assert_eq!(
        words[2], item,
        "the {asset} line's second key is {:?}, not {item:?}",
        words[2]
    );
    (state_by_name_uuid(words[1]), state_by_name_uuid(words[3]))
}

fn state_by_name_uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|_| panic!("the recording's key is not a uuid: {text}"))
}

/// The two sources the recording was taken of.
fn state_by_name_callee() -> &'static str {
    include_str!("../../../../../fixtures/script-oracle/script-state-by-name-callee.lsl")
}

fn state_by_name_caller() -> &'static str {
    include_str!("../../../../../fixtures/script-oracle/script-state-by-name.lsl")
}

fn state_by_name_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn state_by_name_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The scene state the recording replays ─────────────────────────────────────

/// One stored LSL row under one of the recording's names: the type the pin's
/// `FindInventoryItem` matches (`LSLSystemAPI.cs` 19524, `kvp.Value.Type ==
/// type` with `type` `(int)AssetType.LSLText`) on both columns the port reads,
/// and the stored `ScriptRunning` flag the row starts at on, which is the
/// callee's first figure.
fn state_by_name_row(item: Uuid, asset: Uuid, name: &str) -> crate::objects::InventoryItem {
    let mut row = crate::xml::blank_item(1);
    row.item_id = item;
    row.asset_id = asset;
    row.inv_type = INV_TYPE_LSL;
    row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    row.name = name.to_owned();
    row.running = true;
    row
}

/// One stored part for the replay: a blank part carrying the replay's key, its
/// owner in all four places, and the two scripts in the order the oracle rez's
/// them — the callee first, because the scan answers the first match in stored
/// order and the pin's run holds a session for the callee before the caller's
/// first drive.
fn state_by_name_part(recording: &StateByNameRecording) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(STATE_BY_NAME_PART);
    part.name = "StateByName".to_owned();
    part.shape.scale = [1.0, 1.0, 1.0];
    part.group_position = [12.5, 40.0, 23.0];
    let owner = Uuid::from_u128(STATE_BY_NAME_OWNER);
    part.owner_id = owner;
    part.creator_id = STATE_BY_NAME_OWNER_TEXT.to_owned();
    part.last_owner_id = owner;
    part.rezzer_id = owner;
    part.items = vec![
        state_by_name_row(
            recording.callee_item,
            recording.callee_asset,
            &recording.callee_name,
        ),
        state_by_name_row(
            recording.caller_item,
            recording.caller_asset,
            &recording.caller_name,
        ),
    ];
    part
}

/// A frame holding the one part, on the ini above.
fn state_by_name_frame(recording: &StateByNameRecording) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![state_by_name_part(recording)],
        }]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(STATE_BY_NAME_INI).expect("the ini parses"),
    )
    .expect("the frame opens")
}

/// One of the two region starts, with a sink over the run's one channel so the
/// drain holds every line the part said and not only one script's.
fn state_by_name_sink(tx: mpsc::Sender<RegionNote>) -> RegionSink {
    Box::new(move |note| {
        let _ = tx.send(note);
    })
}

/// What the replay drives: the script thread on the frozen clock, the part's one
/// note channel and every line drained off it.
struct StateByNameRun {
    thread: Arc<ScriptThread>,
    notes: Receiver<RegionNote>,
    now: u64,
    says: Vec<(i32, Vec<u8>)>,
}

impl StateByNameRun {
    fn pump(&mut self) {
        let report = self
            .thread
            .set_region_clock(Some(self.now))
            .expect("the pump runs");
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
    }

    fn step_to(&mut self, now: u64) {
        self.now = now;
        self.pump();
    }

    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        self.says.push((say.channel, say.message.to_vec()));
                    }
                }
                // The drive's event completions. The region's delivery ignores
                // these notes and a verification harness collects them, and this
                // recording carries no queue line to compare them against, so the
                // replay drops them; the callee's finished entry and the caller's
                // unfinished one both hand some over.
                RegionNote::Ran(_) => {}
                // Neither script crashes here, so a fault or a kill is a failure
                // and not a shape: the recording carries no kill shout, and the
                // terminated gate this replay does not carry needs a crash this
                // run never produces.
                other => panic!("the session handed {other:?}"),
            }
        }
    }

    /// Pump and drain until the part has said `want` lines, or the wait passes.
    fn wait_says(&mut self, want: usize) {
        let deadline = Instant::now() + STATE_BY_NAME_WAIT;
        loop {
            self.drain();
            if self.says.len() >= want {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the part said {} of {} lines: {:?}",
                self.says.len(),
                want,
                self.says
                    .iter()
                    .map(|(channel, bytes)| (*channel, String::from_utf8_lossy(bytes).into_owned()))
                    .collect::<Vec<_>>()
            );
            self.pump();
            std::thread::sleep(STATE_BY_NAME_TICK);
        }
    }
}

/// Both scripts on one frozen clock, in the pin's order: the callee first and
/// waited for, then the caller, whose start answers parked on the first
/// `llSleep(0.5)`.
fn state_by_name_run(frame: &TerrainFrame, recording: &StateByNameRecording) -> StateByNameRun {
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the thread answers")
        .expect("the frame started a script thread");
    // The clock freezes before the start and not after it, as
    // `bot_create_remove_identity_replay.rs` freezes it: a start that ran on the
    // thread's own clock would measure its two sleeps against a now the test
    // never reads back.
    thread
        .set_region_clock(Some(STATE_BY_NAME_T0))
        .expect("the clock freezes");
    let (tx, rx) = mpsc::channel();

    let callee = frame
        .start_region_script(
            RegionScriptItem {
                item_id: recording.callee_item,
                part_id: Uuid::from_u128(STATE_BY_NAME_PART),
                asset_id: recording.callee_asset,
            },
            state_by_name_callee().as_bytes(),
            true,
            state_by_name_sink(tx.clone()),
            shipped_layout(),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the callee's start answered");
    match callee {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            says,
            ..
        } => {
            assert!(
                ran_state_entry,
                "the callee did not run its state entry, so the caller's first \
                 drive would read a script the engine holds no session for"
            );
            assert!(
                finished,
                "the callee's start did not finish, so the oracle's wait for it \
                 has no counterpart here"
            );
            // The target's own first entry, the recording's first line: the
            // callee counts its global and says the count on the target's channel,
            // away from the caller's answers. One line and that figure are what
            // make the later `up 1` a restart rather than a re-entry, so a start
            // that said nothing here, or said a different count, would leave the
            // pair below unreadable.
            assert_eq!(
                says.len(),
                1,
                "the callee's start said {} lines and it says one",
                says.len()
            );
            assert_eq!(
                says[0].channel, STATE_BY_NAME_TARGET_CHANNEL,
                "the callee's entry said on channel {}, not the target's {}",
                says[0].channel, STATE_BY_NAME_TARGET_CHANNEL
            );
            assert_eq!(
                says[0].message.as_slice(),
                b"up 1".as_slice(),
                "the callee's entry said {:?}, not the recording's first line",
                String::from_utf8_lossy(&says[0].message)
            );
        }
        other => panic!("the callee did not start: {other:?}"),
    }

    let caller = frame
        .start_region_script(
            RegionScriptItem {
                item_id: recording.caller_item,
                part_id: Uuid::from_u128(STATE_BY_NAME_PART),
                asset_id: recording.caller_asset,
            },
            state_by_name_caller().as_bytes(),
            true,
            state_by_name_sink(tx),
            shipped_layout(),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the caller's start answered");
    match caller {
        RegionScriptOutcome::Started {
            ran_state_entry,
            says,
            finished,
            sleep,
            ..
        } => {
            // The entry ran and parked, which is the shape a start ending in
            // `llSleep` answers (`targets_replay.rs` 691-695): both flags are
            // false, the handler having neither completed nor reached its end,
            // and `sleep` is the park the script's own `llSleep(0.5)` left — the
            // callee's entry, which finishes, answers the opposite pair, which is
            // the first two asserts above. The four says are the drive's own, so a zero here
            // would mean the start's work bound cut the drive before the first
            // `llSay` and not that the script parked.
            assert!(
                !ran_state_entry && !finished,
                "the caller's start ran its entry to completion, so its first \
                 sleep was served inside it"
            );
            assert_eq!(
                says.len(),
                4,
                "the caller's start said {} lines, not the four before its first sleep",
                says.len()
            );
            assert!(
                sleep > 0.0,
                "the caller's start left no park, so the first sleep was not taken"
            );
        }
        other => panic!("the caller did not start: {other:?}"),
    }

    StateByNameRun {
        thread,
        notes: rx,
        now: STATE_BY_NAME_T0,
        says: Vec::new(),
    }
}

// ── The comparison ───────────────────────────────────────────────────────────

/// The fifteen lines the pin recorded, hex for hex, against what Ferroan says
/// through the same source on the same part.
#[test]
fn the_name_taking_calls_recording_matches_the_pin() {
    let recording = state_by_name_recording();
    let frame = state_by_name_frame(&recording);
    let mut run = state_by_name_run(&frame, &recording);

    // The target's first entry and the start's four lines, then the two the first
    // sleep's wake buys, then the six the second's, then the target's second entry
    // and the one the third's wake buys. The clock is the only thing that moves a
    // wake: `T0 + 500` is where the start parked the caller, and each resumed drive
    // parks it again 500 ms past the clock it woke on. The target's second entry
    // buys no wake — the reset the caller queued just before its third park rides
    // the queue, and the thread takes it while the clock stands still — so it is
    // waited for at the clock the second wake left, and the caller's own answer
    // after it waits for the third.
    run.wait_says(5);
    run.step_to(STATE_BY_NAME_T0 + 1_000);
    run.wait_says(7);
    run.step_to(STATE_BY_NAME_T0 + 2_000);
    run.wait_says(13);
    run.wait_says(14);
    run.step_to(STATE_BY_NAME_T0 + 3_000);
    run.wait_says(recording.says.len());
    run.drain();

    let got = run.says.clone();
    assert_eq!(
        got.len(),
        recording.says.len(),
        "Ferroan said {} lines, the recording carries {}",
        got.len(),
        recording.says.len()
    );
    for (index, ((channel, bytes), (want_channel, want))) in
        got.iter().zip(recording.says.iter()).enumerate()
    {
        assert_eq!(
            *channel, *want_channel,
            "line {index} is on channel {channel}, the recording carries {want_channel}"
        );
        assert_eq!(
            bytes,
            want,
            "line {index} is {:?}, the recording carries {:?}",
            String::from_utf8_lossy(bytes),
            String::from_utf8_lossy(want)
        );
    }
}
