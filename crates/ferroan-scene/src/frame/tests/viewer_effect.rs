// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q865's `ViewerEffect` row: the walk one forwarded packet sets off, on a
//! frame holding real presences.
//!
//! [`Scene.ProcessViewerEffect`] (`Scene.PacketHandlers.cs` 493-529 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) walks every presence and serves
//! the sender's blocks to the others. The two rules that decide which are
//! [`crate::viewer_effect`]'s and have their own tests beside the module; what
//! is tested here is the walk's own work — that the sender is excluded (517),
//! that a viewer the frame holds no presence for is not served however near it
//! is, that a viewer whose circuit is not open is not served, and that the
//! distance test reads the **recipient's camera** against the **sender's body**.
//!
//! That last reading is the one a unit test of the rule cannot witness:
//! `Vector3.DistanceSquared` is symmetric, so swapping either argument leaves
//! the answer unchanged and only the call site can be wrong. The points below
//! are therefore placed so the correct reading and each of the three wrong
//! ones disagree — the sender's camera in place of the recipient's, the
//! recipient's body in place of its camera, and the recipient's body in place
//! of the sender's — and one walk settles all three. The last is the one a
//! single shared body pose hides, so one recipient's body is seated away from
//! the rest: its camera is level with the sender's body and its own body is
//! fifty metres out, which a walk measuring that body rather than the sender's
//! loses.
//!
//! No body moves once it is seated. A body that moved would make the verdict
//! depend on the physics tick — but a *seat* that moves does move what the walk
//! measures: 533 reads `SceneAgent.AbsolutePosition`, which `ScenePresence.cs`
//! 812-818 recomposes from the seat group's position and rotation on every
//! call, while the pose stays where the sit doors wrote it at boarding. The
//! last check below moves a seat and holds the pose still to say both.

use super::*;

/// Where the bodies sit unless [`OFF_BODY`] says otherwise, and the point the
/// cameras are placed against.
const AT: [f32; 3] = [128.0, 128.0, 25.0];

const SENDER: u128 = 210;
const NEAR: u128 = 211;
const FAR: u128 = 212;
const CLOSED: u128 = 213;
const UNSEATED: u128 = 214;
const OFFSET: u128 = 215;

/// Where one recipient's body is seated instead of [`AT`]: fifty metres out
/// along X, still inside the region, and far enough that a walk measuring that
/// body rather than the sender's loses a viewer whose camera is level with the
/// sender's.
const OFF_BODY: [f32; 3] = [178.0, 128.0, 25.0];

/// A type byte that is neither discardable type, the one the pin's recorded
/// `ViewerEffect` fixture carries.
const OTHER: u8 = 42;

/// One effect block, as the pin's walk copies it into its argument array
/// (500-507) and back out again.
fn block(type_: u8) -> crate::viewer_effect::Block {
    crate::viewer_effect::Block {
        id: uuid::Uuid::from_u128(31),
        agent_id: uuid::Uuid::from_u128(32),
        type_,
        duration: 1.5,
        color: vec![0xa5, 0xa5, 0xa5, 0xa5],
        type_data: vec![0x03, 0x11, 0x22, 0x33],
    }
}

/// Attach `agent` and seat it at [`AT`], as a login does. The feed is the
/// viewer's own, so a packet read from it is a packet that viewer was served.
fn viewer(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    viewer_at(frame, agent, AT)
}

/// As [`viewer`], with the body seated at `body` rather than at [`AT`]. The
/// position the distance test reads for a presence is its login pose, so this
/// is the only way to give two presences different bodies.
fn viewer_at(frame: &TerrainFrame, agent: Uuid, body: [f32; 3]) -> Arc<ViewerFeed> {
    let (_, feed, _) = attach(frame, agent);
    login(frame, agent, pose_at(body));
    feed
}

