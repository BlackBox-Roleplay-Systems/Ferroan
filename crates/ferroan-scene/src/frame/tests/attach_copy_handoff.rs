// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q512 — the wear's copy hand-off: the two halves the review of this item
//! found in it.
//!
//! **A refused copy publishes no item id.** The pin takes the id out of the item
//! `CopyToInventory` returned and writes it to `FromItemID`
//! (`AttachmentsModule.cs` 1198–1205 at Pin10 `7dbaf74dd6`), so a copy that
//! never ran leaves the zero the group arrived with and 844–846 then refuses
//! the drop of it as a temporary attachment's. Ferroan's copy rides to the
//! region's copy worker and can be refused on the way — a full take queue, a
//! closed one, a group the rights guard denies — so `scene_attachments.rs`
//! writes the id only once a job rode.
//!
//! **A ground drop during the copy waits for its reply.** The pin's wear copy
//! is synchronous, so its 891 `DeleteItems` always runs after the 1205 add;
//! Ferroan's copy and its delete ride to two workers that can cross, and a
//! delete that finished first left the wearer holding the inventory copy and
//! the object on the ground. `scene_detach.rs` holds 891–892 until
//! `Request::InventoryCreateUpdate` answers for the item, and
//! `scene_attachments.rs` holds the entry until the worker says a job that named
//! an item made none.
//!
//! Every case below builds a `Scene` by hand and runs the frame's own dispatch
//! over it, as `attach.rs` (Q571c) and `detach.rs` (Q571d) do, so the copy's
//! reply is a request the test answers itself and the take queue is the hold
//! channel `object_scene` leaves in place. The end-to-end shape the review asks
//! for — the copy delayed at the asset store, and the inventory service seeing
//! the add before the delete — is
//! `the_delayed_attachment_copy_leaves_the_add_before_the_delete` in
//! `crates/ferroan-region/src/take_drive.rs`.

use super::*;
use crate::terse::ViewerFeed;

use super::attach::{attach_post, attach_scene, copyable_group, root_of_uuid, wearer};

/// A group's uuid from its index, in the range `attach.rs`'s fixtures do not
/// use: the allocator's order is the scene's own and a case that guessed it
/// would be reading the allocator and not the hand-off.
fn uuid_of(index: u128) -> Uuid {
    Uuid::from_u128(0x3111_1111_2222_4333_8444_5555_5555_0000 + index * 4)
}

/// The two packets this hand-off writes, in the order they went out: the copy's
/// reply (`CopyBundleToInventory` 623–640) and the held delete's removal (892).
#[derive(Debug, PartialEq, Eq)]
enum Handoff {
    Copy(Uuid),
    Remove(Uuid),
}

/// Those two out of one feed's queue order and nothing else: the drop schedules
/// object updates of its own and so does the wear, and neither is what this
/// file reads.
fn handoff_of(feed: &ViewerFeed) -> Vec<Handoff> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::CreateUpdate(update) => {
                Some(Handoff::Copy(update.inventory_data[0].item_id))
            }
            AvatarPacket::RemoveInventoryItem(message) => {
                Some(Handoff::Remove(message.inventory_data[0].item_id))
            }
            _ => None,
        })
        .collect()
}

/// The reply the region's copy worker posts once the item is in the wearer's
/// inventory, built as that worker builds it: the deleter is the wearer, so
/// 623–640's recipient is too and the packet rides their own feed.
fn copy_reply(item: Uuid, owner: Uuid) -> crate::CreateUpdateItem {
    crate::CreateUpdateItem {
        item_id: item,
        asset_id: Uuid::from_u128(0x200),
        folder: Uuid::from_u128(0x300),
        creator_id: owner,
        owner_id: owner,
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
        name: "box".to_owned(),
        description: String::new(),
        creation_date: 1_700_000_000,
    }
}

/// The frame's own dispatch answering the worker's reply, the way it answers
/// every other request a test drives.
fn deliver(scene: &mut Scene, request: Request) {
    assert!(answer(request, scene, None, &[], 0, no_physics(), None));
}

