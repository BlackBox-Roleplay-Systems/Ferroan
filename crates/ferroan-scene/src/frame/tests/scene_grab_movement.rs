// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q859's drag and turn on a non-physical object, through the packet doors.
//!
//! Every case here pushes one of the region's six inbound posts —
//! `object_grab`, `object_grab_update`, `object_de_grab`, `object_spin_start`,
//! `object_spin_update` and `object_spin_stop` — the way the circuit's decode
//! arm pushes it, waits for the frame loop to take it, and then reads the
//! answer off the store and off the viewer's feed. The answer is the group's
//! pose and the offer, which is what the pin's handlers produce:
//! `GrabMovement`'s non-physical branch writes `UpdateGroupPosition`
//! (`SceneObjectGroup.cs` 4936–4937), `NonPhysicalSpinMovement`'s writes
//! `UpdateGroupRotationR` (5314–5318), and both handlers send
//! `SendGroupTerseUpdate` (4156–4174) outside the `CanMoveObject` gate at
//! `Scene.PacketHandlers.cs` 366–375 and 460–468.
//!
//! These parts carry no script but for the cases that need one, and hold the
//! PHYSICS bit for one. That is the half of the row this file closes and the
//! half the pin takes the plain branch for: a scripted group is refused the turn
//! by `ScriptCount` (5316). A physical root has a `PhysActor` and is steered
//! instead (4904, 5286); the steering is pending in `docs/found/Q859.md`, and
//! the one physical case below witnesses the refusal the pending steering leaves
//! behind. Two more cases wear the group, which `is_attachment` refuses ahead of
//! either write (4918–4919, 5314–5318) and whose offer `SendGroupTerseUpdate`'s
//! attachment branch (4161–4169) sends to the wearer in `PrimUpdateFlags.
//! TerseUpdate` (4166); the mark is the store's own setter and P2.13c owns the
//! door that writes it.
//!
//! `the_link_fixture_matches_pin10` in the parent module replays the same
//! nine operations against the pin's own recording (`fixtures/link/cases.json`);
//! this file is the packet-to-answer test beside it, and `scene_grab_replay.rs`
//! is the recording of the three grab packets' touch events, which carries no
//! movement.

use super::*;
use std::time::Duration;

/// The revision every line number above is read at, and the one
/// `fixtures/link/revision.txt` records.
const MOVE_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

const MOVE_OWNER: u128 = 0x859_0001;
const MOVE_STRANGER: u128 = 0x859_0002;
const MOVE_ROOT_UUID: u128 = 0x859_0010;
const MOVE_CHILD_UUID: u128 = 0x859_0011;
const MOVE_ITEM: u128 = 0x859_0021;

/// The attachment point the worn cases mark the group with, the packet's point
/// byte with no append bit and the one `attach.rs` wears the real door with.
const MOVE_WORN_POINT: u8 = 1;

/// The first private attachment point, `HUD_FIRST_POINT` (`attachments.rs` 522,
/// carrying `SceneObjectGroup.HasPrivateAttachmentPoint`'s range at
/// `SceneObjectGroup.cs` 467–473). A group worn here is seen by its wearer
/// alone, so the terse update a worn group's refused drag offers stops at the
/// wearer's own circuit.
const MOVE_HUD_POINT: u8 = 31;

/// `PCodeEnum.Primitive`, the pcode the pin's own attachment term names beside
/// the state byte (`SceneObjectGroup.cs` 816–820). The crate's shape tests read
/// the pair as a bare `9` (`arrival.rs` 189, `compressed_update.rs` 86); named
/// here so the case below reads as that term and not as a magic number.
const MOVE_PRIM_PCODE: u8 = 9;

/// The group's place before the drag, the place the packet asks for, the
/// stranger's own place, the child's offset from the root, and a destination
/// past the region's east edge — `stored_scene.rs` 1559 gives the region as
/// 256 m on both axes, so x = 300 is the figure `PositionIsInCurrentRegion`
/// (`Scene.cs` 3074–3085) refuses.
const MOVE_AT: [f32; 3] = [120.0, 64.0, 25.0];
const MOVE_TO: [f32; 3] = [123.0, 64.0, 25.0];
/// A second place, 3 m past `MOVE_TO`, for the drag that follows an admitted
/// one. An admitted move writes the packet's absolute position (4936–4937, over
/// `UpdateGroupPosition` 5857–5888), so a drag asking for the place the group is
/// already in answers the same whether it was refused or admitted; a case that
/// drags twice to one place cannot tell the two apart, and the restart below
/// drags somewhere the group is not.
const MOVE_FURTHER: [f32; 3] = [126.0, 64.0, 25.0];
const MOVE_CHILD_OFFSET: [f32; 3] = [6.0, 0.0, 0.0];
const MOVE_STRANGER_AT: [f32; 3] = [124.0, 64.0, 25.0];
/// East of the x = 128 line the two-parcel map divides on, so a presence
/// arriving here stands on a parcel of its own. `MOVE_AT` and `MOVE_STRANGER_AT`
/// are both west of it, and [`crate::parcels::ParcelMap::test_cover`]'s one
/// parcel covers both, which is the geography 6218's second term compares and
/// the reason the four cases below build a map of their own.
const MOVE_EAST_AT: [f32; 3] = [140.0, 64.0, 25.0];
const MOVE_OVER: [f32; 3] = [300.0, 64.0, 25.0];

/// A quarter turn about z, the rotation the fixture's turn cases carry. A
/// unit quaternion about an axis, so one `Normalize`
/// (`SceneObjectPart.cs` 1015) must leave it alone to within the ULP
/// [`move_turn_matches`] allows.
const MOVE_Z90: [f32; 4] = [
    0.0,
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
    std::f32::consts::FRAC_1_SQRT_2,
];
const MOVE_UNTURNED: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Milliseconds past `GrabMovement`'s window, which reads `Util.GetTimeStampMS`
/// (`Util.cs` 3685–3688) against a `lastTouchTime` that starts at 0
/// (`SceneObjectGroup.cs` 4850). The pin's oracle has been up for seconds by
/// the time it drags; freezing the frame's own clock here keeps the movement
/// measured on the movement and not on how long the frame has been building.
const MOVE_AGE_MS: i64 = 10_000;

const MOVE_WAIT: Duration = Duration::from_secs(5);

/// A turn, read the way the fixture's own scene comparison reads a rotation:
/// within `1e-4`, and not exactly. The group's rotation is written through the
/// part's `Normalize` (`SceneObjectPart.cs` 1012–1016), and at this magnitude
/// ferroan's lands one ULP above the pin's — `0.7071068` where the recording
/// carries `0.70710677` — which is the drift `the_link_fixture_matches_pin10`
/// compares at, and passes. `docs/found/Q859.md` records it.
fn move_turn_matches(got: [f32; 4], want: [f32; 4]) -> bool {
    got.iter()
        .zip(want)
        .all(|(left, right)| (left - right).abs() <= 1e-4)
}

