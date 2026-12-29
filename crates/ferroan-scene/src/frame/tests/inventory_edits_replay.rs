// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Q448 inventory edits driven through the frame's own request channel.
//!
//! Every call here goes over `Request::ScriptScene`, the channel the bridge
//! serves and the frame's `scene_call` answers, so each one runs the production
//! path and not a copy of it: the handler, the `StoredScene` write, the revised
//! update block and the offer. The read-backs are the frame's own getters —
//! Q447's `llGetInventoryPermMask`, and the stored part — so a write that
//! landed somewhere the getters do not read fails here.
//!
//! The pin's four bodies are `LSLSystemAPI.cs` 5673-5690 (`llRemoveInventory`),
//! 5692-5699 (`llAllowInventoryDrop`), 5525-5556 (`llSetInventoryPermMask`) and
//! 5880-5953 (`llRequestInventoryData`) at Pin10 `7dbaf74dd6`, with the removal's
//! scene half at `SceneObjectPartInventory.cs` 1472-1514, the drop flag's
//! aggregation at `SceneObjectPart.cs` 5451-5502 and the dataserver fan-out at
//! `LSLSystemAPI.cs` 19538-19546.
//!
//! What the script-oracle recording carries and this file cannot is the pin's
//! own bytes; what this file carries and a recording cannot is the scene state a
//! packet does not show — the part's item rows, its `AllowedDrop` field and
//! flags word, the item's five permission words, the gate's two refusals, the
//! job the landmark request queued and the event the worker's answer posted.
//! `docs/found/Q448.md` names where the two halves meet.

use super::*;
use crate::objects::InventoryItem;
use crate::region_start::INV_TYPE_LSL;
use crate::terse::{ViewerFeed, ViewerUpdate};
use ferroan_diag::{REGION_LANDMARK_FETCH_JOBS, REGION_LANDMARK_TEXT_BYTES};
use ferroan_scripting::scene_ids::{
    SCENE_ALLOW_INVENTORY_DROP, SCENE_GET_INVENTORY_PERM_MASK, SCENE_REMOVE_INVENTORY,
    SCENE_REQUEST_INVENTORY_DATA, SCENE_SET_INVENTORY_PERM_MASK,
};
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, SceneArgs, SceneOwner, SessionId};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// The longest the replay waits for the frame's answer, the region start's
/// wake and the event's say.
const WAIT: Duration = Duration::from_secs(30);

// ── The row's own pinned ids, in its 448 block's space ──────────────────────

const EDITS_PART: u128 = 0x4480_0001;
const EDITS_CHILD: u128 = 0x4480_0002;
const EDITS_OWNER: u128 = 0x2222;
const EDITS_SCRIPT_ITEM: u128 = 0x4480_00b1;
const EDITS_SCRIPT_ASSET: u128 = 0x4480_00a1;
const EDITS_NOTECARD_ITEM: u128 = 0x4480_00b2;
const EDITS_LANDMARK_ITEM: u128 = 0x4480_00b5;
const EDITS_LANDMARK_ASSET: u128 = 0x4480_00a5;
const EDITS_MASK_ITEM: u128 = 0x4480_00b6;
const EDITS_CHILD_MASK_ITEM: u128 = 0x4480_00b7;
const EDITS_CHILD_CARD_ITEM: u128 = 0x4480_00b8;
/// The non-landmark that shares the landmark's name, so the walk's one
/// condition is observed and not its two halves taken in turn.
const EDITS_SAME_NAME_CARD: u128 = 0x4480_00b9;
/// A part the region does not resolve, the null host's shape.
const EDITS_GONE: u128 = 0x4480_0fff;

/// The asset-type numbers the row's items carry: `AssetType.Landmark` (3) and
/// `AssetType.Notecard` (7), with `InventoryType.Landmark` for the landmark's
/// own inventory row.
///
/// [`ASSET_LANDMARK`] is a literal and not a read of
/// [`crate::inventory_edits::ASSET_TYPE_LANDMARK`], for the reason
/// [`LANDMARK_ROW_JOBS`] states: the pin's walk matches
/// `kvp.Value.Type == (int)AssetType.Landmark` (`LSLSystemAPI.cs` 5892) against
/// that same constant, so a fixture that took its number from the constant under
/// test would move with it and leave the type filter unobserved — the one filter
/// this row's walk has and the row's other three bodies do not. The number's
/// record is `docs/found/Q448.md`'s 2026-12-17 bullet, which establishes 3 three
/// ways, its third being the `OpenMetaverse.Types` assembly the harness links
/// answering `Landmark = 3` on reflection; the pin's own tree carries no
/// `AssetType` enum to cite, so the literal's machine-checked ties are Ferroan's
/// two other ports of it — `oar/save_assets.rs` 117's `pub const LANDMARK: i8 =
/// 3` and `oar/assets.rs` 537's `"_landmark.txt" => 3`. The hit case asserts the
/// ported constant and the export's copy both agree with the literal, so a move
/// off the number fails there by name. Moving the constant to 4 was measured
/// green against this suite and against `ferroan-region`'s `landmark_drive`, the
/// constant's other consumer and a read of it the same way, before the literal
/// went in. The other two stay reads: `ASSET_TYPE_NOTECARD` and
/// `ASSET_TYPE_LSL_TEXT` are other rows' constants, and this row's walk filters
/// on the landmark's alone.
const ASSET_LANDMARK: i32 = 3;
const ASSET_NOTECARD: i32 = crate::notecard::ASSET_TYPE_NOTECARD;
const ASSET_LSL: i32 = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
const INV_NOTECARD: i32 = crate::notecard::INV_TYPE_NOTECARD;
const INV_LANDMARK: i32 = 3;

/// `PrimFlags.AllowInventoryDrop`, the bit the aggregation folds the field into
/// (`SceneObjectPart.cs` 5478-5481) and `objects.rs` 148 carries.
const FLAG_ALLOW_DROP: u32 = 0x0001_0000;

/// The landmark queue's bound as its own row documents it — `docs/limits/`'s
/// `region.landmark-fetch-jobs.md`, "16 jobs". This is a literal and not a read
/// of [`crate::inventory_edits::LANDMARK_JOBS`], and the difference is the
/// point: a case that takes its own loop bound from the constant it is checking
/// cannot see the constant move, because raising the constant raises the channel
/// and the number of admitted calls with it. The mutation that raised
/// [`crate::inventory_edits::LANDMARK_JOBS`] to 32 admitted 32, refused the 33rd
/// and left the suite green until this literal went in; the case below asserts
/// the two agree, so a move off the row's number fails here by name.
const LANDMARK_ROW_JOBS: usize = 16;

/// The landmark text's ceiling as its own row documents it —
/// `docs/limits/`'s `region.landmark-text-bytes.md`, "65,536 bytes per fetched
/// landmark asset". This is a literal and not a read of
/// [`crate::inventory_edits::LANDMARK_TEXT_BYTES`], for the reason
/// [`LANDMARK_ROW_JOBS`] states: the ceiling case below builds both bodies from
/// the constant it is checking, so a move of the constant — up to 128 KiB, or
/// down off the row's number — moves the bodies with it and leaves the suite
/// green. The case asserts the two agree, so a move off the row's number fails
/// here by name.
const LANDMARK_ROW_TEXT_BYTES: usize = 65_536;

/// A landmark whose fold is exact in a single: the handle's halves are 1000 and
/// 2000, both representable, and the frame's region handle is 0
/// (`frame/scene_open.rs` 290), so `here` is the origin and the corner adds
/// without rounding. `local_pos`'s three tokens and the handle's two are the
/// only lines the pin's walk reads.
const LANDMARK_TEXT: &str = "Landmark version 2\n\
                             region_id 6f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0\n\
                             local_pos 128.5 256.25 40\n\
                             region_handle 4294967298000\n";

/// The dataserver text the fold above gives: `<128.5 + 1000, 256.25 + 2000, 40>`
/// spelled the way .NET spells a single, inside OpenMetaverse's `Vector3`
/// brackets.
const LANDMARK_ANSWER: &str = "<1128.5, 2256.25, 40>";

fn part_uuid() -> Uuid {
    Uuid::from_u128(EDITS_PART)
}

fn owner_uuid() -> Uuid {
    Uuid::from_u128(EDITS_OWNER)
}

/// One task-inventory row as the stored part carries it.
fn item(
    item_id: u128,
    asset_id: u128,
    name: &str,
    asset_type: i32,
    inv_type: i32,
) -> InventoryItem {
    let mut row = crate::xml::blank_item(1_700_000_010);
    row.item_id = Uuid::from_u128(item_id);
    row.asset_id = Uuid::from_u128(asset_id);
    row.name = name.to_owned();
    row.asset_type = asset_type;
    row.inv_type = inv_type;
    row
}

/// The row's prim: the script's own item, a notecard, a landmark and the item
/// the permission-mask cases write, all four named distinctly.
fn edits_part() -> crate::objects::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = part_uuid();
    part.link_num = 1;
    part.name = "Prim".to_owned();
    part.owner_id = owner_uuid();
    part.items = vec![
        item(
            EDITS_SCRIPT_ITEM,
            EDITS_SCRIPT_ASSET,
            "script1",
            ASSET_LSL,
            INV_TYPE_LSL,
        ),
        item(
            EDITS_NOTECARD_ITEM,
            EDITS_SCRIPT_ASSET,
            "Q448Card",
            ASSET_NOTECARD,
            INV_NOTECARD,
        ),
        item(
            EDITS_LANDMARK_ITEM,
            EDITS_LANDMARK_ASSET,
            "Q448Landmark",
            ASSET_LANDMARK,
            INV_LANDMARK,
        ),
        item(EDITS_MASK_ITEM, EDITS_SCRIPT_ASSET, "Q448Mask", 0, 0),
    ];
    part
}

/// The linkset's second prim, so a group's root and a call's part can be told
/// apart, and carrying two items of its own so the **calling part's** inventory
/// can be told apart from the root's. `llRemoveInventory` walks
/// `m_host.TaskInventory` (`LSLSystemAPI.cs` 5677) and `llSetInventoryPermMask`
/// reads `m_host.Inventory.GetInventoryItem` (5530), both the calling part's,
/// while `llAllowInventoryDrop` writes `RootPart` (5695); `link_num = 2` so the
/// root is the group's first part the way the pin's own groups are.
fn edits_child_part() -> crate::objects::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(EDITS_CHILD);
    part.link_num = 2;
    part.name = "Child".to_owned();
    part.owner_id = owner_uuid();
    part.items = vec![
        item(
            EDITS_CHILD_MASK_ITEM,
            EDITS_SCRIPT_ASSET,
            "Q448ChildMask",
            0,
            0,
        ),
        item(
            EDITS_CHILD_CARD_ITEM,
            EDITS_SCRIPT_ASSET,
            "Q448ChildCard",
            ASSET_NOTECARD,
            INV_NOTECARD,
        ),
    ];
    part
}

/// A frame holding those parts as one group, with the god-function key at
/// `allow` and the administrator rule answering for the prim's owner when
/// `administrator` — the hook the oracle's harness installs and the pin's own
/// suite hooks (`DroppedChecksTests.cs` 452). The rule is installed in every
/// frame and not only the administrator ones, because the pin's seam answers
/// true when nothing is attached to it (`Scene.Permissions.cs` 911-923): a frame
/// with no rule would make every owner an administrator and turn the key-off
/// case into a write.
fn edits_group_frame(
    parts: Vec<crate::objects::ObjectPart>,
    allow: bool,
    administrator: bool,
) -> TerrainFrame {
    let parcels = crate::parcels::ParcelMap::empty([256, 256]).expect("the map builds");
    let owner = owner_uuid();
    parcels.set_administrator(Arc::new(move |candidate| {
        administrator && candidate == owner
    }));
    let frame = TerrainFrame::with_object_settings(
        None,
        Some(parcels),
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().expect("the jolt config resolves"),
    )
    .expect("the frame builds");
    frame
        .set_allow_god_functions(allow)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the key installs");
    frame
}

/// The one-prim frame almost every case here runs in.
fn edits_frame(allow: bool, administrator: bool) -> TerrainFrame {
    edits_group_frame(vec![edits_part()], allow, administrator)
}

/// The row's prim's local id.
fn edits_local(frame: &TerrainFrame) -> u32 {
    frame
        .local_id_of_uuid(part_uuid())
        .expect("no live part carries the row's prim")
}

