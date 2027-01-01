// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The two effects 856's `UpdateInventoryItem` carries beside the asset id,
//! witnessed on a frame thread (Q896, P5.104a).
//!
//! `Scene.CapsUpdateItemAsset`'s object branch ends at `Scene.Inventory.cs`
//! 852-856: `CreateAsset` under the row's own words, `AssetService.Store`, then
//! `item.AssetID = asset.FullID` and `sop.Inventory.UpdateInventoryItem(item)`.
//! That last call is the one-argument overload
//! (`SceneObjectPartInventory.cs` 1400-1403), which passes
//! `fireScriptEvents: true, considerChanged: true` and so runs three effects
//! inside the branch that found the row — `m_inventorySerial++` (1439),
//! `m_part.TriggerScriptChangedEvent(Changed.INVENTORY)` (1440-1441) and
//! `considerChanged`'s three (1443-1448). Ferroan splits them: the serial in
//! [`StoredScene::set_item_asset`](crate::stored_scene::StoredScene::set_item_asset),
//! the event from both of `frame/scene_object_item_save.rs`'s commit arms, and the
//! group's `HasGroupChanged` as the store's `stamp_changed`. `HasInventoryChanged`
//! has no Ferroan field.
//!
//! Neither effect is a field of the row, so neither is witnessed by reading the row
//! back: the region's own replay over the nine `an-object-*` cases reads the row and
//! finds it right. These two cases read what the row's neighbours read instead — the
//! serial and the items the contents builder is handed
//! ([`StoredScene::with_task_inventory_source`](crate::stored_scene::StoredScene::with_task_inventory_source)),
//! and the say stream of a script that listens for the change. The first case is the
//! viewer's own two requests with the save between them, because 1543-1547 rebuilds
//! the contents file only when the serial moved, and a save that stepped nothing
//! would leave the viewer downloading a file the row no longer points at.
//!
//! What this file cannot witness is the pin's own bytes: the nine recorded cases in
//! `fixtures/viewer-bakes/cases.json` carry what the C# server answered and not what
//! its part held afterwards, and the serial is a field the pin's own database has no
//! column for (`SceneObjectPartInventory.cs` 58-62). What a recording cannot carry
//! and a frame thread can is the second request's file name and the third effect's
//! delivery, so the two halves meet here and in
//! [`task_inventory_replay`](super::task_inventory_replay), which drives the same
//! builder over the recording's prim.

use super::*;
use crate::frame::scene_task_inventory_file::{
    InventoryFileCache, InventoryFileRequest, request_inventory_file,
};
use crate::object_item_save::ObjectItemCommit;
use crate::objects::InventoryItem;
use crate::region_start::INV_TYPE_LSL;
use ferroan_scripting::RegionNote;
use std::sync::Arc;
use uuid::Uuid;

// ── The rig's own pinned ids, in Q896's space ────────────────────────────────

const SAVE_PART: u128 = 0x8960_0001;
const SAVE_OWNER: u128 = 0x8960_0002;
const SAVE_AGENT: u128 = 0x8960_00c1;
const SAVE_SCRIPT_ITEM: u128 = 0x8960_00b1;
const SAVE_SCRIPT_ASSET: u128 = 0x8960_00a1;
const SAVE_CARD_ITEM: u128 = 0x8960_00b2;
/// The asset the notecard row points at before the save.
const SAVE_CARD_ASSET: u128 = 0x8960_00a2;
/// The asset the offer mints, 852 stores and 856 puts on the row.
const SAVE_NEW_ASSET: u128 = 0x8960_00a3;

/// The serial the seed gives the part, as a number that is not what any field it
/// could be confused with reads.
///
/// The pin's `RestoreInventoryItems` (`SceneObjectPartInventory.cs` 1117-1142)
/// ends with `m_inventorySerial++` at 1140, so a part the region loaded with items
/// in it carries 1 and not the field's unset reading
/// ([`stored_inventory_serial`](crate::object_properties::stored_inventory_serial)
/// gives that same 1 for an absent serial over a populated part). A seed of 1 would
/// agree with the defect this file is about: `set_item_asset` steps the field's own
/// value, so an unset one becomes `Some(1)`, which is the reading an absent serial
/// already answered, and the second request would find the cache unchanged and serve
/// the stale file. Seven makes the step visible whichever of the two readings a
/// reader takes.
const SAVE_SEED_SERIAL: u32 = 7;

const ASSET_NOTECARD: i32 = crate::notecard::ASSET_TYPE_NOTECARD;
const INV_NOTECARD: i32 = crate::notecard::INV_TYPE_NOTECARD;
const ASSET_LSL: i32 = crate::stored_scene::ASSET_TYPE_LSL_TEXT;