/// One stored part: a blank box the given agent owns outright, at the given
/// place, optionally blocking a grab and optionally holding one running LSL
/// item. The item is an inventory row and not a subscription:
/// `Scene::holds_anytouch` reads the word the script thread published for the
/// item's session, so an item no thread holds subscribes to nothing and holds
/// nothing (`an_item_alone_neither_stamps_the_touch_nor_holds_the_drag`).
fn move_part(
    uuid: u128,
    at: [f32; 3],
    owner: Uuid,
    block_grab: bool,
    scripted: bool,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.group_position = at;
    part.owner_id = owner;
    part.base_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.block_grab = block_grab;
    if scripted {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(MOVE_ITEM);
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding the given parts on the fixture's parcel, built the way
/// `link_test_frame` builds one: the parcel is what `CanMoveObject` matches the
/// owner against, and a part's own place is stored and not settled.
fn move_frame(owner: Uuid, parts: Vec<ObjectPart>) -> TerrainFrame {
    let flags = 1 | 2 | 8 | (1 << 13) | (1 << 27) | (1 << 29);
    let parcels = crate::parcels::ParcelMap::test_cover(owner, flags);
    let groups = vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }];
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

fn move_agent(uuid: u128) -> Uuid {
    Uuid::from_u128(uuid)
}

/// The owner and a stranger, each attached and logged in beside the object, as
/// the fixture's two clients are.
fn move_seats(frame: &TerrainFrame) -> (Uuid, Uuid, Arc<ViewerFeed>, Arc<ViewerFeed>) {
    let owner = move_agent(MOVE_OWNER);
    let stranger = move_agent(MOVE_STRANGER);
    let (_owner_id, owner_feed, _owner_seeds) = attach(frame, owner);
    let (_stranger_id, stranger_feed, _stranger_seeds) = attach(frame, stranger);
    login(frame, owner, pose_at(MOVE_AT));
    login(frame, stranger, pose_at(MOVE_STRANGER_AT));
    wait_frames(frame, 3);
    (owner, stranger, owner_feed, stranger_feed)
}

fn move_local(frame: &TerrainFrame, uuid: u128) -> u32 {
    frame
        .objects
        .local_of_uuid(Uuid::from_u128(uuid))
        .expect("the frame stored the part")
}

/// The group's place and turn as the store reports them: the root's
/// `GroupPosition` — `ParentGroup.AbsolutePosition` — and the root's own
/// `GetWorldRotation`.
fn move_pose(frame: &TerrainFrame, root: u32) -> ([f32; 3], [f32; 4]) {
    let pose = frame
        .objects
        .part_pose(root)
        .unwrap_or_else(|| panic!("the group root {root} is not live"));
    (pose.root_position, pose.root_rotation)
}

/// One door, then the frames that drain it: a packet's post is one inbound slot
/// with no answer, so the test waits for the frame loop to take it as the
/// region's tick does.
fn move_grab(frame: &TerrainFrame, agent: Uuid, local: u32) {
    frame
        .object_grab(agent, local, None)
        .expect("the grab door took the post");
    wait_frames(frame, 3);
}

fn move_grab_update(frame: &TerrainFrame, agent: Uuid, uuid: Uuid, at: [f32; 3]) {
    frame
        .object_grab_update(agent, uuid, at, None)
        .expect("the grab update door took the post");
    wait_frames(frame, 3);
}

fn move_de_grab(frame: &TerrainFrame, agent: Uuid, local: u32) {
    frame
        .object_de_grab(agent, local, None)
        .expect("the degrab door took the post");
    wait_frames(frame, 3);
}

fn move_spin_start(frame: &TerrainFrame, agent: Uuid, uuid: Uuid) {
    frame
        .object_spin_start(agent, uuid)
        .expect("the spin start door took the post");
    wait_frames(frame, 3);
}

fn move_spin_update(frame: &TerrainFrame, agent: Uuid, uuid: Uuid, rotation: [f32; 4]) {
    frame
        .object_spin_update(agent, uuid, rotation)
        .expect("the spin update door took the post");
    wait_frames(frame, 3);
}

fn move_spin_stop(frame: &TerrainFrame, agent: Uuid, uuid: Uuid) {
    frame
        .object_spin_stop(agent, uuid)
        .expect("the spin stop door took the post");
    wait_frames(frame, 3);
}

/// The terse blocks one viewer was left holding, as sorted local ids. A drag
/// offers one per part of the group and `SendGroupTerseUpdate`
/// (`SceneObjectGroup.cs` 4171–4173) offers to every client, so a two-part
/// linkset yields two ids per viewer. A worn group is terse too — 4166 asks the
/// wearer's own update for `PrimUpdateFlags.TerseUpdate` — so a full block
/// reaching this reader is a failure and not merely an unexpected id.
fn move_terse_ids(feed: &ViewerFeed, expected: usize) -> Vec<u32> {
    let deadline = std::time::Instant::now() + MOVE_WAIT;
    let mut ids = Vec::new();
    while ids.len() < expected {
        match feed.take_update() {
            Some(ViewerUpdate::PrimTerse { block, .. }) => {
                ids.push(u32::from_le_bytes(
                    block[0..4].try_into().expect("four bytes"),
                ));
            }
            Some(_) => panic!("the viewer was offered an update that was not a terse block"),
            None => assert!(
                std::time::Instant::now() < deadline,
                "the handler offered no terse update"
            ),
        }
        if ids.len() < expected {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    ids.sort_unstable();
    ids
}

/// Complete the two arrivals `move_seats` logged in.
///
/// `Request::Pose` holds the actor back — "Chat can read this pose
/// immediately. The actor waits until the arrival packet samples it"
/// (`frame.rs` 13225–13227) — and `ScenePresence.SendAttachmentUpdate` 6167
/// returns on `IsChildAgent`, which Ferroan's body answers from that hold
/// (`motion.rs` 645–647: the child flag **or no actor**). A worn group's terse
/// offer is therefore nothing at all until the arrival runs, and the two cases
/// below that read it complete the arrival the way `agent_info_replay.rs`
/// 942–952 does: `TerrainFrame::arrive` is the frame's `CompleteMovement`, and
/// `arrive_at_rest` (`frame.rs` 14729–14734) clears the child flag and takes a
/// new actor — the pin's "`sp.Velocity = Vector3.Zero` and a new physics actor
/// at rest" (`motion.rs` 979).
fn move_arrived(frame: &TerrainFrame, seats: [(Uuid, [f32; 3]); 2]) {
    for (agent, at) in seats {
        let look_at = [at[0] + 1.0, at[1], at[2]];
        frame
            .arrive(agent, pose_at(at), look_at)
            .expect("the arrival posts")
            .blocking_wait()
            .expect("the frame answered the arrival");
    }
    wait_frames(frame, 3);
}

/// The touch trio as one running LSL item on the root, started through the
/// frame's own region-start door — the run that seats the session and publishes
/// the word the engine's mask carries, which is what
/// [`TerrainFrame::holds_anytouch`] reads and the inventory row alone is not.
/// The sink's notes are dropped: what these cases observe is the drag and the
/// viewer feeds, and a `llSay` on channel 0 rides neither.
fn move_start_touch_script(frame: &TerrainFrame) -> Arc<ScriptThread> {
    let source = b"default {\
        touch_start(integer n) { llSay(0, \"start\"); }\
        touch(integer n) { llSay(0, \"touch\"); }\
        touch_end(integer n) { llSay(0, \"end\"); }\
    }";
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(MOVE_ITEM),
        part_id: Uuid::from_u128(MOVE_ROOT_UUID),
        asset_id: Uuid::nil(),
    };
    let sink: RegionSink = Box::new(|_note| {});
    let outcome = frame
        .start_region_script(item, source, true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the start answered");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the script did not start: {outcome:?}"
    );
    frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle was read")
        .expect("the frame's worker started no script thread")
}

/// Wait for the engine to apply an enable or a disable.
///
/// `SetScriptEvents`'s request is recorded and answered at once, and the flag
/// and the published word both move on the scheduler's next pass
/// (`PhloxExecutionScheduler.cs` 1363 calls `ProcessEnableDisable` between
/// `CheckSleepingScripts` and `DoTimeslices`), so the read is polled. The
/// witness is the session's own flag and not the published mask: polling the
/// mask would settle the instant the fix published it and would spin forever
/// without it, which is a hang and not a red test.
fn move_wait_enabled(thread: &ScriptThread, item: Uuid, enabled: bool) {
    let until = std::time::Instant::now() + MOVE_WAIT;
    loop {
        let lifecycle = thread
            .region_lifecycle(item)
            .expect("the session is held")
            .expect("the session is still held");
        if lifecycle.general_enable == enabled {
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "the session's enable flag never settled at {enabled}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ── The drag ─────────────────────────────────────────────────────────────────

/// The owner's drag on a non-physical root it may move: the group goes to the
/// position the packet carries and the viewer is left holding the terse update.
/// This is `GrabMovement`'s non-physical branch end to end — the gate at
/// `Scene.PacketHandlers.cs` 366, then `UpdateGroupPosition` at
/// `SceneObjectGroup.cs` 4936–4937, then the handler's own
/// `SendGroupTerseUpdate` at 375. The fixture's `drag-own-solo` recorded the
/// same three facts: the group at [123, 64, 25] and one terse update at 0x1F000
/// to each of its two clients.
#[test]
fn an_admitted_drag_moves_the_group_and_offers_the_terse_update() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, stranger, owner_feed, stranger_feed) = move_seats(&frame);
    move_arrived(&frame, [(owner, MOVE_AT), (stranger, MOVE_STRANGER_AT)]);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));

    move_grab_update(&frame, owner, uuid, MOVE_TO);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_TO, "the drag did not move the group");
    assert_eq!(rotation, MOVE_UNTURNED, "a drag wrote the group's turn");
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "the owner's terse update"
    );
    assert_eq!(
        move_terse_ids(&stranger_feed, 1),
        vec![root],
        "SendGroupTerseUpdate sends to every client, not the dragger alone"
    );
}

