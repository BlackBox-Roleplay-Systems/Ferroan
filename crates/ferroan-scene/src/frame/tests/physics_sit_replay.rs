// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q199a (P3.79a): the physics sit host against the pin's `PhysicsSit` and
//! `PhysicsSitResponse` (`ScenePresence.cs` 3673–3701 and 3716–3793 at Pin10),
//! driven through the viewer's real sit route and through the frame loop's own
//! hand-off, with one case driving the real physics worker.
//!
//! The bits the pin wrote — the three alert strings' `Util.StringToBytes256`
//! bytes and the four statuses' observables — are the recording
//! `fixtures/physics-sit/responses.txt`, written by `tools/physics-sit-oracle`
//! from a real TestScene presence at Pin10 (`cargo xtask physics-sit
//! generate|verify`), and [`the_recorded_alert_bytes_are_the_pins_own`]. The
//! frame side of each case is here.

use super::*;

use std::sync::Arc;

use ferroan_physics::{
    Physics, Refusal, STATUS_IGNORE, STATUS_NO_SURFACE, STATUS_SEATED, STATUS_WIDE_TOP, ScenePrim,
    ScenePrimShape, SitResponse,
};

use crate::frame::NO_SUITABLE_SURFACE;
use crate::frame::physics_sit::{
    NO_SUITABLE_SURFACE_PHYSICS, RESTRICTED_LAND_SIT, SIT_INFLIGHT, SitRequest, SitWait,
    submit_sit_rays, take_sit_answer,
};
use crate::parcels::{LandAccess, Parcel, ParcelMap};
use crate::prim_flags::{PHYS_NONE, PHYSICS};

/// `AccessList.Ban` (`LandObject.cs` 897) and `ParcelFlags.UseBanList` (892),
/// the two the ban clause reads.
const ACCESS_BAN: u32 = 2;
const USE_BAN_LIST: u32 = 1024;

/// The root's UUID, the linkset's child and the agent's, shared by every case
/// so a mutation that moves the seat is visible in the assertion.
const SEAT: u128 = 0x7199_0001;
const CHILD: u128 = 0x7199_0002;
const AGENT: u128 = 0x7199;

/// The 90° pitch `tools/physics-sit-oracle` puts on a child's `RotationOffset`,
/// which the recording's child rows carry back as their `m_bodyRot`. It is
/// written as its bits rather than as the `0.7071068` the recording spells, and
/// not as `f32::consts::FRAC_1_SQRT_2` either: the pitch the pin's
/// `Quaternion.CreateFromAxisAngle` produced is `0x3f3504f4`, one ulp **above**
/// the f32 nearest √2⁄2 (`0x3f3504f3`), which is the constant clippy would
/// substitute. A host that composed with the other bits turns the seat offset to
/// different ones and the comparison below would be against a figure the pin
/// never produced.
const CHILD_PITCH: [f32; 4] = [
    f32::from_bits(0x3f35_04f4),
    0.0,
    0.0,
    f32::from_bits(0x3f35_04f4),
];

/// A seat part with the given shape type and flags, no sit target and no range
/// limit, so the viewer's route takes the engine branch (3508–3517).
fn seat_part(shape: u8, flags: u32) -> crate::ObjectGroup {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SEAT);
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.pcode = 1;
    part.shape.scale = [2.0, 2.0, 1.0];
    part.physics_shape_type = shape;
    part.flags = flags;
    part.sit_active_range = 0.0;
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }
}

/// A two-part linkset at the same position, whose seat is the child: the child
/// carries the pitch and the `0.5 0 0` offset the recording's child rows are
/// taken over, so 3757–3759's composition has figures an identity child would
/// leave as the callback's own.
fn linkset_seat() -> crate::ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(SEAT);
    root.group_position = [128.0, 128.0, 25.0];
    root.shape.pcode = 1;
    root.shape.scale = [2.0, 2.0, 1.0];
    root.link_num = 1;
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(CHILD);
    child.group_position = [128.0, 128.0, 25.0];
    child.shape.pcode = 1;
    child.shape.scale = [2.0, 2.0, 1.0];
    child.link_num = 2;
    child.offset = [0.5, 0.0, 0.0];
    child.rotation = CHILD_PITCH;
    child.physics_shape_type = 0;
    child.flags = PHYSICS;
    child.sit_active_range = 0.0;
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, child],
    }
}