// --- FIX 1: publication follows the copy's answer ----------------------------

/// 1205's write follows the copy, and the two arms below differ in nothing but
/// the room in the take queue.
///
/// The admitted arm is the pair the pin runs on every scripted wear: the job
/// carries the id the wear named, 1205 writes that same id into the group, and
/// 755's show writes the appearance row behind it. The refused arm is the queue
/// the review named — sixteen take-copies of a second copyable group fill it,
/// and a take-copy leaves the prim so the same filler rides again, exactly as
/// `a_full_take_queue_refuses_before_any_kill` fills it on a running frame —
/// and the wear's own copy then refuses at the reservation. What the pin owes
/// for that refusal is the zero the group arrived with: no id for 842 to read,
/// so 844–846 refuses the drop of it, and no row for 1414 to write.
#[test]
fn a_copy_the_queue_refused_publishes_no_id_and_one_it_admitted_publishes_its_own() {
    // The full-queue arm drives one `region.take-jobs` refusal of its own, and
    // every case in this crate that reads that counter — the take bound's four
    // in `frame.rs`, two of them at an exact count — takes the same guard, so
    // this one holds it too rather than leave them to read a delta its refusal
    // landed inside.
    let _limits = crate::parcels::limits_lock();
    for (room, expects_id) in [(false, false), (true, true)] {
        let label = if room {
            "a queue with room"
        } else {
            "a full queue"
        };
        let filler = uuid_of(0x3f);
        let asked = uuid_of(0xa2);
        let (mut scene, feed, _save) = attach_scene(vec![
            copyable_group(filler.as_u128(), Uuid::nil()),
            copyable_group(asked.as_u128(), Uuid::nil()),
        ]);
        let filler_local = root_of_uuid(&scene, filler);
        let asked_local = root_of_uuid(&scene, asked);
        let _ = feed.take_avatar_packets(usize::MAX);

        if !room {
            for _ in 0..TAKE_JOBS {
                apply(
                    Inbound::DeRezTake {
                        agent: wearer(),
                        take_copy: true,
                        destination_id: Uuid::nil(),
                        local_ids: vec![filler_local],
                    },
                    &mut scene,
                );
            }
            assert_eq!(
                scene
                    .take_waiting
                    .load(std::sync::atomic::Ordering::Acquire),
                TAKE_JOBS,
                "the sixteen reservations hold the queue, {label}"
            );
        }

        attach_post(&mut scene, wearer(), asked_local, 1);

        // 728's seat runs on the arm whose copy rode and not on the arm whose
        // copy was refused: the pin throws at 752–753 when the copy made no item,
        // and the throw is past the seat as well as past 730–743, so the group is
        // left on the ground unworn rather than worn with the zero it arrived
        // with (Q571g).
        assert_eq!(
            scene.objects.is_attachment(asked_local),
            expects_id,
            "the wear seats only on the arm whose copy was admitted, {label}"
        );

        let jobs: Vec<crate::take::TakeJob> = {
            let hold = scene._take_hold.as_mut().expect("the hold channel");
            let mut jobs = Vec::new();
            while let Ok(job) = hold.try_recv() {
                jobs.push(job);
            }
            jobs
        };
        let named: Vec<Uuid> = jobs.iter().filter_map(|job| job.named_item).collect();
        assert_eq!(
            named.len(),
            usize::from(expects_id),
            "the wear added no job a refused queue would not carry, {label}"
        );

        let published = scene.objects.group_meta(asked_local).0;
        let rows = scene.presences[&wearer()]
            .appearance_attachments
            .get_attachments();
        if expects_id {
            assert_eq!(published, named[0], "1205 writes the id the copy named");
            assert_eq!(
                rows.iter().map(|row| row.item).collect::<Vec<_>>(),
                vec![named[0]],
                "755's show wrote the row for it and nothing else"
            );
            assert!(
                scene.attach_copy_waits.contains_key(&named[0]),
                "the hold is armed for the id the reply will answer"
            );
        } else {
            assert!(
                published.is_nil(),
                "1205 has no item to take an id from, so the group keeps the zero it \
                 arrived with, {label}"
            );
            assert!(
                rows.is_empty(),
                "755 ran for no id, so no row was written and the appearance model is \
                 the one the presence arrived with, {label}"
            );
            assert!(
                scene.attach_copy_waits.is_empty(),
                "the refusal freed the hold, so nothing waits on a reply that cannot \
                 come, {label}"
            );
        }
    }
}