/// A stranger's drag: `CanMoveObject` refuses, the group does not move, and the
/// terse update still goes out. The pin says why at `Scene.PacketHandlers.cs`
/// 371–374 — a moving user's client must learn the simulator's position even
/// when the object is locked, so that it snaps back — and
/// `SendGroupTerseUpdate` sits outside the gate for exactly that. The fixture's
/// `drag-stranger-refused` recorded the group unmoved and one terse update to
/// each client.
#[test]
fn a_strangers_drag_moves_nothing_and_still_offers_the_terse_update() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (_owner, stranger, _owner_feed, stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));

    move_grab_update(&frame, stranger, uuid, MOVE_TO);

    let (position, _rotation) = move_pose(&frame, root);
    assert_eq!(
        position, MOVE_AT,
        "a refused drag moved the group the stranger may not move"
    );
    assert_eq!(
        move_terse_ids(&stranger_feed, 1),
        vec![root],
        "the refused drag still offered the snap-back"
    );
}

/// The region's permission mode, which `CanMoveObject` reads and not a literal.
/// With no permission handler installed the pin's `OnMoveObject` delegate
/// (`Scene.Permissions.cs` 139) is null, so 532's branch is skipped whole and
/// 545's `return true` admits the move — a stranger included, and the null
/// group-and-client guards at 534–535 sitting inside that branch, never even
/// inspected. `Bypass` is the installed module's own branch
/// (`PermissionsModule.cs` 1569–1574), driven by `serverside_object_permissions`
/// at 158 and inverted there so the shipped default is not bypassed: the forced
/// value admits the move too, its one refusal being a non-owner moving another's
/// attachment, which this unattached part is not.
///
/// The stranger refused above under the default `Enforce` is the other half of
/// the witness: the same frame, the same part and the same packet answer
/// differently under each mode, so a gate that read a literal `Enforce` — the
/// defect this replaces — fails both arms here and passes the stranger case.
#[test]
fn the_regions_permission_mode_admits_the_strangers_drag() {
    for mode in [PermissionMode::NoModule, PermissionMode::Bypass] {
        let owner = move_agent(MOVE_OWNER);
        let frame = move_frame(
            owner,
            vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
        );
        let (_owner, stranger, _owner_feed, stranger_feed) = move_seats(&frame);
        frame
            .set_edit_permissions(mode)
            .expect("the mode door took the request")
            .blocking_wait()
            .expect("the mode lands");
        let root = move_local(&frame, MOVE_ROOT_UUID);
        let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
        frame.set_collision_clock_override(Some(MOVE_AGE_MS));

        move_grab_update(&frame, stranger, uuid, MOVE_TO);

        let (position, _rotation) = move_pose(&frame, root);
        assert_eq!(
            position, MOVE_TO,
            "the {mode:?} region refused a drag its own CanMoveObject admits"
        );
        assert_eq!(
            move_terse_ids(&stranger_feed, 1),
            vec![root],
            "the admitted drag still offered the group's update"
        );
    }
}

/// The same mode behind the ordinary object edit's move leg, which shares
/// `allows_move`: `frame.rs` 23720 answers `EditDecision::can_move` with it and
/// `object_change.rs` 318 keeps a group move or turn only on that answer. The
/// two gates do not move together, because `allows_edit` still reads the literal
/// `Enforce` — so under `NoModule` and `Bypass` a stranger's edit is refused and
/// its move admitted, which is `authorize`'s second branch and the one a mode
/// behind `can_move` reaches, while under `Enforce` both are refused and the
/// block is dropped whole, as `object_change.rs` 839's own case answers. The pin
/// agrees on the admitted side: `CanMoveObject` returns true with no handler
/// installed (`Scene.Permissions.cs` 532–545) and `DefaultPermissionsModule`'s
/// own takes the bypass branch at 1569–1574.
///
/// The parcel carries `ALLOW_A_PRIMITIVE_ENTRY`, so `CanObjectEntry` admits the
/// destination and an authorized group really moves; were that arm closed the
/// position would be refused and only the snap-back offered, and all three rows
/// would read the same and witness nothing. The kind is the viewer's own group
/// move, 9 — a single prim's kind 1 never asks (`object_change.rs` 107) — and
/// the child is there because a group of one is not what 4885's caller sends.
#[test]
fn the_regions_permission_mode_admits_the_strangers_group_edit() {
    for (mode, moves) in [
        (PermissionMode::NoModule, true),
        (PermissionMode::Bypass, true),
        (PermissionMode::Enforce, false),
    ] {
        let owner = move_agent(MOVE_OWNER);
        let mut child = move_part(MOVE_CHILD_UUID, MOVE_AT, owner, false, false);
        child.offset = MOVE_CHILD_OFFSET;
        let frame = move_frame(
            owner,
            vec![
                move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false),
                child,
            ],
        );
        let (_owner, stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
        frame
            .set_edit_permissions(mode)
            .expect("the mode door took the request")
            .blocking_wait()
            .expect("the mode lands");
        let root = move_local(&frame, MOVE_ROOT_UUID);
        frame.set_collision_clock_override(Some(MOVE_AGE_MS));

        frame
            .object_change(
                stranger,
                vec![crate::object_change::PrimEdit {
                    local_id: root,
                    kind: crate::object_change::GROUP | crate::object_change::POSITION,
                    data: MOVE_TO.map(|axis| axis.to_le_bytes()).concat(),
                }],
            )
            .expect("the object change door took the post");
        wait_frames(&frame, 3);

        let (position, _rotation) = move_pose(&frame, root);
        if moves {
            assert_eq!(
                position, MOVE_TO,
                "the {mode:?} region refused a group edit its own CanMoveObject admits"
            );
        } else {
            assert_eq!(
                position, MOVE_AT,
                "the {mode:?} region admitted a group edit its Enforce masks refuse"
            );
        }
    }
}

/// `BlockGrab`, refused at `SceneObjectGroup.cs` 4896–4900 before the physics
/// branch, so the group neither moves nor schedules from the movement. The
/// handler's own terse update still follows, outside the gate — which is what
/// the fixture's `drag-block-grab-refused` recorded, and the one row whose world
/// carries `block_grab`.
#[test]
fn a_block_grab_part_refuses_the_drag() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, true, false)],
    );
    let (owner, _stranger, owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));

    move_grab_update(&frame, owner, uuid, MOVE_TO);

    let (position, _rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "BlockGrab did not refuse the drag");
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "the refused drag still offered the snap-back"
    );
}

/// The same stored bit on the turn, where the pin reads it twice: `SpinStart`
/// refuses at 5137 (`BlockGrabOverride || m_rootPart.BlockGrab`) before the
/// release that follows, and `SpinMovement` at 5276–5280 before
/// `EndSpin`/`NonPhysicalSpinMovement`, so a blocked root neither ends a hold
/// nor takes the rotation the packet carries. The terse update still goes out,
/// because `ProcessSpinObject` sends it at 468 outside `SpinMovement`
/// altogether — the same out-of-gate offer the drag's refusal above gets at
/// 371–375, and the fixture's `turn-block-grab-refused` recorded it from the
/// pin beside `turn-stranger-refused`.
#[test]
fn a_block_grab_root_refuses_the_turn() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, true, false)],
    );
    let (owner, stranger, owner_feed, stranger_feed) = move_seats(&frame);
    move_arrived(&frame, [(owner, MOVE_AT), (stranger, MOVE_STRANGER_AT)]);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);

    move_spin_start(&frame, owner, uuid);
    move_spin_update(&frame, owner, uuid, MOVE_Z90);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "BlockGrab did not refuse the turn");
    assert_eq!(
        rotation, MOVE_UNTURNED,
        "the refused turn wrote the rotation"
    );
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "the refused turn still offered the snap-back"
    );
    assert_eq!(
        move_terse_ids(&stranger_feed, 1),
        vec![root],
        "SendGroupTerseUpdate sends the refused turn to every client"
    );
}