/// A scene with one seat, an arrived viewer two metres away and the arrival's
/// packets drained. The viewer stands off the part so a sit ray has length, as
/// `JoltSitAvatar.cs` 85–92 requires.
fn sit_scene(group: crate::ObjectGroup) -> (Scene, Arc<ViewerFeed>, Uuid, u32) {
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    let agent = Uuid::from_u128(AGENT);
    let feed = open_stored_viewer(&mut scene, agent);
    let (reply, _stored) = pending();
    assert!(answer(
        Request::Arrive {
            agent,
            pose: pose_at([126.0, 128.0, 25.0]),
            look_at: [1.0, 0.0, 0.0],
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let seat = scene
        .objects
        .root_of_uuid(Uuid::from_u128(SEAT))
        .expect("the seat is admitted");
    let _ = feed.take_avatar_packets(usize::MAX);
    (scene, feed, agent, seat)
}

/// Drive one `AgentRequestSit` and take the packets it owed.
fn sit(scene: &mut Scene, feed: &Arc<ViewerFeed>, agent: Uuid) -> Vec<AvatarPacket> {
    apply(
        Inbound::SitRequest {
            agent,
            target: Uuid::from_u128(SEAT),
            offset: [0.0, 0.0, 0.0],
        },
        scene,
    );
    feed.take_avatar_packets(usize::MAX)
}

/// One seated answer for the seat the scene holds.
fn seated_answer(part_id: u32) -> SitResponse {
    SitResponse {
        status: STATUS_SEATED,
        part_id,
        offset: [0.0, 0.0, 0.5],
        orientation: [0.0, 0.0, 0.0, 1.0],
    }
}

/// 3681–3685: a part with no actor whose `PhysicsShapeType` is `none` is
/// refused with the modal alert, and the sit ends there. This is the refusal
/// the viewer's route was missing — it went straight to the position fallback
/// and seated the avatar.
#[test]
fn a_none_shape_part_with_no_actor_alerts_and_seats_nothing() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(PHYS_NONE, 0));
    let packets = sit(&mut scene, &feed, agent);
    assert_eq!(
        packets.len(),
        1,
        "the refusal owes one packet, the alert: {packets:?}"
    );
    let AvatarPacket::Alert(text) = &packets[0] else {
        panic!("expected the modal alert, got {:?}", packets[0]);
    };
    assert_eq!(
        *text, NO_SUITABLE_SURFACE_PHYSICS,
        "the pin's string carries the leading space"
    );
    assert!(
        scene.presences[&agent].seat.is_none(),
        "a refused sit seats nothing"
    );
    assert_eq!(scene.sit_out.len(), 0);
    assert_eq!(scene.sit_waiting.len(), 0);
    assert_eq!(
        scene.objects.root_of_uuid(Uuid::from_u128(SEAT)),
        Some(seat)
    );
}

/// 3686–3690: every other shape with no actor answers false and the direct
/// path seats. The refusal is the shape test, not a blanket one.
#[test]
fn a_phantom_part_with_no_actor_seats_at_the_fallback() {
    let (mut scene, feed, agent, _seat) = sit_scene(seat_part(0, 0));
    let packets = sit(&mut scene, &feed, agent);
    assert_eq!(
        packets.len(),
        2,
        "the response and the seated block: {packets:?}"
    );
    assert!(scene.presences[&agent].seat.is_some());
    assert!(scene.sit_out.is_empty() && scene.sit_waiting.is_empty());
}

/// 3694–3700 with `JoltScene.cs` 2483–2484's gate off: `SitAvatar` answers 0,
/// `PhysicsSit` returns false and core seats the avatar at the clicked point
/// itself — the base `PhysicsScene.SitAvatar`'s answer (380–383), and the one
/// the pin's BasicPhysics run gives.
#[test]
fn the_gate_off_leaves_an_actor_part_to_the_fallback() {
    let (mut scene, feed, agent, _seat) = sit_scene(seat_part(0, PHYSICS));
    scene.physics_sit_gate = false;
    give_an_actor(&mut scene);
    let packets = sit(&mut scene, &feed, agent);
    assert_eq!(packets.len(), 2, "the gate off seats at the fallback");
    assert!(scene.sit_out.is_empty() && scene.sit_waiting.is_empty());
}

/// 3694–3700 with the gate on and an actor: the query is queued, the sit stops
/// here on 3696's 1, and nothing seats until the answer lands.
#[test]
fn the_gate_on_queues_the_query_and_seats_nothing_yet() {
    let (mut scene, feed, agent, _seat) = sit_scene(seat_part(0, PHYSICS));
    scene.physics_sit_gate = true;
    give_an_actor(&mut scene);
    let packets = sit(&mut scene, &feed, agent);
    assert!(
        packets.is_empty(),
        "a dispatched sit owes nothing until its answer: {packets:?}"
    );
    assert_eq!(scene.sit_out.len(), 1, "the query is queued");
    assert!(scene.sit_waiting.is_empty());
    assert!(scene.presences[&agent].seat.is_none());
}

/// The frame thread never waits: [`submit_sit_rays`] is the sit pass the loop's
/// `hand_to_physics` calls, and it posts what the route queued to a real worker
/// and drains what came back, the whole round trip running without the frame
/// blocking on the query.
///
/// What it proves is narrow, and said here rather than left to the name. The
/// worker holds no body the sit ray resolves, so it answers the ignore status
/// (3718–3719) and all three assertions below are negative: they would hold
/// equally if the post were refused or the answer dropped, and a refused post is
/// what [`a_stopped_worker_drains_the_record_without_seating`] measures. A
/// positive delivery witness needs the worker to answer a status with an
/// observable effect, and the only hand-off found that gives it a body is
/// `sync_prim_bodies(_, _, true)`, which rewrites the stored group from the
/// worker's view — the seat then answers 1, and the block carries the relative
/// offset where its world position belongs (`-1.1650009 -0.98999786
/// 1.1499996` for a seat at 128 128 25). That is a gap in the prim hand-off
/// fixture rather than in this row, so it is recorded and not worked around.
/// The accepted-and-composed path is witnessed by
/// [`a_query_the_worker_has_not_answered_stays_in_the_record`], which puts a
/// posted query in the record, and by
/// [`an_answered_query_seats_through_the_completion_pass`], which composes one.
#[test]
fn the_dispatch_reaches_the_worker_and_an_ignore_answer_seats_nothing() {
    let (mut scene, feed, agent, _seat) = sit_scene(seat_part(0, PHYSICS));
    scene.physics_sit_gate = true;
    give_an_actor(&mut scene);
    sit(&mut scene, &feed, agent);
    assert_eq!(scene.sit_out.len(), 1);
    let physics = Physics::for_frame(1.0 / 11.0).expect("the physics worker starts");
    // The frame's own pass never blocks, so this spin is the test's and not the
    // frame's: `submit_sit_rays` is called until the worker's answer lands, one
    // yield per turn, under a wall-clock deadline. A fixed attempt count is what
    // made this red in `--release` and green in debug — the release test body
    // runs fast enough that 2000 turns and their 31 yields pass before the
    // worker thread is scheduled back, so the loop ran out of turns with the
    // query still in flight. Wall clock is the same in both profiles.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !(scene.sit_out.is_empty() && scene.sit_waiting.is_empty()) {
        submit_sit_rays(&physics, &mut scene);
        std::thread::yield_now();
        if std::time::Instant::now() >= deadline {
            break;
        }
    }
    let packets = feed.take_avatar_packets(usize::MAX);
    assert!(
        packets.is_empty(),
        "an ignore status owes nothing, and the worker's own answer is what \
         decided that: {packets:?}"
    );
    assert!(
        scene.sit_waiting.is_empty(),
        "the query was answered or dropped, and the deadline passed with {} \
         still in the record",
        scene.sit_waiting.len()
    );
    assert!(
        scene.presences[&agent].seat.is_none(),
        "an ignore status seats nothing"
    );
    drop(physics);
}

