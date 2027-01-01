// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q864's `ObjectDuplicateOnRay` through the packet door, on the shape the
//! pin's recording does not carry.
//!
//! [`TerrainFrame::object_duplicate_on_ray`] takes every block's local id in
//! packet order and [`Scene::duplicate_on_ray`] runs the body once per block,
//! as the client's loop over `ObjectData` does (`LLClientView.cs` 10089–10097,
//! the fold that picks the rez group at 10085–10087). Every one of the
//! fifty-six cases in `fixtures/link/cases.json` names a single block, so
//! nothing there witnesses the loop; these do, once with two different
//! sources and once with the same source named twice, which is what a
//! viewer that sends a repeated id asks for and what a body that
//! deduplicated the ids would refuse.
//!
//! The nil ray target is the third, and the fixture reaches it too
//! (`dup-ray-no-target`): `GetSceneObjectPart(UUID)` at `Scene.cs` 3908 takes
//! the overload at 5894, finds nothing, and the guard at 3912 leaves every id
//! uncopied.
//!
//! Where the copy lands and what the offer carries are the fixture's to witness
//! and are not repeated here, except for the landing place, which these parts
//! have to agree on: `ScaleOffset` reads the **source's** `shape.scale`
//! (3935–3940) and the trace reads the **target's** (4441–4442), so a part
//! built without one — `blank_part` leaves the shape's scale at zero — lands a
//! copy on the face rather than a scale above it.

use super::*;
use std::time::Duration;

const RAY_OWNER: u128 = 0x864_0001;
const RAY_STRANGER: u128 = 0x864_0002;
const RAY_FIRST: u128 = 0x864_0010;
const RAY_SECOND: u128 = 0x864_0011;
const RAY_TARGET: u128 = 0x864_0012;

/// The fixture's own places: two sources a group apart and the target the ray
/// falls on, each its own linkset of one.
const RAY_FIRST_AT: [f32; 3] = [120.0, 64.0, 25.0];
const RAY_SECOND_AT: [f32; 3] = [110.0, 64.0, 25.0];
const RAY_TARGET_AT: [f32; 3] = [132.0, 64.0, 25.0];

/// The ray's two ends, a segment the pin normalises (3914–3915) and traces
/// forward without bound (3926), so only the direction it names is read.
const RAY_START: [f32; 3] = [132.0, 64.0, 40.0];
const RAY_END: [f32; 3] = [132.0, 64.0, 30.0];

/// A metre cube's top face sits half a scale above its centre and
/// `ScaleOffset / 2` (3943) pushes the copy out by half again, so the copy
/// lands one scale above the target — the number `fixtures/link/cases.json`
/// records for the six metre-cube cases that hit. Of the fifteen ray cases
/// twelve hit and three refuse, and the other six hits are the cases whose
/// parts are not the cube, whose landings are not this number.
const RAY_LANDED: [f32; 3] = [132.0, 64.0, 26.0];

/// Where the two viewers stand, far enough from the target that nothing else
/// in the scene is between the ray and the face.
const RAY_OWNER_AT: [f32; 3] = [136.0, 64.0, 25.0];
const RAY_STRANGER_AT: [f32; 3] = [138.0, 64.0, 25.0];

fn ray_part(uuid: u128, at: [f32; 3], owner: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.group_position = at;
    part.owner_id = owner;
    part.base_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part
}

/// A frame holding the three parts the row needs, each in its own group, on the
/// parcel the fixture's world uses: `CanDuplicateObject` reads the parcel at the
/// source group's position and a missing one refuses the copy.
fn ray_frame(owner: Uuid) -> TerrainFrame {
    let flags = 1 | 2 | 8 | (1 << 13) | (1 << 27) | (1 << 29);
    let parcels = crate::parcels::ParcelMap::test_cover(owner, flags);
    let groups = [RAY_FIRST, RAY_SECOND, RAY_TARGET]
        .iter()
        .zip([RAY_FIRST_AT, RAY_SECOND_AT, RAY_TARGET_AT])
        .map(|(uuid, at)| ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![ray_part(*uuid, at, owner)],
        })
        .collect();
    TerrainFrame::with_object_settings(
        None,
        Some(parcels),
        Arc::new(groups),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        default_jolt_config().expect("the jolt config"),
    )
    .expect("the frame opened")
}

/// The owner and a stranger, each attached and logged in beside the objects, as
/// the fixture's two clients are: the pin offers a duplicate to every client in
/// the scene, and `SendGroupUpdate`'s audience is what these two watch.
fn ray_seats(frame: &TerrainFrame) -> (Uuid, Arc<ViewerFeed>, Arc<ViewerFeed>) {
    let owner = Uuid::from_u128(RAY_OWNER);
    let stranger = Uuid::from_u128(RAY_STRANGER);
    let (_owner_id, owner_feed, _owner_seeds) = attach(frame, owner);
    let (_stranger_id, stranger_feed, _stranger_seeds) = attach(frame, stranger);
    login(frame, owner, pose_at(RAY_OWNER_AT));
    login(frame, stranger, pose_at(RAY_STRANGER_AT));
    wait_frames(frame, 3);
    ray_drain(&owner_feed);
    ray_drain(&stranger_feed);
    (owner, owner_feed, stranger_feed)
}

