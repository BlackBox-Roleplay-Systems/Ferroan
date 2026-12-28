// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q878 (P4.G12.12a1) at the frame's own door: a part whose stored LSL item
//! carries its Running flag off is loaded and held, and the owner's first
//! start speaks the `state_entry` the load owes.
//!
//! The pin is `PhloxExecutionScheduler.cs` 395-405 at Pin10 `7dbaf74dd6`. The
//! load reads the item's stored flag at 397, inside the fresh-start branch and
//! therefore once the item's script instance exists, and with the flag off it
//! builds the instance with `GeneralEnable` off at 401, posts nothing, and
//! leaves the owed `state_entry` in the session's own pending bits. The parcel
//! rule is read separately at 404 and the branch returns at 405 either way, so
//! the hold and the parcel's answer are not one decision. The owner ticking
//! the box is `ChangeEnabledStatus` (774-783), recorded on the scheduler's
//! queue and applied by `ApplyEnableDisable` (2038-2075) between two drives,
//! which spends the membership the load left and runs it.
//!
//! `crates/ferroan-region`'s restart walk carries the same row one level up,
//! and its own test answers `Stopped` for the item, but `Stopped` is the
//! answer the hold and the refusal the row deleted both give, and the walk is
//! in another crate where [`TerrainFrame::script_thread_handle`] is not
//! reachable. This is the frame-level witness: the handle is crate-private and
//! this module is inside the crate, so the session can be read back.
//!
//! The discrimination is one read taken twice, and the sink makes it
//! self-controlling. Before the owner's start the session is there and silent;
//! after it the script has spoken on channel 0. A frame that refused the item
//! instead of holding it holds no session, so the first read is `None` and
//! this file is red on the gate the row removed; and the silence before the
//! start is not a sink that never delivers, because the same sink carries the
//! say after it, which no wrong implementation of the hold can produce.
//!
//! The row's write half has its witness below too. The pin's kill pushes the
//! item's stored Running flag off (`TerminateWithError` 3463), and the write
//! is the frame's: over `FrameBridge`'s door, through the request's dispatch
//! arm and `StoredScene::set_item_running` behind it. The second test drives
//! the capture's crash through the real script thread and reads the row back
//! through the store — the flag moved where it stood on, and the guard
//! refused the write where the value already stood, leaving `timeLastChanged`
//! where it was. The kill's blocking write lands inside the scheduler pass
//! that emits the `Killed` note, so a pump that returns with the kill in hand
//! has the store write landed, and the reads are not a race.
//!
//! The third test moves that crash into the load's own first slice, which is a
//! different door and the one the row's review FIX named: a script killed while
//! the load's first drive is still running never reaches `started.insert`, so
//! `close_faulted` — the write the second test holds — is never reached for it.
//! The pin does not make the distinction — `TerminateWithError`'s comment at
//! 3464-3468 and the dirty mark at 3469: the crash branch returns before its
//! `ScriptChanged`, so a death in the first slice was never dirty and the next
//! start would find the previous asset's row — and the write is now in
//! `Command::RegionStart`'s fault arm too.
//!
//! The fourth test moves the hold to the other door that reads the stored
//! flag. The restore's fallthrough turns into a fresh start for an item only
//! YEngine can take, and it holds a stopped one as this frame holds it: owing
//! its `state_entry`, saying nothing, and writing the row nothing.

use super::*;

use ferroan_scripting::{RegionEvent, RegionNote, ScriptLifecycle};

/// The bound the settle waits under. One drive of one say, and a session that
/// never speaks is a failure to report and not a slow machine.
const SETTLE: Duration = Duration::from_secs(30);

/// One `state_entry` that says on channel 0 and nothing else, the shape the
/// walk's own test uses, so the two agree on what a speaking script sounds
/// like. No clock is read, so the drain needs no frozen one.
const SOURCE: &[u8] = b"default { state_entry() { llSay(0, \"entered\"); } }";

