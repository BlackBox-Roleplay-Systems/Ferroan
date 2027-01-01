// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q199b (P3.79b): the stand pose against the pin's `StandUp`
//! (`ScenePresence.cs` 3334–3436, its pose 3358–3414 at Pin10), and the doors
//! Ferroan's stand runs behind it — [`Scene::stand_up_presence`], the NPC's, and
//! the viewer's [`Scene::clear_seat`] and
//! [`Scene::release_object_seat_after_stand`], which is the half this row adds.
//! All three gather through [`Scene::stand_pose_for`] and compute through the
//! one [`crate::sit::stand_pose`].
//!
//! The figures the pin wrote — every term 3361–3414 reads and the pose it
//! answers, over nine cases — are the recording `fixtures/stand-pose/stand.txt`,
//! written by `tools/stand-pose-oracle` from a real TestScene presence at Pin10
//! (`cargo xtask stand-pose generate|verify`).
//! [`every_recorded_stand_pose_matches_the_recompute`] holds all nine against the
//! port's own computation at exact equality, which is the D150 compare: the
//! frame's tests below compare a Ferroan constant against that same constant, so
//! on their own they would prove the routes agree with each other and nothing
//! else. What they add is the gather — that `stand_pose_for` reads the seat
//! record, the pose's rotation store and the two heights off live state — and
//! the route's observables, which the recording cannot carry because
//! `TestClient` has no avatar-data hook to count a broadcast through
//! (docs/found/Q199b.md).

use super::*;

use std::sync::Arc;

use crate::animation::Movement;
use crate::sit::StandPoseFacts;

/// `HandleAgentRequestSit` (3569–3605) seating on the part.
const ROUTE_SIT: i64 = 1;
/// `HandleAgentSitOnGround` (3943–3957) seating nothing.
const ROUTE_GROUND: i64 = 2;
/// The height the default-case viewer arrives at, which is the pin's
/// `AddToPhysicalScene` default (5540–5542) and gives the 1.05 the sit keeps.
const DEFAULT_HEIGHT: f32 = 1.9;
/// The `m_sitAvatarHeight` field's initial (`ScenePresence.cs` 370), which a
/// route that never sampled left the stand to lift by.
const HEIGHT_FIELD_INITIAL: f32 = 2.0;
/// The tolerance for a comparison that subtracts two positions sharing a ~26
/// metre base and so cancels the low bits of the lift it is measuring. Every
/// figure read straight off the recording is held at exact equality; see
/// `the_sit_keeps_the_size_the_stand_lifts_by` for the one case that is not.
const POSITION_TOLERANCE: f32 = 1.0e-5;

/// The agent and the seat every case here arrives on, so a mutation that reads
/// the wrong presence shows up in the assertion rather than in a pose.
const AGENT: u128 = 0x7199_B001;
const SEAT: u128 = 0x7199_C001;

fn seat_uuid() -> Uuid {
    Uuid::from_u128(SEAT)
}

/// One recorded row of `fixtures/stand-pose/stand.txt`. Every figure is a
/// read-back off the pin's own objects — the stored rotations, the group's
/// absolute position, the presence's `m_pos` and `m_bodyRot` after the sit —
/// and not the case's constants, so both sides consume the same bits.
struct Row {
    name: String,
    route: i64,
    child: bool,
    sit_target: bool,
    /// `part.ParentGroup.AbsolutePosition` (3362).
    group_absolute: [f32; 3],
    /// `part.ParentGroup.RootPart.RotationOffset` (3361).
    root_rotation: [f32; 4],
    /// The presence's `m_pos` after the sit (3362).
    seat_offset: [f32; 3],
    /// The presence's `m_bodyRot` after the sit (3364).
    body_rotation: [f32; 4],
    /// `part.GetWorldPosition()` (3390).
    part_position: [f32; 3],
    /// `part.GetWorldRotation()` (3392).
    part_rotation: [f32; 4],
    /// `part.StandOffset` (3368), whose being zero picks the branch.
    stand_offset: [f32; 3],
    /// `PhysicsActor.Size.Z * 0.5` (3500–3501), which 3386 lifts by.
    sit_avatar_height: f32,
    /// `Appearance.AvatarHeight` (3408), which 3409 lifts by.
    appearance_height: f32,
    /// `m_pos` after the stand (3414), read back as `OffsetPosition`.
    pose: [f32; 3],
    /// `m_bodyRot` after the stand (3365), read back as `Rotation`.
    pose_rotation: [f32; 4],
}

