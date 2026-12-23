// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q650: the UDP `ParcelJoin` end to end through the frame — the post the
//! circuit makes, the store `parcels::join` writes and the pin's two sends
//! after it (`LandManagementModule.cs` 1412-1413: the master's properties to
//! the avatars over the result, then the overlay to every client). The map
//! the joins run on is `ParcelMap::test_east_west`: two same-owner halves of
//! the 256 m region, the fixture's happy path.

use super::*;

/// The two halves with dwells the sum makes observable: west 1.0, east 2.5.
fn join_cover(owner: Uuid) -> Arc<crate::parcels::ParcelMap> {
    let mut parcels = crate::parcels::ParcelMap::test_east_west(
        owner,
        crate::parcels::edit::flags::ALLOW_FLY
            | crate::parcels::edit::flags::CREATE_OBJECTS
            | crate::parcels::edit::flags::SHOW_DIRECTORY,
    );
    let mut west = parcels.by_local_id(1).expect("the west half").clone();
    west.dwell = 1.0;
    parcels = parcels.replaced(1, west).expect("the seeded west half");
    let mut east = parcels.by_local_id(2).expect("the east half").clone();
    east.dwell = 2.5;
    parcels = parcels.replaced(2, east).expect("the seeded east half");
    Arc::new(parcels)
}

/// Q650: the join stores the union on the master — the tie keeps the first
/// sampled parcel, the dwell sums, the slave's slot goes to zero and answers
/// no id — and makes the pin's two sends in its order: the master's
/// properties to every root over the result (the stranger's, too, once the
/// union covers the east half), then the overlay to every client, the child
/// included. The merged boundary is observable in the overlay: the cell east
/// of the old split loses its west-border bit, because its west neighbour is
/// the same parcel now.
#[tokio::test]
async fn a_parcel_join_stores_the_union_and_sends_the_pins_two() {
    let owner = default_parcel_owner();
    let stranger = Uuid::from_u128(31);
    let child = Uuid::from_u128(33);
    let parcels = join_cover(owner);
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let (owner_feed, _) = open_viewer_flags(&mut scene, owner, true, 1 << 7);
    let (stranger_feed, _) = open_viewer_flags(&mut scene, stranger, true, 1 << 7);
    let (child_feed, _) = open_viewer_flags(&mut scene, child, true, 0);
    // The owner stands over the west half and the stranger over the east, so
    // the stranger only hears after the union covers their feet.
    arrive_in(&mut scene, owner, [64.0, 64.0, 25.0]);
    arrive_in(&mut scene, stranger, [200.0, 64.0, 25.0]);
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::ViewChild {
            agent: child,
            pose: pose_at([64.0, 64.0, 25.0]),
            owner,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));

    // The baseline the merged boundary is measured against: the split column
    // carries its west-border bit while the halves are two parcels.
    let baseline: Vec<[u8; 1024]> = parcels
        .overlay(owner, |_| false)
        .map(|chunk| chunk.data)
        .collect();
    let split = 16 * 64 + 32;
    assert_eq!(
        baseline[split / 1024][split % 1024] & 0x40,
        0x40,
        "the cell east of the split carries its west border"
    );

    sent.lock().unwrap().clear();
    for feed in [&owner_feed, &stranger_feed, &child_feed] {
        feed.take_avatar_packets(usize::MAX);
    }

    apply(
        Inbound::ParcelJoin {
            agent: owner,
            west: 0,
            south: 0,
            east: 256,
            north: 256,
        },
        &mut scene,
    );

    let map = scene.parcels.as_ref().unwrap();
    // A tie on area keeps the first sample: the master is the west half, and
    // it keeps its global id — the join creates nothing (1381-1382).
    let master = map.by_local_id(1).expect("the master");
    assert_eq!(master.id, parcels.by_local_id(1).expect("before").id);
    assert_eq!(master.area, 65536, "the union");
    assert_eq!(master.dwell, 3.5, "1.0 + 2.5 (915)");
    assert_eq!(master.simwide_area, 65536);
    assert!(map.by_local_id(2).is_none(), "the slave is gone (916)");
    assert!(map.by_local_id(0).is_none(), "the slot answers no id");
    assert_eq!(map.parcels().len(), 2, "the slave keeps its slot");
    // The grid moved: every cell reads the master's id.
    assert!(map.contains_point(1, 4, 4));
    assert!(map.contains_point(1, 200, 4));
    assert!(!map.contains_point(2, 4, 4));

    let elements = |agent: Uuid| -> Vec<String> {
        sent.lock()
            .unwrap()
            .iter()
            .filter(|(to, _)| *to == agent)
            .map(|(_, element)| String::from_utf8(element.clone()).unwrap())
            .collect()
    };
    // 1412: the master's properties to every root over the result — the
    // owner over the west and the stranger over what was the east, both now
    // over the master.
    for (name, agent) in [("owner", owner), ("stranger", stranger)] {
        let heard = elements(agent);
        assert_eq!(heard.len(), 1, "{name} hears once");
        assert!(
            heard[0].contains("<key>LocalID</key><integer>1</integer>"),
            "{name}: {} ",
            heard[0]
        );
        assert!(
            heard[0].contains("<key>Area</key><integer>65536</integer>"),
            "{name}: the union's area"
        );
        assert!(
            heard[0].contains("<key>SequenceID</key><integer />")
                && heard[0].contains("<key>SnapSelection</key><boolean>0</boolean>"),
            "{name}: SendLandProperties(0, false, 0) (997)"
        );
    }
    assert!(
        elements(child).is_empty(),
        "a child is not a root (SceneGraph.ForEachRootScenePresence)"
    );

    // 1413: the overlay goes to every client, four packets for 4096 cells.
    let after = overlays(&owner_feed);
    for (name, feed) in [("stranger", &stranger_feed), ("child", &child_feed)] {
        let chunks = overlays(feed);
        assert_eq!(chunk_sequences(&chunks), vec![0, 1, 2, 3], "{name}");
    }
    assert_eq!(chunk_sequences(&after), vec![0, 1, 2, 3], "owner");

    // The merged boundary: the split column lost its west-border bit, because
    // its west neighbour is the same parcel now (overlay.rs 106). The byte
    // inside each half did not change: its neighbours were already the same
    // parcel.
    assert_eq!(
        after[split / 1024].1[split % 1024] & 0x40,
        0,
        "the cell east of the merge lost its west border"
    );
    let inside = 16 * 64 + 16;
    assert_eq!(
        after[inside / 1024].1[inside % 1024],
        baseline[inside / 1024][inside % 1024],
        "a cell inside the west half did not change"
    );
}

