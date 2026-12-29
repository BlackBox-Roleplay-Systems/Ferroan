// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The arriving `CreateObject` (P2.10c, Q78): the gates, the placement and
//! the commit one POST's scene half runs through
//! [`TerrainFrame::incoming_create`], against the pin's
//! `HandleIncomingSceneObject` / `AddSceneObject` / `AddRestoredSceneObject`
//! order recorded in `docs/found/Q78.md`.

use super::*;
use crate::arrival::{IncomingCreate, IncomingCreateOutcome};
use crate::entity_queue::FULL_UPDATE;
use crate::objects::ObjectGroup;

const OWNER: Uuid = Uuid::from_u128(78);
const STRANGER: Uuid = Uuid::from_u128(79);

/// One arriving group as the reader leaves it: two parts, both at the source
/// region's position, the root's `link_num` 1 and the child's 2, with the
/// crossing's inventory metadata.
fn arriving(
    root_uuid: u128,
    child_uuid: u128,
    owner: Uuid,
    new_position: [f32; 3],
) -> IncomingCreate {
    let mut root = link_part(root_uuid, owner, [8.0, 128.0, 40.0]);
    root.link_num = 1;
    let mut child = link_part(child_uuid, owner, [8.0, 128.0, 40.0]);
    child.link_num = 2;
    child.offset = [10.0, 0.0, 0.0];
    IncomingCreate {
        group: ObjectGroup {
            from_item_id: Uuid::from_u128(0xE1),
            rez_parameter: Some("crossed".to_owned()),
            parts: vec![root, child],
        },
        new_position,
    }
}

/// A one-part arrival: the solo commit branch.
fn arriving_solo(root_uuid: u128, owner: Uuid, new_position: [f32; 3]) -> IncomingCreate {
    let mut root = link_part(root_uuid, owner, [8.0, 128.0, 40.0]);
    root.link_num = 0;
    IncomingCreate {
        group: ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root],
        },
        new_position,
    }
}

fn create(frame: &TerrainFrame, job: IncomingCreate) -> IncomingCreateOutcome {
    frame.incoming_create(job).unwrap().blocking_wait().unwrap()
}

/// The runtime local id one uuid landed on.
fn local_of(frame: &TerrainFrame, uuid: u128) -> u32 {
    let uuid = Uuid::from_u128(uuid);
    *frame
        .objects
        .runtime_ids()
        .iter()
        .find(|id| {
            frame
                .objects
                .view(**id)
                .is_some_and(|view| view.part.uuid == uuid)
        })
        .expect("the part landed")
}

