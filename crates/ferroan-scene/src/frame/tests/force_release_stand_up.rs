// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The one leg of the viewer's "Release Keys" button that
//! `fixtures/permissions/force-release.json` cannot drive, and the only one of
//! `ScenePresence.HandleForceReleaseControls`'s (6542-6576 at Pin10
//! `7dbaf74dd6`) whose reading a wrong implementation would not show
//! elsewhere: the stand-up at 6574-6575.
//!
//! The recording holds `isSatOnObject` false on all nineteen of its rows,
//! because `tools/permissions-oracle` cannot seat a presence — standing one up
//! runs `AddToPhysicalScene` (3418) and `SendAvatarDataToAllAgents` (3426),
//! which its scene cannot serve (`tools/permissions-oracle/README.md`, "The
//! force-release recording"). Seating one here needs the sit machinery
//! `physics_sit_replay.rs` and `character.rs` drive against a `&mut Scene`, so
//! these cases hold the scene rather than post at a `TerrainFrame`; the
//! packet half — the circuit's decode, the id gate, the region's route and the
//! frame's door — is `controls_state.rs`'s and `circuit_tests.rs`'s, and is
//! already covered over the whole way.
//!
//! Four cases, and between them they pin the guard exactly. The pin's first
//! term is `IsSatOnObject` (1019, `ParentID != 0`) and not `IsSitting` (1020),
//! whose other term is `SitGround`:
//!
//! * a viewer sitting on a sit target **is stood up**, which is the case the
//!   committed guard missed while it read only the NPC pipeline's record;
//! * the same stand **reaches an onlooker**, 3426 going to every presence and
//!   not only to the one stood up;
//! * a presence sitting **on the ground** keeps its seat, and the release still
//!   runs around it — the case `IsSitting` (1020) would have stood up;
//! * an **NPC** seated through the NPC door is stood up through that door's
//!   stand, which releases the claim the viewer's stand would leave bound.
//!
//! Three of the four were driven to fail by a wrong guard and the fourth was
//! not, which is the honest split between them: 1019 read over one record
//! reddens the first two, and 1020 reddens the third. The NPC case reddens on
//! neither, both wrong guards standing an NPC up still — it is the door's
//! contract and not a reading a mutation can put in doubt.
//!
//! The pin reads the presence's own `ParentID`, which both of its sit pipelines
//! write, so the seat is read across both here and the stand runs through the
//! door for the pipeline that wrote it — the read and the dispatch
//! [`Scene::scene_un_sit`] makes of the same field (Q629), and the reason a
//! stand through the wrong door finds no seat and takes the ground branch.

use super::*;

use std::sync::Arc;

/// The viewer, the onlooker and the NPC. Three ids, so a stand that moved the
/// wrong presence shows up in the assertions rather than in a pose.
const AGENT: u128 = 0x930A_0001;
const ONLOOKER: u128 = 0x930A_0002;
const NPC: u128 = 0x930A_0003;
/// The sit target's part.
const SEAT: u128 = 0x930A_00B1;

/// 6562's `SendTakeControls(int.MaxValue, false, false)`: the packet the
/// release sends whatever else it does, and the witness that the handler ran to
/// the stand rather than returning early.
const RELEASE_ALL: u32 = i32::MAX as u32;

fn agent() -> Uuid {
    Uuid::from_u128(AGENT)
}

fn onlooker() -> Uuid {
    Uuid::from_u128(ONLOOKER)
}

fn npc_agent() -> Uuid {
    Uuid::from_u128(NPC)
}

fn seat_uuid() -> Uuid {
    Uuid::from_u128(SEAT)
}

/// The stored part with an active sit target a metre up, the scene holding it,
/// and a viewer attached to it and arrived on the part's ground point. The
/// part's shape is the one Q198a's viewer sit tests seat on.
fn sit_scene() -> (Scene, Arc<ViewerFeed>) {
    let mut part = crate::xml::blank_part();
    part.uuid = seat_uuid();
    part.local_id = 731;
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.sit_target_position = [0.0, 0.0, 1.0];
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
    let feed = open_stored_viewer(&mut scene, agent());
    arrive(&mut scene, agent());
    let _ = feed.take_avatar_packets(usize::MAX);
    (scene, feed)
}

