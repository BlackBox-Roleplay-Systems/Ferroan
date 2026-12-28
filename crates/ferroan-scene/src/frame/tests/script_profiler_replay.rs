// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q509b's script profiler recording against the pin:
//! `fixtures/script-oracle/script-profiler.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the
//! entry the production region start runs and the entry the bridge's part
//! owner serves (D39: the frame owns the scene state, and the script thread
//! blocks for the answer while this frame thread answers its own request
//! loop).
//!
//! One part, one script, nine verdicts. The script works the two calls the
//! row ports — `llScriptProfiler` and `llGetSPMaxMemory` (`LSLSystemAPI.cs`
//! 3151-3162 and 16974-16980 at Pin10 `7dbaf74dd6`) — over the two fields of
//! the pin's `RuntimeState` they keep (`RuntimeState.cs` 139-151, tags 24 and
//! 25), and says one verdict per question rather than a figure, because the
//! two engines count a script's memory by different rules and no stimulus
//! makes the figures agree: the pin's peak is a high-water mark of
//! `MemoryInfo.MemoryUsed`, charged the base size at load and a frame per
//! call, while Ferroan reads the SLua engine's `Script::getUsedMemory()`.
//! `ScriptProfiler.cs` records the reasoning and
//! [docs/found/Q509b.md](../../../../../docs/found/Q509b.md) the divergences.
//!
//! What the nine carry, in the order the script says them: that the peak is
//! zero before a script asks for profiling; that it is positive once it has
//! asked, and that it rises when a call that grows memory is read from inside
//! its own deepest frame; that turning profiling off does not reset it, a
//! shallow read still answering the high-water mark; that it stays frozen
//! while profiling is off, the reading taken after the usage had already risen
//! past it; that a flag which is neither 0 nor 1 is read by its low bit alone,
//! 3 turning profiling on and the peak rising again from the reset; that 2,
//! whose low bit is clear, turns it off and freezes it once more; that turning
//! profiling back on from off leaves a positive peak with nothing stored; and
//! that nothing folds between the two handlers of one start, the second
//! answering the peak with nothing stored after dropping the global the first
//! stored.
//!
//! Which line a wrong implementation fails was measured by mutating each and
//! re-running, not assumed. Four of the nine carry it: a peak folded
//! unconditionally fails `sp_before`, the first line that moves; a fold that
//! turns on with profiling and never turns off again fails `sp_frozen`; a flag
//! compared against 1 rather than masked fails `sp_flag3`; and a boundary
//! sample at every handler start rather than only at the one the queue pop
//! starts fails `sp_drop`, the last line that moves — the pin reaches its one
//! sampling handler start from the event queue's pop and delivers a load's
//! burst from drains that sample nothing
//! (`PhloxExecutionScheduler.cs` 1847-1858 against 1545 and 2204 at Pin10).
//! Three the recording does not carry, because this engine's used memory
//! neither grows between the two depths `sp_flag2` compares nor falls when a
//! call unwinds — both measured, the second at a figure equal to the peak the
//! deep call had already taken — so a flag read as any non-zero value answers
//! `sp_flag2` as the bit test does, and a reset at the shallow read after a
//! deep one writes the peak the fold had already taken, which leaves
//! `sp_noreset` standing under both. The crate's own test at the entry the
//! shim calls supplies the usages by hand and carries those three: the
//! any-non-zero at flag 2, the dropped reset at flag 1 and the reset that
//! fires on every call at flag 0.
//!
//! The stimulus is `DEEP`, a recursion whose innermost frame takes the
//! reading, and it returns that reading and nothing else, so every comparison
//! is between two peaks and not between a peak and the sum of the frames'
//! locals. The depths rise 8, 24, 48, 64 and 80; the deepest is some 5 KB of
//! pin frames against the 131072 ceiling (`MemoryInfo.cs` 26) that neither
//! engine passes, so the script cannot be killed for the stimulus it carries.
//!
//! `script-profiler.lsl` is the script and the recording's own `script` line
//! ties it to the file; `script-profiler.sha256` covers the recording. The
//! asset and item ids are the ones the oracle rez's with, so the replay holds
//! the same session key the pin's recording was taken under.
//!
//! Two things the pin does that this replay cannot show are recorded, not
//! papered over. The boundary sample's fold on a delivered event has no
//! witness here: every handler this recording starts belongs to a load, and
//! the pin delivers a load's burst from drains that sample nothing, so what
//! `sp_drop` witnesses is a fold that does not happen. The reset when
//! profiling turns on from off has no witness either, for the reason above:
//! this engine's used memory does not fall within a run, so the usage at that
//! moment equals the peak the fold had already taken and the reset writes it
//! over itself, and `sp_reset` answers a positive figure with or without it.
//! The crate's test at the entry the shim calls supplies the usages by hand
//! and carries it.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PROFILER_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const PROFILER_WAIT: Duration = Duration::from_secs(30);