/// A child's drag moves the whole group. `GrabMovement` takes the packet's
/// position as the group's own absolute place and `UpdateGroupPosition` writes
/// the root's (5881), so the child travels with it and ends up six metres past
/// where the viewer asked: the pin keeps no grabbed point for a non-physical
/// group, unlike the steer branch's anchor at 4964. The fixture's
/// `drag-child-moves-root` recorded the root at [123, 64, 25], the child's
/// absolute at [129, 64, 25] and two terse updates to each client, one per part.
#[test]
fn a_drag_on_a_child_moves_the_whole_group() {
    let owner = move_agent(MOVE_OWNER);
    let mut child = move_part(MOVE_CHILD_UUID, MOVE_AT, owner, false, false);
    child.offset = MOVE_CHILD_OFFSET;
    let frame = move_frame(
        owner,
        vec![
            move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false),
            child,
        ],
    );
    let (owner, _stranger, owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let child_local = move_local(&frame, MOVE_CHILD_UUID);
    let uuid = Uuid::from_u128(MOVE_CHILD_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));

    move_grab_update(&frame, owner, uuid, MOVE_TO);

    let (position, _rotation) = move_pose(&frame, root);
    assert_eq!(
        position, MOVE_TO,
        "dragging the child did not move the group's root"
    );
    let pose = frame
        .objects
        .part_pose(child_local)
        .expect("the child is live");
    assert_eq!(
        pose.world_position,
        [MOVE_TO[0] + MOVE_CHILD_OFFSET[0], MOVE_TO[1], MOVE_TO[2]],
        "the child did not travel with its root"
    );
    let mut want = vec![root, child_local];
    want.sort_unstable();
    assert_eq!(
        move_terse_ids(&owner_feed, 2),
        want,
        "a two-part group offers one terse update per part"
    );
}

/// A drag restuffs every child's own place and not only the root's.
/// `UpdateGroupPosition` writes the root (`SceneObjectGroup.cs` 5881) and the
/// restuff behind it (977–985) carries the group's place into every part,
/// "because physics may not have linksets but just loose SOPs in world";
/// `SceneObjectPart.GroupPosition`'s getter (873–897) then reports the field it
/// holds and writes that field on the way out, so a child the restuff missed
/// reads back stale here and saves stale: `persist.rs` 1212 binds each part's
/// own coordinates and not the root's. This checks the **stored** value and not
/// the pose [`a_drag_on_a_child_moves_the_whole_group`] reads, because a
/// computed world position can be right while the field the writer binds is
/// behind — which is the whole of the defect, and the reason the fixture replay
/// at `frame.rs` compares a child's place through the root's.
#[test]
fn a_drag_restuffs_every_childs_stored_group_position() {
    let owner = move_agent(MOVE_OWNER);
    let mut child = move_part(MOVE_CHILD_UUID, MOVE_AT, owner, false, false);
    child.offset = MOVE_CHILD_OFFSET;
    let frame = move_frame(
        owner,
        vec![
            move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false),
            child,
        ],
    );
    let (owner, _stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let child_local = move_local(&frame, MOVE_CHILD_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));

    move_grab_update(&frame, owner, uuid, MOVE_TO);

    let stored = |local: u32| {
        frame
            .objects
            .script_part(local)
            .unwrap_or_else(|| panic!("part {local} is not live"))
            .group_position
    };
    assert_eq!(
        stored(root),
        MOVE_TO,
        "the drag did not write the group's place at all"
    );
    assert_eq!(
        stored(child_local),
        MOVE_TO,
        "the child kept a stale group position: the root moved and the \
         child's own field did not, so the row `persist.rs` binds is behind"
    );
}

/// The degrab after a drag. `ReleaseGrab` and `ReleaseSpin`
/// (`Scene.PacketHandlers.cs` 325–326, 408–409) end a hold, and a non-physical
/// group holds none — `m_grabbed` is set only behind `pa.IsPhysical` at 4987 and
/// 4904, and `SceneObjectPart.OnGrab` (2783–2785) is an empty virtual — so the
/// group keeps the place the drag left it and the release schedules nothing. The
/// fixture's `drag-then-degrab` recorded exactly one terse update per client,
/// the drag's and not the release's.
#[test]
fn a_degrab_leaves_the_group_where_the_drag_put_it() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, _stranger, owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));

    move_grab(&frame, owner, root);
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let dragged = move_terse_ids(&owner_feed, 1);
    move_de_grab(&frame, owner, root);

    let (position, _rotation) = move_pose(&frame, root);
    assert_eq!(
        position, MOVE_TO,
        "the release moved the group the drag had placed"
    );
    assert_eq!(dragged, vec![root]);
    assert!(
        owner_feed.take_update().is_none(),
        "the release scheduled an update of its own"
    );
}

/// The 250 ms window a refusal opens: `GrabMovement` refuses a drag whose
/// `now - lastTouchTime` is under 250 (`SceneObjectGroup.cs` 4921–4927) and
/// re-stamps, so the window is measured from the refusal and not from the touch.
/// `lastTouchTime` starts at 0 (4850), and on this unscripted part no grab ever
/// stamps it — `Scene::stamp_last_touch` stamps only a part whose script
/// subscribes the touch trio — so the first reading is the region's own age, and
/// a region less than the window old refuses its first drag. This is the pin's
/// arithmetic on a frozen clock; the case below measures the same boundary from
/// a touch timestamp, and `docs/found/Q859.md` records that a real region
/// reaches the window only through a subscribed part's stamp.
#[test]
fn a_drag_inside_the_touch_window_is_refused_and_the_next_one_admitted() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, _stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(100));

    // 100 ms into the region's life and `lastTouchTime` still 0: refused, and
    // re-stamped at 100.
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let (young, _rotation) = move_pose(&frame, root);
    assert_eq!(young, MOVE_AT, "a drag 100 ms in was admitted");

    // 249 ms after that refusal: still inside, so refused again and re-stamped
    // at 349.
    frame.set_collision_clock_override(Some(349));
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let (still, _rotation) = move_pose(&frame, root);
    assert_eq!(
        still, MOVE_AT,
        "a drag 249 ms after the refusal was admitted"
    );

    // 250 ms after that refusal: the window has passed, the group takes the
    // position and the stamp goes back to 0 (4936).
    frame.set_collision_clock_override(Some(599));
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let (after, _rotation) = move_pose(&frame, root);
    assert_eq!(
        after, MOVE_TO,
        "a drag 250 ms after the refusal was refused"
    );
}

/// The two refusals an unscripted part cannot reach: the stamp a hand on a
/// scripted part writes, and the `anytouch` test standing behind the window.
/// `ObjectGrabHandler` stamps `lastTouchTime` with the clock reading when the
/// part the hand landed on — or the root alone, for a root grab — holds a script
/// the pin's `anytouch` event would fire (`SceneObjectGroup.cs` 2973–2986), and
/// the drag then refuses at the window (4921–4927) and, once the window has
/// passed, at `anytouch` (4929–4934). On an unscripted part neither is
/// reachable: `lastTouchTime` stays 0 (4850), so the window is the region's own
/// age and only a young region refuses — which is what the case above measures.
///
/// The decision is the subscription and not the inventory. The frame does run a
/// script thread and [`move_start_touch_script`] starts one on it, but no script
/// is started here, so nothing is published and the part's one LSL item decides
/// nothing: 2973–2986 stamps nothing and the `anytouch` gate at 4929–4934
/// answers false. That is the defect this replaces witnessed at the packet door.
/// The old version of this case read the item's presence as the subscription and
/// so refused the drag whatever the clock said, which is how a stopped script
/// and one declaring only `timer()` came to hold their group still.
///
/// The positive direction — a published `anytouch` mask stamps and refuses, and
/// the stop clearing it — is witnessed at the seam the frame reads, among
/// `ferroan-scripting`'s own cases for `SharedRuntime::publish_subscription`,
/// and through this door by
/// `a_stopped_touch_script_lets_the_drag_through_and_a_restart_holds_it_again`,
/// which starts a real touch script on a frame and drags it once the window has
/// closed. The seam cases read the published word and not the item, which is the
/// point: the inventory is not consulted at all.
#[test]
fn an_item_alone_neither_stamps_the_touch_nor_holds_the_drag() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, true)],
    );
    let (owner, _stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));

    assert!(
        frame
            .objects
            .script_item_ids(root)
            .is_some_and(|items| !items.is_empty()),
        "the part holds no LSL item, or this proves nothing"
    );

    // The hand lands: nothing is published, so 2973–2986 stamps nothing.
    move_grab(&frame, owner, root);
    assert_eq!(
        frame.objects.last_touch(root),
        0,
        "an item the part holds stamped the touch with no subscription"
    );

    // And the drag is admitted whatever the clock says: the region is old, the
    // window never opened and `anytouch` answers false.
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let (moved, _rotation) = move_pose(&frame, root);
    assert_eq!(
        moved, MOVE_TO,
        "an item the part holds refused the drag with no subscription"
    );
}

