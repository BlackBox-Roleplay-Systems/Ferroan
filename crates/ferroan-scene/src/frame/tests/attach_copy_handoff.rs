// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q512 — the wear's copy hand-off: what the frame publishes and when.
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
//! Every case below builds a `Scene` by hand and runs the frame's own dispatch
//! over it, as `attach.rs` (Q571c) and `detach.rs` (Q571d) do, so the take queue
//! is the hold channel `object_scene` leaves in place and the copy's answer is
//! the one the queue gave.

use super::*;

use super::attach::{attach_post, attach_scene, copyable_group, root_of_uuid, wearer};

/// A group's uuid from its index, in the range `attach.rs`'s fixtures do not
/// use: the allocator's order is the scene's own and a case that guessed it
/// would be reading the allocator and not the hand-off.
fn uuid_of(index: u128) -> Uuid {
    Uuid::from_u128(0x3111_1111_2222_4333_8444_5555_5555_0000 + index * 4)
}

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

        assert!(
            scene.objects.is_attachment(asked_local),
            "the wear is admitted either way, {label}: 728's seat runs after 725–726"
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
        }
    }
}