impl Row {
    /// The terms [`crate::sit::stand_pose`] reads, in the pin's own order.
    fn facts(&self) -> StandPoseFacts {
        StandPoseFacts {
            root_rotation: self.root_rotation,
            group_absolute: self.group_absolute,
            seat_offset: self.seat_offset,
            body_rotation: self.body_rotation,
            stand_offset: self.stand_offset,
            part_position: self.part_position,
            part_rotation: self.part_rotation,
            sit_avatar_height: self.sit_avatar_height,
            appearance_height: Some(self.appearance_height),
        }
    }

    /// The height the stand adds on top of the point its own branch stands from:
    /// `gabs + seat` on the zero-`StandOffset` branch and `part + soff` on the
    /// stand-offset one. A relation between recorded columns rather than a pose,
    /// so it carries the rounding of the sum it is read off and is compared with
    /// a tolerance.
    fn lift(&self) -> f32 {
        let base = if self.stand_offset == [0.0, 0.0, 0.0] {
            self.group_absolute[2] + self.seat_offset[2]
        } else {
            self.part_position[2] + self.stand_offset[2]
        };
        self.pose[2] - base
    }
}

fn take<T: std::str::FromStr>(token: &str, name: &str, what: &str) -> T {
    token.parse().unwrap_or_else(|_| {
        panic!(
            "the {what} column {token:?} of the {} row is not a number",
            name
        )
    })
}

fn flag(token: &str, name: &str, what: &str) -> bool {
    match take::<i64>(token, name, what) {
        0 => false,
        1 => true,
        other => panic!("the {name} row's {what} flag is {other}"),
    }
}