/// The same `anytouch` gate (4929–4934) across a stop and a restart, which is
/// the case `an_item_alone_neither_stamps_the_touch_nor_holds_the_drag` above
/// cannot reach: an inventory row that no thread holds is one state, and a
/// session that ran and was stopped is another. The pin refreshes the item's
/// subscription word on both transitions — `ChangeEnabledStatus`'s apply calls
/// `script.SetScriptEventFlags()` at `PhloxExecutionScheduler.cs` 2074, outside
/// its own `if (req.Enable)` / `else if`, and `LSLSystemAPI.cs` 562–569 gives
/// the word the call publishes: the session's mask while it is enabled and
/// unpaused, and zero otherwise. So the drag the stop admits is admitted by the
/// engine and not by a missing row, and the drag the restart refuses is refused
/// by the same word the first one was.
///
/// Every drag here clears the window first, so what moves the answer is the
/// subscription and not the 250 ms arithmetic: the first reads a 10 s old region
/// against `lastTouchTime` 0, the second 500 ms past the stamp the first
/// refusal wrote, and the third past the 0 the admitted drag reset (4936). The
/// third drag also asks for [`MOVE_FURTHER`] and not for `MOVE_TO` again: an
/// admitted move writes the packet's absolute position, so a drag to the place
/// the group already holds leaves it there whether it was refused or admitted,
/// and the restart half would have proved nothing.
///
/// What the restart half does prove is the behaviour and not the hunk. Once the
/// session is enabled again the next drive publishes the declared word at
/// `drive_held` (`crates/ferroan-scripting/src/thread.rs` 3908) as well as the
/// enable change does, and a disabled session is never driven at all — the
/// guard at 3754 — so the two publications cannot be told apart from here. The
/// mutation that takes the enable change's own publication out and leaves the
/// drive's in leaves this case green; the place that measures the change alone
/// is `a_stop_clears_the_published_subscription_and_a_start_restores_it`
/// (`crates/ferroan-scripting/src/thread.rs` 16094), whose start half reads the
/// word before any drive can put it back.
#[test]
fn a_stopped_touch_script_lets_the_drag_through_and_a_restart_holds_it_again() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, true)],
    );
    let (owner, _stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    let item = Uuid::from_u128(MOVE_ITEM);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));
    let thread = move_start_touch_script(&frame);

    // Running: the refusal is `anytouch`'s and not the window's, and it
    // re-stamps at the reading (4929–4934).
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let (running, _rotation) = move_pose(&frame, root);
    assert_eq!(
        running, MOVE_AT,
        "a running touch script did not hold its group's drag"
    );
    assert_eq!(
        frame.objects.last_touch(root),
        MOVE_AGE_MS,
        "the refusal did not re-stamp the touch"
    );

    // Stopped: the word goes to zero with the flag and the session is still
    // held, so 500 ms past that stamp the drag is admitted.
    assert!(
        thread
            .region_set_enabled(item, false)
            .expect("the stop was sent"),
        "the session was not there to stop"
    );
    move_wait_enabled(&thread, item, false);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS + 500));
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let (stopped, _rotation) = move_pose(&frame, root);
    assert_eq!(
        stopped, MOVE_TO,
        "a stopped touch script still held its group's drag"
    );

    // Restarted: the declared word comes back, and with the stamp the admitted
    // drag reset to 0 the window is clear at once, so the drag is refused and
    // the group stays where the admitted drag put it. The target is a place the
    // group is not in, so staying is a refusal and not a second visit to the
    // place it already holds.
    assert!(
        thread
            .region_set_enabled(item, true)
            .expect("the start was sent"),
        "the session was not there to restart"
    );
    move_wait_enabled(&thread, item, true);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS + 1_000));
    move_grab_update(&frame, owner, uuid, MOVE_FURTHER);
    let (again, _rotation) = move_pose(&frame, root);
    assert_eq!(
        again, MOVE_TO,
        "a restarted touch script did not hold its group's drag again"
    );
}

/// The 250 ms window measured from a **touch** timestamp and not from a refusal.
/// `GrabMovement` refuses while `now - lastTouchTime` is under 250
/// (`SceneObjectGroup.cs` 4921–4927) and re-stamps at the reading, and the
/// timestamp it measures from is the one `ObjectGrabHandler` wrote at the touch
/// (2973–2986). On a part whose script subscribes nothing that stamp never
/// happens, so this seeds the field the stamp would have written and measures
/// the boundary on both sides of the pin's own `<`: 249 ms past the touch
/// refuses, 250 does not.
///
/// Both halves are measured from the same touch. The first refusal re-stamps, so
/// the second half re-seeds the field rather than advancing the clock past a
/// stamp the refusal wrote — which would measure the window from a refusal and
/// pass for the wrong reason.
#[test]
fn the_touch_window_closes_at_250_ms_past_a_touch_timestamp() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, _stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    const TOUCHED_MS: i64 = 4_000;

    // 249 ms past the touch: inside the window, refused, re-stamped at 249.
    frame.objects.set_last_touch(root, TOUCHED_MS);
    frame.set_collision_clock_override(Some(TOUCHED_MS + 249));
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let (inside, _rotation) = move_pose(&frame, root);
    assert_eq!(inside, MOVE_AT, "a drag 249 ms past the touch was admitted");
    assert_eq!(
        frame.objects.last_touch(root),
        TOUCHED_MS + 249,
        "the window's refusal did not re-stamp at the reading"
    );

    // The same touch one millisecond older: the window is 250 ms and closes.
    frame.objects.set_last_touch(root, TOUCHED_MS);
    frame.set_collision_clock_override(Some(TOUCHED_MS + 250));
    move_grab_update(&frame, owner, uuid, MOVE_TO);
    let (outside, _rotation) = move_pose(&frame, root);
    assert_eq!(outside, MOVE_TO, "a drag 250 ms past the touch was refused");
}

// ── The turn ─────────────────────────────────────────────────────────────────

/// The owner's turn on a non-physical root with no script:
/// `NonPhysicalSpinMovement` (5314–5318) reaches `UpdateGroupRotationR`, so the
/// group takes the rotation the packet carries, normalised as the part's own
/// setter normalises it (`SceneObjectPart.cs` 1012–1016), and the viewer is left
/// holding the terse update `ProcessSpinObject` sends at 468. The fixture's
/// `turn-own-solo` recorded the same rotation and one terse update per client.
#[test]
fn an_admitted_turn_writes_the_group_rotation() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, stranger, owner_feed, stranger_feed) = move_seats(&frame);
    move_arrived(&frame, [(owner, MOVE_AT), (stranger, MOVE_STRANGER_AT)]);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);

    move_spin_start(&frame, owner, uuid);
    move_spin_update(&frame, owner, uuid, MOVE_Z90);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "a turn moved the group");
    assert!(
        move_turn_matches(rotation, MOVE_Z90),
        "the turn did not write the rotation: {rotation:?}"
    );
    assert_eq!(move_terse_ids(&owner_feed, 1), vec![root]);
    assert_eq!(
        move_terse_ids(&stranger_feed, 1),
        vec![root],
        "SendGroupTerseUpdate sends the turn to every client"
    );
}

/// A stranger's turn: the gate at `Scene.PacketHandlers.cs` 460 refuses, the
/// group does not turn, and `ProcessSpinObject`'s terse update still goes to
/// every client (464–468). The fixture's `turn-stranger-refused` recorded the
/// group unturned and one terse update to each client — the turn's own
/// out-of-gate witness, where the drag's is `drag-stranger-refused`.
#[test]
fn a_strangers_turn_writes_nothing_and_still_offers() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (_owner, stranger, _owner_feed, stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);

    move_spin_start(&frame, stranger, uuid);
    move_spin_update(&frame, stranger, uuid, MOVE_Z90);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "a refused turn moved the group");
    assert_eq!(rotation, MOVE_UNTURNED, "a refused turn wrote the rotation");
    assert_eq!(
        move_terse_ids(&stranger_feed, 1),
        vec![root],
        "the refused turn still offered the snap-back"
    );
}

/// A scripted group is refused the turn: `NonPhysicalSpinMovement` (5314–5318)
/// turns only when the group holds no script, the pin's own comment saying
/// "scripted objects must be blocked from spinning". The terse update still
/// follows, because `ProcessSpinObject` sends it outside `SpinMovement`
/// altogether. Ferroan reads the script count through the LSL item the part
/// holds, the stand-in `docs/found/Q466.md` records for `ScriptEvents`.
#[test]
fn a_scripted_group_refuses_the_turn() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, true)],
    );
    let (owner, _stranger, owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);

    move_spin_start(&frame, owner, uuid);
    move_spin_update(&frame, owner, uuid, MOVE_Z90);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "a scripted group was moved by a turn");
    assert_eq!(rotation, MOVE_UNTURNED, "a scripted group took the turn");
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "the refused turn still offered the snap-back"
    );
}