/// The crash the capture records: `fixtures/region-trace/trace.txt`'s
/// `crashed-then-reset` scenario, quoted at its own line 79. A touch that
/// faults on `llModPow(1, 1, 0)`, the engine's divide-by-zero killing the
/// script through `TerminateWithError`, and the `"after"` say the handler
/// never reaches — the recording's `killed-line-after no`.
const CRASH_SOURCE: &[u8] = b"default { state_entry() { llSay(0, \"crasher up\"); } touch_start(integer num) { llSay(0, \"touching\"); llModPow(1, 1, 0); llSay(0, \"after\"); } }";

/// The same crash moved into the load's own first slice, quoted from the
/// fixture's `crashed-in-entry` scenario — `llModPow(1, 1, 0)` called directly in
/// `state_entry`, so the engine ends the script while the load's first drive is
/// still running and the `"after"` say is never reached
/// (`killed-line-after no`). The distinction from [`CRASH_SOURCE`] is the whole
/// subject of the last test: here the kill is the load's and not a touch's, and
/// no session is ever inserted.
const ENTRY_CRASH_SOURCE: &[u8] = b"default { state_entry() { llSay(0, \"crasher up\"); llModPow(1, 1, 0); llSay(0, \"after\"); } }";

/// A source the pin routes to YEngine and `slua` still compiles. Its first line
/// `//YEngine:` is the routing's step 3, the first-line `//Name:` header, and it
/// names an engine the region has loaded, so the route reaches YEngine with no
/// saved choice in the item's flags to carry it there. The body is ordinary LSL,
/// so the compile does not refuse and the YEngine-only rule — which needs a
/// refusal beside the route — does not fire: the hold is what decides the
/// answer, and not the engine.
const YENGINE_HEADED_SOURCE: &[u8] =
    b"//YEngine:\ndefault { state_entry() { llSay(0, \"entered\"); } }\n";

/// The channel-0 says the sink has handed over so far, in order.
///
/// A fault or a kill is not a silence to compare against and is reported as
/// one, because a held script that faulted would otherwise read as a held
/// script that is quiet.
fn drain_said(rx: &Receiver<RegionNote>) -> Vec<String> {
    let mut said = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(says) => {
                for say in says {
                    assert_eq!(say.channel, 0, "the script spoke off channel 0");
                    said.push(String::from_utf8_lossy(&say.message).into_owned());
                }
            }
            // The ran trace is not this row's subject: a completion says
            // nothing about the hold or about the start that spends it.
            RegionNote::Ran(_) => {}
            other => panic!("the session reported {other:?}"),
        }
    }
    said
}

/// What the sink has handed over so far, split into the kill's arrival and
/// the script's own channel-0 says in order. The kill shout rides the debug
/// channel and is not the script's say, so it is collected nowhere here; the
/// `Killed` note is the kill's arrival, and a fault instead of one is the
/// wrong path and reported as the panic the drain above keeps.
fn drain_killed(rx: &Receiver<RegionNote>) -> (bool, Vec<String>) {
    let mut killed = false;
    let mut said = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(says) => {
                for say in says {
                    if say.channel == 0 {
                        said.push(String::from_utf8_lossy(&say.message).into_owned());
                    }
                }
            }
            RegionNote::Ran(_) => {}
            RegionNote::Killed { .. } => killed = true,
            other => panic!("the session reported {other:?}"),
        }
    }
    (killed, said)
}