/// The stored part as the frame's scene reads it after a call — the runtime
/// part, the posed overlay over the admitted snapshot, or the snapshot
/// (`stored_scene.rs` 3287-3300), the same resolution `llGetScale` runs.
fn edits_stored(frame: &TerrainFrame) -> crate::objects::ObjectPart {
    frame
        .objects
        .script_part(edits_local(frame))
        .expect("the row's prim is not live")
}

/// The same read of whichever part a uuid names, for the linkset case's child.
fn edits_part_of(frame: &TerrainFrame, part: Uuid) -> crate::objects::ObjectPart {
    let local = frame
        .local_id_of_uuid(part)
        .expect("no live part carries it");
    frame
        .objects
        .script_part(local)
        .expect("the part is not live")
}

/// The root prim's item names, in the order the part holds them.
fn edits_names(frame: &TerrainFrame) -> Vec<String> {
    edits_names_of(frame, part_uuid())
}

/// The item names of whichever part a uuid names, in the order the part holds
/// them — the linkset cases' read of the child's own inventory.
fn edits_names_of(frame: &TerrainFrame, part: Uuid) -> Vec<String> {
    edits_part_of(frame, part)
        .items
        .iter()
        .map(|row| row.name.clone())
        .collect()
}

/// The item a name picks out, as the stored part holds it.
fn edits_row(frame: &TerrainFrame, name: &str) -> InventoryItem {
    edits_stored(frame)
        .items
        .iter()
        .find(|row| row.name == name)
        .cloned()
        .unwrap_or_else(|| panic!("the part holds no item named {name}"))
}

/// A text argument block, the bridge's shape.
fn text_args(text: &str) -> SceneArgs {
    SceneArgs {
        texts: vec![text.as_bytes().to_vec()],
        ..SceneArgs::default()
    }
}

/// An integer argument block.
fn int_args(ints: &[i32]) -> SceneArgs {
    SceneArgs {
        ints: ints.to_vec(),
        ..SceneArgs::default()
    }
}

/// A text and two integers, in that order — the mask setter's shape.
fn text_two_ints(text: &str, ints: &[i32]) -> SceneArgs {
    SceneArgs {
        texts: vec![text.as_bytes().to_vec()],
        ints: ints.to_vec(),
        ..SceneArgs::default()
    }
}

/// One scene call on the frame's request channel — the bridge's own shape —
/// from the row's script's own item, and the answer the frame's loop gave.
fn edits_call(frame: &TerrainFrame, func: i32, args: SceneArgs) -> SceneAnswer {
    edits_call_from(frame, func, part_uuid(), args)
}

/// One scene call on the frame's request channel from a drive that carries the
/// given item id, and the answer the frame's loop gave.
fn edits_request(
    frame: &TerrainFrame,
    func: i32,
    part: Uuid,
    item: Option<Uuid>,
    args: SceneArgs,
) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(part),
                item,
                args,
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(WAIT).expect("the frame did not answer")
}

/// The same on another part, the null host's shape when it is `EDITS_GONE`.
fn edits_call_from(frame: &TerrainFrame, func: i32, part: Uuid, args: SceneArgs) -> SceneAnswer {
    edits_request(
        frame,
        func,
        part,
        Some(Uuid::from_u128(EDITS_SCRIPT_ITEM)),
        args,
    )
}

/// The same on a drive that carries **no** item id, which is the shape a rezzed
/// script's drive sends: `crates/ferroan-scripting/src/scene.rs` 324-331 records
/// that `Command::Rez` knows the script by its local id (`u64`) and not by an
/// item UUID, so the drive has none to carry, while the region-start and
/// held-session drives carry their own.
fn edits_call_without_item(
    frame: &TerrainFrame,
    func: i32,
    part: Uuid,
    args: SceneArgs,
) -> SceneAnswer {
    edits_request(frame, func, part, None, args)
}

/// Q447's `llGetInventoryPermMask` read of one item's category word: the
/// getter the row's own writes are read back through.
fn edits_mask(frame: &TerrainFrame, name: &str, index: i32) -> u32 {
    edits_mask_of(frame, part_uuid(), name, index)
}

/// The same read of one item on whichever part a uuid names. The getter walks
/// the calling part's own inventory, as the pin's does, so reading the child's
/// word means addressing the call at the child.
fn edits_mask_of(frame: &TerrainFrame, part: Uuid, name: &str, index: i32) -> u32 {
    let answer = edits_call_from(
        frame,
        SCENE_GET_INVENTORY_PERM_MASK,
        part,
        SceneArgs {
            texts: vec![name.as_bytes().to_vec()],
            ints: vec![index],
            ..SceneArgs::default()
        },
    );
    let SceneAnswer::Value(SceneValue::Int(word)) = answer else {
        panic!("the getter did not answer a word for {name}[{index}]: {answer:?}");
    };
    word as u32
}

/// The five category words of one item, in the pin's mask order.
fn edits_masks(frame: &TerrainFrame, name: &str) -> [u32; 5] {
    edits_masks_of(frame, part_uuid(), name)
}

/// The same five words of one item on whichever part a uuid names.
fn edits_masks_of(frame: &TerrainFrame, part: Uuid, name: &str) -> [u32; 5] {
    [
        edits_mask_of(frame, part, name, 0),
        edits_mask_of(frame, part, name, 1),
        edits_mask_of(frame, part, name, 2),
        edits_mask_of(frame, part, name, 3),
        edits_mask_of(frame, part, name, 4),
    ]
}

/// The one job the landmark request queued, polled off the frame's inbox: the
/// frame's `try_send` puts it there before the call answers, so a poll bounded
/// by [`WAIT`] is enough and needs no runtime of its own.
fn edits_job(frame: &TerrainFrame) -> crate::inventory_edits::LandmarkJob {
    let mut inbox = frame
        .landmark_inbox()
        .expect("the frame holds the landmark inbox");
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        match inbox.try_recv() {
            Ok(job) => return job,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the call queued no landmark job"
                );
                std::thread::yield_now();
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                panic!("the landmark inbox closed")
            }
        }
    }
}

// ── llRemoveInventory ───────────────────────────────────────────────────────

/// The row's first case: the running script's own item goes. Phlox removes it
/// and says nothing (`LSLSystemAPI.cs` 5673-5690, no exception on any path);
/// YEngine's `ScriptDeleteException` (`LSL_Api.cs` 5344-5345) is not carried,
/// and `docs/found/Q448.md` names the reading. The walk has no type filter, so
/// the script's item matches on its name alone.
#[test]
fn the_running_scripts_own_item_goes_and_nothing_is_shouted() {
    let frame = edits_frame(false, false);
    assert_eq!(
        edits_names(&frame).len(),
        4,
        "the prim starts with its four items"
    );
    let answer = edits_call(&frame, SCENE_REMOVE_INVENTORY, text_args("script1"));
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the removal answers as a void on every path"
    );
    assert_eq!(
        edits_names(&frame),
        vec![
            "Q448Card".to_owned(),
            "Q448Landmark".to_owned(),
            "Q448Mask".to_owned(),
        ],
        "the script's own item must leave the part and the other three stay"
    );
}

/// The second case: another item. A notecard, found by name with no type
/// filter, leaves the part and the other three stay.
#[test]
fn another_items_goes_and_the_others_stay() {
    let frame = edits_frame(false, false);
    let answer = edits_call(&frame, SCENE_REMOVE_INVENTORY, text_args("Q448Card"));
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let left = edits_names(&frame);
    assert_eq!(left.len(), 3, "exactly one item must go: {left:?}");
    assert!(
        !left.iter().any(|name| name == "Q448Card"),
        "the named item must be gone: {left:?}"
    );
    assert!(
        left.iter().any(|name| name == "Q448Landmark"),
        "the landmark must stay: {left:?}"
    );
    assert!(
        left.iter().any(|name| name == "script1"),
        "the script's item must stay when another goes: {left:?}"
    );
}

/// The third case: a missing name. `itemId` stays `UUID.Zero` and 5689 removes
/// nothing, so the part is untouched and the call answers as it answers
/// everywhere — no throw and no shout.
#[test]
fn a_missing_name_removes_nothing() {
    let frame = edits_frame(false, false);
    let before = edits_names(&frame);
    let answer = edits_call(&frame, SCENE_REMOVE_INVENTORY, text_args("Q448Nope"));
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        edits_names(&frame),
        before,
        "a miss must leave the part alone"
    );
    assert_eq!(before.len(), 4);
}

/// The removal's scene half steps the part's inventory serial
/// (`SceneObjectPartInventory.cs` 1490, `m_inventorySerial++`) and leaves the
/// `Scripted` bit and the group's changed flag to Ferroan's own store, which
/// `docs/found/Q452.md` records. The serial is the one of the three a caller can
/// read back, and it is what the object update's inventory CRC folds.
#[test]
fn the_removal_steps_the_part_s_inventory_serial() {
    let frame = edits_frame(false, false);
    let before = edits_stored(&frame).inventory_serial;
    edits_call(&frame, SCENE_REMOVE_INVENTORY, text_args("Q448Card"));
    let after = edits_stored(&frame).inventory_serial;
    assert_ne!(
        after, before,
        "the removal must step the inventory serial the update CRC folds"
    );
    // A miss does not: `RemoveInventoryItem` never runs, so nothing steps.
    edits_call(&frame, SCENE_REMOVE_INVENTORY, text_args("Q448Nope"));
    assert_eq!(
        edits_stored(&frame).inventory_serial,
        after,
        "a missing name must not step the serial"
    );
}

/// The pin's null host: a part the scene does not resolve answers before any
/// read (5674), and so does a gone item id.
#[test]
fn the_gone_part_answers_the_pins_null_host() {
    let frame = edits_frame(false, false);
    let before = edits_names(&frame);
    assert_eq!(
        edits_call_from(
            &frame,
            SCENE_REMOVE_INVENTORY,
            Uuid::from_u128(EDITS_GONE),
            text_args("script1"),
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the null host answers as every scene call does"
    );
    assert_eq!(
        edits_names(&frame),
        before,
        "the null host must not remove from a live part"
    );
}

// ── llAllowInventoryDrop ────────────────────────────────────────────────────

/// The field goes on the linkset's root and not on the calling part (5695),
/// and the stored flags word never carries the bit: the pin's `Flags` setter
/// strips `Touch`, `Money` and `AllowInventoryDrop` from every stored word
/// (`SceneObjectPart.cs` 1605-1615), the bit lives in `m_localFlags` and the
/// wire word ORs it in at send time through `GetEffectiveObjectFlags`
/// (2644-2651), and Ferroan derives it from the field at block build
/// (`from_store`). This prim is its own root, so the two addressings are the
/// same part here; the case below is the one that tells them apart, and the
/// offer case is the one that reads the wire word the derivation feeds.
#[test]
fn the_drop_field_moves_and_the_stored_word_never_carries_the_bit() {
    let frame = edits_frame(false, false);
    let before = edits_stored(&frame);
    assert!(!before.allowed_drop, "a blank part does not allow the drop");
    assert_eq!(
        before.flags & FLAG_ALLOW_DROP,
        0,
        "the bit starts off with the field"
    );

    let answer = edits_call(&frame, SCENE_ALLOW_INVENTORY_DROP, int_args(&[1]));
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let after = edits_stored(&frame);
    assert!(
        after.allowed_drop,
        "llAllowInventoryDrop(1) must set the field"
    );
    assert_eq!(
        after.flags & FLAG_ALLOW_DROP,
        0,
        "the stored word must not carry the bit: the pin's Flags setter strips it (SceneObjectPart.cs 1612) and the wire word derives it from the field at build time"
    );

    let answer = edits_call(&frame, SCENE_ALLOW_INVENTORY_DROP, int_args(&[0]));
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let after = edits_stored(&frame);
    assert!(
        !after.allowed_drop,
        "llAllowInventoryDrop(0) must refuse it"
    );
    assert_eq!(
        after.flags & FLAG_ALLOW_DROP,
        0,
        "the word stays clear on the way back down"
    );
}

/// `(add != 0)` (5695): a negative integer allows the drop as a positive one
/// does, and so does the largest positive one.
#[test]
fn any_nonzero_integer_allows_the_drop() {
    for add in [-7i32, -1, 1, i32::MAX] {
        let frame = edits_frame(false, false);
        let answer = edits_call(&frame, SCENE_ALLOW_INVENTORY_DROP, int_args(&[add]));
        assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
        assert!(
            edits_stored(&frame).allowed_drop,
            "llAllowInventoryDrop({add}) is nonzero and the pin's test is != 0"
        );
    }
}

/// The rule the one-prim frames cannot witness: the field goes on the linkset's
/// **root** and not on the part the call came from. The pin resolves the group
/// (`m_host?.ParentGroup`, 5694) and then writes `RootPart.AllowedDrop` (5695),
/// and `root_local` reads the group's first part (`stored_scene.rs` 4085-4100).
/// Most frames here hold one prim, where the calling part *is* the root and a
/// setter that wrote the part it was called on would pass; this one and the two
/// below it hold a root and a child, address the call at the child, and require
/// the root's field to move while the child's does not. Neither stored word
/// carries the bit on either side: the pin's `Flags` setter strips it
/// (`SceneObjectPart.cs` 1605-1615) and the wire word derives it from the root's
/// field at block build (`from_store`, Q448's review fix) — the offer case below
/// reads the bit the derivation puts on the wire.
#[test]
fn the_drop_field_goes_on_the_root_and_not_on_the_calling_child() {
    let root = part_uuid();
    let child = Uuid::from_u128(EDITS_CHILD);
    let frame = edits_group_frame(vec![edits_part(), edits_child_part()], false, false);

    let root_before = edits_part_of(&frame, root);
    let child_before = edits_part_of(&frame, child);
    assert_ne!(
        root_before.link_num, child_before.link_num,
        "the group holds two distinct prims"
    );
    assert!(
        !root_before.allowed_drop && !child_before.allowed_drop,
        "a blank pair allows no drop"
    );

    let answer = edits_call_from(&frame, SCENE_ALLOW_INVENTORY_DROP, child, int_args(&[1]));
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));

    let root_after = edits_part_of(&frame, root);
    let child_after = edits_part_of(&frame, child);
    assert!(
        root_after.allowed_drop,
        "llAllowInventoryDrop called from a child must set the root's field"
    );
    assert_eq!(
        root_after.flags & FLAG_ALLOW_DROP,
        0,
        "the root's stored word must not carry the bit: the pin's Flags setter strips it and the wire word derives it from the field"
    );
    assert!(
        !child_after.allowed_drop,
        "the calling child must not carry the field: the pin writes RootPart.AllowedDrop"
    );
    assert_eq!(
        child_after.flags & FLAG_ALLOW_DROP,
        0,
        "and not the child's bit either"
    );
}