/// Q650: a selection the pin refuses stores nothing and sends nothing, and
/// sends no alert. A selection over one parcel (1378-1380) and a selection
/// whose slaves carry another owner (1389-1394) are the two the row names.
#[tokio::test]
async fn a_parcel_join_the_pin_refuses_stores_and_sends_nothing() {
    let owner = default_parcel_owner();
    let stranger = Uuid::from_u128(31);

    // One parcel: the selection stays inside the west half.
    let parcels = join_cover(owner);
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let (feed, _) = open_viewer_flags(&mut scene, owner, true, 1 << 7);
    arrive_in(&mut scene, owner, [64.0, 64.0, 25.0]);
    sent.lock().unwrap().clear();
    feed.take_avatar_packets(usize::MAX);
    apply(
        Inbound::ParcelJoin {
            agent: owner,
            west: 0,
            south: 0,
            east: 64,
            north: 256,
        },
        &mut scene,
    );
    let map = scene.parcels.as_ref().unwrap();
    assert_eq!(map.parcels().len(), 2, "nothing was stored");
    assert!(map.by_local_id(2).is_some(), "the second parcel stands");
    assert_eq!(
        map.by_local_id(1).unwrap().area,
        32768,
        "the west half stands"
    );
    assert!(sent.lock().unwrap().is_empty(), "no element was sent");
    assert!(overlays(&feed).is_empty(), "no overlay was sent");

    // Different owners: the east half belongs to the stranger, so the owner
    // check refuses even though both gates admit them.
    let mut parcels = join_cover(owner);
    let mut east = parcels.by_local_id(2).expect("the east half").clone();
    east.owner = stranger;
    parcels = Arc::new(parcels.replaced(2, east).expect("the seeded east half"));
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let (feed, _) = open_viewer_flags(&mut scene, owner, true, 1 << 7);
    arrive_in(&mut scene, owner, [64.0, 64.0, 25.0]);
    sent.lock().unwrap().clear();
    feed.take_avatar_packets(usize::MAX);
    apply(
        Inbound::ParcelJoin {
            agent: owner,
            west: 0,
            south: 0,
            east: 256,
            north: 256,
        },
        &mut scene,
    );
    let map = scene.parcels.as_ref().unwrap();
    assert_eq!(map.parcels().len(), 2, "nothing was stored");
    assert!(map.by_local_id(2).is_some(), "the stranger's parcel stands");
    assert_eq!(
        map.by_local_id(1).unwrap().area,
        32768,
        "the west half stands"
    );
    assert!(sent.lock().unwrap().is_empty(), "no element was sent");
    assert!(overlays(&feed).is_empty(), "no overlay was sent");
}