/// The nine verdicts, in the order the oracle's script says them
/// (`ScriptProfiler.cs` `ScriptProfilerScript`). Each names the question the
/// line answers, so a mismatch says which one moved.
const PROFILER_CASES: [&str; 9] = [
    "sp_before",
    "sp_on",
    "sp_rise",
    "sp_noreset",
    "sp_frozen",
    "sp_flag3",
    "sp_flag2",
    "sp_reset",
    "sp_drop",
];

/// The recording: the nine said bytes in order and the two keys the oracle
/// rez's with. The queue the run left is checked in the parser and not held,
/// because the region start's answer carries no queue of its own to compare
/// it against.
struct ProfilerRecording {
    says: Vec<Vec<u8>>,
    asset: Uuid,
    item: Uuid,
}

/// The recording and its digest, every tie checked: the digest over the
/// recording, the pin, the engine, the script hash against the file the
/// recording names, the nine said lines on channel 0 in the design's order,
/// and the empty queue the run left.
fn profiler_recording() -> ProfilerRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/script-profiler.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/script-profiler.sha256");
    assert_eq!(
        profiler_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut says: Vec<Vec<u8>> = Vec::new();
    let mut asset: Option<Uuid> = None;
    let mut item: Option<Uuid> = None;
    let mut queue: Option<usize> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(PROFILER_PIN),
                    "script-profiler.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "script-profiler.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash,
                    &profiler_sha256(profiler_script().as_bytes()),
                    "script-profiler.txt is not the recording of script-profiler.lsl"
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("asset") => {
                let key = words
                    .next()
                    .unwrap_or_else(|| panic!("an asset line has no key"));
                assert_eq!(words.next(), Some("item"), "an asset line has no `item`");
                let item_key = words
                    .next()
                    .unwrap_or_else(|| panic!("an asset line has no item key"));
                asset = Some(profiler_uuid(key, "asset"));
                item = Some(profiler_uuid(item_key, "item"));
                assert!(words.next().is_none(), "an asset line has extra words");
            }
            Some("said") => {
                let channel = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no channel"));
                assert_eq!(channel, "0", "the recording says on channel {channel}");
                let bytes = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no bytes"));
                assert!(words.next().is_none(), "a said line has extra words");
                says.push(profiler_hex_decode(bytes));
            }
            Some("queue") => {
                let count = words
                    .next()
                    .unwrap_or_else(|| panic!("a queue line has no count"));
                assert!(words.next().is_none(), "a queue line has extra words");
                queue = Some(
                    count
                        .parse()
                        .unwrap_or_else(|_| panic!("the queue count is not a number: {count}")),
                );
            }
            other => panic!("script-profiler.txt holds an unexpected line beginning {other:?}"),
        }
    }
    assert_eq!(
        says.len(),
        PROFILER_CASES.len(),
        "the recording holds {} said lines, the design carries {}",
        says.len(),
        PROFILER_CASES.len()
    );
    assert_eq!(
        queue,
        Some(0),
        "the pin's run left events in the queue, so the recording is not the shape this replays"
    );
    ProfilerRecording {
        says,
        asset: asset.expect("the recording names no asset"),
        item: item.expect("the recording names no item"),
    }
}

/// The script the recording was taken of.
fn profiler_script() -> &'static str {
    include_str!("../../../../../fixtures/script-oracle/script-profiler.lsl")
}

fn profiler_uuid(text: &str, what: &str) -> Uuid {
    Uuid::parse_str(text)
        .unwrap_or_else(|_| panic!("the recording's {what} key is not a uuid: {text}"))
}

fn profiler_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn profiler_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The scene state the recording replays ─────────────────────────────────

/// The part the replay holds. The oracle's harness rez's into a prim of its
/// own random key and records no prim line, so the part is the replay's own;
/// the item and asset are the recording's, so the session the two calls fold
/// into is keyed by the ids the pin's run held.
const PROFILER_PART: u128 = 0x509d;