/// The mirror of the case above, and the rule the row's other two inventory
/// bodies carry: the removal and the mask setter address the **calling part's**
/// inventory and not the linkset's root's — `m_host.TaskInventory` at
/// `LSLSystemAPI.cs` 5677 and `m_host.Inventory.GetInventoryItem` at 5530, where
/// `llAllowInventoryDrop` writes `RootPart` at 5695. In a one-prim frame the
/// calling part *is* the root, so a removal addressed at the group's root would
/// leave the suite green; here the group holds a root carrying the row's four
/// items and a child carrying two of its own, the call is addressed at the child,
/// and the child's item goes while the root's four stay. `scene_remove_inventory`
/// resolves the part through `inventory_part` and removes through
/// `remove_task_items(local_id, …)` on the calling part's own local id, which is
/// the part `Changed.INVENTORY` is posted on too.
#[test]
fn the_removal_takes_the_calling_child_s_item_and_leaves_the_root_s() {
    let child = Uuid::from_u128(EDITS_CHILD);
    let frame = edits_group_frame(vec![edits_part(), edits_child_part()], false, false);

    let root_before = edits_names(&frame);
    assert_eq!(
        edits_names_of(&frame, child),
        vec!["Q448ChildMask".to_owned(), "Q448ChildCard".to_owned()],
        "the child carries two items of its own"
    );
    assert_eq!(root_before.len(), 4, "the root carries the row's four");

    let answer = edits_call_from(
        &frame,
        SCENE_REMOVE_INVENTORY,
        child,
        text_args("Q448ChildCard"),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));

    assert_eq!(
        edits_names_of(&frame, child),
        vec!["Q448ChildMask".to_owned()],
        "the calling child's own item must go"
    );
    assert_eq!(
        edits_names(&frame),
        root_before,
        "the root's four items must stay: the pin walks m_host.TaskInventory and not the group's"
    );
}

/// The same rule on the mask setter, and the reason the read-back is addressed at
/// the child too: `llGetInventoryPermMask` walks the calling part's own inventory
/// as well, so reading the child's word from the root would look for the child's
/// item name in the root's inventory, miss, and prove nothing. The write moves
/// the child's own item's words and leaves the root's item's five alone, and the
/// child's other item stays — the setter writes one item's one category.
#[test]
fn the_mask_write_moves_the_calling_child_s_word_and_leaves_the_root_s() {
    let child = Uuid::from_u128(EDITS_CHILD);
    let frame = edits_group_frame(vec![edits_part(), edits_child_part()], true, true);

    let root_before = edits_masks(&frame, "Q448Mask");
    let child_before = edits_masks_of(&frame, child, "Q448ChildMask");

    let answer = edits_call_from(
        &frame,
        SCENE_SET_INVENTORY_PERM_MASK,
        child,
        text_two_ints("Q448ChildMask", &[0, ferroan_types::PERM_MODIFY as i32]),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));

    assert_ne!(
        edits_masks_of(&frame, child, "Q448ChildMask"),
        child_before,
        "the calling child's own item's words must move"
    );
    assert_eq!(
        edits_masks(&frame, "Q448Mask"),
        root_before,
        "the root's item's five words must not move"
    );
    assert_eq!(
        edits_names_of(&frame, child),
        vec!["Q448ChildMask".to_owned(), "Q448ChildCard".to_owned()],
        "the mask write removes no item"
    );
}

/// The pin's null guards (5694): `m_host?.ParentGroup == null` answers, and so
/// does a part the scene does not resolve.
#[test]
fn the_gone_part_answers_the_pins_null_guards() {
    let frame = edits_frame(false, false);
    let before = edits_stored(&frame);
    assert_eq!(
        edits_call_from(
            &frame,
            SCENE_ALLOW_INVENTORY_DROP,
            Uuid::from_u128(EDITS_GONE),
            int_args(&[1]),
        ),
        SceneAnswer::Value(SceneValue::Void)
    );
    let after = edits_stored(&frame);
    assert_eq!(
        (after.allowed_drop, after.flags),
        (before.allowed_drop, before.flags),
        "the null guards must not write a live part"
    );
}

// ── llSetInventoryPermMask ──────────────────────────────────────────────────

/// The gate, in the pin's order: the config key first (5527), then the
/// administrator rule over the part's owner (5528). Both refuse silently, so a
/// region that leaves the key off — the shipped default — refuses everyone and
/// writes nothing.
#[test]
fn the_gate_refuses_without_the_key_and_without_the_administrator() {
    // The gate open and the caller an administrator: the write lands, which is
    // what the two refusals below are measured against.
    let reference = edits_frame(true, true);
    edits_call(
        &reference,
        SCENE_SET_INVENTORY_PERM_MASK,
        text_two_ints("Q448Mask", &[0, 0x0000_8000]),
    );
    let written = edits_masks(&reference, "Q448Mask");
    let untouched = edits_masks(&edits_frame(true, true), "Q448Mask");
    assert_ne!(
        written[0], untouched[0],
        "the open gate's own write did not land, so the refusals prove nothing"
    );

    // The key off, the administrator on.
    let frame = edits_frame(false, true);
    let before = edits_masks(&frame, "Q448Mask");
    let answer = edits_call(
        &frame,
        SCENE_SET_INVENTORY_PERM_MASK,
        text_two_ints("Q448Mask", &[0, 0x0000_8000]),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        edits_masks(&frame, "Q448Mask"),
        before,
        "with AllowGodFunctions off the write must not land"
    );

    // The key on, the administrator off.
    let frame = edits_frame(true, false);
    let before = edits_masks(&frame, "Q448Mask");
    let answer = edits_call(
        &frame,
        SCENE_SET_INVENTORY_PERM_MASK,
        text_two_ints("Q448Mask", &[0, 0x0000_8000]),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        edits_masks(&frame, "Q448Mask"),
        before,
        "without the administrator rule the write must not land"
    );
}

/// "The mask on each slot": all five categories, each writing its own word and
/// leaving the other four alone. The value carries Modify only, so every slot's
/// word moves and no other slot's does. The snapshot is taken before **each**
/// write and not once before the loop, because the loop writes five times and a
/// single snapshot would read the first write's own change to slot 0 as the
/// second write's.
#[test]
fn each_mask_slot_writes_its_own_word_and_leaves_the_other_four() {
    let frame = edits_frame(true, true);
    for index in 0..5i32 {
        let before = edits_masks(&frame, "Q448Mask");
        edits_call(
            &frame,
            SCENE_SET_INVENTORY_PERM_MASK,
            text_two_ints("Q448Mask", &[index, ferroan_types::PERM_MODIFY as i32]),
        );
        let after = edits_masks(&frame, "Q448Mask");
        assert_ne!(
            after[index as usize], before[index as usize],
            "MASK_{index} did not write its own word: {} -> {}",
            before[index as usize], after[index as usize]
        );
        for other in 0..5i32 {
            if other == index {
                continue;
            }
            assert_eq!(
                after[other as usize], before[other as usize],
                "MASK_{index} wrote slot {other}, which it must not touch"
            );
        }
    }
}

/// `FixedCopyTransfer` (5573-5574) runs on BASE, OWNER and NEXT (5536, 5539,
/// 5548) and not on GROUP and EVERYONE (5542, 5545), so the same value writes
/// different words on the two pairs. This is the difference the row's mask
/// cases turn on, and a setter that ran the converter on all five — or on
/// none — fails here.
///
/// The expected word is the pin's own formula (5560-5571), not the value alone:
/// `oldvalue &= ~FullPerms` clears `PermissionMask.All`'s four bits and ORs in
/// the four the LSL word names, so the bits outside `All` survive the write. A
/// test that expected the word to *become* the value would pass on a converter
/// that dropped them and fail on one that kept them, which is the wrong way
/// round.
#[test]
fn fixed_copy_transfer_picks_three_slots_and_not_two() {
    let frame = edits_frame(true, true);
    // Modify only: neither copy nor transfer, so FixedCopyTransfer adds
    // Transfer on the three slots that run it and the converter then clears
    // All and sets Transfer and Modify.
    let value = ferroan_types::PERM_MODIFY as i32;
    for (index, carried) in [(0i32, true), (1, true), (2, false), (3, false), (4, true)] {
        let before = edits_mask(&frame, "Q448Mask", index);
        edits_call(
            &frame,
            SCENE_SET_INVENTORY_PERM_MASK,
            text_two_ints("Q448Mask", &[index, value]),
        );
        let mut expected = before & !ferroan_types::PERM_ALL | ferroan_types::PERM_MODIFY;
        if carried {
            expected |= ferroan_types::PERM_TRANSFER;
        }
        assert_eq!(
            edits_mask(&frame, "Q448Mask", index),
            expected,
            "MASK_{index} ran FixedCopyTransfer the wrong way: {before:#x} -> {expected:#x}"
        );
        assert_eq!(
            edits_mask(&frame, "Q448Mask", index) & ferroan_types::PERM_COPY,
            0,
            "MASK_{index} must not invent a copy bit"
        );
    }
    // A value that is already transferable is left alone by FixedCopyTransfer
    // (5574's `== 0` test), so the converter's own two bits are the whole
    // change and the bits outside `All` still survive.
    let before = edits_mask(&frame, "Q448Mask", 0);
    edits_call(
        &frame,
        SCENE_SET_INVENTORY_PERM_MASK,
        text_two_ints(
            "Q448Mask",
            &[
                0,
                (ferroan_types::PERM_TRANSFER | ferroan_types::PERM_MODIFY) as i32,
            ],
        ),
    );
    assert_eq!(
        edits_mask(&frame, "Q448Mask", 0),
        before & !ferroan_types::PERM_ALL
            | ferroan_types::PERM_TRANSFER
            | ferroan_types::PERM_MODIFY,
        "an already-transferable value must pass through FixedCopyTransfer whole"
    );
}

