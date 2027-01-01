// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q938's task-inventory delete at the frame's own door: the circuit's post and
//! the row's fate at the completion, driven over the production doors
//! [`TerrainFrame::remove_task_inventory`] (the post the circuit's
//! `HandleRemoveTaskInventory`, `LLClientView.cs` 10637-10641, invokes) and
//! [`TerrainFrame::remove_task_item_done`] (the post the region's worker makes),
//! with no worker running, as `task_inventory_move` drives the drag beside it.
//!
//! Four things these cases turn on and the move's cases cannot:
//!
//! - **1931 takes out whatever is left.** The move's completion runs
//!   `RemoveNonCopyTaskItemFromPrim` (2028-2047), whose 2036 test leaves a
//!   copyable row in the part; the delete's completion runs that *and then*
//!   1931-1941's re-read, so a copyable row leaves too. A delete that reused the
//!   move's removal would store the copy and leave the row, and
//!   [`a_delete_of_a_copyable_row_empties_the_part_too`] is red on it.
//! - **1909 is the edit gate and not the copy gate.** `CanEditObjectInventory`
//!   (`PermissionsModule.cs` 1390-1403) asks for Modify over the group and runs
//!   before 1912 reads the row, so a stranger is turned away without the region
//!   learning whether the row exists.
//! - **1927 is the only message a delete can send.** 1913's missing row and
//!   1910's refused gate are both silence; the one packet is the alert over
//!   `CreateAgentInventoryItemFromTask`'s refusal.
//! - **1943 sits outside 1931's `if` and 1494 inside it.** The two are different
//!   packets on different queues — `ObjectProperties` to the remover and an entity
//!   update to every viewer — and they land on opposite sides of the re-read, so a
//!   row gone by the time the completion runs is still answered with the part's
//!   properties and with no update at all.
//!
//! What these cases cannot witness is the worker's half — the Trash read at
//! 1916, the add at 2067, the (267) over it, and the three roads that end with no
//! answer at all. The first three are `crates/ferroan-region/src/main.rs`'s live
//! test's, and the last three are its four `NoAnswer` tests', which run a second
//! `inventory_ops_drive::spawn` worker over a stub service answering each road and
//! walk three deletes so that the queue given back and the row left in the part
//! are both counted rather than asserted; the recording both are matched against
//! is `fixtures/object-buy/cases.json`'s `remove-task` block.

use super::*;
use crate::objects::InventoryItem;
use crate::terse::ViewerFeed;
use std::sync::Arc;
use uuid::Uuid;

// ── The row's own pinned ids, in its 938 block's space ──────────────────────

const REMOVE_PART: u128 = 0x938_0101;
const REMOVE_OWNER: u128 = 0x938_0001;
const REMOVE_ROW_A: u128 = 0x938_0010;
/// A second row, for the cases that defer one operation behind another: a
/// re-run against the row the first took would find its own row gone at 1912
/// either way and post nothing, hiding the job the re-run owes.
const REMOVE_ROW_B: u128 = 0x938_0011;
const REMOVE_ASSET: u128 = 0x938_0020;
/// The owner of the row 1964's transfer test turns away. The part is the
/// asker's own, so 1909 answers and the walk reaches the build.
const REMOVE_STRANGER: u128 = 0x938_0050;
/// The folder a drag deferred behind a delete carries. 287 carries no folder —
/// 1916 reads the asker's Trash from the service — and the drag beside it does.
const REMOVE_FOLDER: u128 = 0x938_0030;
/// The admission generation of the circuit a case's viewer is seated by and the
/// one its 287s carry. A literal in its own right, for the reason
/// [`TASK_REMOVE_ROW_QUEUED`] is: a case that took the seated generation from
/// the deletes it posted could not see the comparison stop happening, because
/// both sides would move together.
const REMOVE_CIRCUIT: u128 = 0x938_0070;
/// The generation a stale delete still carries after the seat has moved on.
const REMOVE_DEPARTED: u128 = 0x938_0080;

