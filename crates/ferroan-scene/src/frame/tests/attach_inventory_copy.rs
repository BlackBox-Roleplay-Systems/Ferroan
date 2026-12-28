// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q571g's review round on the 112's inventory leg:
//! `UpdateUserInventoryWithAttachment` (`AttachmentsModule.cs` 748–756 at
//! Pin10 `7dbaf74dd6`) over a group whose `FromItemID` is nil, which is the
//! shape the scenario's step 8 leaves — step 7's `114` drop deleted the item
//! (891–892), so 751 reads a zero and 752 takes the copy branch.
//!
//! The pin's copy is synchronous, so 1205's `grp.FromItemID = newItem.ID` and
//! 1414's appearance record name one id before 755 writes the row. Ferroan's
//! copy rides the region's take worker (D6) and `TakeJob` carries no reply
//! channel, so the frame draws the id `CreateItemForObject` would have drawn
//! (`InventoryAccessModule.cs` 881, `ID = UUID.Random()`) and hands it to the
//! job. The cases below read the three ends of that one id — the appearance
//! record, the group's metadata and the job on the queue — plus 751's other
//! arm, where an id the group already carries needs no copy, and the one
//! refusal Ferroan has and the pin does not: a job that did not ride.
//!
//! The fixture is Q571c's, imported from `frame/tests/attach.rs` the way
//! Q478's `attach_gates` imports it: one wearer, one module install, one door.
//! The queue is the scene's own — `object_scene_with` holds the receiver in
//! `_take_hold`, so a job that rides stays there for a case to read, and a case
//! that drops the receiver closes the channel and refuses the send.
//!
//! The foot of the file is this row's second FIX, the same drawn id read from
//! the other end: a `114` drop that asks for the item's deletion while its copy
//! still rides. The pin's copy inserts before it publishes
//! (`InventoryAccessModule.cs` 631 then `AttachmentsModule.cs` 1205 at Pin10
//! `7dbaf74dd6`) and the drop deletes at 891, so the two never cross; Ferroan's
//! copy rides the take worker and the two queues drain independently
//! (`crates/ferroan-region/src/startup.rs`), so the frame holds that delete and
//! the worker's own reply posts it.

use super::attach::{attach_group, attach_post, attach_scene, root_of_uuid, wearer, worn_item};
use super::*;
use crate::frame::scene_detach::AttachmentRecord;

/// This row's own admitted group, beside Q571c's: the same two-prim box the
/// wearer owns, under a uuid no other case in the folder admits.
const COPY_TAIL: u128 = 0x1111_1111_2222_4333_8444_5555_5555_5561;

/// Q571c's box under `from_item`, carrying the three masks `rez::build` gives a
/// rezzed part. The fixture beside it leaves every mask at zero, which no
/// rezzed object carries, and 1198's copy runs Ferroan's `DeRezObjects`
/// admission rather than the pin's ungated `CopyToInventory`: `can_take`'s
/// `TakeCopy` arm reads `EffectiveOwnerPerms` and needs `PERM_COPY` in
/// `object_permissions.rs`. A blank
/// part would therefore refuse the copy and witness the refusal, which is the
/// case at the foot of this file, and not the row.
fn copy_group(from_item: Uuid) -> crate::ObjectGroup {
    use ferroan_types::{PERM_ALL_AND_EXPORT, PERM_MOVE, PERM_TRANSFER};
    let mut group = attach_group(COPY_TAIL, from_item);
    for part in &mut group.parts {
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
    }
    group
}

/// The scene every case drives: one admitted group carrying `from_item`, the
/// wearer seated on land they hold and the module installed.
fn copy_scene(
    from_item: Uuid,
) -> (
    Scene,
    Arc<ViewerFeed>,
    tokio::sync::mpsc::Receiver<AppearanceSave>,
) {
    attach_scene(vec![copy_group(from_item)])
}

/// The record the wear wrote, read by its point rather than by an id the case
/// cannot know before the call: 752's branch draws one and 751's arm carries
/// the group's own.
fn written_record(scene: &Scene) -> AttachmentRecord {
    let records = scene.presences[&wearer()]
        .appearance_attachments
        .get_attachments();
    assert_eq!(records.len(), 1, "755 writes one record and one only");
    records[0]
}