/// The whole LSL value answers every bit of `PermissionMask.All`, and a mask
/// index outside 0..=4 writes nothing (5550-5551) — the pin's `default: return`.
/// `PERM_ALL` is 0x7fffffff, the LSL word and not `ferroan_types::PERM_ALL`'s
/// 0x8e000, which is the object mask the converter's own table holds.
#[test]
fn the_whole_value_writes_every_bit_and_an_index_past_the_end_writes_nothing() {
    let frame = edits_frame(true, true);
    // Two steps on GROUP, the one slot that runs no converter, so the whole
    // value's arm is measured on a word the test shaped: writing zero first
    // clears `PermissionMask.All`'s four bits and keeps what is outside them
    // (5563), and then the whole LSL value ORs `FullPerms` into that word
    // (5562) rather than setting it. One step on a blank word would pass on an
    // implementation that set the word to `All`, because a blank word is
    // 0x7fffffff and `0x7fffffff | All` is `0x7fffffff` either way.
    edits_call(
        &frame,
        SCENE_SET_INVENTORY_PERM_MASK,
        text_two_ints("Q448Mask", &[2, 0]),
    );
    let cleared = edits_mask(&frame, "Q448Mask", 2);
    assert_eq!(
        cleared & ferroan_types::PERM_ALL,
        0,
        "writing zero must clear every bit of PermissionMask.All: {cleared:#x}"
    );
    assert_ne!(
        cleared, 0,
        "the word must still carry the bits outside All, which the next step keeps"
    );
    edits_call(
        &frame,
        SCENE_SET_INVENTORY_PERM_MASK,
        text_two_ints("Q448Mask", &[2, 0x7fff_ffff]),
    );
    assert_eq!(
        edits_mask(&frame, "Q448Mask", 2),
        cleared | ferroan_types::PERM_ALL,
        "the whole LSL value must OR FullPerms into the word and keep what is outside All"
    );
    let before = edits_masks(&frame, "Q448Mask");
    for index in [5i32, -1, i32::MAX, i32::MIN] {
        edits_call(
            &frame,
            SCENE_SET_INVENTORY_PERM_MASK,
            text_two_ints("Q448Mask", &[index, 0]),
        );
        assert_eq!(
            edits_masks(&frame, "Q448Mask"),
            before,
            "an index of {index} is past MASK_NEXT and must write nothing"
        );
    }
}

/// A name the part holds nothing under returns silently (5531-5532): no item is
/// added, and the prim's other items' words do not move — the check that the
/// miss did not write the first item instead.
#[test]
fn a_missing_item_name_writes_nothing() {
    let frame = edits_frame(true, true);
    let before = edits_masks(&frame, "script1");
    let answer = edits_call(
        &frame,
        SCENE_SET_INVENTORY_PERM_MASK,
        text_two_ints("Q448Nope", &[0, 0x0000_8000]),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        edits_names(&frame).len(),
        4,
        "a miss must add no item to the part"
    );
    assert_eq!(
        edits_masks(&frame, "script1"),
        before,
        "a miss must not write the part's first item"
    );
}

// ── llRequestInventoryData ──────────────────────────────────────────────────

/// The miss: the shout, the second and the empty string (5900-5905). No query
/// is drawn and no job is queued, so the inbox stays empty.
#[test]
fn the_miss_shouts_the_name_leaves_the_second_and_answers_the_empty_string() {
    let frame = edits_frame(false, false);
    let answer = edits_call(&frame, SCENE_REQUEST_INVENTORY_DATA, text_args("Q448Nope"));
    let SceneAnswer::ValueDelayed {
        value,
        sleep_ms,
        shout,
    } = answer
    else {
        panic!("the miss must answer the delayed shape, not {answer:?}");
    };
    assert!(
        matches!(value, SceneValue::Key(ref bytes) if bytes.is_empty()),
        "the miss answers the body's string.Empty: {value:?}"
    );
    assert_eq!(
        sleep_ms, 1000,
        "the miss leaves the pin's ScriptSleep(1000)"
    );
    assert_eq!(
        shout.as_deref(),
        Some("Script error: No landmark named 'Q448Nope'"),
        "the shout is the pin's text under the script-error prefix"
    );
    // Nothing queued: the miss draws no query, so the worker has no work, and
    // the inbox is still the frame's to hand to one.
    let mut inbox = frame.landmark_inbox().expect("the inbox is there");
    assert!(
        matches!(
            inbox.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "a miss must queue no job"
    );
}

/// The hit: the query key, the second, and the job the region's worker takes —
/// the landmark's own asset id and the key the call answered (5907-5912).
#[test]
fn the_hit_answers_the_query_key_and_queues_the_landmarks_asset() {
    assert_eq!(
        crate::inventory_edits::ASSET_TYPE_LANDMARK,
        ASSET_LANDMARK,
        "the ported number moved off `AssetType.Landmark`, which the pin's walk matches on at LSLSystemAPI.cs 5892: the fixture would move with the constant and leave the type filter unobserved"
    );
    assert_eq!(
        crate::oar::save_assets::LANDMARK as i32,
        ASSET_LANDMARK,
        "the OAR export's own copy of `AssetType.Landmark` moved off the number the row's walk matches on, so the literal's tie is no longer to two ports that agree"
    );
    let frame = edits_frame(false, false);
    let answer = edits_call(
        &frame,
        SCENE_REQUEST_INVENTORY_DATA,
        text_args("Q448Landmark"),
    );
    let SceneAnswer::ValueDelayed {
        value,
        sleep_ms,
        shout,
    } = answer
    else {
        panic!("the hit must answer the delayed shape, not {answer:?}");
    };
    assert!(shout.is_none(), "a hit shouts nothing");
    assert_eq!(sleep_ms, 1000, "the hit leaves the second too (5951)");
    let SceneValue::Key(bytes) = value else {
        panic!("the hit answers the query key: {value:?}");
    };
    let text = String::from_utf8(bytes).expect("the key is text");
    let query = Uuid::parse_str(&text).expect("the answer is a canonical key");
    assert_ne!(query, Uuid::nil(), "the query is a drawn key, not a zero");

    let job = edits_job(&frame);
    assert_eq!(job.asset, Uuid::from_u128(EDITS_LANDMARK_ASSET));
    assert_eq!(
        edits_row(&frame, "Q448Landmark").asset_id,
        job.asset,
        "the job's asset is the landmark row's own and not the script's"
    );
    assert_eq!(
        job.ask,
        crate::inventory_edits::LandmarkAsk::Dataserver {
            query: *query.as_bytes(),
        },
        "the job carries the call's key"
    );
    assert_eq!(job.asker, Uuid::from_u128(EDITS_SCRIPT_ITEM));
    assert_eq!(job.asker_part, edits_local(&frame));
    assert_eq!(job.name, "Q448Landmark");
}

/// The row's one bound, and the promise `docs/limits/region.landmark-fetch-jobs.md`
/// makes with it: a full queue still answers the query key and still leaves the
/// second, and reports. Sixteen hits are admitted and none is drained, so the
/// channel is exactly full; the seventeenth answers the same delayed shape and
/// moves the id by one, carrying the configured and observed values its row
/// documents. Every number here is the row's own and not the constant's — see
/// [`LANDMARK_ROW_JOBS`] for why, and for the mutation that the distinction
/// caught. The lock is the counter-reading test's own (`crate::parcels::limits_lock`),
/// as the notecard queue's is.
#[test]
fn a_full_landmark_queue_still_answers_the_key_and_reports_the_bound() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::inventory_edits::LANDMARK_JOBS,
        LANDMARK_ROW_JOBS,
        "the bound moved off the number `docs/limits/region.landmark-fetch-jobs.md` documents"
    );
    let frame = edits_frame(false, false);
    let before = crate::parcels::limit_hits(REGION_LANDMARK_FETCH_JOBS, "refuse");

    let mut inbox = frame
        .landmark_inbox()
        .expect("the frame holds the landmark inbox");
    for _ in 0..LANDMARK_ROW_JOBS {
        let answer = edits_call(
            &frame,
            SCENE_REQUEST_INVENTORY_DATA,
            text_args("Q448Landmark"),
        );
        assert!(
            matches!(answer, SceneAnswer::ValueDelayed { sleep_ms: 1000, .. }),
            "an admitted hit did not answer the delayed shape: {answer:?}"
        );
    }
    assert_eq!(
        crate::parcels::limit_hits(REGION_LANDMARK_FETCH_JOBS, "refuse"),
        before,
        "a queue that is not yet full must not report the bound"
    );

    let answer = edits_call(
        &frame,
        SCENE_REQUEST_INVENTORY_DATA,
        text_args("Q448Landmark"),
    );
    let SceneAnswer::ValueDelayed {
        value,
        sleep_ms,
        shout,
    } = answer
    else {
        panic!("the refused hit must still answer the delayed shape: {answer:?}");
    };
    assert!(shout.is_none(), "the refusal is silent to the script");
    assert_eq!(
        sleep_ms, 1000,
        "the refused call still leaves the second (5951)"
    );
    let SceneValue::Key(bytes) = value else {
        panic!("the refused call still answers a key: {value:?}");
    };
    let query = Uuid::parse_str(&String::from_utf8(bytes).expect("the key is text"))
        .expect("the answer is a canonical key");
    assert_ne!(
        query,
        Uuid::nil(),
        "the refusal drew its own query key and not a zero"
    );

    assert_eq!(
        crate::parcels::limit_hits(REGION_LANDMARK_FETCH_JOBS, "refuse"),
        before + 1,
        "the full queue did not report the bound"
    );
    // The readout's own line: the bound its row documents and the value that
    // crossed it. Only this case reports the id in the binary, so the line the
    // ring keeps is this one.
    let reported = format!(
        "limit {REGION_LANDMARK_FETCH_JOBS} hard refuse configured={} observed={} route=landmark-fetch",
        LANDMARK_ROW_JOBS,
        LANDMARK_ROW_JOBS + 1,
    );
    let rendered = ferroan_diag::render();
    assert!(
        rendered.contains(&reported),
        "the readout does not carry the documented bound; looking for\n{reported}\nin\n{rendered}"
    );

    // The drain runs last, and it has to: emptying the channel before the call
    // under test would admit it and the bound would never bite, which is what
    // the first draft of this case did. Sixteen held and the seventeenth dropped
    // is the promise the row makes, read off the queue itself.
    let mut queued = 0;
    while inbox.try_recv().is_ok() {
        queued += 1;
    }
    assert_eq!(
        queued, LANDMARK_ROW_JOBS,
        "the channel did not hold exactly the admitted jobs"
    );
}

/// The type filter the row's other three bodies do not have: a notecard named
/// in the request is not a landmark, so the walk passes over it and the miss
/// answers (5892).
#[test]
fn a_non_landmark_item_takes_the_miss() {
    let frame = edits_frame(false, false);
    let answer = edits_call(&frame, SCENE_REQUEST_INVENTORY_DATA, text_args("Q448Card"));
    let SceneAnswer::ValueDelayed { shout, value, .. } = answer else {
        panic!("a notecard is not a landmark and must take the miss: {answer:?}");
    };
    assert_eq!(
        shout.as_deref(),
        Some("Script error: No landmark named 'Q448Card'"),
        "the miss shouts the name it was given"
    );
    assert!(matches!(value, SceneValue::Key(bytes) if bytes.is_empty()));
}

/// The walk's type filter and its name filter are **one** condition at the pin
/// (5892, `kvp.Value.Type == (int)AssetType.Landmark && kvp.Value.Name == name`),
/// so a non-landmark carrying the landmark's name is passed over and the
/// landmark behind it is found. A name-first-then-type reading — find the first
/// item with the name, then check its type — answers the miss here, and
/// `a_non_landmark_item_takes_the_miss` cannot see the difference because the
/// name it requests is one no landmark carries. So this case puts a notecard and
/// the landmark under one name in one part, the notecard first, and requires the
/// hit: the mutation that splits the condition reddens here and nowhere else.
#[test]
fn the_walk_finds_the_landmark_behind_a_same_named_non_landmark() {
    let mut part = edits_part();
    part.items.insert(
        1,
        item(
            EDITS_SAME_NAME_CARD,
            EDITS_SCRIPT_ASSET,
            "Q448Landmark",
            ASSET_NOTECARD,
            INV_NOTECARD,
        ),
    );
    let frame = edits_group_frame(vec![part], false, false);
    let answer = edits_call(
        &frame,
        SCENE_REQUEST_INVENTORY_DATA,
        text_args("Q448Landmark"),
    );
    let SceneAnswer::ValueDelayed {
        value,
        sleep_ms,
        shout,
    } = answer
    else {
        panic!("the landmark behind the same-named notecard must be found, not missed: {answer:?}");
    };
    assert!(shout.is_none(), "a hit shouts nothing");
    assert_eq!(sleep_ms, 1000, "the hit leaves the second too (5951)");
    let SceneValue::Key(bytes) = value else {
        panic!("the hit answers the query key: {value:?}");
    };
    let text = String::from_utf8(bytes).expect("the key is text");
    let query = Uuid::parse_str(&text).expect("the answer is a canonical key");
    assert_ne!(query, Uuid::nil(), "the query is a drawn key, not a zero");
    let job = edits_job(&frame);
    assert_eq!(
        job.asset,
        Uuid::from_u128(EDITS_LANDMARK_ASSET),
        "the job carries the landmark's asset and not the same-named notecard's"
    );
    assert_eq!(job.name, "Q448Landmark");
    assert_eq!(job.asker, Uuid::from_u128(EDITS_SCRIPT_ITEM));
}