/// Put `agent`'s camera at `camera`, the way one forwarded `AgentUpdate` does.
fn camera(frame: &TerrainFrame, agent: Uuid, camera: [f32; 3]) {
    frame
        .agent_update(
            agent,
            MotionUpdate {
                now_ms: 1_000,
                sequence: 1,
                child: false,
                in_transit: false,
                body_rotation: [0.0, 0.0, 0.0, 1.0],
                head_rotation: [0.0, 0.0, 0.0, 1.0],
                state: 0,
                camera_center: camera,
                camera_at: [1.0, 0.0, 0.0],
                camera_left: [0.0, 1.0, 0.0],
                camera_up: [0.0, 0.0, 1.0],
                far: 96.0,
                control_flags: 0,
                flags: 0,
            },
        )
        .unwrap();
    wait_frames(frame, 1);
}

/// Empty every feed, so what a later read returns arrived after this call.
fn drain(feeds: &[&Arc<ViewerFeed>]) {
    for feed in feeds {
        let _ = (*feed).take_avatar_packets(usize::MAX);
    }
}

/// The blocks one feed was served, in arrival order.
fn served(feed: &ViewerFeed) -> Vec<Vec<crate::viewer_effect::Block>> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ViewerEffect(packet) => Some(packet.effect.clone()),
            _ => None,
        })
        .collect()
}

/// 517: the sender is skipped however near its own camera is, and every other
/// open viewer with a camera near the sender's body is served the sender's
/// blocks unchanged — the array the sender wrote, 497 and 523.
#[test]
fn the_sender_is_never_served_and_every_other_open_viewer_is() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let sender = Uuid::from_u128(SENDER);
    let near = Uuid::from_u128(NEAR);
    let far = Uuid::from_u128(FAR);
    let sender_feed = viewer(&frame, sender);
    let near_feed = viewer(&frame, near);
    let far_feed = viewer(&frame, far);
    // The sender's camera is a metre from its own body, so the distance test
    // would serve it and only 517's exclusion stops it: a port that drops the
    // `sp.ControllingClient.AgentId != remoteClient.AgentId` half serves the
    // sender its own effect here. Since Q865 a sender whose camera was never
    // moved sits at its own body rather than at the origin
    // (`ScenePresence.cs` 1226-1227), which the distance test serves at nil, so
    // the exclusion is what stops it either way and the metre only makes the
    // reading explicit.
    camera(&frame, sender, [AT[0] + 1.0, AT[1], AT[2]]);
    camera(&frame, near, [AT[0] + 1.0, AT[1], AT[2]]);
    camera(&frame, far, [AT[0], AT[1] + 1.0, AT[2]]);
    let blocks = vec![block(crate::viewer_effect::BEAM)];
    drain(&[&sender_feed, &near_feed, &far_feed]);

    frame.viewer_effect(sender, blocks.clone()).unwrap();
    wait_frames(&frame, 2);

    assert!(
        served(&sender_feed).is_empty(),
        "the sender was served its own effect"
    );
    let expected = vec![blocks];
    assert_eq!(served(&near_feed), expected);
    assert_eq!(served(&far_feed), expected);
}