/// Empty both feeds of whatever the arrivals left, so what a case reads next is
/// what its own operation offered.
fn ray_drain(feed: &ViewerFeed) {
    while feed.take_update().is_some() {
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// One door, then the frames that drain it: a packet's post is one inbound slot
/// with no answer, so the test waits for the frame loop to take it as the
/// region's tick does.
fn ray_duplicate(frame: &TerrainFrame, agent: Uuid, local_ids: Vec<u32>) {
    frame
        .object_duplicate_on_ray(
            agent,
            Uuid::nil(),
            0,
            RAY_START,
            RAY_END,
            Uuid::from_u128(RAY_TARGET),
            false,
            false,
            local_ids,
        )
        .expect("the ray duplicate door took the post");
    wait_frames(frame, 3);
}

fn ray_local(frame: &TerrainFrame, uuid: u128) -> u32 {
    frame
        .objects
        .local_of_uuid(Uuid::from_u128(uuid))
        .expect("the frame stored the part")
}

/// The places the offered copies landed on, in the order the viewer was handed
/// them. A duplicate is offered as a full update, `Sched::schedule_group_update`
/// with `PrimUpdateFlags.FullUpdatewithAnimMatOvr`
/// (`SceneGraph.cs` 2270), so a terse block reaching this reader would mean the
/// row scheduled something the pin does not.
fn ray_offered(feed: &ViewerFeed, expected: usize) -> Vec<[f32; 3]> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut places = Vec::new();
    while places.len() < expected {
        match feed.take_update() {
            Some(ViewerUpdate::Full { part, .. }) => places.push(part.group_position),
            Some(_) => panic!("the viewer was offered something that was not a full update"),
            None => assert!(
                std::time::Instant::now() < deadline,
                "the handler offered no full update"
            ),
        }
        if places.len() < expected {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    places
}

/// Two blocks naming two different sources: the client's loop runs the body once
/// per block, so two copies appear and each is offered to both viewers.
#[test]
fn two_blocks_in_one_packet_duplicate_twice() {
    let frame = ray_frame(Uuid::from_u128(RAY_OWNER));
    let (owner, owner_feed, stranger_feed) = ray_seats(&frame);
    let before = frame.objects.live_prim_count();

    ray_duplicate(
        &frame,
        owner,
        vec![ray_local(&frame, RAY_FIRST), ray_local(&frame, RAY_SECOND)],
    );

    assert_eq!(
        frame.objects.live_prim_count(),
        before + 2,
        "two blocks should have copied two groups"
    );
    for (who, feed) in [("owner", &owner_feed), ("stranger", &stranger_feed)] {
        assert_eq!(
            ray_offered(feed, 2),
            vec![RAY_LANDED, RAY_LANDED],
            "the {who} viewer's copies"
        );
    }
}

/// The same source named twice. The client's loop does not deduplicate the
/// packet's blocks — it calls the body once per `ObjectData` entry — so a body
/// that kept the ids it had already copied would answer this packet with one
/// copy and a viewer would see the second never arrive.
#[test]
fn a_repeated_block_duplicates_the_same_group_twice() {
    let frame = ray_frame(Uuid::from_u128(RAY_OWNER));
    let (owner, owner_feed, _stranger_feed) = ray_seats(&frame);
    let before = frame.objects.live_prim_count();
    let first = ray_local(&frame, RAY_FIRST);

    ray_duplicate(&frame, owner, vec![first, first]);

    assert_eq!(
        frame.objects.live_prim_count(),
        before + 2,
        "a repeated block should still copy twice"
    );
    assert_eq!(ray_offered(&owner_feed, 2), vec![RAY_LANDED, RAY_LANDED]);
}

/// A target the scene holds no part for. `GetSceneObjectPart(UUID)` answers null
/// and the guard at 3912 refuses every id in the packet, so neither the copy nor
/// the offer happens; the source stays where it was.
#[test]
fn a_ray_at_nothing_duplicates_nothing() {
    let frame = ray_frame(Uuid::from_u128(RAY_OWNER));
    let (owner, owner_feed, stranger_feed) = ray_seats(&frame);
    let before = frame.objects.live_prim_count();

    frame
        .object_duplicate_on_ray(
            owner,
            Uuid::nil(),
            0,
            RAY_START,
            RAY_END,
            Uuid::nil(),
            false,
            false,
            vec![ray_local(&frame, RAY_FIRST)],
        )
        .expect("the ray duplicate door took the post");
    wait_frames(&frame, 3);

    assert_eq!(
        frame.objects.live_prim_count(),
        before,
        "a nil ray target should have copied nothing"
    );
    ray_drain(&owner_feed);
    ray_drain(&stranger_feed);
    assert!(
        owner_feed.take_update().is_none() && stranger_feed.take_update().is_none(),
        "a refused duplicate should have offered nothing"
    );
}