/// The recording's rows in file order. The layout is the oracle's
/// (`tools/stand-pose-oracle/Program.cs`): the name, the route and the two case
/// flags, then every term the stand reads — the group's absolute position and
/// root rotation, the presence's seat offset and body rotation, the part's world
/// position and rotation, its stand offset, the two heights — then the pose and
/// the pose rotation, 47 columns with floats in the round-trippable `R` format.
/// The seven observables the pin's own sit/stand tests assert are in the file's
/// header and are not parsed here: the broadcast count is Ferroan's and
/// [`the_viewer_stand_sends_one_update_to_viewers`] owns it, and the rest are the
/// oracle's census, which `verify` holds by comparing the whole file.
fn rows() -> Vec<Row> {
    let fixture = include_str!("../../../../../fixtures/stand-pose/stand.txt");
    let mut rows = Vec::new();
    for line in fixture.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let columns: Vec<&str> = line.split(' ').collect();
        assert_eq!(columns.len(), 47, "the row carries 47 columns: {line:?}");
        let name = columns[0].to_owned();
        let route = take(columns[1], &name, "sit_route");
        assert!(
            route == ROUTE_SIT || route == ROUTE_GROUND,
            "the {name} row's sit_route is {route}"
        );
        let f = |i: usize| -> f32 { take(columns[i], &name, "figure") };
        let vec3 = |base: usize| -> [f32; 3] { [f(base), f(base + 1), f(base + 2)] };
        let quat = |base: usize| -> [f32; 4] { [f(base), f(base + 1), f(base + 2), f(base + 3)] };
        // Columns 4..7 are the presence's position before the sit, which only
        // the oracle's own range check reads. They are parsed so that a shift in
        // the layout fails here rather than three assertions further on.
        let _before = vec3(4);
        let group_absolute = vec3(7);
        let root_rotation = quat(10);
        let seat_offset = vec3(14);
        let body_rotation = quat(17);
        let part_position = vec3(21);
        let part_rotation = quat(24);
        let stand_offset = vec3(28);
        let sit_avatar_height = f(31);
        let appearance_height = f(32);
        let pose = vec3(33);
        let pose_rotation = quat(36);
        let child = flag(columns[2], &name, "child");
        let sit_target = flag(columns[3], &name, "sit_target");
        let row = Row {
            name,
            route,
            child,
            sit_target,
            group_absolute,
            root_rotation,
            seat_offset,
            body_rotation,
            part_position,
            part_rotation,
            stand_offset,
            sit_avatar_height,
            appearance_height,
            pose,
            pose_rotation,
        };
        // The layout check that costs nothing: a root part's world position is
        // the group's absolute position and a member's is not, so the `child`
        // flag and those two columns must agree on every row. A column order
        // read wrong puts them in disagreement.
        assert_eq!(
            row.child,
            row.part_position != row.group_absolute,
            "the {} row's child flag and its part's world position disagree",
            row.name
        );
        // The `sit_target` column is 3503's test at the sit — the part carrying
        // an explicit sit target — and it is independent of the stand offset,
        // which is 3369's test at the stand: `stand-sit-target-root` carries a
        // target and no offset and `stand-offset-tall` carries both, so the two
        // columns pick two different branches of the pose. A ground sit seats
        // nothing, so 3503 never runs on it.
        if row.route == ROUTE_GROUND {
            assert!(
                !row.sit_target,
                "the {} row is a ground sit and seats nothing, so 3503's \
                 sit-target test never ran on it",
                row.name
            );
        }
        // And the actor box is the appearance height plus `AVBOXAJUST` 0.2,
        // floored at `AVBOXMINZ` 1.2 and halved by 3500–3501 — the relation the
        // oracle's header states, read back off the two height columns. It holds
        // on every row whose box was built from the appearance the stand reads,
        // and on the one row that changed the appearance afterwards it must
        // *not*: `SetSize` (488–514) does not rebuild a held actor's box, so
        // `stand-offset-tall` keeps the arrival height's 2.1 box beside a 2.4
        // appearance and its two lifts differ by the 0.675 the row records. A
        // grid where the relation held on that row too would be a recording of a
        // rebuilt box, which is the one thing the row exists to say did not
        // happen, and `the_two_branches_lift_by_different_heights` reads the
        // divergence rather than the relation.
        let box_z = (row.appearance_height + 0.2).max(1.2);
        let arrival_box_z = (DEFAULT_HEIGHT + 0.2).max(1.2);
        if row.appearance_height == DEFAULT_HEIGHT {
            assert!(
                (row.sit_avatar_height - box_z * 0.5).abs() < 1.0e-6,
                "the {} row's sit height is {} and its appearance's box halves to {}",
                row.name,
                row.sit_avatar_height,
                box_z * 0.5
            );
        } else {
            assert!(
                row.sit_avatar_height != box_z * 0.5
                    && (row.sit_avatar_height - arrival_box_z * 0.5).abs() < 1.0e-6,
                "the {} row's appearance is {} and its sit height is {}, so its box \
                 is neither the appearance's {} nor the arrival height's {}",
                row.name,
                row.appearance_height,
                row.sit_avatar_height,
                box_z * 0.5,
                arrival_box_z * 0.5
            );
        }
        rows.push(row);
    }
    assert!(
        rows.len() >= 9,
        "the fixture carries {} rows and the grid has nine",
        rows.len()
    );
    // Both branches of the pose are recorded: 3369's test is on `soff`, not on
    // the sit target, so a grid with no explicit sit target would still cover
    // both lift branches and never cover 3503's.
    assert!(
        rows.iter().any(|row| row.sit_target),
        "no row carries an explicit sit target, so 3503-3507's branch at the \
         sit is not recorded"
    );
    rows
}

fn row_named<'a>(rows: &'a [Row], name: &str) -> &'a Row {
    rows.iter()
        .find(|row| row.name == name)
        .unwrap_or_else(|| panic!("the fixture carries no {name} row"))
}

/// The recompute the whole row rests on: [`crate::sit::stand_pose`] over each
/// recorded row's own input columns answers that row's recorded pose, at exact
/// equality. A term that moved in the pin — the 0.65 step, the 0.1, the
/// yaw-only normalisation at 3373–3385, the order of 3362's two factors, the
/// 3392 local that never re-writes 3365's field — fails here on the pin's
/// figures and not on a transcription of them.
#[test]
fn every_recorded_stand_pose_matches_the_recompute() {
    let rows = rows();
    for row in &rows {
        if row.route == ROUTE_GROUND {
            // 3338's `satOnObject` false: 3344–3415 does not run, so the pose
            // is the presence's own figures carried through untouched and the
            // only write 3417–3418 makes is the actor's. The pin's
            // `TestSitAndStandOnGround` (217–235) asserts exactly that pair.
            assert_eq!(
                row.pose, row.seat_offset,
                "the {} row's ground stand moved the position",
                row.name
            );
            assert_eq!(
                row.pose_rotation, row.body_rotation,
                "the {} row's ground stand moved the rotation",
                row.name
            );
            continue;
        }
        let pose = crate::sit::stand_pose(&row.facts());
        assert_eq!(
            pose.position, row.pose,
            "the {} row's position: Ferroan computed {:?}, the pin recorded {:?}",
            row.name, pose.position, row.pose
        );
        assert_eq!(
            pose.rotation, row.pose_rotation,
            "the {} row's rotation: Ferroan computed {:?}, the pin recorded {:?}",
            row.name, pose.rotation, row.pose_rotation
        );
    }
}