/// 2036's locked shape: Move and Transfer, no Copy. The delete's completion
/// reads no mask at all — 1931 takes out whatever it finds — and the build's
/// 1964 test reads Transfer, so the row's words ride along and each case turns
/// on the one the pin reads.
const LOCKED: u32 = ferroan_types::PERM_MOVE | ferroan_types::PERM_TRANSFER;
/// The same word with Copy: the row 2036 leaves in the part on the move's road
/// and 1931 takes out on this one.
const COPYABLE: u32 = LOCKED | ferroan_types::PERM_COPY;
/// 1964's refusal shape: Move and Modify, no Transfer.
const NO_TRANSFER: u32 = ferroan_types::PERM_MOVE | ferroan_types::PERM_MODIFY;
/// The part's five permission words, the object-buy recording's own `a-root`
/// carrying `PERM_ALL_EFFECTIVE` over the base and the owner, nothing over the
/// group or everyone, and the row's locked shape as the next owner's. The blank
/// part carries zeros for all five, and 1909's gate reads Modify off the owner's
/// effective mask — `client_flags.rs` 166-170 folds the root's owner and base
/// words into it and 961's lock turns on `owner_mask`'s Move bit — so a zeroed
/// part refuses its own owner and every case below would be red on the gate
/// rather than on the delete.
const PART_MASK: u32 = ferroan_types::PERM_ALL_EFFECTIVE;

/// The number of deletes one seated circuit may stack behind the one in flight,
/// as `docs/limits/region.task-move-queued.md` documents it. A literal and not
/// a read of [`crate::frame::TASK_MOVE_QUEUED`], for the reason the move
/// module's own literal is: the queue is now shared by 287 and 288
/// (`LLClientView.cs` 8612-8613 registers both on one per-view `JobEngine`), so
/// a case that took its loop bound from the constant could not see the constant
/// move, and the case below asserts the two agree so a move off the row's number
/// fails there by name.
const TASK_REMOVE_ROW_QUEUED: usize = 16;

fn part_uuid() -> Uuid {
    Uuid::from_u128(REMOVE_PART)
}

fn owner_uuid() -> Uuid {
    Uuid::from_u128(REMOVE_OWNER)
}

fn row_uuid() -> Uuid {
    Uuid::from_u128(REMOVE_ROW_A)
}

fn second_row_uuid() -> Uuid {
    Uuid::from_u128(REMOVE_ROW_B)
}

fn folder_uuid() -> Uuid {
    Uuid::from_u128(REMOVE_FOLDER)
}

fn stranger_uuid() -> Uuid {
    Uuid::from_u128(REMOVE_STRANGER)
}

fn circuit_uuid() -> Uuid {
    Uuid::from_u128(REMOVE_CIRCUIT)
}

fn departed_uuid() -> Uuid {
    Uuid::from_u128(REMOVE_DEPARTED)
}

/// One task-inventory row as the stored part carries it, and the shape
/// `task_inventory_move`'s `move_row` gives: `current` in the row's own
/// `CurrentPermissions` word, which is the word 1964's transfer test reads and
/// the word 1989's fold narrows, with the other words riding at it so a fold has
/// something coherent to fold.
fn remove_row(item_id: u128, name: &str, owner: Uuid, current: u32) -> InventoryItem {
    let mut row = crate::xml::blank_item(1_700_000_010);
    row.item_id = Uuid::from_u128(item_id);
    row.asset_id = Uuid::from_u128(REMOVE_ASSET);
    row.name = name.to_owned();
    row.asset_type = 3;
    row.inv_type = 7;
    row.owner_id = owner;
    row.base_permissions = current;
    row.next_permissions = current;
    row.group_permissions = current;
    row.current_permissions = current;
    row.everyone_permissions = current;
    row
}

