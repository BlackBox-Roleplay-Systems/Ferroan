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
//! The save arm's own section is recorded too, and the second run below reads it.
//! `departing-group-save` is the pin's `DoUnload` save arm over an item left in a
//! departing group: `ItemLeftItsPrim` answered false because the item was still in
//! the prim's inventory (`item-in-its-prim-at-unload true`, the conjunct its last
//! line reads at `PhloxExecutionScheduler.cs` 1294-1301 — the group's own deleted
//! flag cannot be set from the oracle, `EntityBase.IsDeleted` being
//! `protected internal` at `EntityBase.cs` 90), no row stood before the unload
//! (`row-before-unload false`), the row was captured at the script's own
//! interrupted state (`runstate-at-save Sleeping`, `said-at-save start,n=1`), the
//! unload left one (`row-after-unload true`) and the region stop left it there
//! (`row-survives-region-stop true`). `retained-copy-restores` is what the
//! retention is for: the same item and asset rezzed by another engine did not run
//! `state_entry` again and went on from the row.
//!
//! What the two runs compare on, and what they cannot. The conjunct compares
//! directly — the recording's `item-in-its-prim-at-unload true` and Ferroan's
//! `item_left_its_prim` answering false for a departing group are the same answer
//! by two routes, the pin reading the inventory and Ferroan's store no longer
//! holding the part. The row's fate compares halfway: the pin's arm *writes* a row
//! where none stood, and Ferroan's save arm has no writer — P4.22 owns the
//! between-events store a crossing reads, and object XML leaving Ferroan carries no
//! script state (Q274) — so what the run compares is the half Ferroan does have,
//! that the drain neither writes nor drops and that the entry left standing is the
//! departing item's own payload and not another's, which is the precondition
//! `LoadState`'s asset match reads (`StateManager.cs` 518-522). The recording is
//! what turns that halfway red when the pin moves: a save arm that stopped leaving
//! a row edits `row-after-unload`, one that stopped meaning a restore edits
//! `start-reran`, and the run below reads both.
//!
//! What the parse refuses is a line it cannot place, and no more: one that is
//! neither a head nor a `key<TAB>value` fact, a fact before the first section and
//! a second `pin`. It does **not** refuse a fact no assertion reads —
//! `Section::facts` holds every line the recording states and `Section::fact`
//! panics only for a key this comparison asks for — so a recording that grows a
//! fact this comparison ignores stores it and drops it, and the claim that such a
//! fact reddens this run is false and was struck here. The run that does carry the
//! claim is `crates/ferroan-region/tests/script_ends_with_object.rs`'s
//! `a_taken_copy_is_read_against_the_pins_recording`, whose census names every
//! fact the section states as either compared or unread with its reason, and whose
//! own header says a census of keys reddens on a fact the set grows that the run
//! has not answered.

use super::{Scene, object_scene};
use crate::culling;
use crate::frame::script_ends::drain_script_ends;
use crate::script_store::ScriptStore;
use crate::stored_scene::ASSET_TYPE_LSL_TEXT;
use crate::xml;
use ferroan_scripting::{SavedLifecycle, SavedScript};
use std::sync::Arc;
use uuid::Uuid;