/// The composition's four statuses through the real completion pass: an ignore
/// answers nothing, a no-surface answers the alert, and a seated status seats
/// and answers the viewer with the composed response and the animation the
/// status picks (3785–3790).
#[test]
fn each_status_composes_what_the_pin_composes() {
    for (status, alert, seated, animation, row) in [
        (STATUS_IGNORE, false, false, "", "response-ignore-root"),
        (
            STATUS_NO_SURFACE,
            true,
            false,
            "",
            "response-no-surface-root",
        ),
        (STATUS_SEATED, false, true, "SIT", "response-seated-root"),
        (
            STATUS_WIDE_TOP,
            false,
            true,
            "SIT_GROUND",
            "response-wide-top-root",
        ),
    ] {
        // The pin's own row for this status over a root part. The literals the
        // assertions below hold to are the recording's, not this file's.
        let pin = recorded(row);
        assert_eq!(
            pin[STATUS_COLUMN],
            status.to_string(),
            "the status of {row}"
        );
        assert_eq!(
            pin[SEATED_COLUMN],
            if seated { "1" } else { "0" },
            "{row}: the pin seated the presence"
        );
        if seated {
            assert_eq!(
                pin[SIT_ANIMATION_COLUMN], animation,
                "{row}: 3785–3788 pick the sit animation from the status"
            );
            assert_eq!(
                figures::<3>(&pin, FIXTURE_POS_X, row),
                [0.0, 0.0, 0.5],
                "{row}: a root's recorded seat offset is the callback's own, its \
                 rotation being the identity"
            );
        }
        let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
        let mut answer = seated_answer(seat);
        answer.status = status;
        scene.physics_sit_response(agent, answer);
        let packets = feed.take_avatar_packets(usize::MAX);
        if !seated {
            assert!(
                scene.presences[&agent].seat.is_none(),
                "status {status} seats nothing"
            );
            assert_eq!(
                packets.len(),
                usize::from(alert),
                "status {status} owes the alert alone: {packets:?}"
            );
            if alert {
                let AvatarPacket::Alert(text) = &packets[0] else {
                    panic!("expected the alert, got {:?}", packets[0]);
                };
                assert_eq!(text, NO_SUITABLE_SURFACE_PHYSICS);
            }
            continue;
        }
        assert_eq!(
            packets.len(),
            2,
            "status {status}: the response and the block"
        );
        let AvatarPacket::SitResponse(response) = &packets[0] else {
            panic!("expected the sit response, got {:?}", packets[0]);
        };
        assert_eq!(response.sit_object.id, Uuid::from_u128(SEAT));
        assert_eq!(
            response.sit_transform.sit_position.to_array(),
            figures::<3>(&pin, FIXTURE_POS_X, row),
            "{row}: 3776's `m_pos` is the seat offset the pin recorded"
        );
        assert_eq!(
            response.sit_transform.sit_rotation.to_array(),
            figures::<4>(&pin, FIXTURE_ROT_X, row),
            "{row}: 3781's packet rotation is the root-composed one the pin recorded"
        );
        assert_eq!(
            scene.presences[&agent].pose.rotation,
            figures::<4>(&pin, FIXTURE_ROT_X, row),
            "{row}: 3775's `m_bodyRot` is the rotation the pin recorded, before \
             the root's compose"
        );
        assert_eq!(
            scene.presences[&agent].pose.position,
            figures::<3>(&pin, FIXTURE_WORLD_X, row),
            "{row}: the tracked world position is the seated `AbsolutePosition` \
             the getter derives"
        );
        let AvatarPacket::Full(full) = &packets[1] else {
            panic!("expected the seated block, got {:?}", packets[1]);
        };
        assert_eq!(full.velocity, [0.0, 0.0, 0.0], "3743–3744 zero both");
        assert!(scene.presences[&agent].seat.is_some());
        assert_eq!(
            scene.presences[&agent].body.sit_animation(),
            animation,
            "3785–3788 pick the sit animation from the status"
        );
    }
}