/// The frame the cases run in: one part carrying `rows` and owned by
/// `part_owner`, the god-function key at `allow_god` and the administrator rule
/// answering for the part's owner when the key is on, bypass off in every frame
/// as `task_inventory_move`'s is. The group is nil in every case below: 1909's
/// gate reads the group's owner first and an ungrouped part owned by the asker
/// answers Modify through that arm alone, which is what keeps the stranger's
/// refusal about 1909 and not about a membership the fixture never grants.
fn remove_frame(rows: Vec<InventoryItem>, part_owner: Uuid, allow_god: bool) -> TerrainFrame {
    let mut part = crate::xml::blank_part();
    part.uuid = part_uuid();
    part.link_num = 1;
    part.name = "RemovePart".to_owned();
    part.owner_id = part_owner;
    part.base_mask = PART_MASK;
    part.owner_mask = PART_MASK;
    part.group_mask = 0;
    part.everyone_mask = 0;
    part.next_owner_mask = LOCKED;
    part.items = rows;
    let parcels = estate(part_owner);
    let rule_owner = part_owner;
    parcels.set_administrator(Arc::new(move |candidate| {
        allow_god && candidate == rule_owner
    }));
    let frame = TerrainFrame::with_object_settings(
        None,
        Some(parcels),
        Arc::new(vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        default_jolt_config().expect("the jolt config resolves"),
    )
    .expect("the frame builds");
    frame
        .set_allow_god_functions(allow_god)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the key installs");
    frame.set_bypass_permissions(false);
    frame
}

/// The row's part's local id.
fn remove_local(frame: &TerrainFrame) -> u32 {
    frame
        .local_id_of_uuid(part_uuid())
        .expect("no live part carries the row's part")
}

/// One row of the stored part as the frame's scene reads it — the same
/// resolution 1912's lookup and 1931's re-read run — and `None` for a row the
/// part no longer holds.
fn stored_row(frame: &TerrainFrame, item_id: Uuid) -> Option<InventoryItem> {
    frame
        .objects
        .script_part(remove_local(frame))
        .expect("the part is not live")
        .items
        .iter()
        .find(|row| row.item_id == item_id)
        .cloned()
}

/// One viewer attached, logged in and arrived on the frame, with the attach's
/// and the login's own traffic drained, so a case that reads the remover's
/// alerts later reads them clean. `generation` is the admission generation of
/// the circuit that carries the viewer's 287s.
fn remove_viewer(
    frame: &TerrainFrame,
    agent: Uuid,
    seat: [f32; 3],
    generation: Uuid,
) -> Arc<ViewerFeed> {
    let (_avatar, feed, _seeds) = attach(frame, agent);
    login_as(frame, agent, pose_at(seat), generation);
    frame
        .arrive(agent, pose_at(seat), EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_frames(frame, 6);
    let _ = wire_fulls_and_kills(&feed);
    let _ = feed.drain_properties(10_000);
    let _ = agent_alert_texts(&feed);
    feed
}

/// One 287 over the production door — the same post the circuit's
/// `HandleRemoveTaskInventory` (`LLClientView.cs` 10637-10641) invokes — and the
/// frames it takes to run. The packet carries no folder: 1916 reads the asker's
/// Trash from the service, which is the worker's half and not this one's.
fn remove_delete(frame: &TerrainFrame, agent: Uuid, generation: Uuid, item_id: Uuid) {
    frame
        .remove_task_inventory(agent, remove_local(frame), item_id, generation)
        .expect("the frame is running");
    wait_frames(frame, 3);
}

/// One 288 over the production door, for the cases that put a drag and a delete
/// on the circuit's one queue from either side.
fn remove_drag(frame: &TerrainFrame, agent: Uuid, generation: Uuid, item_id: Uuid) {
    frame
        .move_task_inventory(
            agent,
            remove_local(frame),
            item_id,
            folder_uuid(),
            generation,
        )
        .expect("the frame is running");
    wait_frames(frame, 3);
}

/// The parts the viewer has been offered a full update for, waiting for at least
/// `expected` of them. This is 1494's `ScheduleFullUpdate`
/// (`SceneObjectPartInventory.cs` 1494) and nothing else: it reads the
/// entity-update channel `offer_edit` fills, and the removal is what schedules it,
/// so a completion that finds the row gone schedules nothing and this answers
/// empty. It waits, which is what a case asserting one offer wants. 1943's
/// `SendPropertiesToClient` is a different packet on a different queue and
/// [`properties_of`] reads it.
fn offered_parts(feed: &ViewerFeed, expected: usize) -> Vec<u32> {
    wait_fulls(feed, expected)
        .into_iter()
        .map(|(local_id, _)| local_id)
        .collect()
}

/// The parts the viewer has been sent an `ObjectProperties` block for, in the
/// order the property queue answered them, with no wait — 1943's
/// `SendObjectPropertiesReply` (`LLClientView.cs` 6202-6205) and not 1494's
/// schedule. The block is decoded with the sale replay's own reader, `sale_block`,
/// which is the same `ObjectData::decode` over the same bytes and is named for the
/// fixture that introduced it. `InventorySerial` rides this packet and not an
/// entity update, so this is the only witness here of the remover being told what
/// number the part is at now.
fn properties_of(feed: &ViewerFeed) -> Vec<Uuid> {
    feed.drain_properties(10_000)
        .objects
        .iter()
        .map(|block| sale_block(block).object_id)
        .collect()
}

/// The parts offered since the last drain with no wait, for a case that asserts
/// nothing went out yet — the negative half of [`offered_parts`], which waits.
fn offered_now(feed: &ViewerFeed) -> Vec<u32> {
    wire_fulls_and_kills(feed)
        .0
        .into_iter()
        .map(|(local_id, _)| local_id)
        .collect()
}

/// `local_id` is offered nothing inside a short window — the negative half of
/// [`offered_parts`], which waits for an offer to arrive. A refusal has nothing
/// to wait for, so the window is short; it is here so that a wrongly offered
/// part has time to reach the drain and turn the case red instead of passing on
/// the strength of one pass that happened to run early.
fn no_part_offered(feed: &ViewerFeed, local_id: u32) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(250);
    loop {
        assert!(
            !offered_now(feed).contains(&local_id),
            "1943 was reached: the part {local_id} was offered"
        );
        if std::time::Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Everything the inbox holds now, in arrival order — and the assertion that
/// holds nothing back: a job the frame posted but the drain missed would make an
/// empty assertion below lie.
fn remove_jobs(
    inbox: &mut tokio::sync::mpsc::Receiver<crate::inventory_ops::OpJob>,
) -> Vec<crate::inventory_ops::OpJob> {
    let mut jobs = Vec::new();
    loop {
        match inbox.try_recv() {
            Ok(job) => jobs.push(job),
            Err(error) => {
                assert!(
                    matches!(error, tokio::sync::mpsc::error::TryRecvError::Empty),
                    "the inbox: {error}"
                );
                break;
            }
        }
    }
    jobs
}

/// One job out of the inbox, as the delete's job it is.
fn remove_job(job: crate::inventory_ops::OpJob) -> crate::inventory_ops::RemoveTaskItemJob {
    match job {
        crate::inventory_ops::OpJob::RemoveTaskItem(job) => job,
        _ => panic!("a 287 delete admits a remove-task job"),
    }
}

/// Complete one delete by hand, the way the worker's answer would: no worker
/// runs in these cases, so the completion is posted here and the frame's next
/// frames apply it. The post carries no decision — 1931 re-reads the row as the
/// completion finds it.
fn remove_complete(frame: &TerrainFrame, job: crate::inventory_ops::RemoveTaskItemJob) {
    frame
        .remove_task_item_done(
            job.actor,
            job.local_id,
            job.item_id,
            job.slot,
            job.generation,
        )
        .expect("the frame is running");
    wait_frames(frame, 3);
}

/// Complete one delete naming a row other than the one the job was admitted
/// for: the completion of a delete whose row something else took out first,
/// which is 1931's null and not 1939's removal.
fn remove_complete_for(
    frame: &TerrainFrame,
    job: crate::inventory_ops::RemoveTaskItemJob,
    item_id: Uuid,
) {
    frame
        .remove_task_item_done(job.actor, job.local_id, item_id, job.slot, job.generation)
        .expect("the frame is running");
    wait_frames(frame, 3);
}

// ── The admitted delete and its completion ──────────────────────────────────

/// The owner deletes a non-copy row from a part they own. 1909's gate answers
/// through the group owner's arm, 1912 finds the row, 1989's fold gate stays shut
/// because the addressed part's owner is the asker too, and one job goes out
/// carrying the copy 2062 built. The row is still in the part until the
/// completion runs — 1931 follows 1922's add and not the packet — and then it is
/// gone, and two offers leave with it: 1494's full update to every viewer that
/// sees the part, inside the re-read's `if`, and 1943's properties reply to the
/// remover alone, outside it. This case holds the two apart.
#[test]
fn a_delete_posts_one_job_and_the_completion_empties_the_part() {
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), LOCKED)],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_delete(&frame, remover, circuit_uuid(), row_uuid());

    let jobs = remove_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "one delete admits one job: {jobs:?}");
    let job = remove_job(jobs.into_iter().next().unwrap());
    assert_eq!(job.actor, remover, "the job is the remover's");
    assert_eq!(job.local_id, remove_local(&frame));
    assert_eq!(job.item_id, row_uuid());
    assert_eq!(job.generation, circuit_uuid());
    // 1975 and 2062's direct branch: the copy the build hands the worker is
    // owned by the remover and carries the row's own masks, because 1989's fold
    // gate is shut when the part's owner is the asker.
    assert_eq!(job.item.owner_id, remover);
    assert_eq!(job.item.current_mask, LOCKED);
    assert_eq!(job.item.name, "card");
    // 1931 has not run: the job is out and the row is still the part's.
    assert!(
        stored_row(&frame, row_uuid()).is_some(),
        "the row leaves the part at the completion and not at the packet"
    );
    assert!(
        offered_now(&feed).is_empty(),
        "nothing is offered while the delete is out: 1943 follows 1939"
    );

    remove_complete(&frame, job);

    assert!(
        stored_row(&frame, row_uuid()).is_none(),
        "1939's removal never ran"
    );
    assert_eq!(
        offered_parts(&feed, 1),
        vec![remove_local(&frame)],
        "1494's schedule rides the removal, and the removal ran"
    );
    assert_eq!(
        properties_of(&feed),
        vec![part_uuid()],
        "1943's properties reply is owed to the remover, who is not the only viewer offered the update"
    );
    assert!(
        agent_alert_texts(&feed).is_empty(),
        "1913's and 1910's silence are the only answers a delete gives beside 1927's alert"
    );
}