/// The two branches read different heights, and the recording carries both at
/// the same default height: `stand-no-target-root` (zero `soff`) lifts
/// `sit_h * 0.5 + 0.1` = 0.625 at 3386 and `stand-offset-root` (non-zero
/// `soff`, the same appearance) lifts `app_h * 0.5 + 0.1` = 1.05 at 3409. A port
/// reading one height on both branches answers one of the two, and the pair is
/// what tells it apart.
///
/// `stand-offset-tall` is the third answer: the only row whose height was set
/// after arrival, where `SetSize` (488–514) leaves the actor's box behind, so
/// its `sit_h` is still the default's 1.05 and a host that read the box there —
/// or one that hard-coded the default's 0.625 — is short by 0.675.
#[test]
fn the_two_branches_lift_by_different_heights() {
    let rows = rows();
    let plain = row_named(&rows, "stand-no-target-root");
    let offset = row_named(&rows, "stand-offset-root");
    let tall = row_named(&rows, "stand-offset-tall");
    let near = |a: f32, b: f32| (a - b).abs() < 1.0e-4;

    assert_eq!(plain.stand_offset, [0.0, 0.0, 0.0]);
    assert_ne!(offset.stand_offset, [0.0, 0.0, 0.0]);
    assert!(
        near(plain.lift(), plain.sit_avatar_height * 0.5 + 0.1),
        "3386's lift is {} and half the kept sit height plus 0.1 is {}",
        plain.lift(),
        plain.sit_avatar_height * 0.5 + 0.1
    );
    assert!(
        near(offset.lift(), offset.appearance_height * 0.5 + 0.1),
        "3409's lift is {} and half the appearance height plus 0.1 is {}",
        offset.lift(),
        offset.appearance_height * 0.5 + 0.1
    );
    assert!(
        !near(plain.lift(), offset.lift()),
        "the two branches lift by {} and {}, so a host reading one height on \
         both answers one of them",
        plain.lift(),
        offset.lift()
    );
    assert!(
        near(tall.lift(), tall.appearance_height * 0.5 + 0.1),
        "3409 on the tall row lifts {}",
        tall.lift()
    );
    assert!(
        !near(tall.lift(), tall.sit_avatar_height * 0.5 + 0.1),
        "the tall row's kept box would lift {} and the recording says {}",
        tall.sit_avatar_height * 0.5 + 0.1,
        tall.lift()
    );
}