/// The spin stop after a turn: `ReleaseSpin` (5182–5189) ends a hold the group
/// never took — `m_spinning` is set only by `SteerSpin` (5250), reached only from
/// the physical branch at 5286 — so the turn stands and the release schedules
/// nothing. The fixture's `turn-then-spinstop` recorded the turn standing and one
/// terse update per client.
#[test]
fn a_spin_stop_leaves_the_turn_standing() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, _stranger, owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);

    move_spin_start(&frame, owner, uuid);
    move_spin_update(&frame, owner, uuid, MOVE_Z90);
    let turned = move_terse_ids(&owner_feed, 1);
    move_spin_stop(&frame, owner, uuid);

    let (_position, rotation) = move_pose(&frame, root);
    assert!(
        move_turn_matches(rotation, MOVE_Z90),
        "the release un-turned the group: {rotation:?}"
    );
    assert_eq!(turned, vec![root]);
    assert!(
        owner_feed.take_update().is_none(),
        "the release scheduled an update of its own"
    );
}

// ── The attachment ───────────────────────────────────────────────────────────

/// A worn group refuses the drag at `GrabMovement`'s own attachment test
/// (`SceneObjectGroup.cs` 4918–4919), ahead of the window and ahead of
/// `UpdateGroupPosition`, whose attachment branch (5861–5863) would write the
/// root's `AttachedPos` — a write target the attach rows own, as
/// `scene_position.rs` records for `llSetPos`.
///
/// The refusal is the guard's and not the store's: `object_change::apply`
/// writes a worn root's position anyway (`object_change.rs` 341–344, which
/// suppresses only the crossing), so nothing stands between the packet and that
/// write but this one test. The mark is the store's own setter,
/// `StoredScene::set_attachment`, which `Scene::attach_to_agent` writes through;
/// P2.13c owns the door and this case owns what a worn group answers. The
/// handler's update still goes out, in the terse spelling the attachment branch
/// of `SendGroupTerseUpdate` gives — 4166 asks the wearer's own update for
/// `PrimUpdateFlags.TerseUpdate`, and a full block here would carry the worn
/// group's name, permissions and shape to every open viewer.
#[test]
fn a_worn_group_refuses_the_drag_and_offers_terse() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, _stranger, owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));
    frame.objects.set_attachment(root, MOVE_WORN_POINT);
    assert!(
        frame.objects.is_attachment(root),
        "the group is worn, or this proves nothing"
    );

    move_grab_update(&frame, owner, uuid, MOVE_TO);

    let (position, _rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "the drag moved a group the viewer wears");
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "a worn group's offer goes out in terse flags, as 4166 gives it"
    );
}

/// Q859's review FIX 5, the fan-out leg: a worn group's terse update takes the
/// wearer's own route, and at a point that is not private every other open
/// viewer is in it. `SceneObjectGroup.SendGroupTerseUpdate` 4163–4167 asks
/// `ScenePresence.SendAttachmentUpdate` for `PrimUpdateFlags.TerseUpdate` and
/// returns, and that method offers the wearer at 6206–6207 and then loops the
/// region's presences at 6212–6226 — skipping the wearer, and skipping a
/// presence whose circuit is closed, which Ferroan's `is_open` answers for the
/// `p.ControllingClient` 6221 dereferences with no null test — and skipping
/// across parcels a wearer who hides (6218). The case above marks the group
/// worn through the store's own setter, which writes the registry half alone,
/// so its `wearer_of` finds nobody and the offers fan out the way an unworn
/// group's do; this one seats the attach through the frame's test-only door
/// onto `Scene::add_attachment`, the one place Ferroan writes both halves, and
/// so runs the route.
///
/// Both viewers are on the fixture's one parcel and neither hides, which is
/// what 6218 compares, so the second viewer is in the update and the assertion
/// is that it is — a route that offered the wearer alone would pass the case
/// below and fail here.
#[test]
fn a_worn_group_at_a_public_point_offers_its_terse_update_to_both_viewers() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, stranger, owner_feed, stranger_feed) = move_seats(&frame);
    move_arrived(&frame, [(owner, MOVE_AT), (stranger, MOVE_STRANGER_AT)]);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));
    let worn = frame
        .admit_attachment(owner, root, MOVE_WORN_POINT)
        .expect("the admit posts")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the wearer holds a presence and the part a stored group");
    assert_eq!(worn, uuid, "the seat wore a different root");
    assert!(
        frame.objects.is_attachment(root),
        "the group is worn, or this proves nothing"
    );
    while stranger_feed.take_update().is_some() {}

    move_grab_update(&frame, owner, uuid, MOVE_TO);

    let (position, _rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "the drag moved a group the viewer wears");
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "6206–6207 did not offer the wearer its own group's update"
    );
    assert_eq!(
        move_terse_ids(&stranger_feed, 1),
        vec![root],
        "6212–6226 did not offer the second viewer a public point's update"
    );
}

/// The same route's private leg: 6209–6210 returns before the fan-out on
/// `SceneObjectGroup.HasPrivateAttachmentPoint` (`SceneObjectGroup.cs`
/// 467–473, the 31–38 HUD range `crate::attachments::is_private_attachment_point`
/// carries), so a HUD worn here reaches its wearer's circuit and no other.
/// The reader is the stranger's own feed drained before the drag and then read
/// empty after it: the offer is queued on the frame thread inside the handler,
/// so the three frames `move_grab_update` waits are the ones that would have
/// carried it, and `move_terse_ids` has by then drained the wearer's.
#[test]
fn a_worn_group_at_a_hud_point_offers_its_terse_update_to_its_wearer_alone() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, stranger, owner_feed, stranger_feed) = move_seats(&frame);
    move_arrived(&frame, [(owner, MOVE_AT), (stranger, MOVE_STRANGER_AT)]);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));
    let worn = frame
        .admit_attachment(owner, root, MOVE_HUD_POINT)
        .expect("the admit posts")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the wearer holds a presence and the part a stored group");
    assert_eq!(worn, uuid, "the seat wore a different root");
    assert!(
        frame.objects.is_attachment(root),
        "the group is worn, or this proves nothing"
    );
    while stranger_feed.take_update().is_some() {}

    move_grab_update(&frame, owner, uuid, MOVE_TO);

    let (position, _rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "the drag moved a group the viewer wears");
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "6206–6207 did not offer the wearer its own HUD's update"
    );
    assert!(
        stranger_feed.take_update().is_none(),
        "6209–6210 let a private attachment point's update past to another viewer"
    );
}

/// A region map for the four cases below, which between them are the whole of
/// `ScenePresence.SendAttachmentUpdate` 6218's three terms and nothing else.
/// Both maps turn `SeeAVs` through `ParcelMap::replaced`, so the two fields 6218
/// reads stay the arrival stamp's — `TerrainFrame`'s `stamp_arrival_parcel`,
/// which writes `parcel` and `parcel_hide = !SeeAVs` off the parcel the presence
/// stands on — and no case here writes either by hand.
///
/// [`crate::parcels::ParcelMap::test_cover`]'s one covering parcel cannot carry
/// the geography: it puts every presence on local id 1, so 6218's second term is
/// false everywhere and the fan-out is never skipped.
/// [`ParcelMap::test_east_west`] gives two, west of x = 128 and east, and
/// `hide_west` decides whether the west one shows avatars. [`move_cover_map`] is
/// the covering parcel with `SeeAVs` where [`move_frame`] leaves it on or off,
/// which is the same geography with the second term forced false and the first
/// free to be true.
fn move_cover_map(owner: Uuid, hide: bool) -> crate::parcels::ParcelMap {
    let flags = 1 | 2 | 8 | (1 << 13) | (1 << 27) | (1 << 29);
    let map = crate::parcels::ParcelMap::test_cover(owner, flags);
    let mut parcel = map
        .by_local_id(1)
        .expect("the covering map holds one parcel")
        .clone();
    parcel.see_avs = !hide;
    map.replaced(parcel.local_id, parcel)
        .expect("the covering parcel took the replacement")
}

fn move_split_map(owner: Uuid, hide_west: bool) -> crate::parcels::ParcelMap {
    let flags = 1 | 2 | 8 | (1 << 13) | (1 << 27) | (1 << 29);
    let map = crate::parcels::ParcelMap::test_east_west(owner, flags);
    let mut west = map
        .by_local_id(1)
        .expect("the split map holds a west parcel")
        .clone();
    west.see_avs = !hide_west;
    map.replaced(west.local_id, west)
        .expect("the west parcel took the replacement")
}

