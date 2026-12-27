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
/// than the gap. 728's seat still lands, because 726's answer is not 728's.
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
        scene.objects.is_attachment(root),
        "728's seat lands whatever 726 did"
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
        vec![WornAttachment {
            point: record.point,
            item: record.item
        }],
        "1414's record travels on the job, in the model's own order"
    );
}