/// The same delete over a copyable row, and the case that tells 287 from 288.
/// 2036's test fails, so `RemoveNonCopyTaskItemFromPrim` leaves the row in the
/// part and the drag above would keep it beside the mover's copy — but 1931
/// re-reads the row *after* the add at 1922 and takes out whatever is left, so
/// the delete empties the part either way. A delete that reused the move's
/// removal is green on the case above and red here.
#[test]
fn a_delete_of_a_copyable_row_empties_the_part_too() {
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), COPYABLE)],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_delete(&frame, remover, circuit_uuid(), row_uuid());

    let jobs = remove_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "one delete admits one job: {jobs:?}");
    let job = remove_job(jobs.into_iter().next().unwrap());
    assert_eq!(
        job.item.current_mask, COPYABLE,
        "the copy carries the row's Copy bit; 2062's direct branch touches no mask"
    );

    remove_complete(&frame, job);

    assert!(
        stored_row(&frame, row_uuid()).is_none(),
        "1931 takes out whatever the add left, and a copyable row is some of it"
    );
    assert_eq!(offered_parts(&feed, 1), vec![remove_local(&frame)]);
}

/// A completion that finds the row gone — something else took it out between the
/// packet and the answer — still runs 1943 and schedules nothing. The pin's `if`
/// at 1931 wraps 1939, and 1494's `ScheduleFullUpdate` sits inside 1472's own
/// `m_items.Remove` test, so a row already gone queues no entity update for any
/// viewer; `SendPropertiesToClient` at 1943 sits outside 1931's `if`, so the
/// remover is still owed the part's properties. The two offers land on opposite
/// sides of the re-read and this is the case that tells them apart.
#[test]
fn a_delete_whose_row_is_gone_at_the_completion_still_sends_the_properties_reply() {
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), LOCKED)],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_delete(&frame, remover, circuit_uuid(), row_uuid());

    let jobs = remove_jobs(&mut inbox);
    assert_eq!(jobs.len(), 1, "one delete admits one job: {jobs:?}");
    let job = remove_job(jobs.into_iter().next().unwrap());
    // The row is named as gone: the completion's 1931 re-read answers null and
    // 1939 never runs.
    remove_complete_for(&frame, job, second_row_uuid());

    assert!(
        stored_row(&frame, row_uuid()).is_some(),
        "the completion removed a row it was not told about"
    );
    assert!(
        offered_now(&feed).is_empty(),
        "1494 sits inside 1472's remove test, so a row already gone schedules no update for any viewer"
    );
    assert_eq!(
        properties_of(&feed),
        vec![part_uuid()],
        "1943 sits outside 1931's `if`, so the reply is owed on the null too"
    );
}