/// A root prim with an explicit sit target half a metre above it — the part the
/// oracle's seated rows sit on (`SetSitTarget(true, (0, 0, 0.5), Identity)`) —
/// and a viewer arrived on it looking a quarter turn about Z. The arrival look
/// is the test's: `look_rotation` maps `[1, 0, 0]` to the identity, which is
/// also the sit target's rotation, and a viewer that arrived facing the target
/// holds one rotation in both stores and the gather's store choice is not
/// observable. Arrived on the quarter turn, the body's rotation store keeps the
/// pre-sit look while the sit's `newRot` lands in the pose's store, and the two
/// tests below watch the gather read the sit's. The sit target is what makes
/// 3503–3507's explicit branch run at the sit.
fn seated_scene(height: f32) -> (Scene, Arc<ViewerFeed>, Uuid) {
    let agent = Uuid::from_u128(AGENT);
    let mut part = crate::xml::blank_part();
    part.uuid = seat_uuid();
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.sit_target_position = [0.0, 0.0, 0.5];
    part.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    part.sit_target_active = true;
    part.sit_active_range = 0.0;
    let group = crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    };
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    let feed = open_stored_viewer_with_height(&mut scene, agent, height);
    let (reply, _stored) = pending();
    assert!(answer(
        Request::Arrive {
            agent,
            pose: pose_at([128.0, 128.0, 25.0]),
            look_at: [0.0, 1.0, 0.0],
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
    apply(
        Inbound::SitRequest {
            agent,
            target: seat_uuid(),
            offset: [0.0, 0.0, 0.0],
        },
        &mut scene,
    );
    let _ = feed.take_avatar_packets(usize::MAX);
    (scene, feed, agent)
}

/// The gather end to end against the recording: a viewer seated through the real
/// `Inbound::SitRequest` on the part the oracle's `stand-sit-target-root` row
/// ran, and [`Scene::stand_pose_for`] answering that row's recorded pose exactly.
///
/// This is the test that says the two routes are one computation in the sense
/// that matters. The pose arithmetic is checked against the pin by
/// [`every_recorded_stand_pose_matches_the_recompute`]; what is checked here is
/// that the terms reaching it are the pin's — the seat offset the sit wrote
/// (0.5 m target, less the 0.05 the up vector carries, plus `SIT_TARGET_ADJUSTMENT`
/// 0.4 at 3866, which is the recording's `0 0 0.85`), the identity body rotation
/// the explicit branch's `newRot` landed in the pose's store, the pin's
/// `m_bodyRot` mirror, while the body's rotation store keeps the arrival's
/// quarter turn, the group's absolute position, and the sit height 3500–3501
/// sampled — and that a viewer's stand off a sit target lands where the pin's
/// does.
#[test]
fn the_viewer_stand_gathers_the_pose_the_pin_lands() {
    let (scene, _feed, agent) = seated_scene(DEFAULT_HEIGHT);
    let fixture = rows();
    let recorded = row_named(&fixture, "stand-sit-target-root");

    let avatar = scene.presences.get(&agent).unwrap();
    assert_eq!(
        avatar.seat.as_ref().map(|seat| seat.offset),
        Some(recorded.seat_offset),
        "the sit wrote the seat offset the recording carries"
    );
    assert_eq!(
        avatar.pose.rotation, recorded.body_rotation,
        "the explicit sit landed the target's rotation as 3911's did, in the \
         pin's m_bodyRot mirror"
    );
    assert_eq!(
        avatar.body.view().body_rotation,
        look_rotation([0.0, 1.0, 0.0]),
        "the body's rotation store keeps the pre-sit quarter turn: the pin's \
         one store carries the sit alone, its actor being away while the \
         avatar sits (3519–3520), and Ferroan's physics feed is not its \
         mirror"
    );
    assert_eq!(
        avatar.body.sit_avatar_height(),
        recorded.sit_avatar_height,
        "3500-3501's sample is the recording's and not the field's initial 2.0"
    );

    let pose = scene
        .stand_pose_for(agent)
        .expect("a seated viewer on a part the store holds gathers a pose");
    assert_eq!(
        pose.position, recorded.pose,
        "the gathered pose is the recorded one"
    );
    assert_eq!(
        pose.rotation, recorded.pose_rotation,
        "the gathered rotation is the recorded one"
    );
    // The sit target's own offset is not the stand's: 3386 and 3409 take their
    // term from the group and the part, and the 0.85 the sit wrote is carried
    // through 3362 and never read again. A host that read the sit target's
    // offset as `part.StandOffset` would answer the other branch.
    assert_eq!(recorded.stand_offset, [0.0, 0.0, 0.0]);
    assert_ne!(recorded.seat_offset, recorded.stand_offset);
}

/// The viewer's stand route driven through the door the teleport runs, and the
/// brief's five observables after it: no seated avatar on the group, parent 0,
/// the character back, the stand animation, and one update to viewers. The
/// corrected block carries the pose the stand wrote and not the position the sit
/// left nor the teleport's landing.
#[test]
fn the_viewer_stand_sends_one_update_to_viewers() {
    let (mut scene, feed, agent) = seated_scene(DEFAULT_HEIGHT);
    let pose = scene
        .stand_pose_for(agent)
        .expect("the seat gathers a pose before the stand");
    let seated = scene.presences[&agent].pose.position;

    let (reply, stored) = pending();
    assert!(answer(
        Request::Teleport {
            agent,
            request: local([200.0, 200.0, 200.0], [1.0, 0.0, 0.0]),
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _teleported = stored.blocking_wait().unwrap();

    let avatar = scene.presences.get(&agent).unwrap();
    assert!(avatar.seat.is_none(), "the stand released the seat record");
    assert!(!avatar.body.is_sitting(), "3340's SitGround is clear");
    assert!(
        !avatar.body.sits_on_object(),
        "the object-seat flag is clear"
    );
    assert!(!avatar.body.is_child(), "the child flag is clear");
    assert!(
        avatar.body.has_actor(),
        "3417-3418 re-adds the actor; Ferroan's stand-in never took it away, \
         so the body steps again the moment the seat flags clear"
    );
    assert_eq!(
        avatar.body.animator().current(),
        Movement::Stand,
        "3433's SetMovementAnimations(\"STAND\")"
    );
    assert_eq!(
        avatar.body.animator().sit_animation(),
        "SIT",
        "3431 resets sitAnimation"
    );
    assert!(
        !scene.sit_claims.contains_key(&seat_uuid()),
        "3420-3423's RemoveSittingAvatar released the claim"
    );

    let packets = feed.take_avatar_packets(usize::MAX);
    let fulls: Vec<_> = packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Full(full) => Some(full),
            _ => None,
        })
        .collect();
    assert_eq!(
        fulls.len(),
        1,
        "one update to viewers, the stand's corrected block only, got {:?}",
        packets
    );
    assert_eq!(fulls[0].parent, 0, "3358's ParentID = 0");
    for (value, expected) in fulls[0].position.iter().zip(pose.position) {
        assert!(
            (value - expected).abs() < 1.0e-4,
            "the corrected block carries the stand pose {value}, expected {expected}"
        );
    }
    assert!(
        fulls[0].position != seated && fulls[0].position[2] > seated[2],
        "the block is the stand's pose {:?}, not the seated {:?} nor the landing",
        fulls[0].position,
        seated
    );
}

/// The control a viewer sends to stand, which is the door [`Body::apply`]'s own
/// CONTROL_STAND_UP branch reaches and the reconcile finishes. It poses through
/// the same gather: a viewer asking to stand must not land somewhere different
/// according to which door the ask came through.
///
/// The packet carries the quarter turn the viewer arrived with while the sit
/// landed the target's identity, and the two are what the gather's order turns
/// on: the pin reads the sit value inside `StandUp` (2831–2843), ahead of the
/// rotation write at 2871, so the pose steps along the identity's yaw. A
/// reconcile that gathered after `Body::apply` — which replaces both stores
/// with the packet's — would step along the quarter turn and land 0.65 m away
/// on the other axis, which is the divergence the pre-gather in `inbound.rs`
/// exists to close.
#[test]
fn the_stand_up_control_poses_through_the_same_gather() {
    let (mut scene, feed, agent) = seated_scene(DEFAULT_HEIGHT);
    let pose = scene
        .stand_pose_for(agent)
        .expect("the seat gathers a pose before the control");
    let seated = scene.presences[&agent].pose.position;

    let update = MotionUpdate {
        body_rotation: look_rotation([0.0, 1.0, 0.0]),
        ..walking_update(2_000, 1, crate::motion::CONTROL_STAND_UP)
    };
    apply(Inbound::Agent { agent, update }, &mut scene);

    let avatar = scene.presences.get(&agent).unwrap();
    assert!(avatar.seat.is_none(), "the control released the seat");
    assert!(!avatar.body.is_sitting(), "the control stood the sitter up");
    assert!(
        !scene.sit_claims.contains_key(&seat_uuid()),
        "the control released the claim"
    );
    assert_eq!(
        avatar.pose.position, pose.position,
        "the control's stand lands on the pose, {:?} and not the seated {:?}",
        avatar.pose.position, seated
    );
    assert_eq!(
        avatar.body.animator().current(),
        Movement::Stand,
        "3433's SetMovementAnimations(\"STAND\")"
    );

    let packets = feed.take_avatar_packets(usize::MAX);
    let fulls: Vec<_> = packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Full(full) => Some(full),
            _ => None,
        })
        .collect();
    assert_eq!(
        fulls.len(),
        1,
        "one update to viewers, the stand's corrected block only, got {:?}",
        packets
    );
    assert_eq!(fulls[0].parent, 0, "3358's ParentID = 0");
    for (value, expected) in fulls[0].position.iter().zip(pose.position) {
        assert!(
            (value - expected).abs() < 1.0e-4,
            "the corrected block carries the stand pose {value}, expected {expected}"
        );
    }
}

/// A seat whose part left the world gathers no pose, and the stand releases
/// without moving the avatar — 3347–3362 would read a null part. This is
/// Ferroan's own order and not the pin's: `DeleteGroupFromScene`
/// (`SceneObjectGroup.cs` 3014–3032) stands every sitter up from inside its
/// deletion loop while the parts are still live, and Ferroan's viewer half stands
/// after `remove_group`. [docs/found/Q199b.md](../../../../../docs/found/Q199b.md)
/// records the gap and what reordering the eviction would cost.
#[test]
fn a_seat_whose_part_left_releases_without_posing() {
    let (mut scene, feed, agent) = seated_scene(DEFAULT_HEIGHT);
    let root_local = scene
        .objects
        .root_of_uuid(seat_uuid())
        .expect("the part is stored");

    assert!(
        scene.stand_pose_for(agent).is_some(),
        "the seat gathers while the part is stored"
    );
    assert!(scene.objects.remove_group(root_local), "the group leaves");
    assert!(
        scene.stand_pose_for(agent).is_none(),
        "a part the store no longer holds gathers no pose"
    );

    let before = scene.presences[&agent].pose.position;
    scene.clear_seat(agent);

    let avatar = scene.presences.get(&agent).unwrap();
    assert!(avatar.seat.is_none(), "the seat record still releases");
    assert!(!avatar.body.is_sitting(), "and the body's flags with it");
    assert_eq!(
        avatar.pose.position, before,
        "with no pose gathered the avatar stays where the sit left it"
    );
    let packets = feed.take_avatar_packets(usize::MAX);
    let fulls: Vec<_> = packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Full(full) => Some(full),
            _ => None,
        })
        .collect();
    assert_eq!(
        fulls.len(),
        1,
        "the corrected block still goes out, its parent released: {packets:?}"
    );
    assert_eq!(fulls[0].parent, 0);
}