/// 3757–3759 and 3775–3778 over a linkset child: the child composes its own
/// rotation into the callback's orientation, turns the callback's seat offset
/// by that rotation and adds its own offset, before the root's. The recording's
/// child rows carry a 90° pitch and a `0.5 0 0` offset, so every one of those
/// has a figure an identity child would leave as the callback's own — which is
/// what makes comparing against them a test rather than a restatement.
#[test]
fn a_child_seat_composes_its_own_rotation_and_offset() {
    let (mut scene, feed, agent, root) = sit_scene(linkset_seat());
    let child = scene
        .objects
        .local_of_uuid(Uuid::from_u128(CHILD))
        .expect("the child is admitted");
    assert_ne!(
        child, root,
        "the seat under test is the child, not the root"
    );
    scene.physics_sit_response(agent, seated_answer(child));
    let packets = feed.take_avatar_packets(usize::MAX);

    const ROW: &str = "response-seated-child";
    let pin = recorded(ROW);
    assert_eq!(pin[SEATED_COLUMN], "1", "the pin seated the presence");
    // The recording's own figures, held against what the composition must do
    // rather than against decimals: a +90° pitch about x sends the callback's
    // `0 0 0.5` to −y, and the child's own `0.5 0 0` survives it on x. The
    // pin's y and z carry the rotation's float noise, so they are bounded and
    // not equalled here — the equality the row owes is against the packet and
    // the presence below, which read the same figures back.
    let pos = figures::<3>(&pin, FIXTURE_POS_X, ROW);
    assert_ne!(
        pos,
        [0.0, 0.0, 0.5],
        "{ROW}: 3758–3759 moved the seat off the callback's own offset"
    );
    assert_eq!(pos[0], 0.5, "{ROW}: 3759 added the child's own `0.5 0 0`");
    assert!(
        pos[1] < -0.49,
        "{ROW}: 3758 turned the callback's `0 0 0.5` by a +90° pitch about x, \
         which sends it to −y, got {pos:?}"
    );
    assert_ne!(
        figures::<4>(&pin, FIXTURE_ROT_X, ROW),
        [0.0, 0.0, 0.0, 1.0],
        "{ROW}: 3757 composed the child's rotation into the callback's identity"
    );

    assert_eq!(packets.len(), 2, "the response and the block");
    let AvatarPacket::SitResponse(response) = &packets[0] else {
        panic!("expected the sit response, got {:?}", packets[0]);
    };
    assert_eq!(
        response.sit_object.id,
        Uuid::from_u128(SEAT),
        "3780–3781 and 3557 name the linkset root, not the child"
    );
    assert_eq!(
        response.sit_transform.sit_position.to_array(),
        figures::<3>(&pin, FIXTURE_POS_X, ROW),
        "{ROW}: 3776's `m_pos` is the pin's child composition"
    );
    assert_eq!(
        response.sit_transform.sit_rotation.to_array(),
        figures::<4>(&pin, FIXTURE_ROT_X, ROW),
        "{ROW}: 3781's packet rotation is the root-composed one"
    );
    assert_eq!(
        scene.presences[&agent].pose.rotation,
        figures::<4>(&pin, FIXTURE_ROT_X, ROW),
        "{ROW}: 3775's `m_bodyRot` keeps the child-composed rotation, before the \
         root's compose"
    );
    assert_eq!(
        scene.presences[&agent].pose.position,
        figures::<3>(&pin, FIXTURE_WORLD_X, ROW),
        "{ROW}: the tracked position is the seated `AbsolutePosition` the getter \
         derives"
    );
    assert_eq!(
        scene.presences[&agent].body.sit_animation(),
        "SIT",
        "3785–3788 pick the animation from the status, as on a root"
    );
}