/// 752–753 and 755: a group with no item id gets the copy **and** the row. The
/// row is what the review found missing — the branch used to return once the job
/// was dispatched, so the second arrival rezzed nothing and the scenario's step
/// 8 left the avatar wearing an object its inventory had no record of.
#[test]
fn a_wear_with_no_item_id_writes_the_appearance_record() {
    let (mut scene, _feed, save_rx) = copy_scene(Uuid::nil());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));
    assert!(
        scene.objects.group_meta(root).0.is_nil(),
        "751 reads a zero before the call"
    );

    attach_post(&mut scene, wearer(), root, 1);

    let record = written_record(&scene);
    assert_eq!(record.point, 1, "the point the chain resolved");
    assert!(
        !record.item.is_nil(),
        "1414 names the item the copy made, and 1397–1401 refuses a zero"
    );
    assert!(record.asset.is_nil(), "the scene holds no inventory rows");
    let _ = save_rx;
    assert!(
        scene
            .appearance
            .get(&wearer())
            .is_some_and(|timing| timing.save.is_some()),
        "1415–1421 arms the save behind the changed answer"
    );
}

/// 1205: the group takes the id the record names. The pin's 743 reads
/// `group.FromItemID` two lines after 726 wrote it, and every later store of
/// the group reads the same field, so the two ends name one id or neither does.
#[test]
fn the_group_takes_the_id_the_record_names() {
    let (mut scene, _feed, _save) = copy_scene(Uuid::nil());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));

    attach_post(&mut scene, wearer(), root, 1);

    assert_eq!(
        scene.objects.group_meta(root).0,
        written_record(&scene).item,
        "1205 and 1414 name one id, as they do on the pin"
    );
}

/// The frame drew that id and the job carries it, so the worker stores the item
/// under the id the record and the group already name. A job that drew its own
/// would store an item nothing points at, which is the gap this round closed
/// from the other end.
#[test]
fn the_copy_job_carries_the_id_the_record_names() {
    let (mut scene, _feed, _save) = copy_scene(Uuid::nil());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));
    attach_post(&mut scene, wearer(), root, 1);
    let item = written_record(&scene).item;

    let job = scene
        ._take_hold
        .as_mut()
        .and_then(|hold| hold.try_recv().ok())
        .expect("the copy job rode");
    assert_eq!(job.action, crate::take::DerezAction::TakeCopy, "1199");
    assert!(
        job.destination.is_nil(),
        "1200's folder, which the take worker overrides with Objects itself"
    );
    assert_eq!(job.groups.len(), 1, "one root is named");
    assert_eq!(
        job.copy_item,
        Some((root, item)),
        "the id travels with the root it was drawn for"
    );
}

/// 751's other arm: a group that already carries an item id needs no copy, and
/// the row names that id. This is the shape the scenario's steps 3 and 5 leave,
/// and a frame that copied unconditionally would store a second item and
/// renumber the row away from the one the viewer holds.
#[test]
fn a_wear_on_a_group_that_carries_an_item_id_writes_no_copy() {
    let (mut scene, _feed, _save) = copy_scene(worn_item());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));

    attach_post(&mut scene, wearer(), root, 1);

    let rode = scene
        ._take_hold
        .as_mut()
        .map(|hold| hold.try_recv().is_ok())
        .unwrap_or(false);
    assert!(!rode, "751's read stands and 752's copy does not run");
    let record = written_record(&scene);
    assert_eq!(record.point, 1);
    assert_eq!(record.item, worn_item(), "751's own id, not a new one");
    assert_eq!(
        scene.objects.group_meta(root).0,
        worn_item(),
        "1205 does not run, so the group keeps what it carried"
    );
}