/// 531-534 with the arguments the pin passes: the recipient's camera against
/// the sender's body. The sender's camera is a hundred metres above its body,
/// one recipient's camera is a hundred metres out and another's is level with
/// it while that recipient's own body sits fifty metres away, so the readings
/// a port could take disagree:
///
/// - `near` is one metre from the sender's **body** and a hundred and one
///   squared metres from the sender's camera. Served, so the sender's camera
///   is not what is measured.
/// - `far`'s camera is a hundred metres from the sender's **body**, and its
///   own body sits where the sender's does. Not served, so a body of the
///   recipient's is not the first argument either.
/// - `offset`'s camera is level with the sender's **body** and its own body is
///   fifty metres out. Served, so the sender's body is the second argument and
///   not the recipient's own.
#[test]
fn the_distance_test_reads_the_recipient_camera_against_the_sender_body() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let sender = Uuid::from_u128(SENDER);
    let near = Uuid::from_u128(NEAR);
    let far = Uuid::from_u128(FAR);
    let offset = Uuid::from_u128(OFFSET);
    let sender_feed = viewer(&frame, sender);
    let near_feed = viewer(&frame, near);
    let far_feed = viewer(&frame, far);
    let offset_feed = viewer_at(&frame, offset, OFF_BODY);
    camera(&frame, sender, [AT[0], AT[1], AT[2] + 100.0]);
    camera(&frame, near, [AT[0] + 1.0, AT[1], AT[2]]);
    camera(&frame, far, [AT[0], AT[1], AT[2] + 100.0]);
    // Level with the sender's body, so the distance this viewer answers on is
    // nil and the only thing that can lose it is a body other than the
    // sender's.
    camera(&frame, offset, AT);
    let blocks = vec![block(crate::viewer_effect::BEAM)];
    drain(&[&sender_feed, &near_feed, &far_feed, &offset_feed]);

    frame.viewer_effect(sender, blocks.clone()).unwrap();
    wait_frames(&frame, 2);

    let expected = vec![blocks];
    assert_eq!(
        served(&near_feed),
        expected.clone(),
        "a viewer a metre from the sender's body was not served, so the \
         distance test is not reading the sender's body"
    );
    assert_eq!(
        served(&offset_feed),
        expected,
        "a viewer whose camera is level with the sender's body was not served \
         although its own body is fifty metres out, so the distance test is \
         reading the recipient's body rather than the sender's"
    );
    assert!(
        served(&far_feed).is_empty(),
        "a viewer a hundred metres away was served, so the distance test is \
         reading a body or the sender's camera rather than the recipient's"
    );
    assert!(served(&sender_feed).is_empty());
}

/// 533's comparison is strict: `< 100`, ten metres. One recipient sits exactly
/// ten metres out along X and the other nine and a half metres out on the pair
/// of five and eight, so a port that wrote `<=` serves the first and one that
/// tightened the bound to nine metres serves neither.
#[test]
fn the_distance_bound_is_strict_in_the_walk() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let sender = Uuid::from_u128(SENDER);
    let bound = Uuid::from_u128(NEAR);
    let inside = Uuid::from_u128(FAR);
    let sender_feed = viewer(&frame, sender);
    let bound_feed = viewer(&frame, bound);
    let inside_feed = viewer(&frame, inside);
    camera(&frame, bound, [AT[0] + 10.0, AT[1], AT[2]]);
    camera(&frame, inside, [AT[0] + 5.0, AT[1] + 8.0, AT[2]]);
    let blocks = vec![block(crate::viewer_effect::BEAM)];
    drain(&[&sender_feed, &bound_feed, &inside_feed]);

    frame.viewer_effect(sender, blocks.clone()).unwrap();
    wait_frames(&frame, 2);

    assert!(
        served(&bound_feed).is_empty(),
        "a viewer exactly ten metres away was served, so the bound is not strict"
    );
    assert_eq!(
        served(&inside_feed),
        [blocks],
        "a viewer 9.4 metres away was not served"
    );
}

/// 519-520: `!discardableEffects ||` short-circuits the distance test, so one
/// effect of another type serves the whole packet to every other open viewer
/// however far they are.
#[test]
fn an_undiscardable_packet_reaches_every_open_viewer_whatever_the_distance() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let sender = Uuid::from_u128(SENDER);
    let far = Uuid::from_u128(FAR);
    let sender_feed = viewer(&frame, sender);
    let far_feed = viewer(&frame, far);
    camera(&frame, far, [AT[0] + 400.0, AT[1], AT[2]]);
    // A beam and one of another type together: the packet as a whole is not
    // discardable, so the beam in it goes too.
    let blocks = vec![
        block(crate::viewer_effect::BEAM),
        block(OTHER),
        block(crate::viewer_effect::LOOK_AT),
    ];
    drain(&[&sender_feed, &far_feed]);

    frame.viewer_effect(sender, blocks.clone()).unwrap();
    wait_frames(&frame, 2);

    assert_eq!(served(&far_feed), [blocks]);
    assert!(served(&sender_feed).is_empty());
}