// ── The gate, the build's refusal and the two silences ──────────────────────

/// A stranger at an ordinary part: 1909's `CanEditObjectInventory` asks for
/// Modify over a group the stranger is not in and does not own, so 1910 returns
/// before 1912 reads the row. Silent, as 2108-2109 is on the move's road, and
/// the row stays — the region never learns whether it existed.
#[test]
fn a_stranger_gets_no_answer_and_the_row_stays() {
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), COPYABLE)],
        owner_uuid(),
        true,
    );
    let stranger = stranger_uuid();
    let feed = remove_viewer(&frame, stranger, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_delete(&frame, stranger, circuit_uuid(), row_uuid());

    assert!(
        remove_jobs(&mut inbox).is_empty(),
        "1910's refusal posts nothing"
    );
    assert!(
        stored_row(&frame, row_uuid()).is_some(),
        "the gate runs before 1912 and the row was never read, let alone taken"
    );
    assert!(agent_alert_texts(&feed).is_empty(), "1910 sends nothing");
    no_part_offered(&feed, remove_local(&frame));
}

/// The one message a delete can send. The part is the asker's own so 1909
/// answers, the row is found at 1912, and 1964's transfer test turns the build
/// away because the row belongs to someone else and carries no Transfer: 2063
/// returns null, 1926 logs it and 1927 sends the alert. Nothing is
/// stored, the row stays, and 1931 and 1943 are past a return, so neither the
/// removal nor the properties reply is owed.
#[test]
fn a_row_without_transfer_alerts_the_remover_and_stays() {
    let frame = remove_frame(
        vec![remove_row(
            REMOVE_ROW_A,
            "scroll",
            stranger_uuid(),
            NO_TRANSFER,
        )],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_delete(&frame, remover, circuit_uuid(), row_uuid());

    assert!(
        remove_jobs(&mut inbox).is_empty(),
        "1928's return posts nothing"
    );
    assert_eq!(
        agent_alert_texts(&feed),
        vec![crate::buy::ITEM_NO_TRANSFER.to_owned()],
        "1927 sends the message 1966 set, non-modally"
    );
    assert!(
        stored_row(&frame, row_uuid()).is_some(),
        "a refused build removes nothing"
    );
    no_part_offered(&feed, remove_local(&frame));
}

/// 1912-1914: a row no part holds. The pin returns without a word and logs
/// nothing, so this posts nothing, tells the viewer nothing and leaves the part
/// alone — the silence 1910's refusal gives, reached by a different line.
#[test]
fn a_row_no_part_holds_is_silence() {
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), LOCKED)],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_delete(&frame, remover, circuit_uuid(), second_row_uuid());

    assert!(remove_jobs(&mut inbox).is_empty());
    assert!(agent_alert_texts(&feed).is_empty());
    assert!(stored_row(&frame, row_uuid()).is_some());
    no_part_offered(&feed, remove_local(&frame));
}