/// The null host answers `UUID.Zero` (5885) — a key, not the empty string the
/// miss answers, and with no pause and no shout.
#[test]
fn the_gone_part_answers_uuid_zero() {
    let frame = edits_frame(false, false);
    assert_eq!(
        edits_call_from(
            &frame,
            SCENE_REQUEST_INVENTORY_DATA,
            Uuid::from_u128(EDITS_GONE),
            text_args("Q448Landmark"),
        ),
        SceneAnswer::Value(SceneValue::Key(Uuid::nil().to_string().into_bytes()))
    );
}

/// The asker's source: one `llRequestInventoryData` in the start, and a
/// `dataserver` handler that brackets what the answer carried, so an empty
/// answer is visibly empty and the fold's is visibly the fold's.
const ASKER: &[u8] = br#"key gQuery;
default {
    state_entry() { gQuery = llRequestInventoryData("Q448Landmark"); }
    dataserver(key query_id, string data) {
        if (query_id == gQuery) llSay(0, "asked [" + data + "]");
    }
}
"#;

/// One full ask-and-answer through the production path — Q375's shape in one
/// test, and the row's end to end: a region start asks for the landmark, the
/// call answers the query key and parks for the pin's second, the job reaches
/// the frame's inbox, the given fetch is posted back through the fan-out, and
/// the running script's own `dataserver` handler says what the answer carried.
/// What comes back is the run's lines as `channel:message`, the start's park,
/// and whether the start's `state_entry` and its handler completed.
fn ask_and_answer(fetch: crate::inventory_edits::LandmarkFetch) -> (Vec<String>, f32, bool, bool) {
    let frame = edits_frame(false, false);
    let item = crate::region_start::RegionScriptItem {
        item_id: Uuid::from_u128(EDITS_SCRIPT_ITEM),
        part_id: part_uuid(),
        asset_id: Uuid::from_u128(EDITS_SCRIPT_ASSET),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, ASKER, true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the region start answered");
    let RegionScriptOutcome::Started {
        ran_state_entry,
        sleep,
        finished,
        ..
    } = &outcome
    else {
        panic!("the asker did not start: {outcome:?}");
    };

    // The job the call queued, and the answer the frame posts for it.
    let job = edits_job(&frame);
    frame
        .landmark_fetched(job, fetch)
        .expect("the answer posts");

    // The call's own second, then the event.
    let mut heard: Vec<String> = Vec::new();
    let deadline = std::time::Instant::now() + WAIT;
    while heard.is_empty() && std::time::Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(RegionNote::Says(says)) => {
                for say in says {
                    heard.push(format!(
                        "{}:{}",
                        say.channel,
                        String::from_utf8_lossy(&say.message)
                    ));
                }
            }
            Ok(other) => panic!("the sink got {other:?}"),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(error) => panic!("the sink went quiet: {error}"),
        }
    }
    (heard, *sleep, *ran_state_entry, *finished)
}

/// The whole path, and the worker's three answers each observed in what a
/// running script heard. The park is the call's own: `ScriptSleep(1000)` on the
/// hit (5951), so the start comes back with `state_entry` and the handler both
/// incomplete and the sleep the body left. The three answers are the pin's — a
/// null asset posts the empty text (5916-5917), a token .NET's parser would
/// have refused posts it too (5948, the `catch` around the walk), and a
/// readable one posts the fold (5941-5945) inside OpenMetaverse's brackets.
/// The fan-out itself is `PostDataserverToPrim`'s port and Q375's replay holds
/// it; what is new here is the text it carries, and the brackets are what make
/// an empty answer visible rather than merely absent.
#[test]
fn the_region_start_parks_for_the_pins_second_and_the_answer_carries_what_the_pin_posts() {
    let (heard, sleep, ran_state_entry, finished) =
        ask_and_answer(landmark_data(LANDMARK_TEXT.as_bytes().to_vec()));
    assert!(
        !ran_state_entry,
        "the paused start's state_entry completed: the pin suspends the handler in the pause"
    );
    assert!(
        !finished,
        "the paused handler ran to its end: the pin suspends it in the pause"
    );
    assert!(
        (sleep - 1.0).abs() < 1e-6,
        "the call did not leave the pin's thousand milliseconds: {sleep}"
    );
    assert_eq!(
        heard,
        vec![format!("0:asked [{LANDMARK_ANSWER}]")],
        "the dataserver event never carried the fold's text: {heard:?}"
    );
    assert!(
        !heard
            .iter()
            .any(|line| line.starts_with(&format!("{DEBUG_CHANNEL}:"))),
        "a hit shouts nothing: {heard:?}"
    );

    // The three arms that answer the empty text: a null asset, a landmark whose
    // `local_pos` token .NET's parser would have refused, and one carrying the
    // group separator .NET's parser **takes** and this port refuses —
    // `D-Q448-dotnet-parse-leniency`'s first divergence, witnessed here through a
    // running script and not only in the converter's own units. All three post
    // the text the pin's own null-asset branch and `catch` post, so all three are
    // the empty bracket and none is a wrong position.
    for fetch in [
        crate::inventory_edits::LandmarkFetch::Missing,
        landmark_data(b"Landmark version 2\nlocal_pos not-a-number 2 3\n".to_vec()),
        landmark_data(b"Landmark version 2\nlocal_pos 1,500 2 3\n".to_vec()),
    ] {
        let (heard, ..) = ask_and_answer(fetch);
        assert_eq!(
            heard,
            vec!["0:asked []".to_owned()],
            "a null asset and a refused token both post the empty text"
        );
    }
}

// ── the rezzed drive's missing item id ──────────────────────────────────────

/// The one place this row's four handlers answer `Failed` where the pin answers
/// a value, and the only divergence on a path a viewer can reach without a
/// recording reaching it too: a rezzed script's drive carries no item id
/// (`crates/ferroan-scripting/src/scene.rs` 324-331, `Command::Rez` knowing the
/// script by its local id), and the data request needs that id twice — the
/// asker the fan-out marks every other copy of the prim *against*, and the
/// job's counterpart of the pin's `m_itemID` at `LSLSystemAPI.cs` 5946. The pin
/// would draw the query key (5907) and post to `m_itemID` there, so this is not
/// a shape difference; the handler refuses rather than substituting `UUID.Zero`,
/// because with a zero asker **every** script of the prim would hear the answer,
/// which the pin posts on its `owed` arm alone (19544-19545) and not on the arm
/// a live script takes. The refusal is therefore witnessed here and not only
/// described in `docs/found/Q448.md`, and the contrast is the same part, the
/// same name and the one field that differs.
/// [D-Q448-rezzed-drive-no-item-id](../../../../../docs/decisions/D-Q448-rezzed-drive-no-item-id.md)
/// records the decision and the seam that can close it (Q432c's).
#[test]
fn a_drive_with_no_item_id_is_refused_and_the_same_call_with_one_answers_the_hit() {
    let frame = edits_frame(false, false);
    let part = part_uuid();

    let answer = edits_call_without_item(
        &frame,
        SCENE_REQUEST_INVENTORY_DATA,
        part,
        text_args("Q448Landmark"),
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("llRequestInventoryData arrived without the script's item".into()),
        "a drive with no item id must be refused by name and not answered"
    );

    // Nothing queued: the refusal is on the hit, so the landmark under the
    // given name drew no query and the worker has no work. The miss on this same
    // drive is the pin's answer and not a refusal — the case below.
    let mut inbox = frame
        .landmark_inbox()
        .expect("the frame holds the landmark inbox");
    assert!(
        matches!(
            inbox.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "a refused call must queue no job"
    );

    // The same part and the same name, the only difference the id the drive
    // carries: the hit.
    let answer = edits_call(
        &frame,
        SCENE_REQUEST_INVENTORY_DATA,
        text_args("Q448Landmark"),
    );
    assert!(
        matches!(answer, SceneAnswer::ValueDelayed { sleep_ms: 1000, .. }),
        "the same call on a drive that carries the item must answer the hit: {answer:?}"
    );
}

/// The other half of that drive, and the one the refusal must not reach: the
/// pin's miss branch (5900-5905) reads no `m_itemID` at all — it shouts
/// `"No landmark named '<name>'"`, sleeps the second and returns the empty
/// string — so a rezzed script asking for a landmark its prim does not hold
/// hears exactly what a region-start script hears, and the refusal belongs to
/// the hit alone, where the fan-out needs an asker to mark against. Driving the
/// miss from a drive with no item id is what holds the guard after the walk:
/// move the guard back above it and this case answers `Failed` by name.
#[test]
fn a_rezzed_drive_s_miss_is_the_pins_miss_and_not_a_refusal() {
    let frame = edits_frame(false, false);
    let answer = edits_call_without_item(
        &frame,
        SCENE_REQUEST_INVENTORY_DATA,
        part_uuid(),
        text_args("Q448NoLandmark"),
    );
    let SceneAnswer::ValueDelayed {
        shout,
        value,
        sleep_ms,
    } = answer
    else {
        panic!("a miss on a drive with no item id must be the pin's miss: {answer:?}");
    };
    assert_eq!(
        shout.as_deref(),
        Some("Script error: No landmark named 'Q448NoLandmark'"),
        "the miss shouts the name it was given, as 5902 does"
    );
    assert_eq!(sleep_ms, 1000, "the miss leaves the second too (5903)");
    let SceneValue::Key(bytes) = value else {
        panic!("the miss answers a key, as 5904's empty string is: {value:?}");
    };
    assert!(
        bytes.is_empty(),
        "the miss answers the empty string and not a drawn key: {bytes:?}"
    );
}

// ── the frame thread's ceiling on the fetched text ──────────────────────────

/// A landmark text padded to exactly [`LANDMARK_ROW_TEXT_BYTES`], the row's
/// number, so the second case below walks a body at the ceiling and not one
/// under it. The padding is lines the walk reads as neither `local_pos` nor
/// `region_handle`, and the last of them is spaces up to the byte.
fn edits_at_the_ceiling() -> Vec<u8> {
    let ceiling = LANDMARK_ROW_TEXT_BYTES;
    let mut body = Vec::with_capacity(ceiling);
    body.extend_from_slice(LANDMARK_TEXT.as_bytes());
    while body.len() + b"pad\n".len() <= ceiling {
        body.extend_from_slice(b"pad\n");
    }
    body.extend(std::iter::repeat_n(b' ', ceiling - body.len()));
    assert_eq!(body.len(), ceiling, "the padding did not land on the byte");
    body
}

/// One fetched landmark body, with the type code the asset service answers for a
/// landmark row. The dataserver leg reads no type — its own scan matched the
/// item's already (`LSLSystemAPI.cs` 5892) — so the code is carried and not
/// looked at here; the teleport leg's replay is the caller that sets it to
/// something else.
fn landmark_data(data: Vec<u8>) -> crate::inventory_edits::LandmarkFetch {
    landmark_data_of_type(ASSET_LANDMARK as i8, data)
}

/// The same fetch carrying another asset's type code. The teleport leg
/// type-checks the asset as well as the inventory item it found
/// (`LSLSystemAPI.cs` 4621) and the dataserver leg does not, so the two legs'
/// answers to a wrong type differ and only the teleport leg's is witnessed here.
fn landmark_data_of_type(type_code: i8, data: Vec<u8>) -> crate::inventory_edits::LandmarkFetch {
    crate::inventory_edits::LandmarkFetch::Data { type_code, data }
}

/// The frame thread's own ceiling, and the second bound this row carries. The
/// asset body is already bounded before the region's worker reads it —
/// `asset.remote-body`, 16 MiB, `remote_asset.rs`'s `read_limited` — and this is
/// a bound on a different quantity: the pin runs `llRequestInventoryData`'s walk
/// inside the queued body on the process thread pool (`LSLSystemAPI.cs`
/// 5913-5950) and caps nothing, while Ferroan runs [`parse_landmark_text`] and
/// the lossy copy before it on the frame thread, which does no I/O and answers
/// every script (D39). A body past the ceiling is not walked and posts the empty
/// text the pin's null-asset branch posts (5917), so the script's observables do
/// not move under the refusal and the readout is the only place the two are told
/// apart. The body at the ceiling is walked and still answers the fold, which is
/// what separates a ceiling from a parse that always refuses.
#[test]
fn a_landmark_body_past_the_ceiling_answers_the_empty_text_and_reports() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::inventory_edits::LANDMARK_TEXT_BYTES,
        LANDMARK_ROW_TEXT_BYTES,
        "the ceiling moved off the number region.landmark-text-bytes.md documents"
    );
    let before = crate::parcels::limit_hits(REGION_LANDMARK_TEXT_BYTES, "refuse");

    let (heard, ..) = ask_and_answer(landmark_data(vec![b'x'; LANDMARK_ROW_TEXT_BYTES + 1]));
    assert_eq!(
        heard,
        vec!["0:asked []".to_owned()],
        "a body one byte past the ceiling must post the empty text"
    );
    assert_eq!(
        crate::parcels::limit_hits(REGION_LANDMARK_TEXT_BYTES, "refuse"),
        before + 1,
        "the refusal did not report the ceiling"
    );

    let (heard, ..) = ask_and_answer(landmark_data(edits_at_the_ceiling()));
    assert_eq!(
        heard,
        vec![format!("0:asked [{LANDMARK_ANSWER}]")],
        "a body at the ceiling is walked and not refused"
    );
    assert_eq!(
        crate::parcels::limit_hits(REGION_LANDMARK_TEXT_BYTES, "refuse"),
        before + 1,
        "a body at the ceiling must not report"
    );
}