/// The hold's own bound, which is the leak guard the hand-off needs: an entry
/// leaves on the copy's reply or on the worker's notice that the job made no
/// item, and a wear that arrives while [`ATTACH_COPY_WAITS`] are already
/// unanswered admits no copy rather than grow the map without end.
///
/// Each wear's reservation is freed by hand, which is what the copy worker's
/// inbox does when it takes the job (`TakeSlot::keep`'s comment) and is the one
/// piece of the worker these cases stand in for. That is the point: without the
/// hand frees the take queue would fill at sixteen and the case would be reading
/// `region.take-jobs` again instead of the hold's bound.
#[test]
fn a_hold_past_the_bound_admits_no_copy_and_reports() {
    let _limits = crate::parcels::limits_lock();
    let hold_before = crate::parcels::limit_hits(ferroan_diag::REGION_ATTACH_COPY_WAITS, "refuse");
    // One group per wear plus one past the bound, each worn at its own point so
    // 720's wear-replace lift never touches an earlier group's published id.
    let mut groups = Vec::with_capacity(ATTACH_COPY_WAITS + 1);
    for index in 0..=ATTACH_COPY_WAITS as u128 {
        groups.push(copyable_group(uuid_of(index).as_u128(), Uuid::nil()));
    }
    let (mut scene, _feed, _save) = attach_scene(groups);

    for index in 0..ATTACH_COPY_WAITS as u128 {
        let local = root_of_uuid(&scene, uuid_of(index));
        attach_post(
            &mut scene,
            wearer(),
            local,
            u8::try_from(index + 1).expect("a point inside the chain's range"),
        );
        assert!(
            scene
                ._take_hold
                .as_mut()
                .expect("the hold channel")
                .try_recv()
                .is_ok(),
            "wear {index} posted its copy"
        );
        scene
            .take_waiting
            .fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
    assert_eq!(
        scene.attach_copy_waits.len(),
        ATTACH_COPY_WAITS,
        "the bound's worth of holds is armed"
    );

    // One more wear, at a point past every one above so 720's lift leaves the
    // seventeen alone, arrives with the map full.
    let local = root_of_uuid(&scene, uuid_of(ATTACH_COPY_WAITS as u128));
    let room = scene
        .take_waiting
        .load(std::sync::atomic::Ordering::Acquire);
    attach_post(
        &mut scene,
        wearer(),
        local,
        u8::try_from(ATTACH_COPY_WAITS + 1).expect("a point inside the chain's range"),
    );
    assert!(
        crate::parcels::limit_hits(ferroan_diag::REGION_ATTACH_COPY_WAITS, "refuse") > hold_before,
        "the refusal reports the hold's bound"
    );
    assert_eq!(
        room, 0,
        "and the take queue had room, so the refusal is the hold's and not the queue's"
    );
    assert!(
        scene.objects.group_meta(local).0.is_nil(),
        "no job rode, so no id was published"
    );
    assert!(
        !scene.objects.is_attachment(local),
        "the wear is refused, so 728's seat does not run: a group worn with the nil \
         item id this refusal leaves would be read as temporary by 930–932 and \
         removed on the next detach (Q571g)"
    );
    assert_eq!(
        scene.attach_copy_waits.len(),
        ATTACH_COPY_WAITS,
        "the refusal added no entry of its own"
    );
}

/// Q571g's review: a refused copy must not leave a **worn** group behind with the
/// nil item id it arrived with, because 113 reads that nil as temporary and
/// removes the group.
///
/// 930–932 inside `DetachSingleAttachmentToInv` (916) is the pin's own
/// "If this didn't come from inventory, it also shouldn't go there on detach.
/// It's likely a temp attachment.", and `src/frame/scene_attachment_save.rs`
/// 432–464 ports it: the nil branch lifts the presence's list, kills the group
/// and removes it from the scene. So a wear whose copy was refused and which was
/// seated anyway hands 113 a group the resident cannot get back — the copy the
/// wear needed is the one that was refused, and the object that would have been
/// rezzed on the ground by the non-nil branch is deleted instead.
///
/// The pin does not seat it: 725–726 runs `UpdateUserInventoryWithAttachment`,
/// whose 752–753 takes the id out of `AddSceneObjectAsNewAttachmentInInv`'s
/// return, and a copy that made no item throws there — `null` dereferenced at
/// 1191–1192 or `[0]` of an empty list at 1201 — so 728's `AttachToAgent` never
/// runs and the group stays on the ground unworn. This case drives the queue's
/// refusal through the same door and then 113 on it, and requires the group to
/// survive.
#[test]
fn a_refused_copy_leaves_the_group_on_the_ground_so_113_removes_nothing() {
    let _limits = crate::parcels::limits_lock();
    let filler = uuid_of(0x51);
    let asked = uuid_of(0x52);
    let (mut scene, feed, _save) = attach_scene(vec![
        copyable_group(filler.as_u128(), Uuid::nil()),
        copyable_group(asked.as_u128(), Uuid::nil()),
    ]);
    let filler_local = root_of_uuid(&scene, filler);
    let asked_local = root_of_uuid(&scene, asked);
    let _ = feed.take_avatar_packets(usize::MAX);

    for _ in 0..TAKE_JOBS {
        apply(
            Inbound::DeRezTake {
                agent: wearer(),
                take_copy: true,
                destination_id: Uuid::nil(),
                local_ids: vec![filler_local],
            },
            &mut scene,
        );
    }
    assert_eq!(
        scene
            .take_waiting
            .load(std::sync::atomic::Ordering::Acquire),
        TAKE_JOBS,
        "the sixteen reservations hold the queue"
    );

    attach_post(&mut scene, wearer(), asked_local, 1);
    let _ = feed.take_avatar_packets(usize::MAX);

    // 113 on the group the refused copy left behind.
    apply(
        Inbound::ObjectDetach {
            agent: wearer(),
            local_id: asked_local,
        },
        &mut scene,
    );

    assert!(
        scene.objects.group_parts(asked_local).is_some(),
        "the group the resident owns is still in the scene: a wear whose copy was \
         refused never wore, so 918's holds is false and 113 returns without \
         touching it"
    );
    assert!(
        !scene.objects.is_attachment(asked_local),
        "and it is not worn, which is the state the pin's throw at 753 leaves it in"
    );
}

// --- FIX 2: the drop waits for the reply -------------------------------------

/// 891–892 wait for the copy's answer, and the answer releases both in the
/// pin's order.
///
/// The drop is the one 842 admits: the wear published the id, so the nil guard
/// at 844–846 does not fire and the group leaves the wearer while the copy is
/// still with the region's worker. Nothing goes out for it — no delete job and
/// no viewer packet — and the hold remembers the drop asked. The reply then
/// posts 891's delete and 892's packet, 623–640's packet first because the pin
/// sends it inside the wear's own copy, before any drop can run.
///
/// Without the hold the delete would ride the region's delete worker while the
/// copy still held the asset, and the add could land after it: the wearer left
/// holding the inventory copy and the object on the ground, which is the
/// duplicate the review found. The end-to-end shape of that, against a real
/// inventory service and a delayed asset store, is in `ferroan-region`.
#[test]
fn a_ground_drop_during_the_copy_waits_for_the_reply_then_deletes() {
    let uuid = uuid_of(0xb3);
    let (mut scene, feed, _save) = attach_scene(vec![copyable_group(uuid.as_u128(), Uuid::nil())]);
    let (delete_tx, mut delete_rx) = item_delete_channel();
    scene.delete_tx = Some(delete_tx);
    let local = root_of_uuid(&scene, uuid);
    let _ = feed.take_avatar_packets(usize::MAX);

    attach_post(&mut scene, wearer(), local, 1);
    let named = scene
        ._take_hold
        .as_mut()
        .expect("the hold channel")
        .try_recv()
        .expect("the wear's copy rode")
        .named_item
        .expect("the wear named its item");
    assert_eq!(
        scene.objects.group_meta(local).0,
        named,
        "1205 published the id the job named"
    );
    assert!(
        scene.attach_copy_waits.contains_key(&named),
        "the hold is armed for it"
    );
    let _ = feed.take_avatar_packets(usize::MAX);

    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: local,
        },
        &mut scene,
    );
    assert!(
        !scene.objects.is_attachment(local),
        "865 lifted the group, so the drop ran and 842 read an id"
    );
    assert!(
        delete_rx.try_recv().is_err(),
        "891's delete waits for the copy's reply"
    );
    assert!(
        handoff_of(&feed).is_empty(),
        "892's packet waits behind it, as the pin's two calls are ordered"
    );
    assert!(
        scene.attach_copy_waits[&named].drop_asked,
        "the hold remembers the drop asked, so the reply posts and does not drop it"
    );

    deliver(
        &mut scene,
        Request::InventoryCreateUpdate {
            to: CreateUpdateTo::Resolved { deleter: wearer() },
            item: copy_reply(named, wearer()),
        },
    );

    let job = delete_rx.try_recv().expect("the reply released 891");
    assert_eq!(job.agent, wearer(), "891 deletes the wearer's own row");
    assert_eq!(job.items, vec![named], "the one item 842 read");
    assert_eq!(
        handoff_of(&feed),
        vec![Handoff::Copy(named), Handoff::Remove(named)],
        "623–640's reply goes out first and 892 behind it"
    );
    assert!(
        scene.attach_copy_waits.is_empty(),
        "the entry left with the answer, so a second drop of the id finds no hold"
    );
}