/// `Changed.INVENTORY` as the wire carries it, the pin's own number for it
/// (`SceneObjectPart.cs` 48-65): the say the listener below must hear.
const CHANGED_INVENTORY_WIRE: i32 = 1;

/// `Changed.REGION_RESTART` (1024), the pin's own member name at
/// `SceneObjectPart.cs` 48-65 and the arrival the region start posts. LSL and
/// `ferroan_scripting::CHANGED_REGION_START` (`executor.rs` 354) spell the same
/// value `CHANGED_REGION_START`, which is why this constant carries that name; the
/// number is written out here and not read off that constant, because the arrival
/// is what the control run below is held to and an expectation taken from the
/// constant the production path posts would agree with it whatever it held. It
/// rides every run of the rig and is what tells the save's `changed 1` from a
/// listener that was never wired.
const CHANGED_REGION_START_WIRE: i32 = 0x400;

fn save_part_uuid() -> Uuid {
    Uuid::from_u128(SAVE_PART)
}

fn save_owner_uuid() -> Uuid {
    Uuid::from_u128(SAVE_OWNER)
}

fn save_agent_uuid() -> Uuid {
    Uuid::from_u128(SAVE_AGENT)
}

fn save_script_item_uuid() -> Uuid {
    Uuid::from_u128(SAVE_SCRIPT_ITEM)
}

fn save_script_asset_uuid() -> Uuid {
    Uuid::from_u128(SAVE_SCRIPT_ASSET)
}

fn save_card_item_uuid() -> Uuid {
    Uuid::from_u128(SAVE_CARD_ITEM)
}

fn save_card_asset_uuid() -> Uuid {
    Uuid::from_u128(SAVE_CARD_ASSET)
}

fn save_new_asset_uuid() -> Uuid {
    Uuid::from_u128(SAVE_NEW_ASSET)
}

/// One task-inventory row as the stored part carries it. The permissions stay at
/// [`crate::xml::blank_item`]'s defaults, which carry `MODIFY_COPY`, so 1624-1637's
/// notecard arm tells its asset id to a viewer who may edit the inventory and not
/// only to a god.
fn item(
    item_id: u128,
    asset_id: u128,
    name: &str,
    asset_type: i32,
    inv_type: i32,
) -> InventoryItem {
    let mut row = crate::xml::blank_item(1_700_000_030);
    row.item_id = Uuid::from_u128(item_id);
    row.asset_id = Uuid::from_u128(asset_id);
    row.name = name.to_owned();
    row.asset_type = asset_type;
    row.inv_type = inv_type;
    row.owner_id = save_owner_uuid();
    row
}

/// The rig's prim: a script that listens for changes and the notecard the save
/// repoints.
fn save_part() -> crate::objects::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = save_part_uuid();
    part.link_num = 1;
    part.name = "Prim".to_owned();
    part.owner_id = save_owner_uuid();
    part.inventory_serial = Some(SAVE_SEED_SERIAL);
    part.items = vec![
        item(
            SAVE_SCRIPT_ITEM,
            SAVE_SCRIPT_ASSET,
            "script1",
            ASSET_LSL,
            INV_TYPE_LSL,
        ),
        item(
            SAVE_CARD_ITEM,
            SAVE_CARD_ASSET,
            "Q896Card",
            ASSET_NOTECARD,
            INV_NOTECARD,
        ),
    ];
    part
}

/// A frame holding that prim as one group, with the administrator rule answering
/// for the prim's owner. The rule is installed rather than left off for the reason
/// `inventory_edits_replay.rs` states: the pin's seam answers true when nothing is
/// attached to it (`Scene.Permissions.cs` 911-923), so a frame with no rule makes
/// every owner an administrator. What admits the two gates a commit re-runs is
/// bypass, which is on in every frame the store builds (`stored_scene.rs` 3422).
fn save_frame() -> TerrainFrame {
    let parcels = crate::parcels::ParcelMap::empty([256, 256]).expect("the map builds");
    let owner = save_owner_uuid();
    parcels.set_administrator(Arc::new(move |candidate| candidate == owner));
    TerrainFrame::with_object_settings(
        None,
        Some(parcels),
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![save_part()],
        }]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().expect("the jolt config resolves"),
    )
    .expect("the frame builds")
}

/// The three fields the contents request reads off the addressed part, in the order
/// [`StoredScene::with_task_inventory_source`](crate::stored_scene::StoredScene::with_task_inventory_source)
/// hands them and through the same resolution it runs — runtime, posed, then the
/// admitted snapshot. Reading them any other way would witness a part the request
/// never saw.
fn save_source(frame: &TerrainFrame) -> (Uuid, Option<u32>, Vec<InventoryItem>) {
    let local = frame
        .local_id_of_uuid(save_part_uuid())
        .expect("no live part carries the rig's prim");
    frame
        .objects
        .with_task_inventory_source(local, |uuid, serial, items| (uuid, serial, items.to_vec()))
        .expect("the part is not live")
}