// ── The offers the two scheduled writes hand the viewers ────────────────────

/// The agent the three offer cases log a viewer in as.
const EDITS_VIEWER: u128 = 0x3333;

/// The local ids the full updates a viewer's feed is holding name, sorted: the
/// entity queue dequeues in priority order and not in insertion order, so a pair
/// is compared as a set and the claim is which parts were offered and not the
/// order they came out in.
///
/// This is the one observable in this file no stored-part read-back shows.
/// `StoredScene`'s write lands whether or not the offer follows it, so a handler
/// that lost its `offer_edit` line left every case above green: the three
/// mutations in `.scratch/mutate-offers.py` — deleting the removal's line,
/// deleting the drop's, and moving the removal's onto the group's root — were
/// each green against the whole suite, and `.scratch/logs/mutate-offers-*.log`
/// carries the three runs. The shape is `colour_replay.rs`'s `offered_fulls`,
/// which the same gap forced there.
fn edits_drain_fulls(feed: &ViewerFeed) -> Vec<u32> {
    let mut ids: Vec<u32> = Vec::new();
    while let Some(update) = feed.take_update() {
        match update {
            ViewerUpdate::Full { part, .. } => ids.push(part.local_id),
            // `ViewerUpdate` implements no `Debug`, so the kind is named rather
            // than printed, as `colour_replay.rs`'s helper does.
            ViewerUpdate::Probe { .. } => panic!("a write left the viewer holding a probe"),
            ViewerUpdate::Kill { .. } => panic!("a write left the viewer holding a kill"),
            ViewerUpdate::Terse(_) | ViewerUpdate::PrimTerse { .. } => {
                panic!("a write left the viewer holding a terse block")
            }
        }
    }
    ids.sort_unstable();
    ids
}

/// The same drain as [`edits_drain_fulls`], and the three things one offered
/// full update carries for the revision and the wire-bit case: the part's local
/// id, the offered block's wire CRC — `crc()`, the revised `PseudoCRC` the
/// sender reads — and the flags word the viewer's own permissions shape, which
/// is `block_for`, the word the packet carries.
fn edits_drain_offers(feed: &ViewerFeed, agent: Uuid) -> Vec<(u32, u32, u32)> {
    let mut out: Vec<(u32, u32, u32)> = Vec::new();
    while let Some(update) = feed.take_update() {
        match update {
            ViewerUpdate::Full { part, update, .. } => {
                if let Ok(stored) = update.as_ref() {
                    out.push((
                        part.local_id,
                        stored.crc(),
                        stored.block_for(agent).update_flags,
                    ));
                } else {
                    panic!("the offered update did not build");
                }
            }
            ViewerUpdate::Probe { .. } => panic!("a write left the viewer holding a probe"),
            ViewerUpdate::Kill { .. } => panic!("a write left the viewer holding a kill"),
            ViewerUpdate::Terse(_) | ViewerUpdate::PrimTerse { .. } => {
                panic!("a write left the viewer holding a terse block")
            }
        }
    }
    out.sort_unstable();
    out
}

/// One viewer attached to the frame and its feed, the two `frame.rs`'s own
/// rez-and-full-update case runs, and whatever the attach and the login queued
/// drained. `offer_edit` walks the frame's viewer order and skips every agent
/// whose circuit is not open, so a frame with no viewer offers to nobody — which
/// is every frame the cases above build, and why none of them can see an offer.
fn edits_viewer(frame: &TerrainFrame) -> Arc<ViewerFeed> {
    let agent = Uuid::from_u128(EDITS_VIEWER);
    let (_avatar, feed, _seeds) = attach(frame, agent);
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
    wait_frames(frame, 2);
    let _ = edits_drain_fulls(&feed);
    feed
}

/// `llRemoveInventory`'s update. `RemoveInventoryItem` ends at
/// `m_part.ScheduleFullUpdate()` (`SceneObjectPartInventory.cs` 1494) — the part
/// whose `TaskInventory` the walk read, so the **calling** part and not the
/// group's root. The case holds the two-prim group and addresses the call at the
/// child, so the offer it requires names the child and not the root: in a
/// one-prim frame the two are the same prim, which is why deleting the line or
/// re-aiming it at the root both left the suite green before this case.
///
/// A miss offers nothing either. `itemId` stays `UUID.Zero` (5689), so
/// `RemoveInventoryItem` never runs, nothing steps the serial (the case above
/// holds that) and nothing is scheduled.
#[test]
fn the_removal_offers_the_calling_part_and_not_the_root() {
    let child = Uuid::from_u128(EDITS_CHILD);
    let frame = edits_group_frame(vec![edits_part(), edits_child_part()], false, false);
    let child_local = frame
        .local_id_of_uuid(child)
        .expect("the group holds the child");
    let feed = edits_viewer(&frame);

    let answer = edits_call_from(
        &frame,
        SCENE_REMOVE_INVENTORY,
        child,
        text_args("Q448ChildCard"),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        edits_drain_fulls(&feed),
        vec![child_local],
        "the removal must offer the calling part: ScheduleFullUpdate rides m_part, whose inventory the name walk read"
    );

    edits_call_from(&frame, SCENE_REMOVE_INVENTORY, child, text_args("Q448Nope"));
    assert!(
        edits_drain_fulls(&feed).is_empty(),
        "a missing name must offer nothing: the pin schedules no update on the miss"
    );
}

/// `llAllowInventoryDrop`'s update, and the two things the offer must carry
/// with the names it makes: the moved revision and the wire bit.
///
/// The body calls `RootPart.aggregateScriptEvents()` (5698), which on the
/// root takes the `ParentGroup.RootPart == this` branch (`SceneObjectPart.cs`
/// 5491-5493) into the group's own aggregation, and that ends at
/// `ScheduleGroupForFullUpdate()` (`SceneObjectGroup.cs` 3128, 4047-4063) — the
/// root's full update **and every child's**. `(add != 0)` picks the bit and the
/// aggregation runs whatever it picked, so both branches schedule. The call is
/// addressed at the child, so a handler that offered the part it was called on
/// would name the child alone and fail here as the removal case fails on a
/// handler that offers the root.
///
/// The schedule does not only name the parts. `ScheduleGroupForFullUpdate` runs
/// `ScheduleFullUpdate` on the root and on every child, and `ScheduleFullUpdate`
/// increments `PseudoCRC` before the send (`SceneObjectPart.cs` 3399-3414), so
/// each call must step every offered block's wire CRC by one: a packet
/// repeating the revision the viewer already holds is the stale packet, and the
/// review's first FIX is exactly that the old case checked the names and not
/// the revision. The wire word must carry `PrimFlags.AllowInventoryDrop` for
/// the root while the field is set and drop it when the field goes — the bit is
/// derived from the field at block build (`from_store`), the port of the pin's
/// send-time `GetEffectiveObjectFlags` OR (`SceneObjectPart.cs` 2644-2651,
/// `Scene.Permissions.cs` 204), and the stored word never carries it. The
/// child's word carries none in this scenario because Ferroan writes the field
/// on the root alone and the derivation reads each part's own field; the pin
/// keeps the child's stored word clear the same way — the group's aggregation
/// copies the root's effective flags onto the children through the stripping
/// `Flags` setter (`SceneObjectGroup.cs` 3078-3086, `SceneObjectPart.cs`
/// 1605-1615) — and a child seeded with the field from storage is a state the
/// pin rides only after the child's own fold has run, which
/// `prim_update.rs`'s `the_child_s_wire_word_carries_the_drop_bit_from_its_own_field`
/// witnesses ungated and `docs/decisions/D-Q448-the-drop-bit-rides-without-the-fold-gate.md`
/// records.
#[test]
fn the_drop_offers_the_whole_group_on_both_branches() {
    let child = Uuid::from_u128(EDITS_CHILD);
    let frame = edits_group_frame(vec![edits_part(), edits_child_part()], false, false);
    let root = edits_local(&frame);
    let child_local = frame
        .local_id_of_uuid(child)
        .expect("the group holds the child");
    let mut both = vec![root, child_local];
    both.sort_unstable();
    let feed = edits_viewer(&frame);
    let agent = Uuid::from_u128(EDITS_VIEWER);

    let answer = edits_call_from(&frame, SCENE_ALLOW_INVENTORY_DROP, child, int_args(&[1]));
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let on = edits_drain_offers(&feed, agent);
    let ids: Vec<u32> = on.iter().map(|(id, _, _)| *id).collect();
    assert_eq!(
        ids, both,
        "llAllowInventoryDrop(1) must carry ScheduleGroupForFullUpdate: the root and every child"
    );
    let root_on = on
        .iter()
        .find(|(id, _, _)| *id == root)
        .expect("the root is offered");
    assert_ne!(
        root_on.2 & FLAG_ALLOW_DROP,
        0,
        "the root's wire word must carry the bit while the field is set: the derivation in from_store reads the field, and the stored word never carries it"
    );
    let child_on = on
        .iter()
        .find(|(id, _, _)| *id == child_local)
        .expect("the child is offered");
    assert_eq!(
        child_on.2 & FLAG_ALLOW_DROP,
        0,
        "the child's wire word carries no bit in this scenario: Ferroan writes the field on the root alone and the derivation reads each part's own field — the pin keeps the child clear through the stripping setter on the group's copy (SceneObjectGroup.cs 3078-3086), and the seeded-child state is D-Q448-the-drop-bit-rides-without-the-fold-gate's record"
    );

    let answer = edits_call_from(&frame, SCENE_ALLOW_INVENTORY_DROP, child, int_args(&[0]));
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let off = edits_drain_offers(&feed, agent);
    let ids: Vec<u32> = off.iter().map(|(id, _, _)| *id).collect();
    assert_eq!(
        ids, both,
        "llAllowInventoryDrop(0) must carry ScheduleGroupForFullUpdate too: the aggregation runs whatever (add != 0) picked"
    );
    for (id, crc, flags) in &off {
        let before = on
            .iter()
            .find(|(other, _, _)| other == id)
            .unwrap_or_else(|| {
                panic!("part {id} was offered on the first call and not the second")
            });
        assert_eq!(
            *crc,
            before.1.wrapping_add(1),
            "part {id}'s offered CRC must step once per ScheduleGroupForFullUpdate (SceneObjectPart.cs 3404), not repeat the revision the viewer already holds"
        );
        assert_eq!(
            flags & FLAG_ALLOW_DROP,
            0,
            "the root's wire bit must come off with the field, and the child's never carried it"
        );
    }
}

