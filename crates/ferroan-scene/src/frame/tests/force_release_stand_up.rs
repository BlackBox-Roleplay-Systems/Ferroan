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
            active_group: None,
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

/// The seat's child prim, and the two scripts the pin's case grants.
const SEAT_CHILD: u128 = 0x930A_00B2;
const SEAT_SCRIPT: u128 = 0x930A_00C1;
const SEAT_CHILD_SCRIPT: u128 = 0x930A_00C2;
/// `ScenePresenceSitTests.cs` 444-445's two bits, plus the `16` the same file's
/// case at 465 grants beside them.
const PERM_SEAT_MASK: i32 = 4 | 2048 | 16;
/// `SlConst.PERMISSION_CONTROL_CAMERA` (`SlConst.cs` 213 at Pin10).
const PERM_CAMERA: i32 = 2048;

/// One granted script row, the way `ScenePresenceSitTests.cs` 447-458's
/// `AddGrantedScript` writes it: an LSLText task item carrying `mask` and the
/// granter `who`.
fn granted_script(serial: u32, item: u128, who: Uuid, mask: i32) -> InventoryItem {
    let mut row = crate::xml::blank_item(serial);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = crate::region_start::INV_TYPE_LSL;
    row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    row.running = true;
    row.perms_granter = who;
    row.perms_mask = mask;
    row
}

/// The seat of `ScenePresenceSitTests.cs` 462-478: a two-prim object whose root
/// carries the sit target and a script granted `TakeControls | ControlCamera |
/// 16`, and whose child carries a script granted `ControlCamera` alone. Neither
/// ever takes the controls, which is what makes the seat leg observable on its
/// own — `TakeAllScriptControls` (6623-6634) answers null, so 6569-6570's
/// trigger never runs and nothing here comes from the engine leg.
fn seat_linkset() -> (Scene, Arc<ViewerFeed>) {
    let mut root = crate::xml::blank_part();
    root.uuid = seat_uuid();
    root.local_id = 731;
    root.link_num = 1;
    root.group_position = [128.0, 128.0, 25.0];
    root.shape.pcode = 9;
    root.shape.scale = [1.0, 1.0, 1.0];
    root.sit_target_position = [0.0, 0.0, 1.0];
    root.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    root.sit_target_active = true;
    root.sit_active_range = 0.0;
    root.items
        .push(granted_script(1, SEAT_SCRIPT, agent(), PERM_SEAT_MASK));
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(SEAT_CHILD);
    child.local_id = 732;
    child.link_num = 2;
    child.group_position = [129.0, 128.0, 25.0];
    child.shape.pcode = 9;
    child.shape.scale = [1.0, 1.0, 1.0];
    child
        .items
        .push(granted_script(1, SEAT_CHILD_SCRIPT, agent(), PERM_CAMERA));
    let group = crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, child],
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

/// Q930 FIX 2: `ScenePresence.cs` 3352-3356, the two legs `StandUp`'s
/// sat-on-object branch runs before it releases the seat —
/// `part.ParentGroup.RemoveScriptsPermissions(this, 2048 | 4)` over every part of
/// the seat's linkset, then `ControllingClient.SendClearFollowCamProperties(part.ParentUUID)`.
///
/// The pin's case is `ScenePresenceSitTests.cs` 462-478
/// (`StandingRevokesCameraAndControlsFromScriptsInEveryPrimOfTheObject`): a
/// two-prim object, the root's script granted `TakeControls | ControlCamera | 16`
/// and the child's `ControlCamera` alone, and after the stand the root reads 16
/// with the sitter still its granter, the child reads 0, and the group's UUID is
/// in `ClearedCameras`. The sibling at 481-497 is the other half: a grant from
/// another avatar is not the standing avatar's to lose, which the granter filter
/// at 943-944 answers and which [`a_forced_release_leaves_a_script_item_another_avatar_granted_alone`]
/// in `controls_state.rs` already pins.
///
/// The child's row is the case the FIX names twice over: a script that holds
/// camera permission and never took the controls, so the core's strip at 6567 —
/// which the button runs before the stand — cannot reach it, and only the seat's
/// own two bits do. Before the fix neither leg ran: the viewer branch cleared the
/// occupancy and broadcast the standing pose, and the seat's grants and its
/// follow camera were left standing.
#[test]
fn the_stand_from_a_scripted_seat_strips_both_bits_over_the_whole_linkset() {
    let (mut scene, feed) = seat_linkset();

    apply(
        Inbound::SitRequest {
            agent: agent(),
            target: seat_uuid(),
            offset: [0.0, 0.0, 0.0],
        },
        &mut scene,
    );
    let _ = feed.take_avatar_packets(usize::MAX);
    assert!(
        scene
            .presences
            .get(&agent())
            .expect("the presence")
            .seat
            .is_some(),
        "the viewer is seated on the object"
    );

    scene.force_script_control_release(agent());

    let root = scene
        .objects
        .local_of_uuid(seat_uuid())
        .expect("the seat root resolved");
    let child = scene
        .objects
        .local_of_uuid(Uuid::from_u128(SEAT_CHILD))
        .expect("the seat child resolved");
    assert_eq!(
        scene
            .objects
            .part_item_grant(root, Uuid::from_u128(SEAT_SCRIPT)),
        Some((agent(), 16)),
        "3352-3354 ends both bits over the seat's group, and 951-952 keeps the \
         granter while the mask stands — the pin's own figure"
    );
    assert_eq!(
        scene
            .objects
            .part_item_grant(child, Uuid::from_u128(SEAT_CHILD_SCRIPT)),
        Some((Uuid::nil(), 0)),
        "the child's camera-only grant reaches zero, and the granter goes with \
         it (949-952)"
    );

    let cameras = feed
        .take_avatar_packets(usize::MAX)
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ClearFollowCamProperties(message) => Some(message.object_data.object_id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        cameras,
        vec![seat_uuid()],
        "3356: SendClearFollowCamProperties for the seat group, the id the pin's \
         own case reads out of ClearedCameras"
    );
}