/// Q650: the first gate reads the region's setting for the join the way it
/// reads it for the divide (`JoinDivideAllowed` 1331-1336, read at 1349):
/// with `AllowLandJoinDivide` off an ordinary owner is refused before the
/// sample walk, while an estate manager who owns the parcels passes both
/// gates — TB233's `allowManager` drop does not bite the owner.
#[tokio::test]
async fn the_first_gate_reads_the_region_setting_for_a_join() {
    let owner = default_parcel_owner();
    let manager = Uuid::from_u128(41);
    let estate = Uuid::from_u128(99);

    // The owner is not on the estate: the first gate refuses them.
    let parcels = crate::parcels::ParcelMap::test_east_west(
        owner,
        crate::parcels::edit::flags::ALLOW_FLY
            | crate::parcels::edit::flags::CREATE_OBJECTS
            | crate::parcels::edit::flags::SHOW_DIRECTORY,
    );
    parcels.set_estate(Some(estate), vec![manager], false);
    let parcels = Arc::new(parcels);
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let (feed, _) = open_viewer_flags(&mut scene, owner, true, 1 << 7);
    arrive_in(&mut scene, owner, [64.0, 64.0, 25.0]);
    shut_the_gate(&mut scene);
    sent.lock().unwrap().clear();
    feed.take_avatar_packets(usize::MAX);
    apply(
        Inbound::ParcelJoin {
            agent: owner,
            west: 0,
            south: 0,
            east: 256,
            north: 256,
        },
        &mut scene,
    );
    assert!(
        scene.parcels.as_ref().unwrap().by_local_id(2).is_some(),
        "the first gate refused before the store"
    );
    assert!(sent.lock().unwrap().is_empty(), "no element was sent");
    assert!(overlays(&feed).is_empty(), "no overlay was sent");

    // The estate manager owns the parcels: the first gate admits them and the
    // second admits the owner, so the join stores and the sends run.
    let parcels = crate::parcels::ParcelMap::test_east_west(
        manager,
        crate::parcels::edit::flags::ALLOW_FLY
            | crate::parcels::edit::flags::CREATE_OBJECTS
            | crate::parcels::edit::flags::SHOW_DIRECTORY,
    );
    parcels.set_estate(Some(estate), vec![manager], false);
    let parcels = Arc::new(parcels);
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let (feed, _) = open_viewer_flags(&mut scene, manager, true, 1 << 7);
    arrive_in(&mut scene, manager, [64.0, 64.0, 25.0]);
    shut_the_gate(&mut scene);
    sent.lock().unwrap().clear();
    feed.take_avatar_packets(usize::MAX);
    apply(
        Inbound::ParcelJoin {
            agent: manager,
            west: 0,
            south: 0,
            east: 256,
            north: 256,
        },
        &mut scene,
    );
    let map = scene.parcels.as_ref().unwrap();
    assert!(map.by_local_id(1).is_some(), "the master stands");
    assert!(map.by_local_id(2).is_none(), "the join stored");
    assert_eq!(map.by_local_id(1).unwrap().area, 65536, "the union");
    let heard = sent
        .lock()
        .unwrap()
        .iter()
        .filter(|(to, _)| *to == manager)
        .count();
    assert_eq!(heard, 1, "the manager stands over the union and hears once");
    assert_eq!(chunk_sequences(&overlays(&feed)), vec![0, 1, 2, 3]);
}