/// 3727–3729: the seat the callback names is gone, and the callback returns
/// without seating. The avatar is untouched and owes nothing.
#[test]
fn a_deleted_seat_answers_the_null_part_case() {
    let (mut scene, feed, agent, _seat) = sit_scene(seat_part(0, PHYSICS));
    let before = scene.presences[&agent].pose.position;
    scene.physics_sit_response(agent, seated_answer(u32::MAX));
    assert!(feed.take_avatar_packets(usize::MAX).is_empty());
    assert!(scene.presences[&agent].seat.is_none());
    assert_eq!(scene.presences[&agent].pose.position, before);
}

/// The avatar leaves while a query is in flight. The pin's callback would seat
/// a presence `RemoveClient` took; Ferroan's drops the answer instead, and the
/// record drains.
#[test]
fn an_answer_that_arrives_after_the_avatar_left_seats_nothing() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
    let (tx, rx) = std::sync::mpsc::channel();
    scene.sit_waiting.push(SitWait { agent, reply: rx });
    let _ = tx.send(Ok(seated_answer(seat)));
    scene.presences.remove(&agent);
    scene.deliver_sit_replies();
    assert!(feed.take_avatar_packets(usize::MAX).is_empty());
    assert!(scene.sit_waiting.is_empty(), "the record drains");
    assert!(!scene.presences.contains_key(&agent));
}

/// The completion pass end to end, from the query the viewer's route queued to
/// the seat the answered query composes. [`submit_sit_rays`]'s post is the only
/// thing this stands in for: a real worker holds no body for this part and
/// answers the ignore status instead, which
/// [`the_dispatch_reaches_the_worker_and_an_ignore_answer_seats_nothing`] drives
/// for real. What runs here is the loop's own call on a record that holds an
/// answer — the record drains, the composition seats, and the viewer owes its
/// response and its block.
#[test]
fn an_answered_query_seats_through_the_completion_pass() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
    scene.physics_sit_gate = true;
    give_an_actor(&mut scene);
    sit(&mut scene, &feed, agent);
    assert_eq!(scene.sit_out.len(), 1, "the route queued one query");
    let request = scene.sit_out.pop().expect("the queued query");
    let (tx, rx) = std::sync::mpsc::channel();
    scene.sit_waiting.push(SitWait {
        agent: request.agent,
        reply: rx,
    });
    let _ = tx.send(Ok(seated_answer(seat)));
    scene.deliver_sit_replies();
    assert!(scene.sit_waiting.is_empty(), "the record drains");
    assert!(scene.sit_out.is_empty());
    assert!(scene.presences[&agent].seat.is_some(), "the answer seats");
    let packets = feed.take_avatar_packets(usize::MAX);
    assert_eq!(packets.len(), 2, "the response and the seated block");
    let AvatarPacket::SitResponse(response) = &packets[0] else {
        panic!("expected the sit response, got {:?}", packets[0]);
    };
    assert_eq!(response.sit_object.id, Uuid::from_u128(SEAT));
    assert!(
        matches!(packets[1], AvatarPacket::Full(_)),
        "the seated block follows: {:?}",
        packets[1]
    );
}

