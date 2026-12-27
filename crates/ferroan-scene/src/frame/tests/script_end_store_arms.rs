// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q841 (P4.20c)'s two unload arms read against the pin's own recording,
//! `fixtures/script-oracle/script-state-at-stop.txt`, which `tools/script-oracle`
//! wrote from a real Phlox engine at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
//!
//! The pin's `DoUnload` takes one of two arms off `ItemLeftItsPrim`
//! (`PhloxExecutionScheduler.cs` 1259-1300 at Pin10 `7dbaf74dd6`): the **delete**
//! arm, for an item that left a prim the scene still holds — that item can never
//! come back, so its saved row goes (`QueueUnloadDelete`, 1276) — and the
//! **save** arm, for an item left in a group that is leaving, which a derez, a
//! take or a crossing may bring back under the same id (`QueueUnloadSave`, 1264).
//! `ItemLeftItsPrim` answers false when the group is gone, deleted or holds no
//! inventory, and true only where a surviving prim no longer holds the row
//! (1291-1300).
//!
//! The recording's `removed-item` section is the delete arm's outcome, and the C#
//! set wrote it deliberately: `RemovalDeletesTheRow`
//! (`tools/script-oracle/Sets/ScriptStateAtStop.cs` 270-310) saves the state,
//! removes the item from a surviving prim's inventory, runs `OnRemoveScript`,
//! waits for `HasSavedState` to answer false and records `row-before-remove
//! true` with `row-after-remove false`. The first run below drives the same two
//! steps through Ferroan's drain and reads the two sides against each other, so
//! the comparison is between a recording and a run and not between two halves of
//! one implementation.
//!
//! What the recording does not carry, and why nothing stands in for it. The
//! retained copy — the save arm's outcome — is in no section of it. `save-at-stop`
//! and `restore-continues` are `StateManager`'s save-and-restore route over a stop
//! and a restore, not `DoUnload`'s save arm, and a recording of that arm needs a
//! group leaving a region with a saved row behind it. Producing one is
//! `cargo xtask script-oracle generate`, which rebuilds every set against a dotnet
//! build of the pin; the second run below therefore drives the arm Ferroan does
//! take, says what it is blocked on, and leaves the recording of it open rather
//! than approximating it with a section that witnesses something else.
//!
//! The parse fails loudly on a line it does not know, the way
//! `crates/ferroan-region/tests/key_value_replay.rs`'s does, so a recording that
//! grows a fact this comparison ignores fails here instead of quietly comparing
//! against half of it.

use super::{Scene, object_scene};
use crate::culling;
use crate::frame::script_ends::drain_script_ends;
use crate::script_store::ScriptStore;
use crate::stored_scene::ASSET_TYPE_LSL_TEXT;
use crate::xml;
use ferroan_scripting::SavedScript;
use std::sync::Arc;
use uuid::Uuid;

/// The pin the recording was written from. A pin move regenerates the fixture and
/// this run goes red until the comparison is carried across, which is the point
/// of reading the line rather than trusting the file name.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The run's ids, in the row's 0x841 block and past every id the region's
/// end-to-end run, the frame's refused-post run, the releases run and the store's
/// own tests already carry, so no two runs in the tree share one.
const PART: u128 = 0x841_0011;
const ITEM: u128 = 0x841_020D;
const DEPARTING_ITEM: u128 = 0x841_020E;
const ASSET: u128 = 0x841_020F;

/// One section of the recording: its name and the facts under it, in the order
/// the set wrote them.
struct Section {
    name: String,
    facts: Vec<(String, String)>,
}

impl Section {
    /// One fact's value. A section that lost a fact this comparison reads panics
    /// here rather than answering `None` into an assertion that would then pass
    /// on the absence.
    fn fact(&self, key: &str) -> &str {
        self.facts
            .iter()
            .find(|(name, _)| name == key)
            .unwrap_or_else(|| panic!("section `{}` states no `{key}`", self.name))
            .1
            .as_str()
    }
}

/// The recording's pin and its sections. The head lines are space-separated and
/// the facts under a section are tab-separated, the form every set writes; a line
/// in neither form is a fact this parser does not know and stops the run.
fn recording() -> (String, Vec<Section>) {
    let text = include_str!("../../../../../fixtures/script-oracle/script-state-at-stop.txt");
    let mut pin = String::new();
    let mut sections: Vec<Section> = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("pin ") {
            assert!(pin.is_empty(), "the recording names its pin twice");
            pin = rest.to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("section ") {
            sections.push(Section {
                name: rest.to_string(),
                facts: Vec::new(),
            });
            continue;
        }
        // The script asset's sha256, which the digest file beside it carries.
        // This run reads no fact off the script itself, so the line is passed
        // over rather than parsed into a section it belongs to.
        if line.starts_with("script ") {
            continue;
        }
        let (key, value) = line.split_once('\t').unwrap_or_else(|| {
            panic!("the recording states `{line}`, which is neither a head nor a fact")
        });
        sections
            .last_mut()
            .unwrap_or_else(|| panic!("the recording states `{key}` before any section"))
            .facts
            .push((key.to_string(), value.to_string()));
    }
    (pin, sections)
}