/// 1901-1903: a local id the region has no part for. The pin resolves the part
/// once and returns on the null, ahead of the gate at 1909, so neither the
/// permissions read nor the row lookup runs.
#[test]
fn a_part_the_region_has_no_is_silence() {
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), LOCKED)],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    frame
        .remove_task_inventory(remover, 999_999, row_uuid(), circuit_uuid())
        .expect("the frame is running");
    wait_frames(&frame, 3);

    assert!(remove_jobs(&mut inbox).is_empty());
    assert!(agent_alert_texts(&feed).is_empty());
    assert!(stored_row(&frame, row_uuid()).is_some());
}

// ── The circuit's one queue, shared by 287 and 288 ──────────────────────────

/// A second delete arriving while the first is out is held, not admitted: the
/// row it names is still in the part until the first completion takes it out,
/// and a second job built from that row would be the pin's second handler
/// running against a row its predecessor had not yet taken (`JobEngine.cs` 75).
/// The held delete re-runs when the first completion drains the queue, against
/// its own row — still in the part, because the first delete took a different
/// one — and then posts.
#[test]
fn a_second_delete_while_the_first_is_out_is_deferred_and_then_runs() {
    let frame = remove_frame(
        vec![
            remove_row(REMOVE_ROW_A, "card", owner_uuid(), LOCKED),
            remove_row(REMOVE_ROW_B, "scroll", owner_uuid(), LOCKED),
        ],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let _feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_delete(&frame, remover, circuit_uuid(), row_uuid());
    let first = remove_jobs(&mut inbox);
    assert_eq!(first.len(), 1, "the delete in flight posts one job");

    remove_delete(&frame, remover, circuit_uuid(), second_row_uuid());
    assert!(
        remove_jobs(&mut inbox).is_empty(),
        "the second delete is held behind the first, not admitted a second job"
    );

    remove_complete(&frame, remove_job(first.into_iter().next().unwrap()));

    let rerun = remove_jobs(&mut inbox);
    assert_eq!(
        rerun.len(),
        1,
        "the drain re-ran the held delete against its own row, which the first \
         completion did not take: {rerun:?}"
    );
    let second = remove_job(rerun.into_iter().next().unwrap());
    assert_eq!(second.item_id, second_row_uuid());
    remove_complete(&frame, second);
    assert!(stored_row(&frame, second_row_uuid()).is_none());
}

/// A delete deferred behind a drag of 288, on the circuit's one queue, re-run
/// against the row as the drag's completion left it. The drag is over a
/// copyable row, so 2036 fails, the row stays in the part and the re-run admits
/// — the two handlers sharing one queue is what makes this re-run possible at
/// all, and a queue per handler would have admitted the delete straight away
/// and built a second copy of a row the drag had not taken.
#[test]
fn a_delete_deferred_behind_a_drag_runs_against_the_row_the_drag_left() {
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), COPYABLE)],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let _feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_drag(&frame, remover, circuit_uuid(), row_uuid());
    let drag = remove_jobs(&mut inbox);
    assert_eq!(drag.len(), 1, "the drag in flight posts one job");
    let drag_job = match drag.into_iter().next().unwrap() {
        crate::inventory_ops::OpJob::MoveTaskItem(job) => job,
        other => panic!("a 288 drag admits a move-task job, not {other:?}"),
    };

    remove_delete(&frame, remover, circuit_uuid(), row_uuid());
    assert!(
        remove_jobs(&mut inbox).is_empty(),
        "the delete is held behind the drag on the circuit's one queue"
    );

    // The drag's completion: 2036 fails over a copyable row, so the row stays.
    frame
        .move_task_item_done(
            drag_job.actor,
            drag_job.local_id,
            drag_job.item_id,
            drag_job.slot,
            drag_job.generation,
        )
        .expect("the frame is running");
    wait_frames(&frame, 3);
    assert!(
        stored_row(&frame, row_uuid()).is_some(),
        "2036 leaves a copyable row in the part"
    );

    let rerun = remove_jobs(&mut inbox);
    assert_eq!(
        rerun.len(),
        1,
        "the shared queue's drain re-ran the held delete against the row the drag \
         left: {rerun:?}"
    );
    let delete = remove_job(rerun.into_iter().next().unwrap());
    assert_eq!(delete.item_id, row_uuid());
    remove_complete(&frame, delete);
    assert!(
        stored_row(&frame, row_uuid()).is_none(),
        "and then 1939 took it out"
    );
}