/// A posted query the worker has not answered stays in the record. This is the
/// arm that keeps the frame thread from ever waiting for a sit ray, and the one
/// [`the_dispatch_reaches_the_worker_and_an_ignore_answer_seats_nothing`] cannot
/// reach: that worker holds no body for this seat and answers the ignore status
/// before the drain runs, so the record never shows it held. A query dropped
/// here instead of held loses the answer that lands later and the seat never
/// arrives, which is the row's "an answer arrives late" end.
#[test]
fn a_query_the_worker_has_not_answered_stays_in_the_record() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
    let (tx, rx) = std::sync::mpsc::channel();
    take_sit_answer(&mut scene, agent, rx);
    assert_eq!(
        scene.sit_waiting.len(),
        1,
        "the unanswered query is held, not dropped and not waited for"
    );
    assert_eq!(scene.sit_waiting[0].agent, agent);
    assert!(scene.sit_out.is_empty());
    assert!(
        feed.take_avatar_packets(usize::MAX).is_empty(),
        "a held query owes nothing yet"
    );
    // The answer that lands on a later turn composes then, and the record
    // drains: the held query is neither lost nor a wait the frame made.
    let _ = tx.send(Ok(seated_answer(seat)));
    scene.deliver_sit_replies();
    assert!(scene.sit_waiting.is_empty(), "the record drains");
    assert!(
        scene.presences[&agent].seat.is_some(),
        "the late answer seats"
    );
    assert_eq!(
        feed.take_avatar_packets(usize::MAX).len(),
        2,
        "the response and the seated block"
    );
}

/// A stopped worker answers nothing: the channel disconnects, the record
/// drains and no seat stays pending on a region that has stopped stepping.
#[test]
fn a_stopped_worker_drains_the_record_without_seating() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
    let (tx, rx) = std::sync::mpsc::channel::<Result<SitResponse, Refusal>>();
    scene.sit_waiting.push(SitWait { agent, reply: rx });
    let _ = tx.send(Err(Refusal::Stopped));
    drop(tx);
    scene.deliver_sit_replies();
    assert!(scene.sit_waiting.is_empty());
    assert!(feed.take_avatar_packets(usize::MAX).is_empty());
    assert!(scene.presences[&agent].seat.is_none());
    let _ = seat;
}

/// `region.sit-inflight`: the record is bounded, and a query past the bound is
/// refused with its readout and answered the way a missed sit ray is, so no
/// seat stays pending on a query that was never posted.
#[test]
fn the_in_flight_record_is_bounded_and_reports() {
    let (mut scene, feed, agent, _seat) = sit_scene(seat_part(0, PHYSICS));
    scene.physics_sit_gate = true;
    give_an_actor(&mut scene);
    for index in 0..SIT_INFLIGHT {
        assert!(
            scene.queue_physics_sit(SitRequest {
                agent,
                local: 1 + index as u32,
                camera: [0.0, 0.0, 0.0],
                offset: [0.0, 0.0, 0.0],
            }),
            "slot {index} takes"
        );
    }
    assert_eq!(scene.sit_out.len(), SIT_INFLIGHT);
    let packets = sit(&mut scene, &feed, agent);
    assert_eq!(
        packets.len(),
        1,
        "the refused query answers the missed-ray alert: {packets:?}"
    );
    let AvatarPacket::Alert(text) = &packets[0] else {
        panic!("expected the alert, got {:?}", packets[0]);
    };
    assert_eq!(text, NO_SUITABLE_SURFACE_PHYSICS);
    assert_eq!(
        scene.sit_out.len(),
        SIT_INFLIGHT,
        "the refused query is not queued"
    );
    assert!(scene.presences[&agent].seat.is_none());
}