#[test]
fn an_arriving_linkset_lands_over_the_runtime_layer() {
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let (_viewer_id, feed, _seeds) = attach(&frame, Uuid::from_u128(500));
    let _ = wire_fulls_and_kills(&feed);

    assert_eq!(
        create(
            &frame,
            arriving(0x7801, 0x7802, OWNER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Added
    );

    // Two runtime prims: the root first, the child after it, the ids drawn
    // root-first as `AttachToScene` allocates them.
    let mut runtime = frame.objects.runtime_ids();
    runtime.sort_unstable();
    assert_eq!(runtime.len(), 2);
    let root_id = runtime[0];
    let child_id = runtime[1];
    let root = frame.objects.view(root_id).expect("root").part;
    let child = frame.objects.view(child_id).expect("child").part;
    assert_eq!(root.uuid, Uuid::from_u128(0x7801));
    assert_eq!(child.uuid, Uuid::from_u128(0x7802));
    assert_ne!(root.local_id, 0);
    assert_eq!(child.local_id, root_id + 1, "the ids allocate root first");
    assert_eq!(root.parent_id, 0, "the root parents to nothing");
    assert_eq!(
        child.parent_id, root_id,
        "the child parents to the new root"
    );
    assert_eq!(root.link_num, 1);
    assert_eq!(child.link_num, 2);
    for part in [&root, &child] {
        assert_eq!(
            part.group_position,
            [248.0, 128.0, 40.0],
            "the entry position places both parts"
        );
    }

    // One linkset, the child under the root — the structure a viewer's
    // selection and movement read. `group_parts` is the walk that answers it,
    // root first: the two members the crossing committed and nothing else.
    let (group_root, members) = frame.objects.group_parts(root_id).expect("linkset");
    assert_eq!(group_root.uuid, root.uuid);
    assert_eq!(members.len(), 2, "the group carries the root and its child");
    assert_eq!(
        members[0].uuid, root.uuid,
        "the walk answers the root first"
    );
    assert_eq!(members[1].uuid, child.uuid, "the child sits under the root");

    // The crossing's inventory metadata rides the commit.
    assert_eq!(
        frame.objects.group_meta(root_id),
        (Uuid::from_u128(0xE1), Some("crossed".to_owned()))
    );

    // The full updates the schedule offers to the open viewer: one per part,
    // plain full updates — a blank part carries no animations or materials.
    let fulls = wait_fulls(&feed, 2);
    assert_eq!(sorted_full_ids(&fulls), vec![root_id, child_id]);
    for (_, flags) in &fulls {
        assert_eq!(*flags, FULL_UPDATE);
    }
    let (_, kills) = wire_fulls_and_kills(&feed);
    assert!(kills.is_empty());
}

#[test]
fn an_arriving_single_prim_commits_solo() {
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let (_viewer_id, feed, _seeds) = attach(&frame, Uuid::from_u128(501));
    let _ = wire_fulls_and_kills(&feed);

    assert_eq!(
        create(&frame, arriving_solo(0x7803, OWNER, [248.0, 128.0, 40.0])),
        IncomingCreateOutcome::Added
    );

    let root_id = local_of(&frame, 0x7803);
    let root = frame.objects.view(root_id).expect("root").part;
    assert_eq!(root.parent_id, 0);
    assert_eq!(root.group_position, [248.0, 128.0, 40.0]);
    assert_eq!(
        frame.objects.group_meta(root_id),
        (Uuid::nil(), None),
        "the solo carries the group's own metadata"
    );
    assert_eq!(sorted_full_ids(&wait_fulls(&feed, 1)), vec![root_id]);
}

#[test]
fn the_entry_position_clamps_and_the_clamp_still_places() {
    let cases: [([f32; 3], [f32; 3], bool); 5] = [
        // X past the border clamps to the size less one.
        ([300.0, 128.0, 40.0], [255.0, 128.0, 40.0], true),
        // X below zero clamps to one.
        ([-5.0, 128.0, 40.0], [1.0, 128.0, 40.0], true),
        // Z below the minimum height clamps to it.
        ([248.0, 128.0, -200.0], [248.0, 128.0, -100.0], true),
        // Y takes the same bounds as X.
        ([128.0, 300.0, 40.0], [128.0, 255.0, 40.0], true),
        // Inside every bound the group keeps the velocities it arrived with.
        ([248.0, 128.0, 40.0], [248.0, 128.0, 40.0], false),
    ];
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    for (index, (entry, placed, clamped)) in cases.into_iter().enumerate() {
        // Two slots per case: the duplicate gate answers for an uuid an
        // admitted *child* holds, so the cases must not overlap.
        let root_uuid = 0x7810 + index as u128 * 2;
        let mut job = arriving(root_uuid, root_uuid + 1, OWNER, entry);
        job.group.parts[0].velocity = [1.0, 2.0, 3.0];
        job.group.parts[0].angular_velocity = [4.0, 5.0, 6.0];
        job.group.parts[0].acceleration = [7.0, 8.0, 9.0];
        assert_eq!(
            create(&frame, job),
            IncomingCreateOutcome::Added,
            "{entry:?}"
        );
        let root = frame
            .objects
            .view(local_of(&frame, root_uuid))
            .expect("root")
            .part;
        let child = frame
            .objects
            .view(local_of(&frame, root_uuid + 1))
            .expect("child")
            .part;
        assert_eq!(root.group_position, placed, "{entry:?}");
        assert_eq!(
            child.group_position, placed,
            "{entry:?}: the placed position reaches every part"
        );
        if clamped {
            assert_eq!(root.velocity, [0.0; 3], "{entry:?}");
            assert_eq!(root.angular_velocity, [0.0; 3], "{entry:?}");
            assert_eq!(root.acceleration, [0.0; 3], "{entry:?}");
        } else {
            assert_eq!(root.velocity, [1.0, 2.0, 3.0], "{entry:?}");
            assert_eq!(root.angular_velocity, [4.0, 5.0, 6.0], "{entry:?}");
            assert_eq!(root.acceleration, [7.0, 8.0, 9.0], "{entry:?}");
        }
    }
}

#[test]
fn a_second_crossing_of_one_uuid_is_refused_and_commits_nothing() {
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let (_viewer_id, feed, _seeds) = attach(&frame, Uuid::from_u128(502));
    let _ = wire_fulls_and_kills(&feed);

    assert_eq!(
        create(
            &frame,
            arriving(0x7820, 0x7821, OWNER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Added
    );
    let landed = frame.objects.runtime_ids();
    assert_eq!(landed.len(), 2);
    let _ = wait_fulls(&feed, 2);

    // The same crossing again: the scene graph already holds the uuid, and
    // the refusal commits nothing — no third prim, no update.
    assert_eq!(
        create(
            &frame,
            arriving(0x7820, 0x7821, OWNER, [100.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Refused
    );
    wait_frames(&frame, 2);
    assert_eq!(
        frame.objects.runtime_ids().len(),
        2,
        "the refusal commits nothing"
    );
    let (fulls, kills) = wire_fulls_and_kills(&feed);
    assert!(
        fulls.is_empty() && kills.is_empty(),
        "the refusal offers nothing"
    );

    // The lookup is stricter than the pin's `Entities` map, which keys groups
    // by their root uuid alone: a crossing whose *root* uuid collides with an
    // admitted child's is refused here and taken in at the pin. The refusal
    // keeps the source, and no two objects here claim one uuid.
    assert_eq!(
        create(
            &frame,
            arriving(0x7821, 0x7822, OWNER, [100.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Refused
    );
    wait_frames(&frame, 2);
    assert_eq!(frame.objects.runtime_ids().len(), 2);
}

#[test]
fn a_zero_owner_is_refused() {
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let mut job = arriving(0x7830, 0x7831, OWNER, [248.0, 128.0, 40.0]);
    job.group.parts[0].owner_id = Uuid::nil();
    assert_eq!(create(&frame, job), IncomingCreateOutcome::Refused);
    assert!(frame.objects.runtime_ids().is_empty());
}

#[test]
fn an_attachment_shaped_root_is_refused_with_or_without_presence() {
    // The pin attaches an arrival whose owner is here, and falls back to a
    // temporary object when the attach fails; Ferroan refuses both, because
    // attaching a crossed prim is not wired yet. The refusal is the safe
    // direction: the source keeps the object either way.
    for with_presence in [false, true] {
        let frame = link_test_frame(link_parcels(OWNER), vec![]);
        if with_presence {
            login(&frame, OWNER, pose_at([128.0, 128.0, 25.0]));
        }
        let mut job = arriving(0x7840, 0x7841, OWNER, [248.0, 128.0, 40.0]);
        job.group.parts[0].shape.state = 1;
        assert_eq!(
            create(&frame, job),
            IncomingCreateOutcome::Refused,
            "with_presence={with_presence}"
        );
        assert!(
            frame.objects.runtime_ids().is_empty(),
            "with_presence={with_presence}"
        );
    }
}

#[test]
fn a_parcel_refusal_deletes_the_object_it_added() {
    // A parcel owned by a stranger, with no entry bit: the crossing is
    // refused at the parcel settings — after the add, as the pin's — and the
    // pin deletes what it added before answering false.
    let frame = link_test_frame(crate::parcels::ParcelMap::test_cover(STRANGER, 0), vec![]);

    assert_eq!(
        create(
            &frame,
            arriving(0x7850, 0x7851, OWNER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Refused
    );
    assert!(
        frame.objects.runtime_ids().is_empty(),
        "the refusal deleted what it added"
    );

    // The uuid is free again: the same crossing owned by the parcel's owner
    // is taken. Had the refusal kept the object, the duplicate gate would
    // answer `Refused` here.
    assert_eq!(
        create(
            &frame,
            arriving(0x7850, 0x7851, STRANGER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Added
    );
    assert_eq!(frame.objects.runtime_ids().len(), 2);
}

#[test]
fn an_arrival_with_no_open_client_commits_but_offers_nothing() {
    // `ScheduleGroupForUpdate` skips the whole group while no client is
    // connected: the commit stands, the feed stays silent.
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let feed = attach_closed(&frame, Uuid::from_u128(503));

    assert_eq!(
        create(
            &frame,
            arriving(0x7860, 0x7861, OWNER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Added
    );
    wait_frames(&frame, 2);
    assert_eq!(
        frame.objects.runtime_ids().len(),
        2,
        "the group commits either way"
    );
    let (fulls, kills) = wire_fulls_and_kills(&feed);
    assert!(
        fulls.is_empty(),
        "no open client: the group's update is skipped"
    );
    assert!(kills.is_empty());
}

#[test]
fn the_arrived_group_reaches_the_backup_where_it_stands() {
    // The commit leaves the root the dirty mark `ForceInventoryPersistence`
    // and `HasGroupChanged` leave, so the next backup persists the group at
    // its placed position — the child's stored position included, which the
    // pin's getter would answer the root's anyway.
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    // The frame starts with the backup off, as a region does before its
    // config lands; the install turns the saves on.
    frame
        .install_backup(crate::persist::BackupPolicy::default())
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        create(
            &frame,
            arriving(0x7870, 0x7871, OWNER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Added
    );

    let batch = frame.force_backup().unwrap().blocking_wait().unwrap().batch;
    assert_eq!(batch.save.len(), 1);
    assert!(batch.delete.is_empty());
    let group = &batch.save[0];
    assert_eq!(group.parts.len(), 2);
    assert_eq!(group.parts[0].uuid, Uuid::from_u128(0x7870));
    assert_eq!(group.parts[1].uuid, Uuid::from_u128(0x7871));
    for part in &group.parts {
        assert_eq!(
            part.group_position,
            [248.0, 128.0, 40.0],
            "the backup carries the placed position"
        );
    }
}

#[test]
fn an_arriving_group_past_the_region_bound_is_refused_and_commits_nothing() {
    // The region's object bound (D42, docs/LIMITS.md) is Ferroan's own: the
    // pin checks no capacity on its incoming path, as no pin path does.
    // Every other runtime add path spends the bound before it commits — the
    // rez paths take room for their parts and a duplicate counts its whole
    // prim list (docs/found/Q71.md) — and an arriving group counts its whole
    // part list the same way, refused before any local id is drawn.
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let (_viewer_id, feed, _seeds) = attach(&frame, Uuid::from_u128(503));
    let _ = wire_fulls_and_kills(&feed);
    let hits = || crate::parcels::limit_hits("region.objects", "refuse");

    // The bound is strict: the group goes in when the kept prims plus its
    // part list land on the cap, and comes out when they would pass it.
    //
    // The counter is process-global, so the window holds the crate's limits
    // lock — the convention every other test that can move `region.objects`
    // follows (`frame.rs`'s rez, inventory-rez and duplicate bound tests, and
    // `regionstore_limits_refuse_a_smaller_cap`) — and the delta read inside
    // it is this refusal's alone. That makes the assertion exact rather than
    // "went up": a cross-in path that stopped reporting the bound leaves the
    // count where it was and turns this test red, which the weaker form did
    // not, because any other test's refusal satisfied it.
    let _limits = crate::parcels::limits_lock();
    frame.objects.set_object_cap(2);
    let before = hits();
    assert_eq!(
        create(
            &frame,
            arriving(0x7880, 0x7881, OWNER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Added,
        "kept prims plus the group at exactly the cap has room"
    );
    let mut landed = frame.objects.runtime_ids();
    landed.sort_unstable();
    assert_eq!(landed.len(), 2);

    assert_eq!(
        create(
            &frame,
            arriving(0x7882, 0x7883, OWNER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Refused
    );
    // One refusal, one report: the bound spent once for the whole part list.
    assert_eq!(hits(), before + 1, "the refusal reports the bound once");
    let mut runtime = frame.objects.runtime_ids();
    runtime.sort_unstable();
    assert_eq!(runtime, landed, "the refused group commits nothing");

    // The refusal left the path working: with room again the next group in.
    frame
        .objects
        .set_object_cap(crate::objects::MAX_REGION_OBJECTS);
    assert_eq!(
        create(
            &frame,
            arriving(0x7884, 0x7885, OWNER, [248.0, 128.0, 40.0])
        ),
        IncomingCreateOutcome::Added
    );
}