/// A copy that did not ride writes neither end. The pin's copy has no failure
/// its caller can test — 1202 indexes `[0]` of what `CopyToInventory` returned
/// — so this is Ferroan's own: a closed queue leaves no item under any id, and
/// pointing 1205 and 1414 at an item the inventory does not hold would be worse
/// than the gap. 728's seat is refused on that answer instead (Q571g FIX 2), so the group stays on the ground unworn rather than worn with no item id.
#[test]
fn a_copy_that_did_not_ride_writes_neither_the_record_nor_the_group() {
    let (mut scene, _feed, _save) = copy_scene(Uuid::nil());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));
    // The scene's own receiver, dropped: the queue closes and the send fails.
    scene._take_hold = None;

    attach_post(&mut scene, wearer(), root, 1);

    assert!(
        scene.presences[&wearer()]
            .appearance_attachments
            .get_attachments()
            .is_empty(),
        "1414 is not reached with no item to name"
    );
    assert!(
        scene.objects.group_meta(root).0.is_nil(),
        "1205 is not reached either"
    );
    assert!(
        !scene.objects.is_attachment(root),
        "Q571g FIX 2: the wear is refused when the copy cannot be admitted, so the group stays on the ground unworn rather than worn with no item id"
    );
}

/// The save the wear arms carries the presence's own worn row, which is the
/// half of Q571g's first FIX that the frame owes. `SaveAppearance` hands the
/// avatar service the presence's whole appearance
/// (`AvatarFactoryModule.cs` 923 at Pin10 `7dbaf74dd6`), and the service's
/// write deletes every row the written appearance does not carry
/// (`AvatarService.cs` 92), so a job that carried only the look would take the
/// new row off again at the next save and the second arrival would rezz nothing.
/// The rows are the model's, read when the save fires and not when it is
/// queued: `1414`'s record and `1205`'s id name one item, and that is the row
/// the job carries.
#[test]
fn the_save_job_carries_the_presence_s_worn_row() {
    let (mut scene, _feed, mut save_rx) = copy_scene(Uuid::nil());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));
    attach_post(&mut scene, wearer(), root, 1);
    let record = written_record(&scene);

    // 861's deadline, driven the way `detach.rs`'s drop case drives it, so the
    // job comes off the timer and not off a direct call.
    scene.appearance_due(Instant::now() + APPEARANCE_SAVE_DELAY + Duration::from_secs(1));
    let job = save_rx.try_recv().expect("the row write");
    assert_eq!(job.agent, wearer());
    assert_eq!(
        job.attachments,
        Some(vec![WornAttachment {
            point: record.point,
            item: record.item
        }]),
        "1414's record travels on the job, in the model's own order"
    );
}

/// The scene with the delete queue's receiver beside the copy job's, so a case
/// can read what the 114's detach posted. The queue is Q571d's and the drop
/// path is Q571d's; this row needs it to witness that a delete asked for while
/// its own item's copy still rides is held and not posted.
fn copy_scene_with_delete(
    from_item: Uuid,
) -> (
    Scene,
    Arc<ViewerFeed>,
    tokio::sync::mpsc::Receiver<AppearanceSave>,
    tokio::sync::mpsc::Receiver<ItemDelete>,
) {
    let (mut scene, feed, save_rx) = copy_scene(from_item);
    let (delete_tx, delete_rx) = item_delete_channel();
    scene.delete_tx = Some(delete_tx);
    (scene, feed, save_rx, delete_rx)
}

/// The copy worker's reply, which `crates/ferroan-region/src/take_drive.rs`
/// posts at 321 behind the insert at 290. The hold reads one field of it, the
/// item id; the rest is the shape the frame's `deliver_create_update` seats, in
/// the form `the_create_update_reply_reaches_the_resolved_recipient` builds.
fn copy_reply(item: Uuid) -> crate::CreateUpdateItem {
    crate::CreateUpdateItem {
        item_id: item,
        asset_id: Uuid::nil(),
        folder: Uuid::nil(),
        creator_id: wearer(),
        owner_id: wearer(),
        group_id: Uuid::nil(),
        group_owned: false,
        base_mask: 0x8e00f,
        owner_mask: 0x8e00f,
        group_mask: 0,
        everyone_mask: 0,
        next_owner_mask: 0x80000,
        asset_type: 6,
        inv_type: 6,
        flags: 0,
        sale_type: 0,
        sale_price: 0,
        name: "Box".to_owned(),
        description: String::new(),
        creation_date: 1_700_000_000,
    }
}