/// `Request::Arrive` for one of these scenes, on the part's ground point.
fn arrive(scene: &mut Scene, who: Uuid) {
    let (reply, _stored) = pending();
    assert!(answer(
        Request::Arrive {
            agent: who,
            pose: pose_at([128.0, 128.0, 25.0]),
            look_at: [1.0, 0.0, 0.0],
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
}

/// The `ScriptControlChange` packets among a drained queue, in order, as
/// `(take_controls, controls, pass_to_agent)`. The reader `controls_state.rs`
/// carries over: the two modules are siblings under `frame::tests` and neither
/// reaches the other's private helpers.
///
/// Both readers here take the queue a case drained once rather than the feed,
/// so a case that reads two of them compares one drain and not an empty second
/// one.
fn release_packets(packets: &[AvatarPacket]) -> Vec<(bool, u32, bool)> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ScriptControlChange(packet) => Some(packet),
            _ => None,
        })
        .map(|packet| {
            let block = packet
                .data
                .first()
                .expect("a SendTakeControls packet carries one DataBlock");
            (block.take_controls, block.controls, block.pass_to_agent)
        })
        .collect()
}

/// The `AvatarPacket::Full` blocks among a drained queue, in order: the
/// corrected avatar block 3426 sends to every presence when an object sitter
/// stands.
fn full_blocks(packets: &[AvatarPacket]) -> Vec<(u32, [f32; 3])> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Full(full) => Some((full.parent, full.position)),
            _ => None,
        })
        .collect()
}

/// 6574-6575 over the viewer's own pipeline: `Avatar::seat` is the record the
/// wire sit writes and `Body::sit` is not, so a guard reading only the body's
/// record leaves this presence seated. The stand that follows releases the
/// record and sends 3426's corrected block, its parent zeroed (3358).
#[test]
fn the_button_stands_a_viewer_sitting_on_an_object_up() {
    let (mut scene, feed) = sit_scene();

    apply(
        Inbound::SitRequest {
            agent: agent(),
            target: seat_uuid(),
            offset: [0.0, 0.0, 0.0],
        },
        &mut scene,
    );
    let _ = feed.take_avatar_packets(usize::MAX);

    let seated = scene.presences.get(&agent()).expect("the presence");
    assert!(seated.seat.is_some(), "the wire sit records the seat");
    assert!(
        seated.body.sits_on_object(),
        "and sets the body's own object-seat flag"
    );
    assert!(
        seated.body.sitting_on().is_none(),
        "while the NPC door's record — the one `IsSatOnObject`'s accessor reads — \
         stays empty for a viewer"
    );
    assert!(seated.body.is_sitting(), "1020 holds of it");
    assert!(
        scene.stand_pose_for(agent()).is_some(),
        "the seat gathers a stand pose while the part is stored"
    );

    scene.force_script_control_release(agent());

    let standing = scene.presences.get(&agent()).expect("the presence");
    assert!(
        !standing.body.is_sitting(),
        "6574-6575: IsSatOnObject stood the viewer up"
    );
    assert!(
        standing.seat.is_none(),
        "the viewer's record is the one released"
    );
    assert!(
        !standing.body.view().sit_ground,
        "and the ground term was never set"
    );
    let fulls = full_blocks(&feed.take_avatar_packets(usize::MAX));
    assert_eq!(
        fulls.len(),
        1,
        "3426: one corrected block to the standing presence's own feed"
    );
    assert_eq!(fulls[0].0, 0, "3358's ParentID = 0");
    close3(
        "the stand's block",
        fulls[0].1,
        scene.presences[&agent()].pose.position,
    );
}

/// The same button on a second viewer, so the effect is one another viewer
/// sees and not only the sitter's own: 3426 goes to every presence, and the
/// onlooker's feed carries the block with the parent released.
#[test]
fn an_onlooker_sees_the_stood_up_viewer_corrected_block() {
    let (mut scene, feed) = sit_scene();
    let watching = open_stored_viewer(&mut scene, onlooker());
    arrive(&mut scene, onlooker());
    let _ = watching.take_avatar_packets(usize::MAX);

    apply(
        Inbound::SitRequest {
            agent: agent(),
            target: seat_uuid(),
            offset: [0.0, 0.0, 0.0],
        },
        &mut scene,
    );
    let _ = feed.take_avatar_packets(usize::MAX);
    let _ = watching.take_avatar_packets(usize::MAX);

    scene.force_script_control_release(agent());

    let fulls = full_blocks(&watching.take_avatar_packets(usize::MAX));
    assert_eq!(
        fulls.len(),
        1,
        "3426 reaches the onlooker too, got {fulls:?}"
    );
    assert_eq!(fulls[0].0, 0, "the parent is released in what it is told");
    close3(
        "the block the onlooker is told",
        fulls[0].1,
        scene.presences[&agent()].pose.position,
    );
}

