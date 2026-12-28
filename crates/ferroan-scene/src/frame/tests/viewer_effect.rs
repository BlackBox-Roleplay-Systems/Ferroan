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
//! depend on the physics tick, and the position the pin reads is
//! `SceneAgent.AbsolutePosition`, which here is the login pose: `post_login`
//! seats it with no actor, so no tick changes it.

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
    // sender its own effect here. Without this the assertion below is vacuous,
    // because a sender whose camera was never moved sits at the origin and
    // loses the discardable packet on distance instead.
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
