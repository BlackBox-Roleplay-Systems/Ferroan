// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q199a (P3.79a): the physics sit host against the pin's `PhysicsSit` and
//! `PhysicsSitResponse` (`ScenePresence.cs` 3673–3701 and 3716–3793 at Pin10),
//! driven through the viewer's real sit route and through the frame loop's own
//! hand-off, with the cases that need one driving the real physics worker's
//! placement, ray and answer.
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
    AVATAR_SIT_OFFSET, NO_SUITABLE_SURFACE_PHYSICS, SIT_INFLIGHT, SitRequest, SitWait,
    submit_sit_rays, take_sit_answer,
};
use crate::frame::run::reconcile_placed;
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
            active_group: None,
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
/// This drives that pass end to end over a real worker with every assertion
/// positive: the hand-off really places the seat's body, the worker really
/// holds it, the route really queues the query, the worker really answers a
/// status the composition seats on, and the delivered answer carries the
/// worker's own figures — the ignore status's bare return (3718–3719) could
/// produce none of them. The seat's answer is read synchronously with the same
/// inputs the route posts — the viewer's camera, the zero click offset and
/// core's avatar offset — and the delivered offset, rotation and block are
/// held against it, so the composition is witnessed against the worker's own
/// answer and not against a hand-built one.
///
/// The seated block's position is the answer's group-relative offset under the
/// root as its parent, which is the pin's own design: `CreateAvatarUpdateBlock`
/// writes the seated block's parent as the root's LocalId (7537–7541) and its
/// position as `m_pos`, and the recording's columns keep the two apart — the
/// relative `m_pos` at 8 and the world `AbsolutePosition` at 15. The tracked
/// pose position is the world one, which
/// [`each_status_composes_what_the_pin_composes`] holds against the recording.
#[test]
fn the_real_worker_seats_the_viewer_on_the_part_it_holds() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
    scene.physics_sit_gate = true;
    // A viewer that has sent its camera: the sit ray runs from the presence's
    // `camera_center` (`ScenePresence.cs` 3695). A fixture that never sent one
    // now leaves the camera where the pin's 1226-1227 puts it, at the arrival
    // pose rather than the origin (Q865), so the ray starts above the body
    // instead of under it — a part at the origin would still make it
    // degenerate and the worker would still ignore it, the pin's own guard
    // (`JoltSitAvatar.cs` 85–92), and not a missing body. This case sends one
    // either way, so what it reads is the update and not the arrival.
    let now = clock_ms(Instant::now());
    apply(
        Inbound::Agent {
            agent,
            update: camera_update(now, 1, [126.0, 128.0, 26.5]),
        },
        &mut scene,
    );
    let camera = scene.presences[&agent].body.view().camera_center;
    assert_eq!(
        camera,
        [126.0, 128.0, 26.5],
        "the viewer's camera is stored"
    );
    let physics = Physics::for_frame(1.0 / 11.0).expect("the physics worker starts");
    // The hand-off the region's own start runs (`run.rs` 437, the frame
    // loop's `hand_to_physics`): the seat's body is placed before the sit
    // asks for it.
    sync_prim_bodies(&physics, &mut scene, true);
    assert!(
        physics
            .scene_prim_state(seat)
            .expect("the worker answers")
            .is_some(),
        "the hand-off placed the seat's body in the worker"
    );
    assert!(
        scene.physics_placed.contains_key(&seat),
        "the record claims the placed body"
    );
    // The worker's own answer to the ray the route will post, read with the
    // same inputs.
    let raw = physics
        .sit_ray(seat, camera, [0.0, 0.0, 0.0], AVATAR_SIT_OFFSET)
        .expect("the worker answers the sit ray");
    assert!(
        matches!(raw.status, STATUS_SEATED | STATUS_WIDE_TOP),
        "the worker answers a status the composition seats on, got {}",
        raw.status
    );
    sit(&mut scene, &feed, agent);
    assert_eq!(scene.sit_out.len(), 1, "the route queued the query");
    // The frame's own pass never blocks, so this spin is the test's and not the
    // frame's: `submit_sit_rays` is called until the worker's answer lands, one
    // yield per turn, under a wall-clock deadline. A fixed attempt count is what
    // made a real-worker case red in `--release` and green in debug — the
    // release test body runs fast enough that the turns pass before the worker
    // thread is scheduled back. Wall clock is the same in both profiles.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !(scene.sit_out.is_empty() && scene.sit_waiting.is_empty()) {
        submit_sit_rays(&physics, &mut scene);
        std::thread::yield_now();
        if std::time::Instant::now() >= deadline {
            break;
        }
    }
    assert!(
        scene.sit_out.is_empty() && scene.sit_waiting.is_empty(),
        "the query was posted and answered within the deadline"
    );
    let packets = feed.take_avatar_packets(usize::MAX);
    assert_eq!(
        packets.len(),
        2,
        "the seat owes its response and its block: {packets:?}"
    );
    let AvatarPacket::SitResponse(response) = &packets[0] else {
        panic!("expected the sit response, got {:?}", packets[0]);
    };
    assert_eq!(
        response.sit_object.id,
        Uuid::from_u128(SEAT),
        "the response names the linkset root"
    );
    assert_eq!(
        response.sit_transform.sit_position.to_array(),
        raw.offset,
        "the delivered seat offset is the worker's own answer"
    );
    assert_eq!(
        response.sit_transform.sit_rotation.to_array(),
        raw.orientation,
        "the delivered rotation is the worker's own answer"
    );
    let held = scene.presences[&agent]
        .seat
        .as_ref()
        .expect("the seat is held");
    assert_eq!(
        held.offset, raw.offset,
        "the presence carries the worker's own offset"
    );
    assert_eq!(held.root_local, seat, "the block's parent is the root");
    let AvatarPacket::Full(full) = &packets[1] else {
        panic!("expected the seated block, got {:?}", packets[1]);
    };
    assert_eq!(
        full.position, raw.offset,
        "the seated block carries the group-relative offset"
    );
    assert_eq!(full.parent, seat, "the block's parent is the root");
    assert_eq!(
        scene.presences[&agent].body.sit_animation(),
        if raw.status == STATUS_WIDE_TOP {
            "SIT_GROUND"
        } else {
            "SIT"
        },
        "3785–3788 pick the sit animation from the status"
    );
    drop(physics);
}