/// A ground sit holds no seat record, so 3338's `satOnObject` is false and the
/// pin recomputes nothing: `StandUp` clears `SitGround` (3344) and plays
/// `STAND` (3433), re-adds the actor (3417–3418), and sends no block, because
/// 3420–3428 sits behind the same flag. Ferroan reads that as no seat and no
/// pose, and the recording's `stand-ground` row carries the presence's own
/// figures through untouched.
#[test]
fn a_ground_sit_stands_without_a_pose() {
    let mut part = crate::xml::blank_part();
    part.uuid = seat_uuid();
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    let group = crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    };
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
            pose: pose_at([128.0, 128.0, 25.0]),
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

    apply(
        Inbound::Agent {
            agent,
            update: walking_update(1_000, 1, crate::motion::CONTROL_SIT_ON_GROUND),
        },
        &mut scene,
    );
    let _ = feed.take_avatar_packets(usize::MAX);
    assert!(
        scene.presences[&agent].body.view().sit_ground,
        "the ground sit holds"
    );
    assert!(
        scene.stand_pose_for(agent).is_none(),
        "3338's satOnObject is false: a ground sit holds no seat record for the \
         pose to gather from"
    );

    let before = scene.presences[&agent].pose.position;
    // Sequence 2, not the ground sit's 1: `Body::apply` (1012) drops an update
    // whose sequence is not newer, and a dropped update never reaches the
    // STAND_UP branch at 1102. The 1000 ms gap past `FORCE_GAP_MS` 500 forces
    // the movement half anyway, so the drop is the only gate here.
    apply(
        Inbound::Agent {
            agent,
            update: walking_update(2_000, 2, crate::motion::CONTROL_STAND_UP),
        },
        &mut scene,
    );

    let avatar = scene.presences.get(&agent).unwrap();
    assert!(!avatar.body.view().sit_ground, "3344 cleared it");
    assert!(avatar.seat.is_none(), "and there was no seat to release");
    assert_eq!(
        avatar.pose.position, before,
        "3344-3415 does not run, so the pin writes no pose"
    );
    assert_eq!(
        avatar.body.animator().current(),
        Movement::Stand,
        "3433 still plays STAND"
    );
    assert_eq!(
        avatar.body.animator().sit_animation(),
        "SIT",
        "3431 resets sitAnimation"
    );
    assert!(
        feed.take_avatar_packets(usize::MAX).is_empty(),
        "the pin's ground stand-up sends nothing: 3420-3428 sits behind \
         satOnObject"
    );
}