/// The negative half of the pair, and the one place the row's offer and the
/// pin's part company. The pin's `AggregatePerms` ends at
/// `if (needUpdate) RootPart.ScheduleFullUpdate()`
/// (`SceneObjectGroup.Inventory.cs` 346, 442-443), and the `needUpdate` it
/// compares is folded from the items' own words: `AggregateInnerPerms`
/// (`SceneObjectPartInventory.cs` 1773-1783) ANDs `CurrentPermissions`,
/// `GroupPermissions` and `EveryonePermissions` of every non-landmark item into
/// the group's three cached aggregates. Slot 1 (`MASK_OWNER`) is therefore the
/// slot that schedules, because the word it writes is one the fold reads, while
/// slots 0 and 4 (`MASK_BASE`, `MASK_NEXT`) write words the fold reads nothing
/// of and the pin leaves unscheduled. Ferroan caches no effective permissions
/// to compare against and offers nothing on any of the five;
/// `docs/decisions/D-Q448-inventory-perm-mask-schedule.md` is that record and carries
/// the two ways to close it, and `docs/found/Q448.md` carries the measurement beside
/// it.
///
/// The case is worth holding for that reason and not for the write it repeats:
/// the two above pass whether or not a handler offers, and this is the one that
/// reddens if an implementation starts offering on a mask write. It reads the
/// child's five words back as well, because a write the gate refused would also
/// offer nothing and would prove nothing.
#[test]
fn the_mask_write_offers_nothing_which_is_the_recorded_divergence() {
    let child = Uuid::from_u128(EDITS_CHILD);
    let frame = edits_group_frame(vec![edits_part(), edits_child_part()], true, true);
    let before = edits_masks_of(&frame, child, "Q448ChildMask");
    let feed = edits_viewer(&frame);

    let answer = edits_call_from(
        &frame,
        SCENE_SET_INVENTORY_PERM_MASK,
        child,
        text_two_ints("Q448ChildMask", &[1, ferroan_types::PERM_MODIFY as i32]),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_ne!(
        edits_masks_of(&frame, child, "Q448ChildMask"),
        before,
        "the write must land: a refused one would offer nothing for the wrong reason"
    );
    assert!(
        edits_drain_fulls(&feed).is_empty(),
        "the mask write offers nothing, and slot 1 is the slot the pin schedules: docs/decisions/D-Q448-inventory-perm-mask-schedule.md is the record, with docs/found/Q448.md beside it"
    );
}

// ── The changed event the removal posts ─────────────────────────────────────

/// The two sources the post's cases run: each removes one item by name in
/// `state_entry` and says the channel of every `changed` it hears —
/// `fixtures/script-oracle/changed.lsl`'s handler shape, with its scale write
/// replaced by the removal this row is about. `Q448Card` is a notecard the part
/// holds beside the script's own item; `script1` **is** the running script's own
/// item, so the two runs differ in one string and in nothing else.
const REMOVES_A_NOTECARD: &[u8] = br#"default {
    state_entry() { llRemoveInventory("Q448Card"); }
    changed(integer c) { llSay(0, "changed " + (string)(c)); }
}
"#;

const REMOVES_ITS_OWN_ITEM: &[u8] = br#"default {
    state_entry() { llRemoveInventory("script1"); }
    changed(integer c) { llSay(0, "changed " + (string)(c)); }
}
"#;

/// Every note the sink has already handed over, as `changed_replay.rs`'s
/// `drain_ready_notes` does: a synchronous drive leaves its notes in the channel
/// before its reply, so a drain after one is complete needs no wait, and a
/// `Ran` note carries no say to compare. A fault or a kill is the run failing
/// and not a claim about the post.
fn edits_drain_ready(rx: &mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
    let mut says = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(batch) => says.extend(batch),
            RegionNote::Ran(_) => {}
            other => panic!("the sink got {other:?}"),
        }
    }
    says
}

/// One region start of `source` on the row's prim, and the whole say stream the
/// session handed over: the first drive's notes, then the pump for whatever the
/// start left queued, so the compare does not rest on which drive delivered the
/// removal's change. The pump is `changed_replay.rs`'s — `set_region_clock`
/// drives the queue to its end and reports whether it capped — and not a wall
/// clock, which is what makes the negative half below a claim rather than a
/// quiet period.
///
/// The start's own arrival change rides the session and is `changed(0x400)` —
/// 1024, `REGION_RESTART` in the pin's `Changed` enum (`SceneObjectPart.cs`
/// 48-65, the member at 60) — so it is in both runs and is not what the two
/// differ on.
fn edits_changed_says(source: &[u8]) -> Vec<String> {
    let frame = edits_frame(false, false);
    let item = crate::region_start::RegionScriptItem {
        item_id: Uuid::from_u128(EDITS_SCRIPT_ITEM),
        part_id: part_uuid(),
        asset_id: Uuid::from_u128(EDITS_SCRIPT_ASSET),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source, true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the region start answered");
    let RegionScriptOutcome::Started {
        ran_state_entry, ..
    } = &outcome
    else {
        panic!("the script did not start: {outcome:?}");
    };
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle answered")
        .expect("the frame's worker started no script thread");

    let mut all = edits_drain_ready(&rx);
    let report = thread.set_region_clock(None).expect("the pump runs");
    assert!(
        !report.capped,
        "the pump hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    all.extend(edits_drain_ready(&rx));

    assert!(
        *ran_state_entry || !all.is_empty(),
        "state_entry did not run and the run said nothing"
    );
    all.iter()
        .map(|say| format!("{}:{}", say.channel, String::from_utf8_lossy(&say.message)))
        .collect()
}

/// `Changed.INVENTORY` is 1 (`SceneObjectPart.cs` 50, the enum at 48-65), the
/// flag `RemoveInventoryItem` fires through `TriggerScriptChangedEvent`
/// (`SceneObjectPartInventory.cs` 1499) when scripts remain, and
/// `post_part_changed` walks the part's items **after** the removal — so the
/// script that removed its own item is no longer among them and does not hear
/// its own removal, which is what the pin's `m_scripts.Remove` (1482) leaves,
/// while a script whose item survived does.
///
/// The two runs are the whole claim and neither half works alone. The control
/// removes a notecard, so the script's own item is still in the walk and the
/// post reaches it: deleting `post_part_changed`'s line takes this half away.
/// The second removes the script's own item, so the walk skips it and nothing
/// is posted: moving the line ahead of the removal puts `changed 1` back here.
/// Both directions were measured green against the suite of twenty-seven before
/// this case existed and are re-measured against it after
/// (`.scratch/mutate-changed.py`, logs `.scratch/logs/mutate-changed-*.log`).
///
/// What this case does **not** carry is the pin's `ScriptEvents` gate:
/// `TriggerScriptChangedEvent` posts only when `(ScriptEvents & changed) != 0`
/// (`SceneObjectPart.cs` 4751-4756) and Ferroan posts to every LSL item's
/// script whatever the state declared. Both scripts here declare the handler, so
/// the gate passes on both sides and the claim holds either way; a script
/// without one would hear nothing under the pin and be posted to under
/// Ferroan's, with no observable difference. `docs/found/Q448.md` records it.
#[test]
fn the_removal_posts_changed_inventory_and_not_to_the_script_that_removed_it() {
    let control = edits_changed_says(REMOVES_A_NOTECARD);
    assert!(
        control.iter().any(|line| line == "0:changed 1"),
        "a removal that leaves the script's own item must post Changed.INVENTORY (1) to the prim's scripts, beside the start's own arrival change: {control:?}"
    );

    let own = edits_changed_says(REMOVES_ITS_OWN_ITEM);
    assert!(
        !own.iter().any(|line| line == "0:changed 1"),
        "the script that removed its own item must not hear its own removal: post_part_changed walks the items after the removal, as the pin's m_scripts.Remove (1482) leaves it: {own:?}"
    );
    assert!(
        own.iter().any(|line| line == "0:changed 1024"),
        "the start's own arrival change still rides, so the second run is not merely silent: {own:?}"
    );
}

// ── llTeleportAgent's landmark leg (Q482e) ──────────────────────────────────

/// The leg's own item names and the asset the shadowing landmark carries.
/// `Q482eShadow` is on the prim **twice**, a notecard ahead of a landmark, and
/// the order is the pin's code and not its suite: the scan breaks at the first
/// item of that name whatever its type and only then type-checks it
/// (`LSLSystemAPI.cs` 4615-4619), so the notecard shadows the landmark, and no
/// pin test puts two items under one name —
/// `AMissingLandmarkOrAnItemThatIsNotALandmarkMovesNobodyAndShoutsAnError`
/// witnesses the two misses that share one sentence, a name the prim does not
/// carry and a notecard's own. The dataserver leg's scan matches name and type
/// together (`LSLSystemAPI.cs` 5892) and reaches the landmark, so the two legs
/// answer the same prim differently and only the teleport leg's reading is the
/// pin's here.
const Q482E_LANDMARK: &str = "Q482eLandmark";
const Q482E_SHADOW: &str = "Q482eShadow";
const Q482E_SHADOW_ASSET: u128 = 0x4480_00a6;
const Q482E_SHADOW_ITEM: u128 = 0x4480_00ba;

/// The agent the leg moves and the look-at the script's own argument would
/// carry. Both are distinctive rather than zero, so a spec that dropped either
/// fails on its own line and not on a default that happens to match.
const Q482E_AGENT: u128 = 0x4480_00c1;
const Q482E_LOOK_AT: [f32; 3] = [0.25, 0.5, 0.75];

/// The miss's three sentences, as literals and not as a rebuild of the leg's own
/// `format!`: the two agreeing is the round trip the row's first checklist item
/// refuses. Each is the pin's `ShoutError` body (4630) inside the
/// `"Script error: "` prefix [`crate::notecard::script_error_shout`] adds, and
/// the name each carries is the one the leg was asked about.
const Q482E_MISS_LANDMARK: &str = concat!(
    "Script error: llTeleportAgent: Could not find landmark 'Q482eLandmark' in the ",
    "object's inventory."
);
const Q482E_MISS_SHADOW: &str = concat!(
    "Script error: llTeleportAgent: Could not find landmark 'Q482eShadow' in the ",
    "object's inventory."
);
const Q482E_MISS_ABSENT: &str = concat!(
    "Script error: llTeleportAgent: Could not find landmark 'Q482eAbsent' in the ",
    "object's inventory."
);

/// A script whose body holds its session and makes no scene call. The leg is
/// called from the test and not from the script, because `llTeleportAgent`'s
/// binding is Q482b's, and the rig owes two things: a held session for the
/// shout to be posted to, and an inbox no other job is queued into.
const LANDMARK_LEG_ASKER: &[u8] = br#"default {
    state_entry() { llSleep(5000); }
}"#;

/// The budget a negative reading gets. A shout is posted to the script thread
/// and reaches the sink asynchronously, so "heard nothing" can only be bounded
/// and never proved; the budget is long enough for the thread to have run and
/// short enough not to idle for [`WAIT`]. The miss cases beside it are the
/// positive half — they show the shout does arrive when the leg makes one — so
/// an empty reading here is the leg's silence and not the rig's.
const NO_SHOUT: Duration = Duration::from_millis(2_000);

/// The leg's prim: the row's script, one landmark the leg reads, and the
/// shadowing pair in the pin's scan order.
fn landmark_leg_part() -> crate::objects::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = part_uuid();
    part.link_num = 1;
    part.name = "Prim".to_owned();
    part.owner_id = owner_uuid();
    part.items = vec![
        item(
            EDITS_SCRIPT_ITEM,
            EDITS_SCRIPT_ASSET,
            "script1",
            ASSET_LSL,
            INV_TYPE_LSL,
        ),
        item(
            EDITS_LANDMARK_ITEM,
            EDITS_LANDMARK_ASSET,
            Q482E_LANDMARK,
            ASSET_LANDMARK,
            INV_LANDMARK,
        ),
        item(
            EDITS_NOTECARD_ITEM,
            EDITS_SCRIPT_ASSET,
            Q482E_SHADOW,
            ASSET_NOTECARD,
            INV_NOTECARD,
        ),
        item(
            Q482E_SHADOW_ITEM,
            Q482E_SHADOW_ASSET,
            Q482E_SHADOW,
            ASSET_LANDMARK,
            INV_LANDMARK,
        ),
    ];
    part
}