/// The production hazard the record's reconciliation closes (Q199a): a part
/// the worker refused used to keep the frame's claim, the sit dispatched into
/// the ignore status — which `PhysicsSitResponse` 3718–3719 drops bare — and
/// the viewer stood with nothing, where main seated them at the clicked point.
/// The refusal driven here is the worker's own finite guard: a size that is
/// not finite answers `Bounds` in `place_prim`, and admission's clamp lets a
/// NaN scale through because both of its comparisons are false for NaN. The
/// sync's shortfall answer now corrects the record to the bodies the worker
/// holds, the part reads as the pin's no-actor part (3686–3690) and the
/// position fallback seats.
///
/// Before the reconciliation this test was red on every line: the record held
/// one claim against a worker that held no body, the route queued the query,
/// and the ignore left the seat empty and the viewer owed nothing.
#[test]
fn a_part_the_worker_refused_seats_at_the_fallback() {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(0x7199_0009);
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.scale = [f32::NAN; 3];
    let group = crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    };
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    let agent = Uuid::from_u128(0x7199_000A);
    let feed = open_stored_viewer(&mut scene, agent);
    let (reply, _stored) = pending();
    assert!(answer(
        Request::Arrive {
            agent,
            pose: pose_at([126.0, 128.0, 25.0]),
            look_at: [1.0, 0.0, 0.0],
            active_group: None,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _ = feed.take_avatar_packets(usize::MAX);
    let physics = Physics::for_frame(1.0 / 11.0).expect("the physics worker starts");
    scene.physics_sit_gate = physics.physics_sit();
    sync_prim_bodies(&physics, &mut scene, true);
    let local = scene
        .objects
        .local_of_uuid(Uuid::from_u128(0x7199_0009))
        .expect("the part is admitted");
    assert!(
        physics
            .scene_prim_state(local)
            .expect("the worker answers")
            .is_none(),
        "the worker refused the part's body"
    );
    assert!(
        !scene.physics_placed.contains_key(&local),
        "the refused part carries no claim: the record answers to the worker"
    );
    apply(
        Inbound::SitRequest {
            agent,
            target: Uuid::from_u128(0x7199_0009),
            offset: [0.0, 0.0, 0.0],
        },
        &mut scene,
    );
    let packets = feed.take_avatar_packets(usize::MAX);
    assert!(
        scene.sit_out.is_empty() && scene.sit_waiting.is_empty(),
        "no query was dispatched: the part has no actor"
    );
    assert_eq!(
        packets.len(),
        2,
        "the fallback's response and block: {packets:?}"
    );
    assert!(
        scene.presences[&agent].seat.is_some(),
        "the refused part seats at the fallback, as main does today"
    );
    drop(physics);
}

/// The no-actor branch a dropped claim reads (3681–3692), shared by the two
/// stopped-worker cases below: the `none` shape is refused with the modal alert
/// and seats nothing, and every other shape answers false so the position
/// fallback seats. Neither dispatches a query — the part has no actor, so there
/// is nothing to ask the worker about.
fn the_dropped_claim_reads_the_no_actor_branch(
    scene: &mut Scene,
    feed: &Arc<ViewerFeed>,
    agent: Uuid,
    alert: bool,
) {
    let packets = sit(scene, feed, agent);
    assert!(
        scene.sit_out.is_empty() && scene.sit_waiting.is_empty(),
        "no query was dispatched: the part has no actor"
    );
    if alert {
        assert_eq!(
            packets.len(),
            1,
            "3683–3685 owes the alert alone: {packets:?}"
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
            "the refused sit seats nothing"
        );
    } else {
        assert_eq!(
            packets.len(),
            2,
            "3686–3690 answers false, and the fallback's response and block \
             follow: {packets:?}"
        );
        assert!(
            scene.presences[&agent].seat.is_some(),
            "the position fallback seats"
        );
    }
}

/// The placement record's lossiest arm (Q199a), driven end to end: the worker
/// has stopped, the sync it cannot answer leaves the frame nothing to vouch
/// with, and every claim this call wrote goes with it. The sit route then reads
/// those parts as the pin reads a part with no actor (3681–3692), which is the
/// whole of the correction's point — before it, the claim the call had just
/// written would dispatch the query into the ignore status and the viewer would
/// stand with nothing.
///
/// [`Physics::stop`] is what leaves the handle answering the refusal a stopped
/// region answers. A region's own handle is owned by the frame thread and
/// dropped with it, so its worker reaches this state only by leaving on its
/// own; this is the drive the arm's contract has, and without it the arm has
/// none. The part is asserted to give the sync something to place first, so
/// what takes the claim back is the refusal and not an empty batch.
#[test]
fn a_stopped_worker_leaves_no_claim_and_the_sit_reads_the_no_actor_branch() {
    for (shape, alert) in [(PHYS_NONE, true), (0, false)] {
        let (mut scene, feed, agent, seat) = sit_scene(seat_part(shape, PHYSICS));
        assert!(
            !scene.objects.physics_prims(seat).is_empty(),
            "shape {shape}: the part gives the sync something to place"
        );
        let mut physics = Physics::for_frame(1.0 / 11.0).expect("the physics worker starts");
        physics.stop();
        sync_prim_bodies(&physics, &mut scene, true);
        assert!(
            !scene.physics_placed.contains_key(&seat),
            "shape {shape}: the sync the worker did not answer takes back the \
             claim the call wrote, so the part reads as one with no actor"
        );
        the_dropped_claim_reads_the_no_actor_branch(&mut scene, &feed, agent, alert);
    }
}

/// The reconcile's own lossiest arm (Q199a), one call later than the above: the
/// sync answered with a shortfall, and by the time the record is corrected the
/// worker has stopped, so [`Physics::scene_prim_states`] cannot answer and the
/// whole batch's claims go — an unread worker holds nothing the frame can vouch
/// for. The claims dropped here are a live worker's: the seat is really placed
/// and really claimed first, so what the arm takes back is a claim the worker
/// had vouched for and no longer can, and the sit reads the no-actor branch.
///
/// The answer is asserted beside the claims because the answer is the whole of
/// what the caller decides on: `false` is `sync_prim_bodies`'s unconfirmation of the
/// batch's locals, and the claims going back is not a settlement of the gate they were
/// placed with. The retry it owes is read off the set at the head of the next handoff
/// and not stored on the way out, no root being written down when a refusal happens.
/// The sync itself answered `Ok` and so the worker was alive one post earlier, and one
/// post is not enough to say the thread is gone — which is why the function's own gone
/// arm takes the claims back and still answers `false`. The window leaves no residue:
/// the next handoff's schedule marks the root each uncertain local answers to, the
/// record is rewritten from the descriptor, and the placement match then answers
/// `Err(Stopped)` and confirms the batch (Q932).
#[test]
fn a_reconcile_the_stopped_worker_cannot_answer_drops_the_claims() {
    for (shape, alert) in [(PHYS_NONE, true), (0, false)] {
        let (mut scene, feed, agent, seat) = sit_scene(seat_part(shape, PHYSICS));
        let mut physics = Physics::for_frame(1.0 / 11.0).expect("the physics worker starts");
        sync_prim_bodies(&physics, &mut scene, true);
        assert!(
            scene.physics_placed.contains_key(&seat),
            "shape {shape}: the live worker places the seat and the record \
             claims it, which is what the arm below has to take back"
        );
        physics.stop();
        let locals: Vec<u32> = scene.physics_placed[&seat]
            .iter()
            .map(|prim| prim.local)
            .collect();
        let answered = reconcile_placed(&physics, &mut scene, &[seat], &locals);
        assert!(
            !answered,
            "shape {shape}: a read the gone worker cannot answer is the caller's \
             unconfirmation and not a settlement, so the batch's locals stay \
             uncertain until the schedule names the root each of them answers to \
             — the function's answer is the whole of what its caller decides on"
        );
        assert!(
            !scene.physics_placed.contains_key(&seat),
            "shape {shape}: a read the gone worker cannot answer drops every \
             claim in the batch"
        );
        the_dropped_claim_reads_the_no_actor_branch(&mut scene, &feed, agent, alert);
    }
}

/// The reconcile's keep half (Q199a's second first-pass review): a mixed
/// batch over the real worker, the one case in the file where the entry
/// keeps a strict subset of its claims. Two placed parts in one root — the
/// finite box and a child whose scale is NaN, which admission's clamp lets
/// through (both of its comparisons are false for NaN) and the finite guard
/// refuses in `place_prim`, the same refusal
/// `a_part_the_worker_refused_seats_at_the_fallback` drives — so the sync
/// answers one-short and the reconcile keeps a partial entry: the refused
/// child's claim goes, the held root's survives beside it, and the entry is
/// not removed. Every other case here is a whole-batch loss, where an
/// unconditional clear of the entry passes; under that mutation the entry
/// goes, `part_has_actor` reads the held root as a no-actor part, and the
/// sit below takes the position fallback — two packets and a seat — instead
/// of the gate's silence and its queued query.
#[test]
fn a_mixed_batch_keeps_the_held_part_and_drops_only_the_refused_claim() {
    let mut root_part = crate::xml::blank_part();
    root_part.uuid = Uuid::from_u128(SEAT);
    root_part.group_position = [128.0, 128.0, 25.0];
    root_part.shape.pcode = 1;
    root_part.shape.scale = [2.0, 2.0, 1.0];
    root_part.link_num = 1;
    root_part.flags = PHYSICS;
    root_part.sit_active_range = 0.0;
    let mut child_part = crate::xml::blank_part();
    child_part.uuid = Uuid::from_u128(CHILD);
    child_part.group_position = [128.0, 128.0, 25.0];
    child_part.shape.pcode = 1;
    child_part.shape.scale = [f32::NAN; 3];
    child_part.link_num = 2;
    child_part.offset = [0.5, 0.0, 0.0];
    child_part.flags = PHYSICS;
    child_part.sit_active_range = 0.0;
    let group = crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root_part, child_part],
    };
    let (mut scene, feed, agent, root) = sit_scene(group);
    scene.physics_sit_gate = true;
    let child = scene
        .objects
        .local_of_uuid(Uuid::from_u128(CHILD))
        .expect("the child is admitted");
    assert_ne!(child, root, "the refused part is the child, not the root");
    let physics = Physics::for_frame(1.0 / 11.0).expect("the physics worker starts");
    // The hand-off the region's own start runs (`run.rs` 437, the frame
    // loop's `hand_to_physics`): the sync places the finite root, refuses
    // the NaN child and answers one-short, which is what brings the
    // reconcile. No heartbeat runs, so the root keeps its own body and the
    // refused child never joins a weld.
    sync_prim_bodies(&physics, &mut scene, true);
    assert!(
        physics
            .scene_prim_state(root)
            .expect("the worker answers")
            .is_some(),
        "the finite root's body is placed"
    );
    assert!(
        physics
            .scene_prim_state(child)
            .expect("the worker answers")
            .is_none(),
        "the NaN-scale child is refused by the finite guard"
    );
    // The keep half: the entry survives with the held part's claim and
    // without the refused one.
    let entry = scene
        .physics_placed
        .get(&root)
        .expect("the held part's entry survives the partial reconcile");
    assert_eq!(
        entry.len(),
        1,
        "the entry keeps one of the batch's two claims"
    );
    assert_eq!(
        entry[0].local, root,
        "the held part keeps its claim; the refused child's is gone"
    );
    // The sit on the held part still dispatches through the gate: the query
    // is queued and the sit stops on 3696's 1, where the no-actor branch's
    // false would run the position fallback and owe the response and block.
    let packets = sit(&mut scene, &feed, agent);
    assert!(
        packets.is_empty(),
        "a dispatched sit owes nothing until its answer: {packets:?}"
    );
    assert_eq!(scene.sit_out.len(), 1, "the query is queued for the worker");
    assert!(scene.sit_waiting.is_empty());
    assert!(
        scene.presences[&agent].seat.is_none(),
        "nothing seats until the answer lands"
    );
    drop(physics);
}