/// `CanEnterLandPosition` (3703–3713) through `CanBeOnThisLand`
/// (`LandObject.cs` 809–830): an agent banned on the parcel, under the ban
/// line, is refused with its own alert and seats nothing. The estate's four
/// exemptions (811–821) are `ParcelMap::exempts`'s own, which the ban
/// enforcement rows pin; this case is the clause they feed.
#[test]
fn a_seat_the_land_channel_refuses_alerts_and_seats_nothing() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
    scene.parcels = Some(Arc::new(banned_cover()));
    // The seat is at 25 m, under the ban line's 100, so the ban list decides.
    scene.physics_sit_response(agent, seated_answer(seat));
    let packets = feed.take_avatar_packets(usize::MAX);
    assert_eq!(packets.len(), 1, "the refusal owes the alert alone");
    let AvatarPacket::Alert(text) = &packets[0] else {
        panic!("expected the alert, got {:?}", packets[0]);
    };
    assert_eq!(text, RESTRICTED_LAND_SIT);
    assert!(scene.presences[&agent].seat.is_none());
}

/// One parcel covering the region, owned by an agent nobody is, with `AGENT`
/// banned on it: the map `CanBeOnThisLand`'s ban clause refuses.
fn banned_cover() -> ParcelMap {
    let map = crate::parcels::test_parcel_cover(Uuid::from_u128(0x7199_7000), 0);
    let mut parcel: Parcel = map.parcels()[0].clone();
    parcel.flags |= USE_BAN_LIST;
    parcel.access.push(LandAccess {
        agent: Uuid::from_u128(AGENT),
        flags: ACCESS_BAN,
        expires: 0,
    });
    map.replaced(parcel.local_id, parcel)
        .expect("the covering parcel replaces")
}

/// Give the seat an actor in the frame's own record, the way `sync_prim_bodies`
/// leaves one after it places a body. The record is the read `PhysicsSit`'s
/// actor test makes; a hand-built entry keeps these cases off the native
/// worker, which
/// [`the_dispatch_reaches_the_worker_and_an_ignore_answer_seats_nothing`]
/// drives for real.
fn give_an_actor(scene: &mut Scene) {
    let seat = scene
        .objects
        .root_of_uuid(Uuid::from_u128(SEAT))
        .expect("the seat is admitted");
    let local = scene
        .objects
        .parts_of(seat)
        .map(|(part, _)| part.local_id)
        .expect("the seat resolves");
    scene.physics_placed.insert(
        seat,
        vec![ScenePrim {
            local,
            shape: ScenePrimShape::Bounds {
                half: [1.0, 1.0, 0.5],
            },
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            sensor: false,
            phantom: false,
            physical: false,
            convex: false,
            shape_none: false,
            dynamics: None,
            link_root: 0,
            friction: 0.5,
            restitution: 0.0,
            rotation_axis_locks: 0,
        }],
    );
}

/// The pin's own recording, `fixtures/physics-sit/responses.txt`: 12 rows over a
/// real TestScene presence at Pin10, written by `tools/physics-sit-oracle` and
/// held against the pin by `cargo xtask physics-sit verify`. 26 space-separated
/// columns under `#` comments; the file's header names every one, and the
/// positions this module reads are the constants below. The rows the recording
/// cannot state absolutely — the seat's LocalId — are recorded as a relation,
/// which is why `parented` is a flag and not a number.
const FIXTURE: &str = include_str!("../../../../../fixtures/physics-sit/responses.txt");
const FIXTURE_COLUMNS: usize = 26;
const STATUS_COLUMN: usize = 2;
const SEATED_COLUMN: usize = 7;
const FIXTURE_POS_X: usize = 8;
const FIXTURE_ROT_X: usize = 11;
const FIXTURE_WORLD_X: usize = 15;
const SIT_ANIMATION_COLUMN: usize = 22;
const ALERT_PACKET_COLUMN: usize = 24;
const ALERT_BYTES_COLUMN: usize = 25;

/// One recorded row by name, with every row's column count checked.
fn recorded(name: &str) -> Vec<String> {
    recorded_rows()
        .into_iter()
        .find(|columns| columns[0] == name)
        .unwrap_or_else(|| panic!("the recording carries no {name} row"))
}