/// Pumps the scheduler and drains the sink until `done` holds of what has
/// been handed over, or the bound passes.
///
/// The kill's blocking flag write lands inside the scheduler pass that emits
/// the `Killed` note: the script thread waits on the frame's reply before the
/// pass ends, and a pump command is the script thread's own next command, so
/// a pump call returns only with the pass — and with the store write — done.
/// A read taken after this returns with the kill in hand is not a race.
fn pump_until(
    thread: &ScriptThread,
    rx: &Receiver<RegionNote>,
    done: impl Fn(bool, &[String]) -> bool,
    why: &str,
) -> (bool, Vec<String>) {
    let deadline = Instant::now() + SETTLE;
    let mut said = Vec::new();
    loop {
        let report = thread.set_region_clock(None).unwrap();
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        let (killed, mut fresh) = drain_killed(rx);
        said.append(&mut fresh);
        if done(killed, &said) {
            return (killed, said);
        }
        assert!(
            Instant::now() < deadline,
            "{why} within the bound; the sink had {said:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A frame with one prim holding one LSL item whose stored Running flag is
/// `running`, and the two uuids the start names.
fn frame_with_item(running: bool) -> (TerrainFrame, Uuid, Uuid) {
    let part_id = Uuid::from_u128(0x8780_0001);
    let item_id = Uuid::from_u128(0x8780_0002);
    let mut part = crate::xml::blank_part();
    part.uuid = part_id;
    part.owner_id = Uuid::from_u128(0x8780_0003);
    let mut row = crate::xml::blank_item(1);
    row.item_id = item_id;
    row.inv_type = INV_TYPE_LSL;
    row.running = running;
    part.items.push(row);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .unwrap();
    (frame, part_id, item_id)
}

/// The item the start names, on the shipped layout: one stored LSL row in one
/// admitted prim, the region's own routing rather than a stored choice, run on
/// the source the act needs — the held start's own, or the capture's crash.
fn start_item(
    frame: &TerrainFrame,
    part_id: Uuid,
    item_id: Uuid,
    source: &[u8],
) -> (RegionScriptOutcome, Receiver<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id,
                part_id,
                asset_id: Uuid::nil(),
            },
            source,
            true,
            Box::new(move |note| {
                let _ = tx.send(note);
            }),
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    (outcome, rx)
}

/// The thread the frame opened, which the reads below go through.
fn thread_of(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame opened with a script thread")
}

/// The part's local id, the key the store's door takes.
fn local_of(frame: &TerrainFrame, part_id: Uuid) -> u32 {
    frame
        .objects
        .groups
        .iter()
        .flat_map(|group| group.parts.iter())
        .find(|part| part.uuid == part_id)
        .map(|part| part.local_id)
        .expect("the frame stored the part")
}

/// The item's stored Running flag, read back through the store's own view —
/// the row the region saves and the viewer's checkbox shows.
fn running_of(frame: &TerrainFrame, part_id: Uuid, item_id: Uuid) -> bool {
    let view = frame
        .objects
        .view(local_of(frame, part_id))
        .expect("the frame stores the part");
    view.part
        .items
        .iter()
        .find(|row| row.item_id == item_id)
        .map(|row| row.running)
        .expect("the stored part holds the item")
}

/// The part's `timeLastChanged` in ticks, zero meaning never stamped. A store
/// write that landed stamped it; a refused one leaves it, so the figure tells
/// a write apart from a refusal of the same value.
fn changed_ticks(frame: &TerrainFrame, part_id: Uuid) -> i64 {
    frame
        .objects
        .changed_ticks_for_test(local_of(frame, part_id))
}

/// The row's own witness: the item whose flag is off is loaded and held, owes
/// its `state_entry` and speaks it only when the owner starts it.
#[test]
fn a_stopped_item_is_loaded_and_held_and_the_owner_s_first_start_speaks_it() {
    let (frame, part_id, item_id) = frame_with_item(false);
    let thread = thread_of(&frame);

    let (outcome, rx) = start_item(&frame, part_id, item_id, SOURCE);
    assert_eq!(
        outcome,
        RegionScriptOutcome::Stopped,
        "the held item's record answers Stopped, as the pin's branch returns at 405"
    );

    // The session is there. The refusal the row deleted answered `Stopped`
    // without reading the asset and without reaching the thread, so it holds
    // no session and this read is `None` on it.
    let held = thread
        .region_lifecycle(item_id)
        .unwrap()
        .expect("the stopped item's session is held, so the frame loaded and held it");
    assert_eq!(
        held,
        ScriptLifecycle {
            loaded: true,
            running: false,
            terminated: false,
            parcel_paused: false,
            general_enable: false,
        },
        "the pin turns the item's stored flag and the owner's flag off together (397-402)"
    );

    // The `state_entry` the load owes is a pending bit and not a post, and
    // nothing spoke.
    let start = thread
        .region_state(item_id)
        .unwrap()
        .expect("the session keeps its start's record");
    assert!(
        start.queued_state_entry,
        "the held start did not owe the state_entry it left unrun: {start:?}"
    );
    assert!(
        !start.ran_state_entry,
        "the held start ran the state_entry it owes: {start:?}"
    );
    assert!(
        drain_said(&rx).is_empty(),
        "the held start spoke before the owner's enable"
    );

    // The owner ticks the box: the request is recorded and the next pass
    // applies it, spending the membership the load left.
    assert!(
        thread.region_set_enabled(item_id, true).unwrap(),
        "the thread held no session to enable"
    );
    let deadline = Instant::now() + SETTLE;
    let mut said = Vec::new();
    loop {
        let report = thread.set_region_clock(None).unwrap();
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        said.extend(drain_said(&rx));
        if !said.is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the owner's start never spoke the state_entry the load owed within the bound"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        said,
        vec!["entered".to_owned()],
        "the owed state_entry ran once, and once"
    );

    let after = thread
        .region_lifecycle(item_id)
        .unwrap()
        .expect("the owner's start left the session held");
    assert_eq!(
        after,
        ScriptLifecycle {
            loaded: true,
            running: true,
            terminated: false,
            parcel_paused: false,
            general_enable: true,
        },
        "the owner's start turned the flag on and the session stayed held"
    );
}

/// The write half of the row at the frame's own door: the pin's kill pushes
/// the item's stored Running flag off through the frame's bridge, the
/// request's dispatch arm and the store behind it, and the store's
/// unchanged-value guard refuses the write when the flag already stands at
/// the value asked for.
///
/// The frame hop is the subject, so the acts are driven through the real
/// script thread and the row is read back through the store: the flag moved
/// where it stood on, with `timeLastChanged` stamped by the write that
/// landed, and the flag stood with `timeLastChanged` unmoved where the guard
/// refused. A frame that dropped the bridge override, the dispatch arm or the
/// store's call leaves the first phase's flag standing on; a store without
/// the guard leaves the second phase's stamp moved. The kill's blocking write
/// is landed by the time a pump returns with the `Killed` note in hand, so
/// neither read is a race.
#[test]
fn the_frames_door_writes_the_kill_s_flag_off_and_the_guard_refuses_a_value_already_standing() {
    // The flag stands on, and the capture's crash driven through the real
    // thread writes it off through the frame's door.
    {
        let (frame, part_id, item_id) = frame_with_item(true);
        let thread = thread_of(&frame);

        let (outcome, rx) = start_item(&frame, part_id, item_id, CRASH_SOURCE);
        assert!(
            matches!(outcome, RegionScriptOutcome::Started { .. }),
            "the stored-on item started, as the pin's load runs it: {outcome:?}"
        );
        let (_, said) = pump_until(
            &thread,
            &rx,
            |_, said| said.iter().any(|line| line == "crasher up"),
            "the started script never spoke its state_entry",
        );
        assert_eq!(
            said,
            vec!["crasher up".to_owned()],
            "the start spoke its state_entry, once"
        );

        assert!(
            running_of(&frame, part_id, item_id),
            "the row stands at its stored on value before the act"
        );
        let before = changed_ticks(&frame, part_id);
        thread
            .region_post(item_id, RegionEvent::TouchStart)
            .unwrap();
        let (_, said) = pump_until(
            &thread,
            &rx,
            |killed, _| killed,
            "the touched script never faulted into the kill",
        );
        assert_eq!(
            said,
            vec!["touching".to_owned()],
            "the handler ran to the fault and no further, as the capture's killed-line-after no records"
        );
        assert!(
            !running_of(&frame, part_id, item_id),
            "the kill wrote the row's flag off through the frame's door"
        );
        assert!(
            changed_ticks(&frame, part_id) > before,
            "the write that landed stamped timeLastChanged, from {before} to {}",
            changed_ticks(&frame, part_id)
        );
    }

    // The flag stands off — the held row the first test loads — and the
    // owner's start runs the script without writing the flag, so the kill's
    // write of the value already standing is refused and stamps nothing.
    {
        let (frame, part_id, item_id) = frame_with_item(false);
        let thread = thread_of(&frame);

        let (outcome, rx) = start_item(&frame, part_id, item_id, CRASH_SOURCE);
        assert_eq!(
            outcome,
            RegionScriptOutcome::Stopped,
            "the held item's record answers Stopped, as the first test reads"
        );
        assert!(
            thread.region_set_enabled(item_id, true).unwrap(),
            "the thread held no session to enable"
        );
        pump_until(
            &thread,
            &rx,
            |_, said| said.iter().any(|line| line == "crasher up"),
            "the owner's start never spoke the state_entry the load owed",
        );
        assert!(
            !running_of(&frame, part_id, item_id),
            "the owner's start does not write the stored flag, as the pin's ChangeEnabledStatus does not"
        );

        let before = changed_ticks(&frame, part_id);
        thread
            .region_post(item_id, RegionEvent::TouchStart)
            .unwrap();
        let (_, said) = pump_until(
            &thread,
            &rx,
            |killed, _| killed,
            "the touched script never faulted into the kill",
        );
        assert_eq!(
            said,
            vec!["touching".to_owned()],
            "the handler ran to the fault and no further, as the capture's killed-line-after no records"
        );
        assert!(
            !running_of(&frame, part_id, item_id),
            "the refused write left the flag at the value it already stood at"
        );
        assert_eq!(
            changed_ticks(&frame, part_id),
            before,
            "the unchanged-value guard refused the write and stamped nothing"
        );
    }
}

/// The load's own first slice, at the frame's door — the row's review FIX 2. The
/// test above provokes its kill with a touch after the start, which reaches
/// `close_faulted`; a script the engine ends while the load's first drive is
/// still running never reaches `started.insert`, so that write is never reached
/// for it and the fault arm has to make the write itself.
///
/// The pin does not make the distinction. `TerminateWithError`
/// (`PhloxExecutionScheduler.cs` 3452-3478 at Pin10 `7dbaf74dd6`) writes the
/// item's flag at 3463 whatever the script's age, and the comment at 3464-3468
/// gives the reason: the crash branch returns before its `ScriptChanged`, so a
/// death in the first slice was never dirty and the next start would find the
/// previous asset's row. The capture's `crashed-in-entry` records the pair — `killed-item-flag
/// no` beside `entry-item-flag-before yes` — so the row moves from on to off
/// through the frame's own door, over `FrameBridge`, the request's dispatch arm
/// and `StoredScene::set_item_running`, and stamps `timeLastChanged` doing it.
/// A frame that dropped the write leaves the flag standing on; a store without
/// the guard would stamp where the value already stood, which the second test's
/// second phase holds.
#[test]
fn a_kill_inside_the_load_s_own_first_slice_writes_the_row_s_flag_off() {
    let (frame, part_id, item_id) = frame_with_item(true);
    let thread = thread_of(&frame);

    assert!(
        running_of(&frame, part_id, item_id),
        "the row stands at its stored on value before the load"
    );
    let before = changed_ticks(&frame, part_id);

    // The load answers the engine's error rather than a session's record: the
    // first drive faulted, so nothing is held and `decide_async` maps the error
    // to `Refused`.
    let (outcome, rx) = start_item(&frame, part_id, item_id, ENTRY_CRASH_SOURCE);
    assert!(
        matches!(outcome, RegionScriptOutcome::Refused(_)),
        "the load that ended in its own first slice answered something other than \
         the engine's error: {outcome:?}"
    );

    let (killed, said) = pump_until(
        &thread,
        &rx,
        |killed, _| killed,
        "the load's first slice never faulted into the kill",
    );
    assert!(
        killed,
        "the load's first slice did not report the kill the capture records"
    );
    assert_eq!(
        said,
        vec!["crasher up".to_owned()],
        "the load ran up to the call that ends the script and no further, as the \
         capture's killed-line-after no records"
    );

    assert!(
        !running_of(&frame, part_id, item_id),
        "the kill inside the load's first slice wrote the row's flag off through \
         the frame's door"
    );
    assert!(
        changed_ticks(&frame, part_id) > before,
        "the write that landed stamped timeLastChanged, from {before} to {}",
        changed_ticks(&frame, part_id)
    );
}

/// The other door that reads the stored flag, and the one a fresh start does not
/// pass through: the restore's fallthrough turns an item only YEngine can take
/// into a start, and a start reads the flag as its hold. The item is not
/// restored — it carries no saved payload, which is the case the fallthrough
/// exists for — so the restart starts it from scratch, and from scratch a
/// stopped item is held exactly as the frame's own fresh start holds it above.
///
/// The discrimination is the outcome and the sink together. A fallthrough that
/// passed `false` for the hold would start the script: the parcel admits it, the
/// answer is `Started` and not the `Stopped` a held load answers at
/// `PhloxExecutionScheduler.cs` 397, and the owed `state_entry` runs at once and
/// says on channel 0 — so a wrong hold reddens the outcome, the session's reads
/// and the silence, and not one of them alone. A refusal in place of a hold
/// holds no session, which the lifecycle read answers `None` for, and the pin's
/// own refusal of a YEngine-only script cannot stand in for that because this
/// source compiles.
#[test]
fn a_stopped_item_only_yengine_can_take_is_held_by_the_restores_fallthrough() {
    let (frame, part_id, item_id) = frame_with_item(false);
    let thread = thread_of(&frame);

    assert!(
        !running_of(&frame, part_id, item_id),
        "the row stands at its stored off value before the restore"
    );
    let before = changed_ticks(&frame, part_id);

    let (tx, rx) = mpsc::channel();
    let outcome = frame
        .restore_region_script(
            RegionScriptItem {
                item_id,
                part_id,
                asset_id: Uuid::nil(),
            },
            YENGINE_HEADED_SOURCE,
            // No saved payload: the script that cannot be restored is the one
            // started from scratch, which is where the flag is read.
            b"",
            ferroan_scripting::SavedLifecycle::fresh(),
            None,
            true,
            Box::new(move |note| {
                let _ = tx.send(note);
            }),
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        outcome,
        RegionScriptOutcome::Stopped,
        "the restore's fallthrough did not hold the item whose flag is off, so \
         the stored flag is not the hold the fresh start reads it as: {outcome:?}"
    );

    // The session is there and held, as the frame's own fresh start leaves it.
    let held = thread
        .region_lifecycle(item_id)
        .unwrap()
        .expect("the fallthrough held a session, so the restore door loaded and held it");
    assert_eq!(
        held,
        ScriptLifecycle {
            loaded: true,
            running: false,
            terminated: false,
            parcel_paused: false,
            general_enable: false,
        },
        "the fallthrough's held session does not carry the item's stored flag off"
    );

    let start = thread
        .region_state(item_id)
        .unwrap()
        .expect("the held session keeps its start's record");
    assert!(
        start.queued_state_entry,
        "the fallthrough's held start did not owe the state_entry it left unrun: {start:?}"
    );
    assert!(
        !start.ran_state_entry,
        "the fallthrough ran the state_entry of a script the item's flag holds: {start:?}"
    );
    assert!(
        drain_said(&rx).is_empty(),
        "the held fallthrough spoke before the owner's enable"
    );

    // The hold writes nothing, so the row's flag stands where the stored row
    // left it and its `timeLastChanged` is unmoved.
    assert!(
        !running_of(&frame, part_id, item_id),
        "the fallthrough wrote the row's flag, which a held start does not"
    );
    assert_eq!(
        changed_ticks(&frame, part_id),
        before,
        "the fallthrough stamped timeLastChanged without writing the flag"
    );
}