/// 6574 reads `IsSatOnObject` (1019) and not `IsSitting` (1020), whose other
/// term is `SitGround`: a presence sitting on the ground keeps its seat through
/// the button. The release runs around it — 6562's packet is unconditional — so
/// the case is not a pass by an early return.
#[test]
fn a_ground_sitter_keeps_its_seat_through_the_button() {
    let (mut scene, feed) = sit_scene();

    apply(
        Inbound::Agent {
            agent: agent(),
            update: walking_update(1_000, 1, crate::motion::CONTROL_SIT_ON_GROUND),
        },
        &mut scene,
    );
    let _ = feed.take_avatar_packets(usize::MAX);

    let seated = scene.presences.get(&agent()).expect("the presence");
    assert!(seated.body.view().sit_ground, "the ground sit holds");
    assert!(seated.body.is_sitting(), "1020 holds of a ground sitter");
    assert!(
        !seated.body.sits_on_object() && seated.body.sitting_on().is_none(),
        "while neither of 1019's two records does"
    );

    scene.force_script_control_release(agent());

    let avatar = scene.presences.get(&agent()).expect("the presence");
    assert!(
        avatar.body.view().sit_ground,
        "6574 reads 1019: the ground sit keeps its seat"
    );
    assert!(
        avatar.body.is_sitting(),
        "which is the reading 1020 would have stood up"
    );
    // One drain, read twice: 6562's packet is the witness that the handler ran
    // to the stand rather than returning early, and the empty block list is
    // 3420-3428 sitting behind 3338's `satOnObject`.
    let packets = feed.take_avatar_packets(usize::MAX);
    assert_eq!(
        release_packets(&packets),
        vec![(false, RELEASE_ALL, false)],
        "6562 ran, so the refusal above is the guard's and not an early return"
    );
    assert!(
        full_blocks(&packets).is_empty(),
        "a ground stand sends no block: 3420-3428 sits behind 3338's satOnObject"
    );
}

/// 6574-6575 over the NPC pipeline: `HandleAgentSit` (3922-3924) writes
/// `Body::sit` and leaves the viewer's record and the body's object-seat flag
/// alone, so the stand goes out through the door that reads that record and
/// releases the claim the table holds (3528, 3420-3423). A stand through the
/// viewer's door would find no `Avatar::seat`, clear the body's flags and leave
/// the claim bound.
#[test]
fn the_button_stands_an_npc_up_through_the_npc_door() {
    let mut part = crate::xml::blank_part();
    part.uuid = seat_uuid();
    part.local_id = 731;
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.sit_target_position = [0.0, 0.0, 1.0];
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

    let npc = create_npc(
        &mut scene,
        npc_input(Some(npc_agent()), "Sitter", "Npc", [128.0, 128.0, 25.0]),
    )
    .expect("the npc");
    assert!(npc_sit(&mut scene, npc, seat_uuid()), "3922-3924 seated it");

    let seated = scene.presences.get(&npc).expect("the presence");
    assert!(
        seated.body.sitting_on().is_some(),
        "the NPC door writes the body's record"
    );
    assert!(
        !seated.body.sits_on_object() && seated.seat.is_none(),
        "and leaves the viewer's two alone"
    );
    assert_eq!(
        scene.sit_claims.get(&seat_uuid()),
        Some(&npc),
        "3528: the NPC holds the target"
    );

    scene.force_script_control_release(npc);

    let stood = scene.presences.get(&npc).expect("the presence");
    assert!(
        !stood.body.is_sitting(),
        "6574-6575 stood the NPC up through its own door"
    );
    assert!(
        stood.body.sitting_on().is_none(),
        "the record that door wrote is the one released"
    );
    assert_eq!(
        scene.sit_claims.get(&seat_uuid()),
        None,
        "3420-3423 released the claim, which the viewer's door would not"
    );
}