/// The recording's rows in file order, comments and blanks skipped.
fn recorded_rows() -> Vec<Vec<String>> {
    FIXTURE
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| {
            let columns: Vec<String> = line.split(' ').map(str::to_owned).collect();
            assert_eq!(
                columns.len(),
                FIXTURE_COLUMNS,
                "a row of the recording carries {FIXTURE_COLUMNS} columns: {line:?}"
            );
            columns
        })
        .collect()
}

/// One recorded figure, which the oracle writes in the round-trippable `R`
/// format.
fn figure(columns: &[String], index: usize, row: &str) -> f32 {
    columns[index].parse().unwrap_or_else(|_| {
        panic!(
            "the {row} row's column {index:?} {:?} is not a number",
            columns[index]
        )
    })
}

/// One recorded vector or quaternion field, in the file's column order.
fn figures<const N: usize>(columns: &[String], first: usize, row: &str) -> [f32; N] {
    std::array::from_fn(|axis| figure(columns, first + axis, row))
}

/// A recorded alert field decoded, with the one trailing NUL the pin's builder
/// appends taken off the end. `Util.StringToBytes256` is `Utils.StringToBytes`
/// with a 255 cut (`Util.cs` 2880–2883) and the rule that cut answers is pinned
/// by `fixtures/alert-bytes`; what this compares is the field the pin recorded
/// against Ferroan's own constant, so a text that lost its leading space, a
/// period or the whole sentence fails here.
fn recorded_alert(field: &str) -> Vec<u8> {
    assert!(
        field.len().is_multiple_of(2),
        "the recorded alert field {field:?} is hex"
    );
    let bytes: Vec<u8> = (0..field.len())
        .step_by(2)
        .map(|pair| {
            u8::from_str_radix(&field[pair..pair + 2], 16)
                .unwrap_or_else(|_| panic!("the recorded alert field {field:?} is not hex"))
        })
        .collect();
    assert_eq!(
        bytes.last(),
        Some(&0),
        "the pin's builder ends the alert field with a NUL"
    );
    bytes[..bytes.len() - 1].to_vec()
}

/// The row's claim about its two alerts, against the bytes the pin wrote. 3685
/// and 3723's modal alert and 3581's agent alert are the same words: they differ
/// by the leading space and by the packet, and a recording that carried the sit
/// status alone could not tell them apart, so both are here as bytes.
#[test]
fn the_recorded_alert_bytes_are_the_pins_own() {
    // 3683–3685 and 3721–3725: the modal alert of a sit the physics engine
    // refused, from the part's own `none` shape with no actor and from a
    // status-zero answer alike. Both rows carry one field, and it is Ferroan's
    // constant plus the builder's NUL.
    for name in [
        "physics-sit-none-shape-no-actor",
        "response-no-surface-root",
        "response-no-surface-child",
    ] {
        let row = recorded(name);
        assert_eq!(
            row[ALERT_PACKET_COLUMN], "AlertMessage",
            "{name} rides the modal packet (3186–3192)"
        );
        assert_eq!(
            recorded_alert(&row[ALERT_BYTES_COLUMN]),
            NO_SUITABLE_SURFACE_PHYSICS.as_bytes(),
            "{name}: the pin's alert bytes are not Ferroan's constant"
        );
    }

    // 3579–3583: the manual sit a scripted-sit-only part refuses, the same words
    // with no leading space on the non-modal agent-alert packet (3232–3243),
    // which is `NO_SUITABLE_SURFACE` at frame.rs 1519. The bytes are the text the
    // sit code handed the sender; the "/" that sender prepends before the same
    // builder is `fixtures/alert-bytes`'s rule and not this row's.
    let agent = recorded("request-scripted-sit-only");
    assert_eq!(
        agent[ALERT_PACKET_COLUMN], "AgentAlertMessage",
        "the refusal rides the agent-alert packet"
    );
    assert_eq!(
        recorded_alert(&agent[ALERT_BYTES_COLUMN]),
        NO_SUITABLE_SURFACE.as_bytes(),
        "the pin's agent-alert bytes are not Ferroan's constant"
    );

    // The claim itself, on both sides: the leading space is the whole of the
    // text's difference, and the packet is the other half.
    assert_eq!(
        NO_SUITABLE_SURFACE_PHYSICS,
        format!(" {NO_SUITABLE_SURFACE}"),
        "Ferroan's two alerts differ by the leading space alone"
    );
    assert_ne!(
        recorded("response-no-surface-root")[ALERT_PACKET_COLUMN],
        agent[ALERT_PACKET_COLUMN],
        "and the two packets the pin records differ"
    );
}