/// Q224: the pin's `performFinalLandJoin` removes each slave (916,
/// `TriggerLandObjectRemoved` → `RemoveLandObject` through `Scene.cs` 954) and
/// then stores the master (917, `UpdateLandObject` → `TriggerLandObjectAdded` →
/// `StoreLandObject` through `Scene.cs` 953). The frame answers those two events
/// with two messages on the persistence channel, removals first, which is the
/// pin's own order; behind a full writer channel the two arrive on **one**
/// message, where `write_land` still runs every removal before the store.
///
/// The store's payload is the union. `JoinLand` sets the master's bitmap to the
/// merged one at 1400-1401, inside the land list's lock and before
/// `performFinalLandJoin` runs, and `SetLandBitmap` ends in
/// `ForceUpdateLandInfo`, which writes `ConvertLandBitmapToBytes` into
/// `LandData.Bitmap` — so 917's `UpdateLandObject` stores the union, not the
/// cells the master arrived claiming.
#[tokio::test]
async fn a_parcel_join_queues_the_slaves_removals_then_the_masters_store() {
    let owner = default_parcel_owner();
    // Q224: the master arrives claiming the west half alone. Seeding those bytes
    // is what makes the assertion below mean anything — the load's bytes and
    // the writer's whole-region fallback for a payload carrying none would
    // otherwise both be indistinguishable from the union the join stores.
    let cover = join_cover(owner);
    let mut arrived = cover.by_local_id(1).expect("the west half").clone();
    arrived.stored_bitmap = Some(Arc::from(west_half()));
    let parcels = Arc::new(cover.replaced(1, arrived).expect("the seeded west half"));
    let mut scene = scene_with(&parcels);
    let held: Vec<Uuid> = parcels.parcels().iter().map(|parcel| parcel.id).collect();
    assert!(held.len() > 1, "the cover holds more than one parcel");

    apply(
        Inbound::ParcelJoin {
            agent: owner,
            west: 0,
            south: 0,
            east: 256,
            north: 256,
        },
        &mut scene,
    );

    let first = take_queued(&mut scene).expect("the join queues the removals");
    assert!(
        first.land.is_none(),
        "the removals go out before the master is stored, as 916 precedes 917"
    );
    assert!(
        !first.removals.is_empty(),
        "the join dropped parcels, so it removes them"
    );
    let joined: Vec<(Uuid, i32, i32)> = scene
        .parcels
        .as_ref()
        .unwrap()
        .parcels()
        .iter()
        .map(|parcel| (parcel.id, parcel.local_id, parcel.area))
        .collect();
    for id in &first.removals {
        assert!(
            held.contains(id),
            "a removal names a parcel the region held"
        );
        let (_, local_id, _) = joined
            .iter()
            .find(|(parcel, _, _)| parcel == id)
            .expect("the removed parcel keeps its slot");
        assert_eq!(
            *local_id, 0,
            "and the slot is zeroed, as `Join::removed` records: {id}"
        );
    }

    let second = take_queued(&mut scene).expect("the join queues the master's store");
    let land = second.land.expect("the master is stored");
    let (_, master_local_id, master_area) = joined
        .iter()
        .find(|(parcel, _, _)| *parcel == land.parcel.id)
        .expect("the master stands in the joined map");
    assert_ne!(*master_local_id, 0, "the master keeps its local id");
    assert_eq!(
        *master_area, land.parcel.area,
        "and the stored row is the union the map now holds"
    );
    assert_eq!(
        land.bitmap.as_deref(),
        Some(whole_region().as_slice()),
        "Q224: 1400-1401 merge the slaves' bitmaps into the master's and \
         ForceUpdateLandInfo re-encodes it into LandData.Bitmap before 917 \
         stores the row, so the master carries the union and not the west half \
         it arrived claiming"
    );
    assert!(
        !first.removals.contains(&land.parcel.id),
        "the master is stored, not removed"
    );
    assert!(
        second.removals.is_empty(),
        "one join, one removal message and one store message"
    );
    assert!(take_queued(&mut scene).is_none(), "and nothing else");
}