/// The same sharing from the other side: a drag deferred behind a delete
/// re-runs when the delete's completion drains the queue, and its own row —
/// which the delete did not take — is still there, so it posts. A queue that
/// dropped the held operation instead of re-running it would post nothing here
/// and leave the row in the part.
#[test]
fn a_drag_deferred_behind_a_delete_runs_when_the_delete_lands() {
    let frame = remove_frame(
        vec![
            remove_row(REMOVE_ROW_A, "card", owner_uuid(), LOCKED),
            remove_row(REMOVE_ROW_B, "scroll", owner_uuid(), LOCKED),
        ],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let _feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    remove_delete(&frame, remover, circuit_uuid(), row_uuid());
    let delete = remove_jobs(&mut inbox);
    assert_eq!(delete.len(), 1, "the delete in flight posts one job");

    remove_drag(&frame, remover, circuit_uuid(), second_row_uuid());
    assert!(
        remove_jobs(&mut inbox).is_empty(),
        "the drag is held behind the delete on the circuit's one queue"
    );

    remove_complete(&frame, remove_job(delete.into_iter().next().unwrap()));

    let rerun = remove_jobs(&mut inbox);
    assert_eq!(
        rerun.len(),
        1,
        "the drain re-ran the held drag against its own row: {rerun:?}"
    );
    let dragged = match rerun.into_iter().next().unwrap() {
        crate::inventory_ops::OpJob::MoveTaskItem(job) => job,
        other => panic!("the re-run of a 288 is a move-task job, not {other:?}"),
    };
    assert_eq!(dragged.item_id, second_row_uuid());
    assert_eq!(dragged.folder, folder_uuid());
}

/// The bound the shared queue answers with, and the readout it leaves. The pin
/// has no queue of its own to fill — its serialization is the circuit's packet
/// buffer — so a region at the bound declines to post and reports
/// `region.task-move-queued`, the same answer a refused gate gives.
#[test]
fn a_full_task_queue_refuses_a_delete_and_reports_the_bound() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::frame::TASK_MOVE_QUEUED,
        TASK_REMOVE_ROW_QUEUED,
        "the bound moved off the number `docs/limits/region.task-move-queued.md` \
         documents"
    );
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), LOCKED)],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let _feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");
    let row = row_uuid();
    let before = crate::parcels::limit_hits(ferroan_diag::REGION_TASK_MOVE_QUEUED, "refuse");

    // The first delete is in flight: it holds the queue's one place and posts
    // the one job. No completion runs, so it stays in flight for the rest.
    remove_delete(&frame, remover, circuit_uuid(), row);

    // [`TASK_REMOVE_ROW_QUEUED`] more deletes stack behind it, each deferred in
    // arrival order, and a queue that is not yet full must not report the bound.
    for _ in 0..TASK_REMOVE_ROW_QUEUED {
        remove_delete(&frame, remover, circuit_uuid(), row);
    }
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::REGION_TASK_MOVE_QUEUED, "refuse"),
        before,
        "a queue that is not yet full must not report the bound"
    );

    // The seventeenth queued delete crosses the bound: refused in silence, and
    // the id moves by one carrying the configured and observed values its row
    // documents.
    remove_delete(&frame, remover, circuit_uuid(), row);
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::REGION_TASK_MOVE_QUEUED, "refuse"),
        before + 1,
        "the full queue did not report the bound"
    );
    let reported = format!(
        "limit {} hard refuse configured={} observed={} route=task-move-queued",
        ferroan_diag::REGION_TASK_MOVE_QUEUED,
        TASK_REMOVE_ROW_QUEUED,
        TASK_REMOVE_ROW_QUEUED + 1,
    );
    let rendered = ferroan_diag::render();
    assert!(
        rendered.contains(&reported),
        "the readout does not carry the documented bound; looking for\n{reported}\nin\n{rendered}"
    );

    // The inbox read last, and it has to: only the in-flight delete posted, the
    // [`TASK_REMOVE_ROW_QUEUED`] behind it and the refused seventeenth posted
    // nothing.
    let mut queued = 0;
    while inbox.try_recv().is_ok() {
        queued += 1;
    }
    assert_eq!(
        queued, 1,
        "only the in-flight delete posted a job; the queue holds the rest"
    );
}