/// [`move_frame`] on a map a case builds itself: the same one part on the
/// fixture's place, and the parcel map the case chose rather than the covering
/// one.
fn move_map_frame(parts: Vec<ObjectPart>, parcels: crate::parcels::ParcelMap) -> TerrainFrame {
    let groups = vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }];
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

/// One seat of [`move_two_seats`], the shared `attach` helper's own shape and
/// with the god flag `god` asks for: `GodController::new(GOD_LEVEL, false, true)`
/// is the automatic-gods controller, which fills `m_viewergodlevel` with the
/// rights level at construction (`GodController.cs` 122–126), so `IsViewerUIGod`
/// (129) reads true without the viewer asking. The arrival's `SyncViewerState`
/// (200–211) resends that level and moves nothing, so the flag is still there
/// when [`move_arrived`] has run and [`move_viewer_ui_god`] reads it back.
fn move_two_seat(frame: &TerrainFrame, agent: Uuid, at: [f32; 3], god: bool) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: if god {
            crate::GodController::new(crate::god_mode::GOD_LEVEL, false, true)
        } else {
            crate::GodController::default()
        },
    };
    frame
        .attach(agent, link)
        .expect("the attach posts")
        .blocking_wait()
        .expect("the frame answered the attach");
    login(frame, agent, pose_at(at));
    feed
}

/// [`move_seats`] with the second viewer wherever a case puts it: the wearer at
/// `MOVE_AT` and never a god, the stranger at `stranger_at` and a god if `god`
/// says so. The wearer's own hide flag is the map's to decide and not the seat's,
/// because both fields 6218 reads come off the parcel the presence stands on.
fn move_two_seats(
    frame: &TerrainFrame,
    stranger_at: [f32; 3],
    god: bool,
) -> (Uuid, Uuid, Arc<ViewerFeed>, Arc<ViewerFeed>) {
    let owner = move_agent(MOVE_OWNER);
    let stranger = move_agent(MOVE_STRANGER);
    let owner_feed = move_two_seat(frame, owner, MOVE_AT, false);
    let stranger_feed = move_two_seat(frame, stranger, stranger_at, god);
    wait_frames(frame, 3);
    (owner, stranger, owner_feed, stranger_feed)
}

/// The two viewers' parcel ids as the frame's agent-list row reports them
/// (`TerrainFrame::presence_rows`, whose `PresenceRow.parcel` is
/// `ScenePresence.currentParcelUUID`), which is 6218's second term as an outside
/// read can see it. The row carries no hide flag — the pin's
/// `XmlRpcGetAgentsMethod` (`RemoteAdminPlugin.cs` 2145–2208) sends none — so
/// 6218's first term has no door from here and is witnessed the other way round:
/// a case that expects the offer to stop passes only if it did, and an arrival
/// stamp that left the wearer unhidden would leave the second viewer's feed
/// holding the offer rather than empty.
fn move_parcels(frame: &TerrainFrame, owner: Uuid, stranger: Uuid) -> (Option<Uuid>, Option<Uuid>) {
    let rows = frame
        .presence_rows(None)
        .expect("the agent list door answers")
        .blocking_wait()
        .expect("the frame answered the agent list")
        .rows;
    let parcel_of = |agent: Uuid| {
        rows.iter()
            .find(|row| row.uuid == agent)
            .map(|row| row.parcel)
            .expect("the frame lists the presence")
    };
    (parcel_of(owner), parcel_of(stranger))
}

/// `ScenePresence.IsViewerUIGod` as the frame's own live read answers it
/// (`TerrainFrame::viewer_god`, Q858): the flag 6218's third term reads and the
/// one the god case differs from its control in.
fn move_viewer_ui_god(frame: &TerrainFrame, agent: Uuid) -> Option<bool> {
    frame
        .viewer_god(agent)
        .expect("the god read answers")
        .blocking_wait()
        .expect("the frame answered the god read")
}

/// One worn-group offer, and the whole of 6218's comparison in one place. The
/// group is worn at a public point, so 6209–6210 does not return early and the
/// fan-out at 6212–6226 runs; the drag is then refused by `is_attachment` as
/// every worn case above is refused, and the handler's update still follows at
/// 468. The wearer is offered whatever the fan-out decides about everyone else,
/// 6206–6207 being outside it, so `offered` is the second viewer's feed alone.
///
/// The four cases below set the three terms of 6218 — the wearer's
/// `parcelHide`, the two parcel ids, and the second viewer's `IsViewerUIGod` —
/// one at a time against the case where all three would refuse, so that each
/// term has a case whose outcome the term alone decides. `two_parcels` says
/// whether the geography is the split map's or the covering parcel's, and is
/// read back off the frame's own agent list rather than assumed.
fn move_worn_offer_case(
    map: crate::parcels::ParcelMap,
    stranger_at: [f32; 3],
    god: bool,
    two_parcels: bool,
    offered: bool,
) {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_map_frame(
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
        map,
    );
    let (owner, stranger, owner_feed, stranger_feed) = move_two_seats(&frame, stranger_at, god);
    move_arrived(&frame, [(owner, MOVE_AT), (stranger, stranger_at)]);
    let (here, there) = move_parcels(&frame, owner, stranger);
    if two_parcels {
        assert_ne!(here, there, "the two viewers stand on two parcels");
    } else {
        assert_eq!(here, there, "both viewers stand on the one covering parcel");
        assert!(
            here.is_some(),
            "and it is a parcel, not the pin's zero uuid"
        );
    }
    assert_eq!(
        move_viewer_ui_god(&frame, stranger),
        Some(god),
        "the second viewer's god flag is the case's, or the third term is untested"
    );
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));
    let worn = frame
        .admit_attachment(owner, root, MOVE_WORN_POINT)
        .expect("the admit posts")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the wearer holds a presence and the part a stored group");
    assert_eq!(worn, uuid, "the seat wore a different root");
    assert!(
        frame.objects.is_attachment(root),
        "the group is worn, or this proves nothing"
    );
    while stranger_feed.take_update().is_some() {}

    move_grab_update(&frame, owner, uuid, MOVE_TO);

    let (position, _rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "the drag moved a group the viewer wears");
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "6206–6207 did not offer the wearer its own group's update"
    );
    if offered {
        assert_eq!(
            move_terse_ids(&stranger_feed, 1),
            vec![root],
            "6212–6226 refused the second viewer an update 6218 does not hide"
        );
    } else {
        assert!(
            stranger_feed.take_update().is_none(),
            "6218 offered a presence a group the wearer hides from on another parcel"
        );
    }
}

/// 6218's three terms all true: the wearer hides avatars, the second viewer
/// stands a parcel east and is no god, so the fan-out skips it and the worn
/// group's terse update reaches the wearer's circuit and stops. The two cases
/// above are what make this the parcel's and not the point's — both seat the
/// second viewer on the wearer's own parcel, where the comparison is against
/// itself, and the HUD case's point is private, where 6209–6210 returns before
/// 6218 is ever read.
#[test]
fn a_hiding_wearer_a_parcel_away_hides_a_worn_groups_update_from_the_second_viewer() {
    let owner = move_agent(MOVE_OWNER);
    move_worn_offer_case(
        move_split_map(owner, true),
        MOVE_EAST_AT,
        false,
        true,
        false,
    );
}

/// The same geography and the same wearer, and the second viewer a viewer-UI
/// god, which the pin never hides an avatar from. This and the case above are
/// one frame builder, one seat builder and one arrival apart by this single
/// read, so between them the third term is what decides: drop it and this case
/// fails, while the case above is what says the first two were true.
#[test]
fn a_viewer_ui_god_is_never_hidden_from_by_a_hiding_wearer_on_another_parcel() {
    let owner = move_agent(MOVE_OWNER);
    move_worn_offer_case(move_split_map(owner, true), MOVE_EAST_AT, true, true, true);
}

/// The first term alone false: the same two parcels and no god, but the west one
/// shows avatars, so the wearer hides nothing and 6218's first term refuses the
/// skip. A fan-out that compared the parcel ids and forgot the hide flag would
/// pass the case above and the god case and fail here.
#[test]
fn a_wearer_that_hides_nothing_offers_its_worn_group_across_a_parcel_border() {
    let owner = move_agent(MOVE_OWNER);
    move_worn_offer_case(
        move_split_map(owner, false),
        MOVE_EAST_AT,
        false,
        true,
        true,
    );
}

/// The second term alone false: the one covering parcel hides avatars, so the
/// wearer hides and both viewers stand on the one id the comparison compares.
/// The pin's second term is what keeps a wearer's own parcel-mates in the
/// update, and a fan-out that read the hide flag alone would pass the three
/// cases above and fail here.
#[test]
fn a_hiding_wearer_on_the_same_parcel_as_the_second_viewer_offers_it_the_update() {
    let owner = move_agent(MOVE_OWNER);
    move_worn_offer_case(
        move_cover_map(owner, true),
        MOVE_STRANGER_AT,
        false,
        false,
        true,
    );
}