/// The leg's frame, with no agent seated and no door installed: the miss cases
/// reach neither.
fn landmark_leg_frame() -> TerrainFrame {
    edits_group_frame(vec![landmark_leg_part()], false, false)
}

/// What the teleport door recorded: every `(agent, spec)` the frame queued, in
/// the order it queued them.
type TeleportDoorRecording =
    Arc<std::sync::Mutex<Vec<(Uuid, crate::server_teleport::ServerTeleport)>>>;

/// The leg's frame with Q482c's teleport door installed and recording what the
/// frame queued, so the answer leg's destination is read off the door and not
/// off the scene's own presence map. `seated` logs the agent in; the unseated
/// frame is the avatar who left, since Ferroan holds no deleted-presence state
/// and a departure removes the presence (Q615).
fn landmark_leg_door(seated: bool) -> (TerrainFrame, TeleportDoorRecording) {
    let frame = landmark_leg_frame();
    if seated {
        login(
            &frame,
            Uuid::from_u128(Q482E_AGENT),
            pose_at([128.0, 128.0, 25.0]),
        );
    }
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recording = Arc::clone(&seen);
    frame
        .set_server_teleport_sender(Arc::new(move |queued, spec| {
            recording
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push((queued, spec));
            true
        }))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the door installs");
    (frame, seen)
}

/// The leg called directly, on the leg's prim and for `agent`.
fn landmark_leg_call(frame: &TerrainFrame, agent: Uuid, name: &str) {
    frame
        .landmark_teleport(
            Uuid::from_u128(EDITS_SCRIPT_ITEM),
            frame
                .local_id_of_uuid(part_uuid())
                .expect("the leg's prim is not live"),
            agent,
            name.into(),
            Q482E_LOOK_AT,
        )
        .expect("the frame is running");
}

/// A region start holding the leg's script on the leg's prim, and the sink's
/// receiver beside it.
fn landmark_leg_start() -> (TerrainFrame, std::sync::mpsc::Receiver<RegionNote>) {
    let frame = landmark_leg_frame();
    let item = crate::region_start::RegionScriptItem {
        item_id: Uuid::from_u128(EDITS_SCRIPT_ITEM),
        part_id: part_uuid(),
        asset_id: Uuid::from_u128(EDITS_SCRIPT_ASSET),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(item, LANDMARK_LEG_ASKER, true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the region start answered");
    (frame, rx)
}

/// What the running script heard, polled to `budget` and breaking on the first
/// say: one miss is one sentence and not a run of them.
fn landmark_leg_heard(rx: &std::sync::mpsc::Receiver<RegionNote>, budget: Duration) -> Vec<String> {
    let mut heard: Vec<String> = Vec::new();
    let deadline = std::time::Instant::now() + budget;
    while std::time::Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(RegionNote::Says(says)) => {
                for say in says {
                    heard.push(format!(
                        "{}:{}",
                        say.channel,
                        String::from_utf8_lossy(&say.message)
                    ));
                }
                break;
            }
            Ok(other) => panic!("the sink got {other:?}"),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(error) => panic!("the sink went quiet: {error}"),
        }
    }
    heard
}

/// The sink's record, polled to `budget`. The answer is posted on the frame's
/// inbox and the **frame thread** is the one that calls the sink, so a record
/// read straight after the post is read before the frame has run and is empty
/// whatever the leg answered; [`wait_frames`] is the other half of the same
/// proof, and the miss cases above get it from [`landmark_leg_heard`]'s poll.
fn landmark_leg_delivered(
    seen: &TeleportDoorRecording,
    budget: Duration,
) -> Vec<(Uuid, crate::server_teleport::ServerTeleport)> {
    let deadline = std::time::Instant::now() + budget;
    loop {
        let rows = seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if !rows.is_empty() || std::time::Instant::now() >= deadline {
            return rows;
        }
        std::thread::yield_now();
    }
}

/// The hit, end to end through the door: the named item is found, its asset is
/// admitted, the call alone moves nobody, and the answer moves the agent to the
/// region and position the landmark names. The position is the landmark's **own**
/// and not the fold the dataserver leg posts, because
/// `EntityTransferModule.RequestTeleportLandmark` carries `lm.Position` and the
/// circuit's `CompareRegionHandles` is the only thing that may replace it.
#[test]
fn a_landmark_moves_the_agent_to_the_region_and_position_it_names() {
    let (frame, seen) = landmark_leg_door(true);
    let agent = Uuid::from_u128(Q482E_AGENT);
    landmark_leg_call(&frame, agent, Q482E_LANDMARK);
    let job = edits_job(&frame);
    assert_eq!(
        job.asset,
        Uuid::from_u128(EDITS_LANDMARK_ASSET),
        "the job's asset is the landmark row's own and not the script's"
    );
    assert_eq!(
        job.ask,
        crate::inventory_edits::LandmarkAsk::Teleport {
            agent,
            look_at: Q482E_LOOK_AT,
        },
        "the job carries the agent and the look-at the call was given"
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "the call alone moves nobody: the asset is read first and the frame does not wait"
    );
    frame
        .landmark_fetched(job, landmark_data(LANDMARK_TEXT.as_bytes().to_vec()))
        .expect("the answer posts");
    assert_eq!(
        landmark_leg_delivered(&seen, WAIT).as_slice(),
        &[(
            agent,
            crate::server_teleport::ServerTeleport::Landmark {
                region_id: Uuid::parse_str("6f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0")
                    .expect("the fixture's identifier"),
                region_handle: 4294967298000,
                position: [128.5, 256.25, 40.0],
                look_at: Q482E_LOOK_AT,
            }
        )],
        "the door was not given the destination the landmark names"
    );
}

/// The shadow: a notecard of the landmark's name ahead of the landmark, which
/// the pin's scan breaks at. The leg shouts the miss and spends no queue slot,
/// because the shout needs no asset and the read is not admitted for an item
/// that is not a landmark.
#[test]
fn a_notecard_of_the_landmarks_name_shadows_it_and_shouts_the_miss() {
    let (frame, rx) = landmark_leg_start();
    landmark_leg_call(&frame, Uuid::from_u128(Q482E_AGENT), Q482E_SHADOW);
    assert_eq!(
        landmark_leg_heard(&rx, WAIT),
        vec![format!("{DEBUG_CHANNEL}:{Q482E_MISS_SHADOW}")],
        "the shadowing notecard did not produce the pin's miss"
    );
    assert!(
        frame
            .landmark_inbox()
            .expect("the frame holds the landmark inbox")
            .try_recv()
            .is_err(),
        "the shadow spent a queue slot on an item that is not a landmark"
    );
}

/// A name the prim does not carry: the miss, on this frame, with no read
/// admitted.
#[test]
fn a_name_the_prim_does_not_carry_shouts_the_miss() {
    let (frame, rx) = landmark_leg_start();
    landmark_leg_call(&frame, Uuid::from_u128(Q482E_AGENT), "Q482eAbsent");
    assert_eq!(
        landmark_leg_heard(&rx, WAIT),
        vec![format!("{DEBUG_CHANNEL}:{Q482E_MISS_ABSENT}")],
        "an absent name did not produce the pin's miss"
    );
    assert!(
        frame
            .landmark_inbox()
            .expect("the frame holds the landmark inbox")
            .try_recv()
            .is_err(),
        "an absent name spent a queue slot"
    );
}

/// The four answers that leave the landmark null and are none of them the
/// scan's: the service holds no asset, the asset is of another type, the body
/// names no region and the body names no position. All four are the pin's miss
/// and all four are the same sentence, because the pin's own code leaves `lm`
/// null and falls into the one `if (lm == null)` at 4628; the decode's two
/// refusals are its `FormatException` at 109-112, caught at 4627.
#[test]
fn every_answer_that_leaves_the_landmark_null_shouts_the_same_miss() {
    let cases: Vec<(&str, crate::inventory_edits::LandmarkFetch)> = vec![
        ("no asset", crate::inventory_edits::LandmarkFetch::Missing),
        (
            "another asset's type",
            landmark_data_of_type(ASSET_NOTECARD as i8, LANDMARK_TEXT.as_bytes().to_vec()),
        ),
        (
            "no region identifier",
            landmark_data(b"Landmark version 2\nlocal_pos 1 2 3\n".to_vec()),
        ),
        (
            "no position",
            landmark_data(
                b"Landmark version 2\nregion_id 6f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0\n".to_vec(),
            ),
        ),
    ];
    for (name, fetch) in cases {
        let (frame, rx) = landmark_leg_start();
        landmark_leg_call(&frame, Uuid::from_u128(Q482E_AGENT), Q482E_LANDMARK);
        let job = edits_job(&frame);
        frame
            .landmark_fetched(job, fetch)
            .expect("the answer posts");
        assert_eq!(
            landmark_leg_heard(&rx, WAIT),
            vec![format!("{DEBUG_CHANNEL}:{Q482E_MISS_LANDMARK}")],
            "the {name} answer did not produce the pin's miss"
        );
    }
}

/// The ceiling's second caller. The dataserver leg's own case above reads the
/// counter's delta and posts the empty text; this one witnesses the same bound
/// and the same report from the other leg, where the answer is the miss and not
/// a text.
#[test]
fn a_body_past_the_ceiling_shouts_the_miss_and_reports_the_shared_bound() {
    let _limits = crate::parcels::limits_lock();
    let before = crate::parcels::limit_hits(REGION_LANDMARK_TEXT_BYTES, "refuse");
    let (frame, rx) = landmark_leg_start();
    landmark_leg_call(&frame, Uuid::from_u128(Q482E_AGENT), Q482E_LANDMARK);
    let job = edits_job(&frame);
    frame
        .landmark_fetched(job, landmark_data(vec![b'x'; LANDMARK_ROW_TEXT_BYTES + 1]))
        .expect("the answer posts");
    assert_eq!(
        landmark_leg_heard(&rx, WAIT),
        vec![format!("{DEBUG_CHANNEL}:{Q482E_MISS_LANDMARK}")],
        "a body past the ceiling did not produce the pin's miss"
    );
    assert_eq!(
        crate::parcels::limit_hits(REGION_LANDMARK_TEXT_BYTES, "refuse"),
        before + 1,
        "the teleport leg did not report the ceiling the two legs share"
    );
}

/// The avatar who left while the asset was read. The presence is re-checked on
/// the answer's frame and not on the call's — `Scene.cs` 5461-5463 and
/// `EntityTransferModule` 1645-1648 both answer a null or deleted presence with
/// a silent return — so the leg moves nobody, and the log line is the only
/// readout: the pin's miss is the scan's, and by the answer's frame the scan has
/// already succeeded. The emptiness is read **after the frame has ticked**, and
/// not straight after the post: read there it is empty because nothing has run
/// yet, which is what the case beside it proves by moving the agent.
#[test]
fn an_avatar_who_left_while_the_asset_was_read_is_not_moved() {
    let (frame, seen) = landmark_leg_door(false);
    landmark_leg_call(&frame, Uuid::from_u128(Q482E_AGENT), Q482E_LANDMARK);
    let job = edits_job(&frame);
    frame
        .landmark_fetched(job, landmark_data(LANDMARK_TEXT.as_bytes().to_vec()))
        .expect("the answer posts");
    wait_frames(&frame, 2);
    assert!(
        seen.lock().unwrap().is_empty(),
        "an agent with no presence was moved"
    );
}

/// A hit shouts nothing, read against [`NO_SHOUT`]'s budget and beside the miss
/// cases above, which are the positive half of the same reading.
#[test]
fn a_hit_shouts_nothing() {
    let (frame, rx) = landmark_leg_start();
    landmark_leg_call(&frame, Uuid::from_u128(Q482E_AGENT), Q482E_LANDMARK);
    let job = edits_job(&frame);
    frame
        .landmark_fetched(job, landmark_data(LANDMARK_TEXT.as_bytes().to_vec()))
        .expect("the answer posts");
    assert!(
        landmark_leg_heard(&rx, NO_SHOUT).is_empty(),
        "a hit shouts, and the pin's hit path sends no shout"
    );
}