/// The pin walks presences, so a viewer whose login has not seated one is not
/// served, and it reads the client off the presence, so a viewer whose circuit
/// is not open is not served either. Both are refused for a discardable packet
/// by the camera the viewer has none of and for an undiscardable one by the
/// presence or the client it lacks: the presence lookup is before the distance
/// test, not inside it.
#[test]
fn a_viewer_with_no_presence_or_no_open_circuit_is_not_served() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let sender = Uuid::from_u128(SENDER);
    let unseated = Uuid::from_u128(UNSEATED);
    let closed = Uuid::from_u128(CLOSED);
    let near = Uuid::from_u128(NEAR);
    let served_feed = viewer(&frame, near);
    let sender_feed = viewer(&frame, sender);
    camera(&frame, near, [AT[0] + 1.0, AT[1], AT[2]]);
    // Attached, seated and a metre from the sender's body — only the circuit
    // is missing.
    let closed_feed = attach_closed(&frame, closed);
    login(&frame, closed, pose_at(AT));
    camera(&frame, closed, [AT[0] + 1.0, AT[1], AT[2]]);
    // Attached and never seated: no presence at all.
    let (_id, unseated_feed, _seeds) = attach(&frame, unseated);
    let beams = vec![block(crate::viewer_effect::BEAM)];
    let others = vec![block(OTHER)];
    drain(&[&sender_feed, &served_feed]);

    frame.viewer_effect(sender, beams).unwrap();
    frame.viewer_effect(sender, others.clone()).unwrap();
    wait_frames(&frame, 3);

    assert_eq!(
        served(&served_feed),
        [vec![block(crate::viewer_effect::BEAM)], others],
        "the one open, seated viewer near the sender lost an effect"
    );
    assert!(served(&sender_feed).is_empty());
    assert!(
        served(&closed_feed).is_empty(),
        "a viewer whose circuit is not open was served"
    );
    assert!(
        served(&unseated_feed).is_empty(),
        "a viewer with no presence was served"
    );
}

/// 533 reads the sender's `SceneAgent` *inside* the distance test, so a sender
/// the frame holds no presence for throws into the graph's per-presence catch
/// (`SceneGraph.cs` 1472-1488), which logs and moves on: its discardable
/// packets reach nobody. 519's `!discardableEffects ||` short circuit means an
/// undiscardable packet from the same sender never reads it and still reaches
/// every other open viewer however far. Both halves are carried together,
/// because each half kills the other's wrong port: a guard ahead of the
/// loop — the shape this walk first had — serves the second half wrongly,
/// and no guard at all serves the first.
#[test]
fn a_sender_with_no_presence_is_skipped_by_the_distance_test_alone() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let ghost = Uuid::from_u128(UNSEATED);
    let near = Uuid::from_u128(NEAR);
    let far = Uuid::from_u128(FAR);
    let near_feed = viewer(&frame, near);
    let far_feed = viewer(&frame, far);
    camera(&frame, near, [AT[0] + 1.0, AT[1], AT[2]]);
    camera(&frame, far, [AT[0] + 400.0, AT[1], AT[2]]);
    drain(&[&near_feed, &far_feed]);

    // Discardable, so the distance test runs and the sender's body is the
    // argument it has none of. `near` is a metre from where the sender's body
    // would be, so the only reason it loses this packet is the missing one.
    frame
        .viewer_effect(ghost, vec![block(crate::viewer_effect::BEAM)])
        .unwrap();
    wait_frames(&frame, 1);

    assert!(
        served(&near_feed).is_empty(),
        "a discardable effect from a sender with no presence was served to a viewer a metre away"
    );
    assert!(served(&far_feed).is_empty());
    drain(&[&near_feed, &far_feed]);

    // The same sender, one effect of another type: 519 short circuits the
    // distance test, so four hundred metres is no longer a reason.
    frame.viewer_effect(ghost, vec![block(OTHER)]).unwrap();
    wait_frames(&frame, 2);

    assert_eq!(served(&near_feed), [vec![block(OTHER)]]);
    assert_eq!(
        served(&far_feed),
        [vec![block(OTHER)]],
        "an undiscardable effect from a sender with no presence was refused on distance"
    );
}