/// The reply driven through the frame's own dispatch and not through the method
/// the handler reaches, because the wiring is half of this fix: the worker
/// posts, the frame thread answers, and the delete the worker's insert unblocked
/// is the one that goes out.
fn answer_copy_insert(scene: &mut Scene, item: Uuid) {
    assert!(answer(
        Request::InventoryCreateUpdate {
            deleter: wearer(),
            item: copy_reply(item),
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
}

/// A drop that arrives while the copy still rides does not reach the service
/// ahead of its own item (Q571g's second FIX).
///
/// The pin's copy is synchronous and inserts the inventory item
/// (`InventoryAccessModule.cs` 631 at Pin10 `7dbaf74dd6`) before 1205 publishes
/// the id, so 891's `DeleteItems` always finds its own row. Ferroan's copy rides
/// the region's take worker (D6) and the two queues have independent consumers
/// (`crates/ferroan-region/src/startup.rs`), so a delete posted inside that
/// window could reach `InventoryService.DeleteItems` before `AddInventoryItem`
/// and leave the later insert an extra inventory item beside the object on the
/// ground.
#[test]
fn a_drop_while_the_copy_rides_is_held_until_the_insert_is_reported() {
    let (mut scene, _feed, _save, mut delete_rx) = copy_scene_with_delete(Uuid::nil());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));
    attach_post(&mut scene, wearer(), root, 1);
    let item = written_record(&scene).item;
    assert_eq!(
        scene.attachment_copy_deletes.get(&item),
        Some(&None),
        "the admitted copy is on the registry before its id can be dropped"
    );

    // 114, the way `detach.rs`'s drop case drives it.
    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: root,
        },
        &mut scene,
    );

    assert!(
        delete_rx.try_recv().is_err(),
        "891 is not posted: the item does not exist at the service yet"
    );
    assert_eq!(
        scene.attachment_copy_deletes.get(&item),
        Some(&Some(wearer())),
        "the delete waits on the agent whose viewer asked for it"
    );
    assert!(
        !scene.objects.is_attachment(root),
        "the detach itself completed: the object is on the ground"
    );
    assert!(
        scene.presences[&wearer()]
            .appearance_attachments
            .get_attachments()
            .is_empty(),
        "1414's record left with the detach, as the pin's 858–861 does"
    );

    answer_copy_insert(&mut scene, item);

    let job = delete_rx
        .try_recv()
        .expect("891 is posted once the insert is reported");
    assert_eq!(job.agent, wearer());
    assert_eq!(job.items, vec![item], "the one item the detach named");
    assert!(
        scene.attachment_copy_deletes.is_empty(),
        "the entry leaves with the delete it held"
    );
}

/// The other order: the insert is reported before the viewer drops, so 891 is
/// posted at once and no entry is left to hold it. A frame that held every
/// delete until some later reply would pass the case above and fail this one;
/// the pin's own order — insert, then publish, then delete — is what makes the
/// first case's wait the recovery of an ordering and not a delay of one.
#[test]
fn a_drop_after_the_insert_is_reported_posts_at_once() {
    let (mut scene, _feed, _save, mut delete_rx) = copy_scene_with_delete(Uuid::nil());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));
    attach_post(&mut scene, wearer(), root, 1);
    let item = written_record(&scene).item;

    answer_copy_insert(&mut scene, item);
    assert!(
        scene.attachment_copy_deletes.is_empty(),
        "the entry leaves with nothing held"
    );

    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: root,
        },
        &mut scene,
    );
    let job = delete_rx
        .try_recv()
        .expect("891 posts with no copy left riding");
    assert_eq!(job.items, vec![item]);
}