// ── The circuit's closure ───────────────────────────────────────────────────

/// A delete carrying a generation that has left the seat is refused at the top
/// of the handler, ahead of the queue and ahead of the gate. The pin's handler
/// is queued on the *receiving* client's own `JobEngine` (`LLClientView.cs`
/// 8612, one engine per view at 555) and a closed circuit's engine is stopped
/// and its queue disposed (637, `JobEngine.cs` 123, 221), so its handler never
/// runs at all and there is no alert to send.
#[test]
fn a_delete_of_a_departed_generation_is_refused_before_anything_runs() {
    let frame = remove_frame(
        vec![remove_row(REMOVE_ROW_A, "card", owner_uuid(), LOCKED)],
        owner_uuid(),
        true,
    );
    let remover = owner_uuid();
    let feed = remove_viewer(&frame, remover, [132.0, 64.0, 25.0], circuit_uuid());
    let mut inbox = frame.inventory_op_inbox().expect("the inventory op inbox");

    frame
        .remove_task_inventory(remover, remove_local(&frame), row_uuid(), departed_uuid())
        .expect("the frame is running");
    wait_frames(&frame, 3);

    assert!(
        remove_jobs(&mut inbox).is_empty(),
        "the generation check runs ahead of the queue and the gate"
    );
    assert!(stored_row(&frame, row_uuid()).is_some());
    assert!(agent_alert_texts(&feed).is_empty());
    no_part_offered(&feed, remove_local(&frame));
}