/// The pin the recording was written from. A pin move regenerates the fixture and
/// this run goes red until the comparison is carried across, which is the point
/// of reading the line rather than trusting the file name.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The run's ids, in the row's 0x841 block and past every id the region's
/// end-to-end run, the frame's refused-post run (`0x841_0013` and its
/// `0x841_0212..0214`, `0x841_0310`), the releases run and the store's own tests
/// already carry, so no two runs in the tree share one.
const PART: u128 = 0x841_0011;
const ITEM: u128 = 0x841_020D;
const DEPARTING_ITEM: u128 = 0x841_020E;
const ASSET: u128 = 0x841_020F;
/// A second item's row in the same store, so the save arm's run can read which
/// entry the drain left and not merely that one stands.
const OTHER_ITEM: u128 = 0x841_0210;
const OTHER_ASSET: u128 = 0x841_0211;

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
/// under, and the engine's bytes. The bytes are the run's own and not a literal
/// inside the assertions, so a comparison that reads them back is comparing the
/// entry the drain left and not a constant both sides happen to share.
fn one_script_scene(item: u128, asset: u128, state: Vec<u8>) -> (Scene, u32, Arc<ScriptStore>) {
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
        asset: Uuid::from_u128(asset),
        state,
        lifecycle: SavedLifecycle::fresh(),
        sleep_rest_ms: None,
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
    let (mut scene, part, store) = one_script_scene(ITEM, ASSET, vec![1, 2, 3]);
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

/// The save arm, against the recording's own section: a group that leaves the
/// scene takes its item with it, the item is left in the prim's inventory, and the
/// row stands. Ferroan reaches the same answer by the other route —
/// `item_left_its_prim` answers false where the store no longer holds the part —
/// and the run reads the recording's conjunct first, so a pin whose save arm
/// stopped being the arm an item left in a departing group takes goes red here
/// rather than in a comment.
///
/// The write is not compared, and the run says why rather than standing in for it:
/// P4.22 (Q274) owns the between-events store a crossing reads, object XML leaving
/// Ferroan carries no script state, and the store is written only at a stop, so
/// Ferroan's save arm has nothing to write. What it does have is the row the drain
/// must not take, and the run reads that back by payload and not by presence: two
/// entries stand before the departure, the one that comes back is the departing
/// item's own bytes, and the other is untouched. That is the precondition
/// `LoadState`'s asset match reads (`StateManager.cs` 518-522), and it is the half
/// of the pin's `row-after-unload true` a Ferroan run can witness until P4.22
/// lands.
///
/// `retained-copy-restores` is read in the same run because it is the reason the
/// arm exists: the pin's retained copy went on from the row instead of running
/// `state_entry` again. Ferroan's counterpart of a retained copy *restoring* is the
/// restart walk, whose keep set holds an item the region rezzes again and whose
/// prune drops the entry of one it does not (`crates/ferroan-region/src/
/// region_scripts.rs`), so the row a departure leaves is read only by a restart
/// that brings the item back.
#[test]
fn the_save_arm_leaves_the_row_of_a_group_that_left() {
    let (pin, sections) = recording();
    assert_eq!(
        pin, PIN10,
        "the recording is the pin this tree is built against"
    );
    let departing = section(&sections, "departing-group-save");
    assert_eq!(
        departing.fact("item-in-its-prim-at-unload"),
        "true",
        "the recording no longer witnesses the save arm: its departing item left its \
         prim, so the pin took the delete arm and this run's premise is gone"
    );
    assert_eq!(departing.fact("row-before-unload"), "false");
    assert_eq!(
        departing.fact("runstate-at-save"),
        "Sleeping",
        "the pin's row was no longer captured at the script's interrupted state"
    );
    assert_eq!(departing.fact("row-after-unload"), "true");
    assert_eq!(departing.fact("row-survives-region-stop"), "true");
    let retained = section(&sections, "retained-copy-restores");
    assert_eq!(
        retained.fact("start-reran"),
        "false",
        "the pin's retained copy now re-runs state_entry, so the departing group's \
         row no longer restores and this arm has no purpose left"
    );
    assert_eq!(
        retained.fact("runstate-after"),
        "Waiting",
        "the pin's retained copy ended inside its interrupted handler"
    );

    let departing_state = vec![7, 8, 9];
    let (mut scene, part, store) = one_script_scene(DEPARTING_ITEM, ASSET, departing_state.clone());
    store.save(vec![SavedScript {
        item: Uuid::from_u128(OTHER_ITEM),
        asset: Uuid::from_u128(OTHER_ASSET),
        state: vec![1, 2, 3],
        lifecycle: SavedLifecycle::fresh(),
        sleep_rest_ms: None,
    }]);
    assert_eq!(store.len(), 2, "the rows stand before the group leaves");

    assert!(
        scene.objects.remove_group(part),
        "the group leaves the scene, the pin's DeleteSceneObject"
    );
    assert!(
        !scene
            .objects
            .item_left_its_prim(part, Uuid::from_u128(DEPARTING_ITEM)),
        "a part the store no longer holds answers none, so the item did not leave \
         a prim the scene keeps, the pin's ItemLeftItsPrim"
    );
    drain_script_ends(&mut scene);

    assert_eq!(
        store.len(),
        2,
        "the save arm leaves the row where the pin's save would read it, and the \
         drain writes none of its own: P4.22 owns that write"
    );
    let left = store
        .take(Uuid::from_u128(DEPARTING_ITEM))
        .expect("the drain took the departing item's row");
    assert_eq!(
        left.state, departing_state,
        "the entry that came back is the departing item's own payload and not \
         another's"
    );
    assert_eq!(left.asset, Uuid::from_u128(ASSET));
    let other = store
        .take(Uuid::from_u128(OTHER_ITEM))
        .expect("the other item's row stands");
    assert_eq!(
        other.state,
        vec![1, 2, 3],
        "the drain touched a row no departure named"
    );
}