/// The registry's own bound, and the refusal it makes at it: with the registry
/// full a real wear's copy is **refused** rather than admitted unordered, its
/// delete is never asked for, and the report names the agent whose copy was
/// refused. An admitted copy with no entry is a copy whose drop can post its
/// delete ahead of its own insert, which is the race the hold exists to close,
/// and the pin has no such window at any depth because its copy is synchronous
/// (`InventoryAccessModule.cs` 631 before `AttachmentsModule.cs` 1205, both at
/// Pin10 `7dbaf74dd6`). So past the bound this side refuses the copy the way a
/// full take queue refuses and the object stays where it is; Q571g FIX 2 adds the
/// wear to that refusal, so the group stays on the ground unworn rather than worn
/// with no item id — the trade
/// [docs/limits/region.attachment-copy-deletes.md](../../../../../docs/limits/region.attachment-copy-deletes.md)
/// records, and the one `region.take-jobs` makes on the queue beside it.
///
/// The 64 entries are recorded through the door the admit path uses and not
/// through 64 wears: one agent's wear list is capped at 38 by `region.attachments`,
/// so reaching the bound through real wears needs two avatars seated and wearing
/// at once, a fixture this row does not build. The wear below is real, and it
/// runs against a full registry, which is the part a viewer sees.
#[test]
fn a_full_registry_refuses_the_next_copy_and_reports_it() {
    let (mut scene, _feed, _save, mut delete_rx) = copy_scene_with_delete(Uuid::nil());
    let bound = crate::item_delete::ATTACHMENT_COPY_DELETES;
    for index in 0..bound {
        assert!(
            scene.record_attachment_copy(
                wearer(),
                Uuid::from_u128(0x2222_0000_0000_4000_8000_0000_0000_0000 | index as u128),
            ),
            "the registry takes every entry up to the bound"
        );
    }
    assert_eq!(scene.attachment_copy_deletes.len(), bound);

    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));
    let before = attachment_copy_hits();
    attach_post(&mut scene, wearer(), root, 1);
    assert_eq!(
        attachment_copy_hits(),
        before + 1,
        "the refused copy reports once through ferroan-diag"
    );
    assert_eq!(
        scene.attachment_copy_deletes.len(),
        bound,
        "and nothing is recorded past the bound"
    );
    let rode = scene
        ._take_hold
        .as_mut()
        .map(|hold| hold.try_recv().is_ok())
        .unwrap_or(false);
    assert!(!rode, "the copy did not ride: unordered, it is no copy");
    assert!(
        scene.presences[&wearer()]
            .appearance_attachments
            .get_attachments()
            .is_empty(),
        "1414 is not reached with no item to name"
    );
    assert!(
        scene.objects.group_meta(root).0.is_nil(),
        "1205 is not reached either"
    );
    assert!(
        !scene.objects.is_attachment(root),
        "Q571g FIX 2: the wear is refused when the copy cannot be admitted, so the group stays on the ground unworn rather than worn with no item id"
    );
    assert!(
        delete_rx.try_recv().is_err(),
        "and no delete was posted for an item never drawn"
    );
}

/// A reservation whose copy never rode leaves no entry behind. Both send-failure
/// arms of `enqueue_derez_copies` reserve the hold before the send, so without
/// the withdrawal an entry would stand for an insert that is not coming: it
/// would hold a later drop's delete forever and count against the bound forever.
/// The closed queue is the arm this case can drive; the full one is the same
/// withdrawal on the same `drawn`.
#[test]
fn a_copy_whose_send_failed_leaves_no_hold_behind() {
    let (mut scene, _feed, _save, _delete_rx) = copy_scene_with_delete(Uuid::nil());
    let root = root_of_uuid(&scene, Uuid::from_u128(COPY_TAIL));
    scene._take_hold = None;

    attach_post(&mut scene, wearer(), root, 1);

    assert!(
        scene.attachment_copy_deletes.is_empty(),
        "the entry went back with the job that never rode"
    );
}

/// This limit's counter out of `ferroan_diag::metrics()`. The counter
/// increments on every hit, including the ones the 60-second rate limit
/// suppresses a line for, so it is the witness that does not depend on this test
/// being the first to report the id in the process — the reading
/// `detach.rs`'s `item_delete_drop_hits` takes for the queue beside it.
fn attachment_copy_hits() -> u64 {
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| {
            line.strip_prefix(
                "ferroan_limit_hits_total{limit=\"region.attachment-copy-deletes\",action=\"refuse\"} ",
            )
            .and_then(|count| count.trim().parse().ok())
        })
        .unwrap_or(0)
}