/// The seat the moving-seat check boards its sender on, the owner it belongs to,
/// where its root stands and the six metres it then moves along X.
const SEAT: u128 = 216;
const SEAT_OWNER: u128 = 217;
const SEAT_AT: [f32; 3] = [128.0, 128.0, 25.0];
/// Six metres towards [`CAMERA`], which stands fourteen out: eight left, so
/// 533's strict `< 100` answers the other way.
const SEAT_MOVED: [f32; 3] = [134.0, 128.0, 25.0];
/// The recipient's camera, fourteen metres from where the seat stands.
const CAMERA: [f32; 3] = [142.0, 128.0, 25.0];

/// One stored part holding an explicit sit target, as the sit-target replay's
/// seat is: a manual sit reads one (`ScenePresence.cs` 3608-3620), so a part
/// without it refuses.
fn seat_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SEAT);
    part.link_num = 1;
    part.group_position = SEAT_AT;
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.owner_id = Uuid::from_u128(SEAT_OWNER);
    part.sit_target_position = [0.0, 0.0, 0.5];
    part.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    part.sit_target_active = true;
    part.sit_active_range = 0.0;
    part
}

/// A frame holding the seat and nothing else.
fn seat_frame() -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![seat_part()],
        }]),
        None,
    )
    .unwrap()
}

/// The sender's saved pose, read back through the frame's own door.
fn pose_of(frame: &TerrainFrame, agent: Uuid) -> [f32; 3] {
    frame
        .seated(agent)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the sender has a presence")
        .pose
        .position
}

/// 533's second argument is `AbsolutePosition` (`ScenePresence.cs` 783-822),
/// and for a seated presence 812-818 recomposes it from the seat group's
/// position and the seat offset turned by the root's rotation **on the call** —
/// not the pose the sit doors wrote once at boarding (`frame.rs` 18677-18683
/// and 19684), which nothing writes again while the avatar sits. The seat below
/// stands fourteen metres from the recipient's camera and then moves six metres
/// towards it, so the sender is eight out and the strict bound answers the other
/// way. A walk still reading the boarding pose loses the recipient on the second
/// send, and that assertion is the one that fails.
///
/// The pose is read back before and after the move so the check cannot pass by
/// the pose following the seat: were it to, both sends would answer the same and
/// the second would prove nothing about what the walk reads.
///
/// The sender completes its arrival before it sits, and that step is main's
/// Q465a reading rather than this check's subject. `ScenePresence.cs` 1185's
/// constructor sets `IsChildAgent` true, the login pose holds the actor without
/// clearing it, and `Request::Arrive` is `CompleteMovement` (2325) making the
/// presence root through `MakeRootAgent` (1435); `HandleAgentRequestSit` answers
/// a child at 3571-3572 before it reads the part, so a presence only logged in
/// is refused the seat and the walk below measures a sender that never sat. The
/// frame's own wearers are arrived the same way before they sit.
#[test]
fn a_seat_that_moved_moves_what_the_distance_test_measures() {
    let frame = seat_frame();
    let sender = Uuid::from_u128(SENDER);
    let near = Uuid::from_u128(NEAR);
    let sender_feed = viewer(&frame, sender);
    let near_feed = viewer_at(&frame, near, SEAT_AT);
    camera(&frame, near, CAMERA);
    frame
        .arrive(sender, pose_at(AT), [1.0, 0.0, 0.0])
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .sit_request(sender, Uuid::from_u128(SEAT), [0.0, 0.0, 0.0])
        .unwrap();
    wait_frames(&frame, 2);
    let boarded = pose_of(&frame, sender);
    drain(&[&sender_feed, &near_feed]);

    // Fourteen metres: the strict bound refuses, so the geometry below is
    // measured against a send that would not have left anyway.
    frame
        .viewer_effect(sender, vec![block(crate::viewer_effect::BEAM)])
        .unwrap();
    wait_frames(&frame, 2);
    assert!(
        served(&near_feed).is_empty(),
        "a recipient fourteen metres from the seat was served before the seat \
         moved, so this check measures nothing"
    );

    // The seat moves under its sitter through the production edit path, the
    // `apply_change` the frame's own prim-edit handler runs — the same
    // stand-in the keyframe and sit-target replays use for the pin's harness
    // writing `part.GroupPosition` by hand.
    let root = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(SEAT))
        .expect("the stored scene holds the seat");
    assert!(
        frame
            .objects
            .apply_change(
                root,
                crate::object_change::Change {
                    kind: 0x01 | 0x02,
                    position: SEAT_MOVED,
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: [1.0, 1.0, 1.0],
                },
                crate::object_change::EditDecision {
                    can_edit: true,
                    can_move: true,
                    can_entry: true,
                },
            )
            .changed,
        "the edit did not move the seat to {SEAT_MOVED:?}"
    );
    wait_frames(&frame, 2);
    assert_eq!(
        pose_of(&frame, sender),
        boarded,
        "the saved pose followed the seat, so the send below proves nothing \
         about what the walk reads"
    );

    frame
        .viewer_effect(sender, vec![block(crate::viewer_effect::BEAM)])
        .unwrap();
    wait_frames(&frame, 2);
    assert_eq!(
        served(&near_feed),
        [vec![block(crate::viewer_effect::BEAM)]],
        "a seat that moved six metres towards a camera fourteen out left the \
         sender at the boarding point for the distance test"
    );
}