/// Q224: the writer's full channel hands a message back, and the arm that takes
/// it apart puts **both** halves back — the pending store into its one slot and
/// the removals into the list, through the same bound `queue_land_removals`
/// uses, so the two doors share one cap. Nothing else exercises that arm: a
/// divide removes no parcel, and every join test above runs against an empty
/// channel. What it must not do is lose a removal — the loss
/// `docs/limits/region.land-removals.md` warns about, a removal the writer never
/// runs leaving a `land` row the next load reads back as a parcel the region no
/// longer holds — nor count one twice.
///
/// The cap itself is covered by `the_removal_queue_keeps_what_fits_and_refuses_the_rest`,
/// which reaches `requeue_removals` through `queue_land_removals`; what is added
/// here is the call site inside the flush.
#[tokio::test]
async fn a_full_channel_hands_a_join_s_removals_back_once() {
    let owner = default_parcel_owner();
    let cover = join_cover(owner);
    let mut arrived = cover.by_local_id(1).expect("the west half").clone();
    arrived.stored_bitmap = Some(Arc::from(west_half()));
    let parcels = Arc::new(cover.replaced(1, arrived).expect("the seeded west half"));
    let mut scene = scene_with(&parcels);
    let held: Vec<Uuid> = parcels.parcels().iter().map(|parcel| parcel.id).collect();
    assert!(held.len() > 1, "the cover holds more than one parcel");

    // The four-slot channel is full before the join runs, so both of its flushes
    // are handed back: `queue_land_removals` flushes on its own, and so does
    // `queue_land_write` with the master's store.
    for _ in 0..4 {
        scene
            .backup_tx
            .try_send(crate::persist::QueuedBackup {
                batch: crate::persist::BackupBatch::default(),
                land: None,
                removals: Vec::new(),
                done: None,
                finish: false,
            })
            .expect("the four-slot channel takes its fillers");
    }

    apply(
        Inbound::ParcelJoin {
            agent: owner,
            west: 0,
            south: 0,
            east: 256,
            north: 256,
        },
        &mut scene,
    );

    let removed = scene.land_queue.removals.clone();
    assert!(
        !removed.is_empty(),
        "the join dropped parcels, so the requeue arm has something to hand back"
    );
    let mut seen: Vec<Uuid> = Vec::new();
    for id in &removed {
        assert!(!seen.contains(id), "no removal counted twice: {id}");
        seen.push(*id);
        assert!(
            held.contains(id),
            "a removal names a parcel the region held: {id}"
        );
    }
    let pending = scene
        .land_queue
        .pending
        .first()
        .expect("the master's store came back into the pending list");
    assert_eq!(
        pending.parcel.area, 65536,
        "and it is the union the join produced, not the half the master arrived as"
    );

    // The channel is drained, so the next flush delivers both halves in one
    // message. The writer runs a message's removals before its store, so one
    // message can carry the master and its slaves in the pin's order.
    for _ in 0..4 {
        scene
            ._backup_hold
            .as_mut()
            .expect("the test scene holds the receiver")
            .try_recv()
            .expect("the four fillers leave");
    }
    scene.flush_pending_land();
    let queued = take_queued(&mut scene).expect("the flush delivers the join's write");
    let land = queued.land.expect("the master is stored");
    assert_eq!(land.parcel.area, 65536);
    assert_eq!(
        queued.removals, removed,
        "the same removals, once each, in the order 916 ran them"
    );
    assert!(
        scene.land_queue.removals.is_empty() && scene.land_queue.pending.is_empty(),
        "and the queue is empty again: nothing left behind, nothing duplicated"
    );
    assert!(take_queued(&mut scene).is_none(), "one message, not two");
}