/// The size kept across the sit. 3500–3501 samples `m_sitAvatarHeight` from the
/// actor's box, 3519–3520 takes the actor away, and 3386 lifts by half the kept
/// figure plus 0.1 — so the sit has to sample it and the stand has to read it
/// back. Ferroan's viewer route did not sample it before this row, and the field
/// kept its initial 2.0 (`ScenePresence.cs` 370), so a viewer's stand lifted
/// 1.1 where the pin lifts 0.625 for the default avatar.
#[test]
fn the_sit_keeps_the_size_the_stand_lifts_by() {
    let (scene, _feed, agent) = seated_scene(DEFAULT_HEIGHT);
    let fixture = rows();
    let recorded = row_named(&fixture, "stand-no-target-root");

    let avatar = scene.presences.get(&agent).unwrap();
    let sampled = avatar.body.sit_avatar_height();
    assert!(
        avatar.body.has_actor(),
        "3500's guard, `PhysicsActor != null`, which Ferroan's stand-in keeps"
    );
    assert_eq!(
        sampled,
        crate::sit::sit_seat_height(DEFAULT_HEIGHT),
        "the sample is the appearance box's half height"
    );
    assert_eq!(sampled, 1.05, "the figure the pin's default avatar keeps");
    assert_eq!(
        sampled, recorded.sit_avatar_height,
        "and the figure the recording carries"
    );

    // The stand reads the field back and nothing samples again between the two,
    // so the difference the field's initial would have made is the difference
    // 3386's half-height term carries.
    //
    // This one comparison is a tolerance and not the exact equality the rest of
    // the file holds: both poses carry the same base — the group's figure and the
    // seat's offset, some 26 metres — and `(base + lift_a) - (base + lift_b)`
    // loses the low bits of each lift to that magnitude, so the delta comes out
    // 0.47500038 against 0.47500002. Two ulp of 26 at f32 is 6e-6 and the
    // observed error is 3.6e-7; `POSITION_TOLERANCE` covers it with room. The
    // claim here is the magnitude — half the difference between the two heights —
    // and the exact figures are held where they are exact, by
    // `every_recorded_stand_pose_matches_the_recompute` over the pin's own.
    let pose = scene
        .stand_pose_for(agent)
        .expect("the seat gathers a pose");
    let mut facts = pose_facts_of(&scene, &agent);
    facts.sit_avatar_height = HEIGHT_FIELD_INITIAL;
    let left_alone = crate::sit::stand_pose(&facts);
    let delta = (HEIGHT_FIELD_INITIAL - sampled) * 0.5;
    assert!(
        (left_alone.position[2] - pose.position[2] - delta).abs() < POSITION_TOLERANCE,
        "the field's initial 2.0 would have lifted {} further than the {} the \
         sit keeps, and the two poses differ by {}",
        delta,
        sampled,
        left_alone.position[2] - pose.position[2]
    );
    assert!(
        pose.position[2] > 26.0,
        "the default avatar's stand is {:?} and not the seated 25.85",
        pose.position
    );
}

/// The seat record's terms as the store and the presence hold them, for a case
/// that changes one term and recomputes. This is [`Scene::stand_pose_for`]'s
/// gather read independently of it, so the two agreeing is a check on the route
/// and not a restatement of it.
fn pose_facts_of(scene: &Scene, agent: &Uuid) -> StandPoseFacts {
    let avatar = scene.presences.get(agent).expect("the presence is there");
    let seat = avatar.seat.as_ref().expect("the viewer holds a seat");
    let facts = scene
        .objects
        .sit_facts(seat.part)
        .expect("the seat's part is stored");
    StandPoseFacts {
        root_rotation: facts.root_rotation,
        group_absolute: facts.group_absolute,
        seat_offset: seat.offset,
        // The pose's rotation store, which the gather reads: the sit's
        // `newRot` landed there and the body's store keeps the pre-sit look.
        body_rotation: avatar.pose.rotation,
        stand_offset: facts.stand_offset,
        part_position: facts.position,
        part_rotation: facts.world_rotation,
        sit_avatar_height: avatar.body.sit_avatar_height(),
        appearance_height: scene
            .viewers
            .get(agent)
            .map(|viewer| viewer.link.look.height),
    }
}
