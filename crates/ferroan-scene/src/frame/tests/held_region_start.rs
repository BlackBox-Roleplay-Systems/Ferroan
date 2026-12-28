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

use super::*;

use ferroan_scripting::{RegionNote, ScriptLifecycle};

/// The bound the settle waits under. One drive of one say, and a session that
/// never speaks is a failure to report and not a slow machine.
const SETTLE: Duration = Duration::from_secs(30);

/// One `state_entry` that says on channel 0 and nothing else, the shape the
/// walk's own test uses, so the two agree on what a speaking script sounds
/// like. No clock is read, so the drain needs no frozen one.
const SOURCE: &[u8] = b"default { state_entry() { llSay(0, \"entered\"); } }";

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
/// admitted prim, the region's own routing rather than a stored choice.
fn start_item(
    frame: &TerrainFrame,
    part_id: Uuid,
    item_id: Uuid,
) -> (RegionScriptOutcome, Receiver<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id,
                part_id,
                asset_id: Uuid::nil(),
            },
            SOURCE,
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

/// The row's own witness: the item whose flag is off is loaded and held, owes
/// its `state_entry` and speaks it only when the owner starts it.
#[test]
fn a_stopped_item_is_loaded_and_held_and_the_owner_s_first_start_speaks_it() {
    let (frame, part_id, item_id) = frame_with_item(false);
    let thread = thread_of(&frame);

    let (outcome, rx) = start_item(&frame, part_id, item_id);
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