/// The window between the part becoming visible and the loop's next hand-off:
/// the record holds nothing yet, so the sit reads the part as the pin's
/// no-actor part and the position fallback seats — the answer 3686–3690 gives
/// for every shape but `none`. The pin has no such window — `AttachToScene`
/// runs `ApplyPhysics` synchronously (`SceneObjectGroup.cs` 2378) — and its
/// no-actor parts get the same false, so the window's seat matches the pin's
/// no-actor seat and diverges from none of its branches. The placed half of
/// the window is [`the_real_worker_seats_the_viewer_on_the_part_it_holds`],
/// which syncs first and seats through the worker.
#[test]
fn a_sit_before_the_placement_seats_at_the_fallback() {
    let (mut scene, feed, agent, _seat) = sit_scene(seat_part(0, PHYSICS));
    scene.physics_sit_gate = true;
    assert!(
        scene.physics_placed.is_empty(),
        "the hand-off has not run: nothing placed and nothing claimed"
    );
    let packets = sit(&mut scene, &feed, agent);
    assert_eq!(packets.len(), 2, "the fallback's response and block");
    assert!(scene.presences[&agent].seat.is_some());
    assert!(
        scene.sit_out.is_empty() && scene.sit_waiting.is_empty(),
        "no query was dispatched"
    );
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
        // 3781's packet rotation and 3775's `m_bodyRot` are two computed
        // fields — the root-composed one and the pre-root one — and every
        // recorded case carries an identity root, so both equal the one
        // recorded figure here and these two assertions cannot tell them
        // apart; the swap is witnessed invisible in
        // [docs/found/Q199a.md](../../../../../docs/found/Q199a.md).
        assert_eq!(
            response.sit_transform.sit_rotation.to_array(),
            figures::<4>(&pin, FIXTURE_ROT_X, row),
            "{row}: 3781's packet rotation is the one the pin recorded"
        );
        assert_eq!(
            scene.presences[&agent].pose.rotation,
            figures::<4>(&pin, FIXTURE_ROT_X, row),
            "{row}: 3775's `m_bodyRot` is the rotation the pin recorded"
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
    // As on the root rows: the identity root makes the packet's and the
    // pose's computed figures coincide, so the root's compose is not
    // witnessed here (docs/found/Q199a.md records the gap). The child's
    // compose is witnessed — the pitch below and the recording's child row
    // pin it, and skipping it reddens this test.
    assert_eq!(
        response.sit_transform.sit_rotation.to_array(),
        figures::<4>(&pin, FIXTURE_ROT_X, ROW),
        "{ROW}: 3781's packet rotation is the one the pin recorded"
    );
    assert_eq!(
        scene.presences[&agent].pose.rotation,
        figures::<4>(&pin, FIXTURE_ROT_X, ROW),
        "{ROW}: 3775's `m_bodyRot` keeps the child-composed rotation"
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
    // 7537–7541's `parentPart.ParentGroup.LocalId`, over a seat that is a
    // child: the block's parent and the presence's stored root are the **root's**
    // local id, and neither is the seat part's own — 3750's `ParentID`, which
    // differs from it here and is the one this pair of assertions tells apart.
    // Every other case in this file seats a one-part group, where the root *is*
    // the part and a write of the part's own id would pass them too, so this is
    // the only place the distinction is witnessed.
    let AvatarPacket::Full(full) = &packets[1] else {
        panic!("expected the seated block, got {:?}", packets[1]);
    };
    let held = scene.presences[&agent]
        .seat
        .as_ref()
        .expect("the seat is held");
    assert_eq!(
        full.parent, root,
        "{ROW}: the block's parent is the group root's local id, not the seat \
         part's (7537–7541)"
    );
    assert_ne!(
        full.parent, child,
        "{ROW}: the block's parent is not 3750's `ParentID`, the seat part's own"
    );
    assert_eq!(
        held.root_local, root,
        "{ROW}: the presence carries the root's local id for the block to read"
    );
    assert_ne!(
        held.root_local, child,
        "{ROW}: the presence does not carry the seat part's own local id"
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
/// thing this stands in for:
/// [`the_real_worker_seats_the_viewer_on_the_part_it_holds`] drives the real
/// worker, where the placed body answers a seated status and the delivered
/// figures are the worker's own. What runs here is the loop's own call on a
/// record that holds an answer — the record drains, the composition seats, and
/// the viewer owes its response and its block.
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
/// arm that keeps the frame thread from ever waiting for a sit ray, and the
/// real worker's round trip rides on it: [`submit_sit_rays`]'s post answers on
/// the receiver whenever the worker gets to it, so
/// [`the_real_worker_seats_the_viewer_on_the_part_it_holds`]'s drain loop runs
/// this arm's turns until the answer lands. A query dropped here instead of
/// held loses the answer that lands later and the seat never arrives, which is
/// the row's "an answer arrives late" end.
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

/// A post the worker's queue refused never ran its ray, and the route already
/// answered the viewer that the sit is in flight (3696's 1), so the refusal
/// owes the reply a missed sit ray gives: the status-zero alert, no seat and
/// nothing held. The channel that died with the worker is the other registered
/// arm and this test pins both halves: the refusal answers, the dead channel
/// stays silent. The receivers are hand-built, as
/// [`a_stopped_worker_drains_the_record_without_seating`]'s are, because a
/// real worker's queue refusal cannot be made to land deterministically.
#[test]
fn a_refused_post_answers_the_viewer_the_missed_ray_does() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
    let (tx, rx) = std::sync::mpsc::channel::<Result<SitResponse, Refusal>>();
    let _ = tx.send(Err(Refusal::Full));
    drop(tx);
    take_sit_answer(&mut scene, agent, rx);
    let packets = feed.take_avatar_packets(usize::MAX);
    assert_eq!(
        packets.len(),
        1,
        "the refused post answers the alert alone: {packets:?}"
    );
    let AvatarPacket::Alert(text) = &packets[0] else {
        panic!("expected the alert, got {:?}", packets[0]);
    };
    assert_eq!(text, NO_SUITABLE_SURFACE_PHYSICS);
    assert!(
        scene.sit_waiting.is_empty(),
        "the refused query is not held"
    );
    assert!(scene.presences[&agent].seat.is_none());

    let (tx, rx) = std::sync::mpsc::channel::<Result<SitResponse, Refusal>>();
    drop(tx);
    take_sit_answer(&mut scene, agent, rx);
    assert!(
        feed.take_avatar_packets(usize::MAX).is_empty(),
        "the dead channel owes nothing: its query dies with it"
    );
    assert!(scene.sit_waiting.is_empty());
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
/// enforcement rows pin; this case is the clause they feed. The alert is held
/// against the pin's own literal, not against the constant it ports: the
/// oracle cannot record this string (`TestLandChannel` answers the synthetic
/// `NO LAND` parcel, so the ban clause never fires there —
/// [docs/found/Q199a.md](../../../../../docs/found/Q199a.md)'s land-channel
/// bullet), and an assertion importing the constant would compare it with
/// itself.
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
    // Transcribed from `ScenePresence.cs` 3734 at Pin10, leading space and
    // all: a constant that lost either fails here.
    assert_eq!(text, " Sit position on restricted land, try another spot");
    assert!(scene.presences[&agent].seat.is_none());
}

/// The ban line is the configured height, not the pin's default as a constant
/// (Q704): `CanBeOnThisLand`'s 823 reads the channel's `BanLineSafeHeight`,
/// the scene's channel is the `LandManagementModule` itself
/// (`LandManagementModule.cs` 160), and the module's field is the one 146's
/// ini read wrote — so a region's configured height decides the seat, the way
/// the enforcement ceiling reads the same field. This is the refusal's own
/// scene with the line at 20 m: the seat at 25 m clears it and the
/// composition runs, where the default 100 — and any constant standing in
/// for it — would refuse the same seat. The oracle records neither answer:
/// `TestLandChannel` hardcodes `BanLineSafeHeight` to `100f`
/// (`TestLandChannel.cs` 44), as the land-channel bullet in
/// [docs/found/Q199a.md](../../../../../docs/found/Q199a.md) records, so this
/// case is hand-built against the pin's line like its refusal sibling, and
/// the configured value arrives on the scene's `ban_lines` the way the
/// region's install does.
#[test]
fn a_seat_above_the_configured_ban_line_is_not_refused() {
    let (mut scene, feed, agent, seat) = sit_scene(seat_part(0, PHYSICS));
    scene.parcels = Some(Arc::new(banned_cover()));
    scene.ban_lines.safe_height = 20.0;
    // The seat is at 25 m, above the configured line of 20, so the ban list
    // never decides and the answer composes.
    scene.physics_sit_response(agent, seated_answer(seat));
    assert!(
        scene.presences[&agent].seat.is_some(),
        "above the configured line the seat composes"
    );
    let packets = feed.take_avatar_packets(usize::MAX);
    assert_eq!(
        packets.len(),
        2,
        "the response and the seated block, and no restricted alert"
    );
    let AvatarPacket::SitResponse(response) = &packets[0] else {
        panic!("expected the sit response, got {:?}", packets[0]);
    };
    assert_eq!(response.sit_object.id, Uuid::from_u128(SEAT));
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
/// worker, which [`the_real_worker_seats_the_viewer_on_the_part_it_holds`]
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
            wants_contact_events: false,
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
/// The row's kind: 1 is `PhysicsSitResponse` called directly, 2 is
/// `PhysicsSit(part, Vector3.Zero)` and 3 is `HandleAgentRequestSit` — the
/// header's own numbering.
const KIND_COLUMN: usize = 1;
/// `PhysicsSit`'s own bool, which only the kind-2 rows carry; the kind-1 and
/// kind-3 rows' 0 is the void call's.
const RETURNED_COLUMN: usize = 6;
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

/// The recording's `returned` column is `PhysicsSit`'s own bool — the oracle
/// calls `sp.PhysicsSit(part, Vector3.Zero)` — and the two no-actor rows
/// carry it: 1 for the `none` shape, whose refusal 3683–3685 ends the sit
/// with the alert, and 0 for every other shape, whose 3686–3690 false lets
/// the position fallback seat. This holds the route's own bool against the
/// column through the door the route runs. The observables the two answers
/// leave are the existing no-actor tests', and the kind-3 row's 0 is the void
/// call's: its scripted-sit-only refusal (3579–3583) runs at
/// `HandleAgentRequestSit`, before `PhysicsSit` is reached at all.
#[test]
fn the_returned_column_is_the_bool_the_route_answers() {
    for (row, shape, expect) in [
        ("physics-sit-none-shape-no-actor", PHYS_NONE, true),
        ("physics-sit-prim-shape-no-actor", 0u8, false),
    ] {
        let (mut scene, feed, agent, _seat) = sit_scene(seat_part(shape, 0));
        let root = scene
            .objects
            .root_of_uuid(Uuid::from_u128(SEAT))
            .expect("the seat is admitted");
        let (part, root_part) = scene.objects.parts_of(root).expect("the seat resolves");
        let returned = scene.physics_sit_seat(agent, &part, &root_part, [0.0, 0.0, 0.0]);
        let pin = recorded(row);
        assert_eq!(
            pin[KIND_COLUMN], "2",
            "{row}: only the kind-2 rows carry the bool"
        );
        assert_eq!(
            pin[RETURNED_COLUMN],
            if expect { "1" } else { "0" },
            "{row}: the recording's own column"
        );
        assert_eq!(
            returned, expect,
            "{row}: PhysicsSit's bool is the recording's returned column"
        );
        let packets = feed.take_avatar_packets(usize::MAX);
        if expect {
            assert_eq!(
                packets.len(),
                1,
                "{row}: the none-shape refusal owes the alert alone"
            );
            let AvatarPacket::Alert(text) = &packets[0] else {
                panic!("expected the alert, got {:?}", packets[0]);
            };
            assert_eq!(*text, NO_SUITABLE_SURFACE_PHYSICS);
        } else {
            assert!(
                packets.is_empty(),
                "{row}: the false answer owes nothing at this door: {packets:?}"
            );
        }
        assert!(
            scene.presences[&agent].seat.is_none(),
            "{row}: the door seats nothing itself"
        );
    }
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
    // which is `NO_SUITABLE_SURFACE` at frame.rs 1759. The bytes are the text the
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