/// 1226-1227: the constructor sets
/// `AbsolutePosition = posLastMove = posLastSignificantMove = CameraPosition =
/// m_reprioritizationLastPosition = ControllingClient.StartPos`, so a viewer
/// that has arrived and sent no `AgentUpdate` yet is measured from where it
/// stands and not from the origin. The recipient below arrives a metre from the
/// sender's body with no camera update at all and is served; a camera left at
/// the origin loses the packet on distance. The second half is the other half of
/// the reading — the arrival point is an initialization and not a standing
/// value, so the viewer's own update replaces it and the same viewer sixty-four
/// metres out loses the next packet.
///
/// Both sends are beams. A second send of any other type would clear 496's flag
/// for the whole packet and 519's `!discardableEffects ||` short circuit would
/// skip the distance test altogether, so the second half would pass whatever
/// the camera held and witness nothing.
#[test]
fn a_viewer_with_no_camera_update_is_measured_from_where_it_arrived() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let sender = Uuid::from_u128(SENDER);
    let near = Uuid::from_u128(NEAR);
    let sender_feed = viewer(&frame, sender);
    let near_feed = viewer_at(&frame, near, [AT[0] + 1.0, AT[1], AT[2]]);
    drain(&[&sender_feed, &near_feed]);

    frame
        .viewer_effect(sender, vec![block(crate::viewer_effect::BEAM)])
        .unwrap();
    wait_frames(&frame, 2);

    assert_eq!(
        served(&near_feed),
        [vec![block(crate::viewer_effect::BEAM)]],
        "a viewer a metre from the sender with no camera update was not served, \
         so the kept camera is not where 1226-1227 puts it"
    );
    assert!(served(&sender_feed).is_empty());

    // The arrival point gives way to the viewer's own update, and the update is
    // what the next packet is measured against. Sixty-four metres is inside the
    // 256 m region and well past the strict bound, so the packet that does not
    // leave is the distance test's answer and not the region's.
    camera(&frame, near, [AT[0] + 64.0, AT[1], AT[2]]);
    frame
        .viewer_effect(sender, vec![block(crate::viewer_effect::BEAM)])
        .unwrap();
    wait_frames(&frame, 2);

    assert!(
        served(&near_feed).is_empty(),
        "a viewer sixty-four metres out was served, so the arrival point \
         overwrote the viewer's own camera update"
    );
}

/// Two returning children the region already held, one promoted by a teleport
/// and one by a border crossing.
const HOP: u128 = 218;
const CROSSING: u128 = 219;
/// `Constants.TeleportFlags.ViaLogin` (`Constants.cs` 128), the bit a plain
/// login sets and the one this module's [`attach`] records, and
/// `TeleportFlags.Default`, whose value is nil and which is what a crossing
/// carries. `Scene.cs` 4549 writes whichever the arriving connection brought
/// onto the presence the region already holds; Ferroan's counterpart is
/// `Request::Attach`, which replaces the whole `Viewer` record and so the flags
/// with it.
const VIA_LOGIN: u32 = 1 << 7;
const DEFAULT_CROSSING: u32 = 0;
/// Fifty metres east and west of [`AT`], both inside the 256 m region: where
/// each constructor puts the camera (`ScenePresence.cs` 1226-1227) and the
/// only camera either traveller holds until the promotion below.
const EAST_OF_SENDER: [f32; 3] = [178.0, 128.0, 25.0];
const WEST_OF_SENDER: [f32; 3] = [78.0, 128.0, 25.0];
/// One metre from the sender's body, where both travellers land.
const LANDING: [f32; 3] = [129.0, 128.0, 25.0];