/// One named section, or a panic naming what the recording does hold.
fn section<'a>(sections: &'a [Section], name: &str) -> &'a Section {
    sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording has no `{name}` section"))
}

/// One LSL row under the test's id, the shape both of the row's doors read: the
/// inventory type the three unload sites select on and the asset type the stored
/// XML carries beside it.
fn lsl_row(item: u128) -> crate::InventoryItem {
    let mut row = xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = crate::INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row
}

/// One one-part group holding one LSL row, the part's local id, and a store the
/// frame's drain can reach holding that row's saved entry. The store is installed
/// the way the region installs it (`Request::SetScriptStore`, Q802) and the entry
/// is the shape a stop's save writes: the item, the asset the session was held
/// under, and the engine's bytes.
fn one_script_scene(item: u128) -> (Scene, u32, Arc<ScriptStore>) {
    let mut part = xml::blank_part();
    part.uuid = Uuid::from_u128(PART);
    part.items.push(lsl_row(item));
    let mut scene = object_scene(
        vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }],
        culling::settings(true, true, 5000.0, 32.0),
    );
    let local = scene
        .objects
        .root_of_uuid(Uuid::from_u128(PART))
        .expect("the part is in the scene");
    let store = Arc::new(ScriptStore::new());
    store.save(vec![SavedScript {
        item: Uuid::from_u128(item),
        asset: Uuid::from_u128(ASSET),
        state: vec![1, 2, 3],
    }]);
    scene.script_clock.store = Some(Arc::clone(&store));
    (scene, local, store)
}

/// The delete arm, against the recording: an item that left a prim the scene
/// still holds takes its saved row with it. The pin's side is
/// `row-after-remove false`; Ferroan's is `ScriptStore::forget` under
/// `StoredScene::item_left_its_prim`, which had no run of its own before this one
/// — the predicate is reached only through the drain, and a run that asserted the
/// drain's outcome alone could not say which of the two produced it.
///
/// Three mutations were run against this pair and each turns exactly one run
/// red, so the two runs between them hold the arm's whole truth table and not
/// one side of it: a part the store no longer holds counting as a delete
/// (`None => true` in `item_left_its_prim`) takes the row in the run below, a
/// surviving prim never counting as one (`Some(_) => false`) leaves this run's
/// row standing, and dropping the store's arm from the drain does the same.
#[test]
fn the_delete_arm_matches_the_pins_recording_of_a_removed_item() {
    let (pin, sections) = recording();
    assert_eq!(
        pin, PIN10,
        "the recording is the pin this tree is built against"
    );
    let removed = section(&sections, "removed-item");
    assert_eq!(removed.fact("row-before-remove"), "true");
    assert_eq!(removed.fact("row-after-remove"), "false");

    // The same two steps the C# set takes, on Ferroan's side: the row stands, and
    // the item leaves a prim the scene keeps.
    let (mut scene, part, store) = one_script_scene(ITEM);
    assert_eq!(store.len(), 1, "row-before-remove: the saved row stands");

    assert_eq!(
        scene
            .objects
            .remove_task_items(part, &[Uuid::from_u128(ITEM)]),
        1,
        "the item left the prim's contents, the pin's RemoveInventoryItem"
    );
    assert!(
        scene
            .objects
            .item_left_its_prim(part, Uuid::from_u128(ITEM)),
        "the prim is here and no longer holds the row, the pin's ItemLeftItsPrim"
    );
    drain_script_ends(&mut scene);

    assert_eq!(
        store.len(),
        0,
        "row-after-remove: the pin's delete arm took the row and so does the drain"
    );
}

/// The save arm: a group that leaves the scene takes its item with it and the row
/// stands, because `ItemLeftItsPrim` answers false where the store no longer holds
/// the part and the pin queues a save rather than a delete. This is the arm with
/// no Ferroan outcome to reach — P4.22 (Q274) puts no script state in object XML
/// leaving the region and the store is written only at a stop — so what the run
/// witnesses is the other half of the predicate's truth table, and that a stale
/// entry here is not a leak: the next start's walk prunes it, `keep` holding no
/// item the departed group left behind. The pin's own save is recorded nowhere
/// yet, and this run says so by not reading a fact off the recording.
#[test]
fn the_save_arm_leaves_the_row_of_a_group_that_left() {
    let (mut scene, part, store) = one_script_scene(DEPARTING_ITEM);
    assert_eq!(store.len(), 1, "the row stands before the group leaves");

    assert!(
        scene.objects.remove_group(part),
        "the group leaves the scene, the pin's DeleteSceneObject"
    );
    assert!(
        !scene
            .objects
            .item_left_its_prim(part, Uuid::from_u128(DEPARTING_ITEM)),
        "a part the store no longer holds answers none, so the item did not leave \
         a prim the scene keeps"
    );
    drain_script_ends(&mut scene);

    assert_eq!(
        store.len(),
        1,
        "the save arm leaves the row where the pin's save would read it"
    );
    assert!(
        store.take(Uuid::from_u128(DEPARTING_ITEM)).is_some(),
        "and the entry is the one the group left, not another's"
    );
}