/// A worn group refuses the turn at `NonPhysicalSpinMovement`'s own test
/// (5314–5318): a linkset turns by hand only when it is not an attachment, the
/// clause the pin's `SpinMovement` doc gives beside the drag's (5308–5311). As
/// with the drag, the store would write — `update_rotation`
/// (`object_change.rs`) tests only whether the rotation already equals the
/// target — so the guard is the whole of the refusal, and the handler's update
/// still follows at 468, in terse flags as above.
#[test]
fn a_worn_group_refuses_the_turn() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, _stranger, owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.objects.set_attachment(root, MOVE_WORN_POINT);
    assert!(
        frame.objects.is_attachment(root),
        "the group is worn, or this proves nothing"
    );

    move_spin_start(&frame, owner, uuid);
    move_spin_update(&frame, owner, uuid, MOVE_Z90);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "a turn moved a group the viewer wears");
    assert_eq!(
        rotation, MOVE_UNTURNED,
        "a worn group took the turn: {rotation:?}"
    );
    assert_eq!(
        move_terse_ids(&owner_feed, 1),
        vec![root],
        "a refused turn still offered, in terse flags as 4166 gives it"
    );
}

// ── The physical root ────────────────────────────────────────────────────────

/// A physical root takes neither direct write. Both handlers select their branch
/// on the root's own actor state — `SceneObjectGroup.cs` 4904 for the drag and
/// 5286 for the turn — and the branch a physical root takes steers the body
/// through `SteerGrab` (4912) and `SteerSpin` (5298) rather than writing a pose.
/// That steering is pending in `docs/found/Q859.md`, so what this row owes is the
/// refusal: a pose written under a body Jolt is integrating is fought by the next
/// step, and the group would come to rest where neither branch puts it. The two
/// admitted cases above run the same seat, the same clock and the same two
/// packets on a root with no actor and move under them, so a physical frame that
/// holds is the guard and not the harness.
///
/// The frame holds no physics worker — `Physics::start` belongs to the region's
/// run loop (`frame/run.rs` 467) — so the actor is the store's own reading of the
/// part's flags and nothing integrates the body underneath the assertion.
#[test]
fn a_physical_root_takes_neither_direct_write() {
    let owner = move_agent(MOVE_OWNER);
    let mut physical = move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false);
    physical.flags |= crate::prim_flags::PHYSICS;
    let frame = move_frame(owner, vec![physical]);
    let (owner, _stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));
    assert!(
        frame.objects.has_physical_actor(root),
        "the root holds no actor, or this proves nothing"
    );

    move_grab_update(&frame, owner, uuid, MOVE_TO);
    move_spin_start(&frame, owner, uuid);
    move_spin_update(&frame, owner, uuid, MOVE_Z90);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(position, MOVE_AT, "the drag wrote a physical root's pose");
    assert!(
        move_turn_matches(rotation, MOVE_UNTURNED),
        "the turn wrote a physical root's rotation: {rotation:?}"
    );
}

/// An arriving attachment-shaped physical root takes neither direct write.
/// `has_physical_actor` asks whether the pin would have given the root an actor,
/// and the pin's term for that is `ParentGroup.IsAttachment` — the property,
/// `SceneObjectPart.cs` 4974–4983 — and not `IsAttachmentCheckFull`'s shape half.
/// An arriving group never carries the property: the deserializer does not set it
/// and `ObjectAdd` never does, which is why `arrival.rs` 181–184 has
/// `attachment_shaped` read the byte alone and why the OAR placement gates on it
/// (`oar_objects.rs` 590). The pin answers the actor question with the property,
/// so 4974's term is false for an arrival, the else at 4987 adds an actor to a
/// physical root, and 4904 takes the physical branch that steers and writes no
/// pose.
///
/// The case is the disagreement and nothing else. The worn cases above mark the
/// group through `set_attachment`, which writes the registry and the state byte
/// together (`stored_scene.rs` 10874–10884, "so the registry and the state byte
/// move together as the pin's setter moves them"), so both sources agree there
/// and neither can show which one the guard reads. Here they part — the byte
/// says attachment, the registry does not carry it — and the group holds. Reading
/// the byte would answer no actor, clear the guard, and let both handlers write a
/// pose under a body the pin never handed one.
#[test]
fn an_arriving_attachment_shaped_root_takes_neither_direct_write() {
    let owner = move_agent(MOVE_OWNER);
    let mut part = move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false);
    part.flags |= crate::prim_flags::PHYSICS;
    part.shape.pcode = MOVE_PRIM_PCODE;
    part.shape.state = MOVE_WORN_POINT;
    let frame = move_frame(owner, vec![part]);
    let (owner, _stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));

    // The disagreement the case rests on, read back off the store rather than
    // assumed: the shape kept the archived byte and the registry carries no mark
    // for it, which is the state an arrival arrives in.
    let shape = frame
        .objects
        .script_part(root)
        .map(|part| part.shape)
        .expect("the root the frame was built with is gone");
    assert_eq!(
        shape.pcode, MOVE_PRIM_PCODE,
        "the archived pcode did not land"
    );
    assert_ne!(shape.state, 0, "the archived state byte did not land");
    assert!(
        !frame.objects.is_attachment(root),
        "the registry carries the arrival's mark, or this proves nothing"
    );
    assert!(
        frame.objects.has_physical_actor(root),
        "the root holds no actor, or this proves nothing"
    );

    move_grab_update(&frame, owner, uuid, MOVE_TO);
    move_spin_start(&frame, owner, uuid);
    move_spin_update(&frame, owner, uuid, MOVE_Z90);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(
        position, MOVE_AT,
        "the drag wrote an arriving attachment-shaped root's pose"
    );
    assert!(
        move_turn_matches(rotation, MOVE_UNTURNED),
        "the turn wrote its rotation: {rotation:?}"
    );
}

// ── The border ───────────────────────────────────────────────────────────────

/// A drag past the border starts the crossing and leaves the group home. The
/// `AbsolutePosition` setter returns before the write when the destination is
/// outside the region (`SceneObjectGroup.cs` 931–957, whose 945 skips a group
/// already in transit) and 952 starts the crossing with the target the setter
/// handed back. The drag consumed only the viewer offers, so the target was
/// dropped on the floor: the group neither moved nor left, and the snap-back was
/// the only thing the viewer got. The frame's ordinary edit makes the same call
/// on the same figure (`frame.rs` 23248).
///
/// What is observable here is the transit mark `begin_crossing` sets. The
/// crossing worker belongs to the region's run loop, so in a frame built for a
/// test nobody takes the inbox and the job rides the channel the frame holds; the
/// mark is the pin's `inTransit` that 944 reads and that
/// `SendGroupTerseUpdate` 4158 answers to.
#[test]
fn a_border_drag_starts_the_crossing_and_leaves_the_group_home() {
    let owner = move_agent(MOVE_OWNER);
    let frame = move_frame(
        owner,
        vec![move_part(MOVE_ROOT_UUID, MOVE_AT, owner, false, false)],
    );
    let (owner, _stranger, _owner_feed, _stranger_feed) = move_seats(&frame);
    let root = move_local(&frame, MOVE_ROOT_UUID);
    let uuid = Uuid::from_u128(MOVE_ROOT_UUID);
    frame.set_collision_clock_override(Some(MOVE_AGE_MS));
    assert!(
        !frame.objects.in_transit(root),
        "the group already reads in transit, or this proves nothing"
    );

    move_grab_update(&frame, owner, uuid, MOVE_OVER);

    let (position, rotation) = move_pose(&frame, root);
    assert_eq!(
        position, MOVE_AT,
        "the border drag moved the group out of the region"
    );
    assert!(
        move_turn_matches(rotation, MOVE_UNTURNED),
        "the border drag turned the group: {rotation:?}"
    );
    assert!(
        frame.objects.in_transit(root),
        "the border drag lost its crossing target: the group stayed home and never left for the neighbour"
    );
}

/// The revision `fixtures/link/revision.txt` records, which is the one every
/// line number above is read at and the one the fixture's drag and turn cases
/// were recorded from.
#[test]
fn the_movement_cases_cite_the_revision_the_fixture_was_recorded_at() {
    assert_eq!(
        include_str!("../../../../../fixtures/link/revision.txt").trim(),
        MOVE_PIN
    );
}