/// Attach `agent` with `teleport_flags` on its link, seat it at `body` and
/// demote it, so the frame holds the child presence a returning traveller's
/// region already holds. As [`viewer_at`] otherwise, but the flags are the
/// point of the check and [`attach`] records only one value.
fn viewer_returning(
    frame: &TerrainFrame,
    agent: Uuid,
    body: [f32; 3],
    teleport_flags: u32,
) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(teleport_flags)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at(body));
    frame.make_child(agent).unwrap().blocking_wait().unwrap();
    wait_frames(frame, 1);
    feed
}

/// The camera the frame holds for `agent`.
fn camera_of(frame: &TerrainFrame, agent: Uuid) -> [f32; 3] {
    frame
        .motion(agent)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the traveller has a presence")
        .camera_center
}

/// `MakeRootAgent` has one call site, `CompleteMovement`
/// (`ScenePresence.cs` 2375), and 1441's `if (!IsChildAgent) return false;`
/// refuses a presence that is already root, so the promotion below is the only
/// one that reaches the camera. There `AbsolutePosition = pos` (1615) is
/// followed by a branch on the flags the region recorded at 4549: `Default`
/// keeps the camera and hands over the arrival momentum instead (1621-1630),
/// anything else resets `CameraPosition = pos` (1633-1636).
///
/// Both travellers below start fifty metres from the sender on opposite sides
/// of it, complete the same hop to the same point one metre away and arrive
/// there. The only difference between them is the flags their attach recorded,
/// so the two verdicts isolate the branch: the `ViaLogin` one is measured from
/// its landing point and served, the `Default` one keeps the camera its
/// constructor put fifty metres west and loses the packet. A port that reset on
/// both halves serves the second and a port that reset on neither loses the
/// first; a port that reset the camera but not the position, or read the
/// sender's camera rather than this one, lands somewhere else again.
///
/// The cameras are read back before the hop and the poses after it, so neither
/// verdict can be carried by a number the test never wrote.
#[test]
fn a_promoted_child_is_measured_from_its_landing_point_unless_the_crossing_was_default() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let sender = Uuid::from_u128(SENDER);
    let hopper = Uuid::from_u128(HOP);
    let crosser = Uuid::from_u128(CROSSING);
    let sender_feed = viewer(&frame, sender);
    let hop_feed = viewer_returning(&frame, hopper, EAST_OF_SENDER, VIA_LOGIN);
    let cross_feed = viewer_returning(&frame, crosser, WEST_OF_SENDER, DEFAULT_CROSSING);
    assert_eq!(
        camera_of(&frame, hopper),
        EAST_OF_SENDER,
        "the traveller did not start with the camera its constructor put at its body"
    );
    assert_eq!(camera_of(&frame, crosser), WEST_OF_SENDER);

    // The hop stores the returning `UpdateAgent` and holds the actor for the
    // arrival sample; neither writes a camera, which is why the promotion below
    // is the only place one can be.
    let hop_pose = complete(&frame, hopper, standing_return(LANDING));
    let cross_pose = complete(&frame, crosser, standing_return(LANDING));
    assert_eq!(hop_pose.position, LANDING);
    assert_eq!(cross_pose.position, LANDING);
    assert_eq!(camera_of(&frame, hopper), EAST_OF_SENDER);
    assert_eq!(camera_of(&frame, crosser), WEST_OF_SENDER);

    // `CompleteMovement`, and with it `MakeRootAgent`. An existing record keeps
    // its position, so the answer carries the landing point either way.
    let arrived = frame
        .arrive(hopper, hop_pose, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    let arrived_crossing = frame
        .arrive(crosser, cross_pose, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_frames(&frame, 2);

    // The observable first, as the review's own check measured it: one metre
    // from the sender's body, one beam served and one lost.
    let blocks = vec![block(crate::viewer_effect::BEAM)];
    drain(&[&sender_feed, &hop_feed, &cross_feed]);

    frame.viewer_effect(sender, blocks.clone()).unwrap();
    wait_frames(&frame, 2);

    assert_eq!(
        served(&hop_feed),
        [vec![block(crate::viewer_effect::BEAM)]],
        "a traveller one metre from the sender lost its beam after being \
         promoted by a teleport, so 533 is measuring a camera the pin has \
         already reset"
    );
    assert!(
        served(&cross_feed).is_empty(),
        "a traveller whose crossing was default was served, so the reset ran on \
         nil teleport flags and 1621's branch is not preserved"
    );
    assert!(served(&sender_feed).is_empty());
    assert_eq!(arrived.position[0], LANDING[0], "the hop's landing point");
    assert_eq!(
        arrived_crossing.position[0], LANDING[0],
        "the crossing's landing point"
    );

    // Then the camera each verdict was reached on, so a port that served the
    // beam some other way — a loosened bound, a body in place of a camera —
    // still fails here.
    assert_eq!(
        camera_of(&frame, hopper),
        LANDING,
        "a teleport that promoted a child left its camera at the point it \
         started, so 1636's reset is missing"
    );
    assert_eq!(
        camera_of(&frame, crosser),
        WEST_OF_SENDER,
        "a default crossing reset the camera, which is 1621's branch and not \
         1636's"
    );
}

/// Six metres from [`LANDING`], along X and still inside the 256 m region: where
/// the viewer's own update puts the camera between the two arrivals below, far
/// enough that a reset to the landing point is a different number and not one
/// this test could reach by accident.
const CAMERA_MOVED: [f32; 3] = [135.0, 128.0, 25.0];

/// `MakeRootAgent`'s first line, `if (!IsChildAgent) return false;`
/// (`ScenePresence.cs` 1441), and the half of the gate the other test cannot
/// see: 1636 sits **behind** 1441, so an arrival for a presence that is already
/// root reaches neither branch and writes no camera.
///
/// The promotion is the normal case and that test carries it, because a hop
/// always interleaves a `Complete` and `hold_for_arrival` marks the record a
/// child again. This is the other one, and `TerrainFrame::arrive`'s own doc
/// names it: "an existing record keeps its position". The pin runs
/// `CompleteMovement` for that agent too, finds it root at 1441 and returns
/// before 1615, so a camera the viewer moved with an `AgentUpdate` in between
/// survives the second arrival. A port that gated the reset on the flags alone
/// overwrites what the viewer sent here, and so does one that reset on every
/// arrival whatever the record was.
#[test]
fn a_rearrival_on_a_root_presence_keeps_the_camera_the_viewer_sent() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let hopper = Uuid::from_u128(HOP);
    let hop_feed = viewer_returning(&frame, hopper, EAST_OF_SENDER, VIA_LOGIN);
    drain(&[&hop_feed]);

    // The promotion itself: a child whose teleport was not `Default`, arriving
    // at the landing point with its camera reset to it (1633-1636).
    let hop_pose = complete(&frame, hopper, standing_return(LANDING));
    frame
        .arrive(hopper, hop_pose, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_frames(&frame, 2);
    assert_eq!(
        camera_of(&frame, hopper),
        LANDING,
        "the promotion the other test carries did not run, so this one has no \
         root presence to refuse a second arrival on"
    );

    // The viewer's own update, which moves the camera off the body.
    camera(&frame, hopper, CAMERA_MOVED);
    assert_eq!(camera_of(&frame, hopper), CAMERA_MOVED);

    // A second arrival on the same record, with the same flags still on its
    // link. 1441 refuses it, so the camera stays where the viewer put it.
    frame
        .arrive(hopper, hop_pose, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_frames(&frame, 2);
    assert_eq!(
        camera_of(&frame, hopper),
        CAMERA_MOVED,
        "a second arrival reset the camera of a presence that was already root, \
         so 1441's guard is not the gate `promoted` reads as"
    );
}