/// The part's owner, in the two forms a stored part carries it. Nothing the
/// recording reads comes off the owner — the script asks about its own
/// memory — but the region start takes the scene context from it.
const PROFILER_OWNER: u128 = 0x2222;
const PROFILER_OWNER_TEXT: &str = "00000000-0000-0000-0000-000000002222";

/// One stored part for the replay: a blank part carrying the replay's key and
/// the single running LSL item the oracle rez's into it.
fn profiler_part(recording: &ProfilerRecording) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(PROFILER_PART);
    part.name = "Profiler".to_owned();
    part.shape.scale = [1.0, 1.0, 1.0];
    part.group_position = [12.5, 40.0, 23.0];
    let owner = Uuid::from_u128(PROFILER_OWNER);
    part.owner_id = owner;
    part.creator_id = PROFILER_OWNER_TEXT.to_owned();
    part.last_owner_id = owner;
    part.rezzer_id = owner;
    let mut row = crate::xml::blank_item(1);
    row.item_id = recording.item;
    row.asset_id = recording.asset;
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    row.name = "script-profiler".to_owned();
    part.items = vec![row];
    part
}

/// A frame holding the one part.
fn profiler_frame(recording: &ProfilerRecording) -> TerrainFrame {
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![profiler_part(recording)],
        }]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap();
    frame
        .set_allow_god_functions(false)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
}

/// One region start of the recorded script through the frame: the answer's
/// says and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39). The two calls the row ports are
/// not scene calls: they reach the session's run-time record over the script
/// thread's own drive, which is why the replay has to run one for them to be
/// installed at all.
fn start_profiler_script(
    frame: &TerrainFrame,
    recording: &ProfilerRecording,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: recording.item,
        part_id: Uuid::from_u128(PROFILER_PART),
        asset_id: recording.asset,
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            item,
            profiler_script().as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the script did not start: {other:?}"),
    };
    // Every note the run hands the sink, not only the first. A fault or a kill
    // arriving after the says would otherwise go unread and this would compare
    // a recording against a session the engine had stopped; and a `Ran` note —
    // which a cleared queue's hands over before the drive's own, and which the
    // region's delivery ignores — would fail the test on a shape the engine
    // hands over on purpose. One bounded wait for the first note, then a drain,
    // because the run has already returned and what is in the channel is what
    // the session handed over.
    let first = match rx.recv_timeout(PROFILER_WAIT) {
        Ok(note) => note,
        Err(error) => panic!("no note arrived from the sink: {error}"),
    };
    let mut notes = Vec::new();
    collect_sink_note(&mut notes, first);
    while let Ok(note) = rx.try_recv() {
        collect_sink_note(&mut notes, note);
    }
    (says, notes)
}

/// One note off the sink into the says the replay compares: the run's `Says`
/// payloads in the order it made them, the drive's `Ran` completions drained
/// and not compared, and a fault or a kill named here rather than left for a
/// later line to trip over.
fn collect_sink_note(notes: &mut Vec<HostSay>, note: RegionNote) {
    match note {
        RegionNote::Says(says) => notes.extend(says),
        RegionNote::Ran(_) => {}
        other => panic!("the sink got {other:?}, which closes the session"),
    }
}

/// Every said line against the recording, byte for byte, each one named by
/// the question it answers: the answer, the channel and the order are all the
/// pin's.
fn assert_says(what: &str, got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "{what} said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for ((name, say), want) in PROFILER_CASES.iter().zip(got).zip(recorded) {
        assert_eq!(say.channel, 0, "the case {name} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "case {name}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The one section: the script asks for profiling, grows its memory inside a
/// call, and reads the peak back at every step the pin's two bodies describe.
/// Mutated and re-run, a peak folded unconditionally fails `sp_before` — the
/// first line that moves — a fold that turns on with profiling and never turns
/// off again fails `sp_frozen`, a flag compared against 1 rather than masked
/// fails `sp_flag3`, and a boundary sample at every handler start rather than
/// only at the one the queue pop starts fails `sp_drop`. The three this
/// recording does not carry, and the crate's test at the entry the shim calls
/// does, are in this file's header.
#[test]
fn the_profiler_recording_matches_the_pin() {
    let recording = profiler_recording();
    let frame = profiler_frame(&recording);
    let (says, notes) = start_profiler_script(&frame, &recording);
    assert_says("the run", &says, &recording.says);
    assert_says("the sink", &notes, &recording.says);
}