/// 856's write, driven the way the region drives it: the commit phase over the
/// asset id an offer minted, awaited. The `Save` phase is not run first, because
/// the commit re-runs those gates itself and the pin's own 856 has no phase of its
/// own to skip.
fn save_notecard(frame: &TerrainFrame) -> ObjectItemSaveAnswer {
    frame
        .save_object_item_asset(
            save_agent_uuid(),
            save_part_uuid(),
            save_card_item_uuid(),
            ObjectItemSave::Notecard,
            ObjectItemPhase::Commit(ObjectItemCommit {
                asset_id: save_new_asset_uuid(),
                running: false,
                experience: Uuid::nil(),
                compile_target: None,
            }),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the save answered")
}

/// One request of the contents path over the rig's prim: a viewer who may edit the
/// inventory and is not a god, so 1569-1570 gives `privileged` 1 and 1624-1637's
/// notecard arm tells the asset id. `cache` is the cache the part kept for its
/// previous request, which is what 1543-1547 compares against.
fn contents(
    part: Uuid,
    serial: Option<u32>,
    items: &[InventoryItem],
    cache: Option<&InventoryFileCache>,
) -> InventoryFileRequest {
    request_inventory_file(part, serial, items, cache, false, true)
}

/// The text of a registered contents file, the terminator 1667's
/// `Utils.StringToBytes` adds and nothing else removed.
fn contents_text(registered: &(String, Vec<u8>)) -> String {
    String::from_utf8_lossy(&registered.1).into_owned()
}

/// The `asset_id` line of the item block that names `item_id`, as 1618 writes it:
/// `\t\tasset_id\t<uuid>\n`. The block's own `item_id` line is the anchor and the
/// asset line is the first one after it, which is the same block's because the
/// builder writes one block per item and nothing between the two lines.
fn asset_id_line(text: &str, item_id: Uuid) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let anchor = format!("\t\titem_id\t{item_id}");
    let start = lines
        .iter()
        .position(|line| line.contains(&anchor))
        .unwrap_or_else(|| panic!("the file holds no item block for {item_id}: {text}"));
    lines[start..]
        .iter()
        .find(|line| line.contains("\t\tasset_id\t"))
        .copied()
        .unwrap_or_else(|| panic!("the block for {item_id} holds no asset_id: {text}"))
        .to_owned()
}