/// A copy the worker says made no item releases the hold without posting the
/// delete, because 891 deletes the row 1205 named and with no item there is no
/// row. This is the leak the notice exists for: such a job never replies, so an
/// entry keyed by its id would stay armed for the life of the scene.
#[test]
fn a_copy_that_made_no_item_releases_the_hold_and_posts_no_delete() {
    let uuid = uuid_of(0xc4);
    let (mut scene, feed, _save) = attach_scene(vec![copyable_group(uuid.as_u128(), Uuid::nil())]);
    let (delete_tx, mut delete_rx) = item_delete_channel();
    scene.delete_tx = Some(delete_tx);
    let local = root_of_uuid(&scene, uuid);
    let _ = feed.take_avatar_packets(usize::MAX);

    attach_post(&mut scene, wearer(), local, 1);
    let named = scene
        ._take_hold
        .as_mut()
        .expect("the hold channel")
        .try_recv()
        .expect("the wear's copy rode")
        .named_item
        .expect("the wear named its item");
    let _ = feed.take_avatar_packets(usize::MAX);
    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: local,
        },
        &mut scene,
    );
    assert!(
        scene.attach_copy_waits.contains_key(&named),
        "the drop is held behind the copy"
    );

    deliver(
        &mut scene,
        Request::AttachmentCopyUnmade {
            agent: wearer(),
            item: named,
        },
    );

    assert!(
        scene.attach_copy_waits.is_empty(),
        "the notice released the hold"
    );
    assert!(
        delete_rx.try_recv().is_err(),
        "no row was added, so 891 has nothing to delete"
    );
    assert!(
        handoff_of(&feed).is_empty(),
        "and 892's packet, which names the row that was never made, goes out for none"
    );
    // An id the frame never armed is every packet's take and every copy whose
    // reply rode, and the notice passes over it.
    deliver(
        &mut scene,
        Request::AttachmentCopyUnmade {
            agent: wearer(),
            item: Uuid::from_u128(0xd5),
        },
    );
    assert!(
        delete_rx.try_recv().is_err(),
        "an id nothing armed posts nothing"
    );
}