/// Every note the sink has already handed over. A synchronous drive leaves its notes
/// in the channel before its reply, so a drain after one is complete needs no wait,
/// and a `Ran` note carries no say to compare.
fn drain_ready(rx: &mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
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

// ── The serial, and the file the serial decides ──────────────────────────────

/// The review's third step: request the contents, save, request them again, and the
/// second file must name the new asset under a new serial and a new file name.
///
/// The assertions are one causal chain and not three readings. 1439's step is what
/// moves the serial 1543 compares against the cached one; the moved serial is what
/// takes the second request off the cached path at 1572-1578 and onto the rebuild at
/// 1669-1676, which mints a fresh name; and the rebuild is what folds the row's new
/// asset id into 1618's line. A write that put the asset on the row and stepped
/// nothing would pass the row read and fail the second two, and a write that stepped
/// the serial without repointing the row would pass the serial and fail the text.
#[test]
fn the_save_steps_the_serial_and_the_second_request_names_the_new_asset() {
    let frame = save_frame();
    let (part, serial, items) = save_source(&frame);
    assert_eq!(part, save_part_uuid(), "the store answers another part");
    assert_eq!(
        serial,
        Some(SAVE_SEED_SERIAL),
        "the seed's serial is what the first request is answered for"
    );

    let first = contents(part, serial, &items, None);
    let first_registered = first
        .registered
        .clone()
        .expect("the first request registered a file");
    assert_ne!(
        first.serial, 0,
        "1529-1541 refuses a prim with no serial, and this one carries one"
    );
    let first_text = contents_text(&first_registered);
    assert!(
        first_text.contains(&save_card_asset_uuid().to_string()),
        "the first file names the asset the row held: {first_text}"
    );
    assert!(
        !first_text.contains(&save_new_asset_uuid().to_string()),
        "the new asset does not exist yet: {first_text}"
    );

    assert_eq!(
        save_notecard(&frame),
        ObjectItemSaveAnswer::Saved { stopped: false },
        "the commit wrote the row the rig seeded"
    );

    let (part_after, serial_after, items_after) = save_source(&frame);
    assert_eq!(part_after, part, "the save answered another part");
    assert_eq!(
        serial_after,
        Some(SAVE_SEED_SERIAL + 1),
        "1439's `m_inventorySerial++` runs inside the branch that found the row, so \
         the second request is answered for a serial the first never saw"
    );
    let row = items_after
        .iter()
        .find(|row| row.item_id == save_card_item_uuid())
        .expect("the save took the row out of the part");
    assert_eq!(
        row.asset_id,
        save_new_asset_uuid(),
        "856's repoint is the one field the row holds and the only one 852-856 writes"
    );

    let second = contents(part_after, serial_after, &items_after, Some(&first.cache));
    let second_registered = second
        .registered
        .expect("a serial that moved rebuilds, and a rebuild registers");
    assert_ne!(
        second_registered.0, first_registered.0,
        "1669-1676 mints a fresh name on every rebuild, so the two files the viewer \
         downloads are two files and not one re-registered under a reference count"
    );
    assert_ne!(
        second.serial, first.serial,
        "the wire's serial is the shadow 1543-1547 last set, and it moved with the \
         store's own counter"
    );
    let second_text = contents_text(&second_registered);
    assert!(
        second_text.contains(&save_new_asset_uuid().to_string()),
        "the second file names the asset the row now holds: {second_text}"
    );
    assert!(
        !second_text.contains(&save_card_asset_uuid().to_string()),
        "the second file must not name the asset the save replaced: {second_text}"
    );
    assert!(
        asset_id_line(&second_text, save_card_item_uuid())
            .contains(&save_new_asset_uuid().to_string()),
        "the new asset is on the notecard's own line and not only somewhere in the \
         file: {second_text}"
    );
}

// ── The event the same call fires ────────────────────────────────────────────

/// The rig's listener. `state_entry` says a word so a run that delivered nothing is
/// distinguishable from one whose `changed` handler was never found, and `changed`
/// spells its own argument so the two numbers the pin's `Changed` enum gives — the
/// arrival's 1024 and the save's 1 — stay apart on the wire.
const SAVE_LISTENER: &[u8] = br#"default {
    state_entry() { llSay(0, "state"); }
    changed(integer c) { llSay(0, "changed " + (string)(c)); }
}"#;

/// One run of the rig, `save` saying whether the commit runs between the two
/// drains. The pump is `set_region_clock`, which drives the post queue to its end
/// and reports whether it capped, and not a wall clock, which is what makes the
/// control run below a claim rather than a quiet period.
fn save_changed_says(save: bool) -> Vec<String> {
    let frame = save_frame();
    let script = crate::region_start::RegionScriptItem {
        item_id: save_script_item_uuid(),
        part_id: save_part_uuid(),
        asset_id: save_script_asset_uuid(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(script, SAVE_LISTENER, true, sink, shipped_layout())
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

    let mut all = drain_ready(&rx);
    let report = thread.set_region_clock(None).expect("the pump runs");
    assert!(
        !report.capped,
        "the pump hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    all.extend(drain_ready(&rx));
    assert!(
        *ran_state_entry || !all.is_empty(),
        "state_entry did not run and the run said nothing"
    );

    if save {
        assert_eq!(
            save_notecard(&frame),
            ObjectItemSaveAnswer::Saved { stopped: false },
            "the commit wrote the row the rig seeded"
        );
        let report = thread.set_region_clock(None).expect("the pump runs");
        assert!(
            !report.capped,
            "the pump hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        all.extend(drain_ready(&rx));
    }

    all.iter()
        .map(|say| format!("{}:{}", say.channel, String::from_utf8_lossy(&say.message)))
        .collect()
}

/// The review's fourth step: a listening script hears `changed(1)` after the save.
/// The control run is what makes it a step and not a coincidence — the same rig, the
/// same listener and the same pump, with no save between them, must hear the
/// arrival's 1024 and must not hear 1.
#[test]
fn the_save_posts_changed_inventory_to_a_listening_script() {
    let arrival = format!("0:changed {CHANGED_REGION_START_WIRE}");
    let inventory = format!("0:changed {CHANGED_INVENTORY_WIRE}");

    let control = save_changed_says(false);
    assert!(
        control.contains(&arrival),
        "the start's own arrival change rides, so the listener is wired and the pump \
         delivers: {control:?}"
    );
    assert!(
        !control.contains(&inventory),
        "with no save, nothing posts Changed.INVENTORY: {control:?}"
    );

    let saved = save_changed_says(true);
    assert!(
        saved.contains(&inventory),
        "1440-1441's `TriggerScriptChangedEvent(Changed.INVENTORY)` reaches the prim's \
         scripts after a write that landed, so a script that reloads on it hears the \
         save and not only its own start: {saved:?}"
    );
}
