// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The tests for [`super::load_oar_objects`].
//!
//! The object XML is the pin's own, and it comes from two recordings.
//! `fixtures/oar-owners/objects.json` carries the two
//! `SceneObjectSerializer.ToXml2Format` documents `OarOwnersOracle` wrote, which
//! the unit-shaped tests below read back on their own. The replay reads
//! `fixtures/oar-objects/load.json`, which carries the six documents
//! `OarObjectsOracle` wrote together with what the pin's `LoadObjects` returned
//! for thirteen load-option, scene-seed and archive combinations, and compares
//! every placed field, count and log line against it. Both files record the
//! revision they were written at, and
//! `the_fixture_is_the_pins_and_the_references_know_it` checks that revision is
//! still one [docs/REFERENCES.md](../../../../../docs/REFERENCES.md) names. The
//! decisions each test asserts are the ones `ArchiveReadRequest.cs` 678-810
//! makes at that revision, read line by line; the counts the replay compares are
//! the pin's own too — `loaded`, the length of the list `LoadObjects` appended
//! to, and the `mergeskip` and `ignoredObjects` figures read out of the
//! `[ARCHIVER]` lines the run wrote.

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;

use ferroan_diag::{OAR_OBJECT_XML_BYTES, OAR_OBJECTS};
use serde_json::Value;
use uuid::Uuid;

use super::*;
use crate::oar_owners::{OwnerLookups, OwnerOptions, OwnerResolver};
use crate::settings::SpawnPoint;

/// Every account and every group exists, so the owner rewrite keeps every id
/// and these tests see the placement decisions alone.
struct Known;

impl OwnerLookups for Known {
    fn user_exists(&mut self, _id: Uuid) -> impl Future<Output = bool> + Send {
        let exists = true;
        async move { exists }
    }
    fn group_exists(&mut self, _id: Uuid) -> impl Future<Output = bool> + Send {
        let exists = true;
        async move { exists }
    }
    fn alias_user(&mut self, _alias: Uuid) -> impl Future<Output = Option<Uuid>> + Send {
        let user: Option<Uuid> = None;
        async move { user }
    }
    fn add_creator_user(&mut self, _id: Uuid, _creator_data: &str) {}
}

fn resolver() -> OwnerResolver<Known> {
    OwnerResolver::new(Known, OwnerOptions::new(None, Uuid::nil()))
}

fn region() -> SimulatorRegion {
    SimulatorRegion {
        id: Uuid::nil(),
        loc_x: 0,
        loc_y: 0,
    }
}

fn control_xml() -> &'static [u8] {
    b"<archive major_version=\"0\" minor_version=\"8\">\n\
      <id>11111111-1111-1111-1111-111111111111</id>\n\
      <size_in_meters>256,256</size_in_meters></archive>"
}

fn header(path: &str, size: i32) -> Vec<u8> {
    let mut head = vec![0u8; 512];
    head[..path.len()].copy_from_slice(path.as_bytes());
    head[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
    head[156] = b'0';
    head
}

fn member(path: &str, data: &[u8]) -> Vec<u8> {
    let mut bytes = header(path, i32::try_from(data.len()).unwrap());
    bytes.extend(data);
    if !data.len().is_multiple_of(512) {
        bytes.extend(vec![0u8; 512 - (data.len() % 512)]);
    }
    bytes
}

/// One uncompressed tar: the control file, then the members.
fn archive(members: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = member("archive.xml", control_xml());
    for (name, data) in members {
        bytes.extend(member(name, data));
    }
    bytes.extend(vec![0u8; 1024]);
    bytes
}

fn objects() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/oar-owners/objects.json");
    let document: Value = serde_json::from_slice(&std::fs::read(root).unwrap()).unwrap();
    document["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|object| object.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_fixture_is_the_pins_and_the_references_know_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/oar-owners/objects.json");
    let document: Value = serde_json::from_slice(&std::fs::read(root).unwrap()).unwrap();
    let revision = document["revision"].as_str().unwrap();
    let references = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/REFERENCES.md"),
    )
    .unwrap();
    assert!(
        references.contains(&format!("`{revision}`")),
        "the object fixture was written at {revision}, which REFERENCES.md does not name"
    );
}

fn scene_state(telehub: Uuid, roots: &[Uuid], spawns: usize) -> HashMap<Uuid, SceneObjects> {
    let mut map = HashMap::new();
    map.insert(
        region().id,
        SceneObjects {
            telehub,
            spawn_points: vec![
                SpawnPoint {
                    yaw: 1.0,
                    pitch: 2.0,
                    distance: 3.0,
                };
                spawns
            ],
            roots: roots.to_vec(),
        },
    );
    map
}

fn placed(load: &ObjectLoad) -> Vec<&OarObject> {
    load.events
        .iter()
        .filter_map(|event| match event {
            ObjectEvent::Place(object) => Some(object),
            _ => None,
        })
        .collect()
}

/// The two documents the pin serialized, read back on their own so a test can
/// compare the reset against the ids the archive carried.
fn pin_groups() -> Vec<crate::objects::ObjectGroup> {
    objects()
        .iter()
        .map(|text| crate::from_xml2(text).expect("the pin's own XML reads"))
        .collect()
}

#[tokio::test]
async fn the_pins_objects_place_with_new_ids_that_keep_each_objects_links() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let mut live = scene_state(Uuid::nil(), &[], 0);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;

    assert!(load.report.error.is_none(), "{:?}", load.report.error);
    assert_eq!(load.loaded, 2);
    assert_eq!(load.mergeskip, 0);
    assert_eq!(load.ignored, 0);
    assert!(load.unreadable.is_none());
    // `DeleteAllSceneObjects` runs before the first object on a non-merge load.
    assert!(matches!(load.events.first(), Some(ObjectEvent::Clear)));

    let before = pin_groups();
    let after = placed(&load);
    assert_eq!(after.len(), 2);
    for (index, object) in after.iter().enumerate() {
        let old = &before[index];
        let new = &object.group;
        assert_eq!(new.parts.len(), old.parts.len(), "member {index}");
        for (part, fresh) in old.parts.iter().zip(&new.parts) {
            // `ResetIDs`: a new uuid, the link number kept, the local id gone.
            assert_ne!(fresh.uuid, part.uuid, "member {index}: a new part uuid");
            assert_eq!(fresh.uuid.get_version_num(), 4, "member {index}");
            assert_eq!(fresh.link_num, part.link_num, "member {index}: link nums");
            assert_eq!(fresh.local_id, 0, "member {index}: no local id");
            assert_eq!(
                fresh.items.len(),
                part.items.len(),
                "member {index}: the task inventory is kept"
            );
            for (item, item_id) in part.items.iter().zip(&fresh.items) {
                assert_ne!(
                    item_id.item_id, item.item_id,
                    "member {index}: a new item id"
                );
                assert_eq!(
                    item_id.item_id.get_version_num(),
                    4,
                    "member {index}: a random item id"
                );
                // `TaskInventoryItem.ResetIDs`: both parents are the part's new
                // uuid, so a link and a script item stay inside one object.
                assert_eq!(item_id.parent_part_id, fresh.uuid, "member {index}");
                assert_eq!(item_id.parent_id, fresh.uuid, "member {index}");
                assert_ne!(item_id.parent_part_id, item.parent_part_id);
                // Everything the reset does not touch survives.
                assert_eq!(item_id.asset_id, item.asset_id, "member {index}");
                assert_eq!(item_id.name, item.name, "member {index}");
                assert_eq!(item_id.inv_type, item.inv_type, "member {index}");
            }
        }
        assert_ne!(new.parts[0].uuid, object.archived_root);
        assert_eq!(object.archived_root, old.parts[0].uuid);
    }
    // Every new id in the load is distinct from every other.
    let mut seen: Vec<Uuid> = Vec::new();
    for object in &after {
        for part in &object.group.parts {
            assert!(!seen.contains(&part.uuid), "a repeated part uuid");
            seen.push(part.uuid);
            for item in &part.items {
                assert!(!seen.contains(&item.item_id), "a repeated item id");
                seen.push(item.item_id);
            }
        }
    }
    // The scene holds the two new roots.
    assert_eq!(live[&root.id].roots.len(), 2);
    assert!(live[&root.id].roots.iter().all(|root| {
        after
            .iter()
            .any(|object| object.group.parts[0].uuid == *root)
    }));
}

/// A part this load places whose inventory holds items must not keep the serial
/// the archive carried, because 0 is the pin's empty-inventory sentinel:
/// `RequestInventoryFile` (`SceneObjectPartInventory.cs` 1529-1533) sends an
/// empty task inventory and returns while `m_inventorySerial == 0`, before it
/// looks at the items. A placed part that keeps it therefore answers the viewer,
/// and a later save — the object writer reads the same field at `xml.rs` 387-390 —
/// as a part with no inventory at all.
///
/// The linkset is the document that shows both halves of the rule: its root holds
/// a script and a notecard, its third part a script, and its middle part nothing.
/// Every number below is the pin's, and the fixture carries both ends of the
/// relation. `archived` is what `FromXml2Format` left on each part before the
/// load — the document's own `InventorySerial` plus the parse's two increments,
/// the `Items` setter (`SceneObjectPartInventory.cs` 86-98, reached from
/// `SceneObjectPart.TaskInventory` at 653-663) and `ResetObjectID` (206-227),
/// which the `UUID` element's setter calls at 686. `expected.placed` is what
/// `LoadObjects` left on each one after, and the reset takes the serial up twice
/// more on a part that holds items: the uuid assignment inside
/// `SceneObjectPart.ResetIDs` (3242-3249) runs the same property setter, whose
/// `ResetObjectID` increments at 225, and `ResetInventoryIDs` increments again at
/// 201. Every one of those four increments sits behind a count-zero return, at
/// 215-219 and 171-175, which is why the middle part's archived and placed
/// serials are the same number the document carried.
#[tokio::test]
async fn a_placed_part_steps_its_inventory_serial_and_a_part_with_no_items_keeps_its() {
    let fixture = load_fixture();
    let linkset = fixture
        .objects
        .get("linkset")
        .expect("the oracle records the linkset document");
    let archived = fixture
        .archived
        .get("linkset")
        .expect("the oracle records what the pin read out of the linkset");
    let plain = fixture
        .cases
        .iter()
        .find(|case| case.input.name == "plain")
        .expect("the fixture records the plain case");
    let recorded = plain
        .expected
        .placed
        .iter()
        .find(|object| object.name == "linkset")
        .expect("the plain case places the linkset");

    // One member under the plain case's own options, so the placement is the one
    // the pin recorded and the serial is the only thing this test turns on.
    let bytes = archive(&[("objects/0.xml".to_string(), linkset.clone().into_bytes())]);
    let root = region();
    let mut live = scene_state(Uuid::nil(), &[], 0);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &case_options(&fixture, &plain.input),
    )
    .await;

    assert!(load.report.error.is_none(), "{:?}", load.report.error);
    let group = &placed(&load)[0].group;
    assert_eq!(group.parts.len(), 3, "the linkset is three parts");
    assert_eq!(group.parts.len(), archived.parts.len(), "the archived view");
    assert_eq!(group.parts.len(), recorded.parts.len(), "the recording");

    let mut stepped = 0;
    let mut kept = 0;
    for index in 0..group.parts.len() {
        let part = &group.parts[index];
        let before = &archived.parts[index];
        let after = &recorded.parts[index];
        let at = format!("linkset part {index}");
        // The order both readers produce from one document, which
        // `both_readers_agree_on_the_order_of_every_part_and_item` witnesses over
        // every document; the names say the same thing here for a reader of this
        // test alone.
        assert_eq!(part.name, before.name, "{at}: the archived name");
        assert_eq!(part.name, after.name, "{at}: the name the pin placed");
        let want = if after.items.is_empty() {
            before.inventory_serial
        } else {
            before.inventory_serial.wrapping_add(1).wrapping_add(1)
        };
        assert_eq!(
            part.inventory_serial,
            Some(after.inventory_serial),
            "{at}: the serial the pin's placed part carries"
        );
        assert_eq!(
            part.inventory_serial,
            Some(want),
            "{at}: two increments for a part that holds items, none for one that holds none"
        );
        // What the viewer is told, which is the harm the step prevents. The object
        // block sends the placed serial and nothing else.
        let wire = crate::object_properties::inventory_serial(part);
        assert_eq!(
            u32::try_from(wire).ok(),
            part.inventory_serial,
            "{at}: the object block sends the placed serial"
        );
        if after.items.is_empty() {
            kept += 1;
            assert_eq!(
                wire, 0,
                "{at}: a part with no items keeps the serial 0 the sentinel is"
            );
        } else {
            stepped += 1;
            assert_ne!(
                wire, 0,
                "{at}: a part that holds items must not answer as an empty inventory"
            );
        }
    }
    assert_eq!(
        (stepped, kept),
        (2, 1),
        "the linkset's root and third part hold items and its middle part holds none"
    );
}

/// The two halves of the increments no recording can show, because every document
/// the oracle writes carries serial 0 and none of them starts near the maximum:
/// the wrap, and the part with no items keeping the serial it arrived with. Both
/// are the pin's — `m_inventorySerial++` is an unchecked `uint` increment at both
/// of its two sites in a reset, `SceneObjectPartInventory.cs` 225 and 201, and
/// both sit behind a count-zero return, at 215-219 and 171-175 — and both are on
/// the function the load calls, so they are tested on it directly. The increments
/// wrap the way the link path's own inventory reset wraps (Q71).
#[test]
fn the_serial_increments_wrap_at_the_maximum_and_an_empty_part_keeps_its_own() {
    let fixture = load_fixture();
    let text = fixture
        .objects
        .get("linkset")
        .expect("the oracle records the linkset document");
    let mut group = crate::from_xml2(text).expect("the pin's own XML reads");
    let occupied = group
        .parts
        .iter()
        .position(|part| !part.items.is_empty())
        .expect("the linkset has a part that holds items");
    let empty = group
        .parts
        .iter()
        .position(|part| part.items.is_empty())
        .expect("the linkset has a part that holds none");
    group.parts[occupied].inventory_serial = Some(u32::MAX);
    group.parts[empty].inventory_serial = Some(7);

    reset_group_ids(&mut group);

    assert_eq!(
        group.parts[occupied].inventory_serial,
        Some(1),
        "two increments from the maximum wrap to 1 instead of panicking or saturating"
    );
    assert_eq!(
        group.parts[empty].inventory_serial,
        Some(7),
        "a part with no items keeps the serial it arrived with"
    );
    for (index, part) in group.parts.iter().enumerate() {
        if index == occupied || index == empty {
            continue;
        }
        assert_eq!(
            part.inventory_serial,
            Some(
                fixture.archived["linkset"].parts[index]
                    .inventory_serial
                    .wrapping_add(1)
                    .wrapping_add(1)
            ),
            "the part the recording covers still takes the parsed value up twice"
        );
    }
}

#[tokio::test]
async fn a_non_merge_load_clears_and_a_merge_load_deletes_nothing() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let replace = |merge: bool| ObjectOptions {
        merge,
        ..ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0])
    };

    let mut live = scene_state(Uuid::nil(), &[], 0);
    let plain = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &replace(false),
    )
    .await;
    assert_eq!(
        plain
            .events
            .iter()
            .filter(|e| matches!(e, ObjectEvent::Clear))
            .count(),
        1
    );

    let mut live = scene_state(Uuid::nil(), &[], 0);
    let merge = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &replace(true),
    )
    .await;
    assert!(
        !merge
            .events
            .iter()
            .any(|event| matches!(event, ObjectEvent::Clear))
    );
    assert_eq!(merge.loaded, 2);
}

#[tokio::test]
async fn no_objects_places_nothing_but_still_clears() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let mut live = scene_state(Uuid::nil(), &[Uuid::from_bytes([7; 16])], 0);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions {
            no_objects: true,
            ..ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0])
        },
    )
    .await;
    assert!(load.report.error.is_none());
    assert_eq!(load.loaded, 0);
    assert!(placed(&load).is_empty());
    // The scene context exists whatever the members are, so the clear runs.
    assert!(matches!(load.events.first(), Some(ObjectEvent::Clear)));
}

#[tokio::test]
async fn an_object_outside_the_bounding_cube_is_ignored_and_the_load_goes_on() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let mut live = scene_state(Uuid::nil(), &[], 0);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions::new([256, 256])
            .with_bounding_origin([0.0, 0.0, 0.0])
            .with_bounding_size([64.0, 64.0, f32::MAX]),
    )
    .await;
    assert!(load.report.error.is_none());
    assert_eq!(load.loaded, 0, "both objects fall outside a 64 m cube");
    assert_eq!(load.ignored, 2);
    assert!(placed(&load).is_empty());
}

/// `with_bounding_size` is `ArchiveReadRequest.cs` 262-281 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, read at that pin: a side that is
/// not positive (266, 271) or is larger than the box the constructor built at 250
/// becomes that box's side, on X and Y only; `m_boundingBox` takes the option when
/// what is left differs from it (276-280); and the clip's own line is 281. No
/// recorded case trips it — the oracle's two bounding cubes are 256 and 128 against
/// a 256 m region, and its `bounding-size` reaches the pin through the options
/// dictionary at `Program.cs` 724 — so the branch is witnessed here against the
/// pin's source, and `docs/found/Q219a.md` records the gap.
#[test]
fn a_bounding_side_the_region_cannot_hold_is_clipped_on_x_and_y_only() {
    // X over the region's side and Y not positive: both become the region's, and
    // Z is not one of the two axes the pin adjusts.
    let clipped = ObjectOptions::new([256, 256]).with_bounding_size([512.0, 0.0, 51_100.0]);
    assert_eq!(clipped.bounding_size, [256.0, 256.0, 51_100.0]);
    assert!(
        clipped.bounding_box,
        "what is left differs from the box the constructor built at 250"
    );
    // A negative side is clipped the same way, and Z keeps `float.MaxValue`.
    let negative = ObjectOptions::new([256, 256]).with_bounding_size([-4.0, -9.0, f32::MAX]);
    assert_eq!(negative.bounding_size, [256.0, 256.0, f32::MAX]);
    // NaN is neither not-positive nor larger, so both of the pin's comparisons are
    // false for it and it stays; the oversized neighbour on Y still clips.
    let nan = ObjectOptions::new([256, 256]).with_bounding_size([f32::NAN, 512.0, f32::NAN]);
    assert!(nan.bounding_size[0].is_nan(), "NaN is neither bound");
    assert_eq!(nan.bounding_size[1], 256.0);
    // Inside the region on both clipped axes: kept as given, and still different
    // from the constructor's box, so the option raises the flag.
    let inside = ObjectOptions::new([256, 256]).with_bounding_size([64.0, 64.0, f32::MAX]);
    assert_eq!(inside.bounding_size, [64.0, 64.0, f32::MAX]);
    assert!(inside.bounding_box, "64 differs from the 256 built at 250");
    // Exactly the box the constructor built: nothing differs, so 276 leaves the
    // flag as it was. 50 100 is 50 000 − (−100), the constructor's own Z.
    let same = ObjectOptions::new([256, 256]).with_bounding_size([256.0, 256.0, 50_100.0]);
    assert_eq!(same.bounding_size, [256.0, 256.0, 50_100.0]);
    assert!(
        !same.bounding_box,
        "the option is the box the constructor built"
    );
}

/// The clip decides placements, so it is witnessed through the load as well: an
/// unclipped Y of 0 puts `bounding_extent[1]` at the origin, and `LoadObjects`'
/// own test at 736-740 then skips every object at or past it, which is what
/// `an_object_outside_the_bounding_cube_is_ignored_and_the_load_goes_on` measures
/// with a 64 m cube. Both fixture documents sit at Y ≥ 0 and inside the region's
/// 256, so the clipped cube holds them and the unclipped one holds neither.
#[tokio::test]
async fn a_clipped_bounding_cube_places_the_objects_an_unclipped_one_would_skip() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let mut live = scene_state(Uuid::nil(), &[], 0);
    let options = ObjectOptions::new([256, 256])
        .with_bounding_origin([0.0, 0.0, 0.0])
        .with_bounding_size([512.0, 0.0, 51_100.0]);
    assert_eq!(options.bounding_size, [256.0, 256.0, 51_100.0]);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &options,
    )
    .await;
    assert!(load.report.error.is_none(), "{:?}", load.report.error);
    assert_eq!(load.loaded, 2, "the clipped cube holds both objects");
    assert_eq!(load.ignored, 0);
    assert_eq!(placed(&load).len(), 2);
}

/// A multi-region control file: one row and three regions, so the walk puts
/// `west` at cell (0, 0), `east` at (1, 0) and `north` at (2, 0) relative to the
/// root (`oar/control.rs` 200-224 for the rows, 314-328 for the cell each region
/// resolves to), and files a member under `regions/<dir>/` to that scene
/// (337-353). Every other test in this file loads one region, so the per-scene
/// loop at `oar/objects.rs` 433-463 — one context per scene in walk order, one
/// clear per scene, the counts summed per scene, the break at 457-461 and the
/// guard at 434-443 — needs an archive that reaches three: with three, a loop
/// that ran on past a stop, or a clear that ran once for the whole load, is
/// visible instead of merely different.
fn three_region_control() -> Vec<u8> {
    b"<archive major_version=\"1\" minor_version=\"0\">\n\
      <regions><row><region>\n\
      <id>11111111-1111-1111-1111-111111111111</id>\n\
      <dir>west</dir>\n\
      <size_in_meters>256,256</size_in_meters>\n\
      </region><region>\n\
      <id>22222222-2222-2222-2222-222222222222</id>\n\
      <dir>east</dir>\n\
      <size_in_meters>256,256</size_in_meters>\n\
      </region><region>\n\
      <id>33333333-3333-3333-3333-333333333333</id>\n\
      <dir>north</dir>\n\
      <size_in_meters>256,256</size_in_meters>\n\
      </region></row></regions></archive>\n"
        .to_vec()
}

/// The root and the three scenes the control file resolves to: `west` at (0, 0),
/// `east` at (1, 0) and `north` at (2, 0), the root itself at (0, 0).
fn three_regions() -> (SimulatorRegion, Vec<SimulatorRegion>) {
    let west = SimulatorRegion {
        id: Uuid::from_u128(0x1111),
        loc_x: 0,
        loc_y: 0,
    };
    let east = SimulatorRegion {
        id: Uuid::from_u128(0x2222),
        loc_x: 1,
        loc_y: 0,
    };
    let north = SimulatorRegion {
        id: Uuid::from_u128(0x3333),
        loc_x: 2,
        loc_y: 0,
    };
    (west, vec![west, east, north])
}

/// One uncompressed tar over that control file, its members named under
/// `regions/<dir>/` so the walk files each to its own scene.
fn three_region_archive(members: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = member("archive.xml", &three_region_control());
    for (name, data) in members {
        bytes.extend(member(name, data));
    }
    bytes.extend(vec![0u8; 1024]);
    bytes
}

/// The live state for the ids named, each of those scenes empty.
fn scene_live(seeded: &[Uuid]) -> HashMap<Uuid, SceneObjects> {
    seeded
        .iter()
        .map(|id| (*id, SceneObjects::default()))
        .collect()
}

#[tokio::test]
async fn a_multi_region_load_clears_and_counts_each_scene_in_walk_order() {
    let documents = objects();
    let (root, scenes) = three_regions();
    let bytes = three_region_archive(&[
        (
            "regions/west/objects/0.xml".to_string(),
            documents[0].clone().into_bytes(),
        ),
        (
            "regions/east/objects/0.xml".to_string(),
            documents[1].clone().into_bytes(),
        ),
        (
            "regions/north/objects/0.xml".to_string(),
            documents[1].clone().into_bytes(),
        ),
    ]);
    // West starts holding a root the scene no longer has. A clear that ran once
    // for the whole load instead of once per scene leaves it in the list, and a
    // placement that mirrored into the wrong scene doubles one list.
    let stale = Uuid::from_u128(0xdead);
    let mut live = scene_live(&[scenes[0].id, scenes[1].id, scenes[2].id]);
    live.get_mut(&scenes[0].id)
        .expect("west is seeded")
        .roots
        .push(stale);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &scenes,
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;
    assert!(load.report.error.is_none(), "{:?}", load.report.error);
    assert_eq!(load.loaded, 3, "one object per scene");
    // One clear per scene in the order the walk met them, each ahead of that
    // scene's own placements, and nothing else (444-452).
    assert_eq!(load.events.len(), 6, "{:?}", load.events);
    for index in 0..scenes.len() {
        let base = index * 2;
        assert!(
            matches!(load.events[base], ObjectEvent::Clear),
            "scene {index} is cleared before it places"
        );
        assert!(
            matches!(load.events[base + 1], ObjectEvent::Place(_)),
            "scene {index} places"
        );
    }
    // The scenes ran in the order the walk met them, which the documents show:
    // west carries the fixture's first document and east and north its second,
    // so a scene order that was reversed or sorted places a different document
    // first and the sequence is not the walk's.
    let before = pin_groups();
    let first = root_id(&before[0]).expect("the first document has a root");
    let second = root_id(&before[1]).expect("the second document has a root");
    let after = placed(&load);
    assert_eq!(after.len(), 3);
    assert_eq!(after[0].archived_root, first, "west ran first");
    assert_eq!(after[1].archived_root, second, "east ran second");
    assert_eq!(after[2].archived_root, second, "north ran third");
    // Each scene's own list: west's stale root is gone and each holds the one
    // object placed into it (449, 677).
    for scene in &scenes {
        assert_eq!(
            live[&scene.id].roots.len(),
            1,
            "scene {} holds its own object",
            scene.id
        );
    }
    assert!(!live[&scenes[0].id].roots.contains(&stale));
    let mut all: Vec<Uuid> = scenes
        .iter()
        .map(|scene| live[&scene.id].roots[0])
        .collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 3, "three distinct roots, one per scene");
}

#[tokio::test]
async fn an_unreadable_member_in_the_first_scene_stops_the_load_before_the_next() {
    let documents = objects();
    let (root, scenes) = three_regions();
    let bytes = three_region_archive(&[
        // A refusal and not a skip: `FromXml2Format` answers null for a document
        // holding no `SceneObjectPart` node (`SceneObjectSerializer.cs` 287-294 at
        // Pin10), which `read_xml2` ports at `xml_read.rs` 136-139 and the load
        // turns into the throw at `objects.rs` 514.
        (
            "regions/west/objects/bad.xml".to_string(),
            b"<SceneObjectGroup></SceneObjectGroup>".to_vec(),
        ),
        (
            "regions/east/objects/0.xml".to_string(),
            documents[1].clone().into_bytes(),
        ),
        (
            "regions/north/objects/0.xml".to_string(),
            documents[0].clone().into_bytes(),
        ),
    ]);
    let mut live = scene_live(&[scenes[0].id, scenes[1].id, scenes[2].id]);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &scenes,
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;
    assert!(load.unreadable.is_some(), "{:?}", load.unreadable);
    assert!(load.report.error.is_some());
    assert_eq!(
        load.loaded, 0,
        "nothing is placed once a member does not parse"
    );
    // West's clear ran, then the throw returned from its scene and the break at
    // 457-461 stopped the loop. East and north get no clear and no placement,
    // which is what separates this from the four skips that cost one object.
    assert_eq!(load.events.len(), 1, "{:?}", load.events);
    assert!(matches!(load.events[0], ObjectEvent::Clear));
    for scene in &scenes[1..] {
        assert!(
            live[&scene.id].roots.is_empty(),
            "scene {} never ran",
            scene.id
        );
    }
}

#[tokio::test]
async fn a_scene_the_caller_did_not_seed_stops_the_load_and_keeps_the_first() {
    let documents = objects();
    let (root, scenes) = three_regions();
    let bytes = three_region_archive(&[
        (
            "regions/west/objects/0.xml".to_string(),
            documents[0].clone().into_bytes(),
        ),
        (
            "regions/east/objects/0.xml".to_string(),
            documents[1].clone().into_bytes(),
        ),
        (
            "regions/north/objects/0.xml".to_string(),
            documents[0].clone().into_bytes(),
        ),
    ]);
    // The walk resolves east's member to east and north's to north, because the
    // control file puts those regions at the cells east and north occupy, but the
    // caller seeded west and north only. C# cannot represent that state
    // (435-437), so the guard is this side's own and its text is not the pin's.
    let mut live = scene_live(&[scenes[0].id, scenes[2].id]);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &scenes,
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;
    let error = load.report.error.clone().unwrap_or_default();
    assert!(
        error.contains("the load has no live objects for scene"),
        "{error}"
    );
    assert!(
        error.contains(&scenes[1].id.to_string()),
        "{error} names the scene the caller did not seed"
    );
    assert_eq!(load.loaded, 1, "west's object is placed before the guard");
    assert_eq!(load.events.len(), 2, "{:?}", load.events);
    // The guard returns rather than continuing, and north is after east in the
    // walk, so a loop that ran on would clear and place into north too.
    assert!(
        live[&scenes[2].id].roots.is_empty(),
        "north never ran: the guard stops the load"
    );
    assert_eq!(live.len(), 2, "east is not created by the load");
}

#[tokio::test]
async fn a_displacement_past_the_region_is_ignored() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let mut live = scene_state(Uuid::nil(), &[], 0);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions {
            displacement: [300.0, 0.0, 0.0],
            ..ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0])
        },
    )
    .await;
    assert_eq!(load.loaded, 0);
    assert_eq!(load.ignored, 2);
}

#[tokio::test]
async fn a_merge_collision_skips_and_a_replace_deletes_first() {
    let documents = objects();
    let first_root = crate::from_xml2(&documents[0]).unwrap().parts[0].uuid;
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let merge = |replace_objects: bool| ObjectOptions {
        merge: true,
        merge_replace_objects: replace_objects,
        ..ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0])
    };

    let mut live = scene_state(Uuid::nil(), &[first_root], 0);
    let skip = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &merge(false),
    )
    .await;
    assert_eq!(skip.mergeskip, 1);
    assert_eq!(skip.loaded, 1);
    assert!(
        !skip
            .events
            .iter()
            .any(|event| matches!(event, ObjectEvent::Delete { .. }))
    );

    let mut live = scene_state(Uuid::nil(), &[first_root], 0);
    let replace = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &merge(true),
    )
    .await;
    assert_eq!(replace.mergeskip, 1);
    assert_eq!(replace.loaded, 2);
    let deletes: Vec<Uuid> = replace
        .events
        .iter()
        .filter_map(|event| match event {
            ObjectEvent::Delete { root } => Some(*root),
            _ => None,
        })
        .collect();
    assert_eq!(deletes, vec![first_root]);
    // The delete comes before the placement that replaced it.
    let events = &replace.events;
    let delete_at = events
        .iter()
        .position(|event| matches!(event, ObjectEvent::Delete { .. }))
        .unwrap();
    let place_at = events
        .iter()
        .position(|event| matches!(event, ObjectEvent::Place(_)))
        .unwrap();
    assert!(delete_at < place_at);
}

#[tokio::test]
async fn the_telehub_object_takes_the_new_id_and_saves_once() {
    let documents = objects();
    let first_root = crate::from_xml2(&documents[0]).unwrap().parts[0].uuid;
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let mut live = scene_state(first_root, &[], 1);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;
    let saves: Vec<Uuid> = load
        .events
        .iter()
        .filter_map(|event| match event {
            ObjectEvent::SaveSettings { telehub } => Some(*telehub),
            _ => None,
        })
        .collect();
    assert_eq!(saves.len(), 1, "one Save for one match (775)");
    let first = placed(&load)[0];
    assert_eq!(saves[0], first.group.parts[0].uuid);
    assert_eq!(live[&root.id].telehub, saves[0]);
    assert_eq!(load.telehub_missing, None);
    // The match is the first object, so its save precedes its placement.
    let events = &load.events;
    let save_at = events
        .iter()
        .position(|event| matches!(event, ObjectEvent::SaveSettings { .. }))
        .unwrap();
    let place_at = events
        .iter()
        .position(|event| matches!(event, ObjectEvent::Place(_)))
        .unwrap();
    assert!(save_at < place_at);
    let _ = first.archived_root;
}

#[tokio::test]
async fn a_live_telehub_no_object_matched_is_zeroed_and_its_spawns_cleared() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let missing = Uuid::from_bytes([9; 16]);
    let mut live = scene_state(missing, &[], 2);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;
    assert_eq!(load.telehub_missing, Some(missing));
    assert_eq!(live[&root.id].telehub, Uuid::nil());
    assert!(live[&root.id].spawn_points.is_empty());
    // Zeroing is not a save (807-808).
    assert!(
        !load
            .events
            .iter()
            .any(|event| matches!(event, ObjectEvent::SaveSettings { .. }))
    );
}

#[tokio::test]
async fn an_unreadable_member_ends_the_load_and_keeps_what_was_placed() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let mut members: Vec<(String, Vec<u8>)> =
        vec![("objects/0.xml".to_string(), owned[0].1.clone())];
    // The same refusal and not a skip: a document with no `SceneObjectPart` node,
    // which the pin answers null (`SceneObjectSerializer.cs` 287-294) and the load
    // turns into the throw (`objects.rs` 514).
    members.push((
        "objects/bad.xml".to_string(),
        b"<SceneObjectGroup></SceneObjectGroup>".to_vec(),
    ));
    members.push(("objects/2.xml".to_string(), owned[1].1.clone()));
    let bytes = archive(&members);
    let mut live = scene_state(Uuid::nil(), &[], 0);
    let load = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;
    assert!(load.unreadable.is_some(), "{:?}", load.unreadable);
    assert!(load.report.error.is_some());
    assert_eq!(load.loaded, 1, "the object before the bad one stays placed");
    assert_eq!(placed(&load).len(), 1);
    assert_eq!(live[&root.id].roots.len(), 1);
}

#[tokio::test]
async fn the_member_count_bound_refuses_before_any_object_is_parsed() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let mut live = scene_state(Uuid::nil(), &[], 0);
    let before = limit_hits(OAR_OBJECTS);
    let walk = super::Walk {
        root: &root,
        scenes: &[root],
        bytes: &bytes,
        source: OarSource::TarNoSeek,
        objects_max: 1,
        bytes_max: MAX_OAR_OBJECT_XML_BYTES,
    };
    let load = load_within(
        &mut resolver(),
        &walk,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;
    assert_eq!(
        load.report.error.as_deref(),
        Some("oar limit oar.objects"),
        "{:?}",
        load.report.error
    );
    assert!(load.events.is_empty());
    assert_eq!(limit_hits(OAR_OBJECTS), before + 1);
}

#[tokio::test]
async fn the_member_byte_bound_refuses_before_any_object_is_parsed() {
    let documents = objects();
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let mut live = scene_state(Uuid::nil(), &[], 0);
    let before = limit_hits(OAR_OBJECT_XML_BYTES);
    let walk = super::Walk {
        root: &root,
        scenes: &[root],
        bytes: &bytes,
        source: OarSource::TarNoSeek,
        objects_max: MAX_OAR_OBJECTS,
        bytes_max: 8,
    };
    let load = load_within(
        &mut resolver(),
        &walk,
        &mut live,
        &ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]),
    )
    .await;
    assert_eq!(
        load.report.error.as_deref(),
        Some("oar limit oar.object-xml-bytes")
    );
    assert!(load.events.is_empty());
    assert_eq!(limit_hits(OAR_OBJECT_XML_BYTES), before + 1);
}

#[tokio::test]
async fn a_clear_empties_the_held_roots_and_a_replace_drops_the_collided_one() {
    let documents = objects();
    let first_root = crate::from_xml2(&documents[0]).unwrap().parts[0].uuid;
    let owned: Vec<(String, Vec<u8>)> = documents
        .iter()
        .enumerate()
        .map(|(index, text)| (format!("objects/{index}.xml"), text.clone().into_bytes()))
        .collect();
    let root = region();
    let bytes = archive(&owned);
    let plain = ObjectOptions::new([256, 256]).with_bounding_origin([0.0, 0.0, 0.0]);

    // A non-merge load deletes every live group first (556), so the list the
    // next load's collision test reads is the placements alone.
    let stale = Uuid::from_bytes([3; 16]);
    let mut live = scene_state(Uuid::nil(), &[stale, first_root], 0);
    let clear = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &plain,
    )
    .await;
    assert_eq!(clear.loaded, 2);
    assert!(!live[&root.id].roots.contains(&stale));
    assert!(!live[&root.id].roots.contains(&first_root));
    assert_eq!(live[&root.id].roots.len(), 2);

    // A merge replace deletes the colliding object (701), and the list loses it
    // with the rest of the deleted roots.
    let mut live = scene_state(Uuid::nil(), &[first_root], 0);
    let replace = load_oar_objects(
        &mut resolver(),
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &ObjectOptions {
            merge: true,
            merge_replace_objects: true,
            ..plain
        },
    )
    .await;
    assert_eq!(replace.mergeskip, 1);
    assert_eq!(replace.loaded, 2);
    assert!(!live[&root.id].roots.contains(&first_root));
    assert_eq!(live[&root.id].roots.len(), 2);
}

fn limit_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// The pin's own LoadObjects, recorded by tools/oar-objects-oracle
// ---------------------------------------------------------------------------

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

/// What `tools/oar-objects-oracle` recorded from the pin's `LoadObjects` at the
/// revision the file names.
///
/// The uuids `ResetIDs` regenerates are not in it and cannot be: every run draws
/// new ones, so no two recordings agree. What the fixture carries instead is the
/// pin's observable state with those ids replaced by the two relations this
/// module's fold stands on — [`OarObject::archived_root`] for a root, and an
/// item's `OldItemID`, which `TaskInventoryItem.ResetIDs` (163-170) keeps — and by
/// the order both readers produce from the same document, which
/// `both_readers_agree_on_the_order_of_every_part_and_item` witnesses.
const LOAD_FIXTURE: &str = include_str!("../../../../../fixtures/oar-objects/load.json");

/// A position the two sides agree on to within a millimetre, and a quaternion
/// component to within 1e-5. Both are far below any placement difference this row
/// decides on, and far above the last-bit differences two faithful f32
/// formulations of the same product can leave. Whether the rotation itself is the
/// pinned library's own is witnessed separately, exactly, by
/// `the_rotation_is_the_pins_own_axis_angle_quaternion`.
const POSITION_TOLERANCE: f32 = 1e-3;
const ROTATION_TOLERANCE: f32 = 1e-5;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoadFixture {
    revision: String,
    // The fixture also carries `scope`, the grid the user account service was asked
    // in. The oracle's own proxy refuses a call in any other scope, so it is
    // provenance for a reader and this side never reads it.
    estate_owner: String,
    users: Vec<String>,
    groups: Vec<String>,
    region_size: u32,
    unreadable: String,
    unreadable_xml: String,
    objects: BTreeMap<String, String>,
    archived: BTreeMap<String, Archived>,
    cases: Vec<CaseRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Archived {
    parts: Vec<ArchivedPart>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArchivedPart {
    uuid: String,
    name: String,
    link_num: i32,
    /// The serial the pin's own `FromXml2Format` left on the part: the document's
    /// `InventorySerial` element plus the two steps that parse takes, the `Items`
    /// setter (`SceneObjectPartInventory.cs` 86-98) and `ResetObjectID` (206-227),
    /// either of which returns before it steps on a part with no items.
    inventory_serial: u32,
    group_position: [f32; 3],
    rotation: [f32; 4],
    items: Vec<ArchivedItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArchivedItem {
    item_id: String,
    name: String,
    inv_type: i32,
}

#[derive(Deserialize)]
struct CaseRow {
    input: CaseInput,
    expected: CaseExpected,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaseInput {
    name: String,
    members: Vec<String>,
    merge: bool,
    merge_replace_objects: bool,
    rotation: f32,
    displacement: [f32; 3],
    bounding_origin: Option<[f32; 3]>,
    bounding_size: Option<[f32; 3]>,
    telehub: Option<String>,
    telehub_object: Option<String>,
    spawn_points: Vec<SpawnPointIn>,
    seed_live: Vec<String>,
    lookup_aliases: bool,
    no_default_user: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpawnPointIn {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaseExpected {
    abort_type: Option<String>,
    abort_message: Option<String>,
    rotation_quaternion: Option<[f32; 4]>,
    loaded: usize,
    /// `None` when the pin logged no such line. `ignoredObjects` is a subtraction
    /// the pin computes in `int` and logs only when it is positive, so a
    /// merge-replace load leaves it unwritten rather than zero.
    mergeskip: Option<usize>,
    ignored: Option<usize>,
    logs: Vec<String>,
    calls: Vec<String>,
    telehub: TelehubExpected,
    entity_count: usize,
    seed_survivors: Vec<String>,
    placed: Vec<PlacedObject>,
    /// The same members driven through the pin's own `DearchiveRegion`, the
    /// caller the console uses. `None` on the eleven cases that place every
    /// member: the abort is what this row has to witness, and the rest of
    /// `DearchiveRegion` is Q384's driver.
    dearchive: Option<DearchiveExpected>,
}

/// What the pin wrote and did when `DearchiveRegion` caught the throw, recorded
/// by the oracle's own run over an archive it wrote with the pin's
/// `TarArchiveWriter`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DearchiveExpected {
    control_file: String,
    entries: Vec<String>,
    /// Every `[ARCHIVER]` line the run wrote, in order.
    logs: Vec<String>,
    /// The catch's own line, verbatim, `ArchiveReadRequest.cs` 572. The wrapper
    /// prefix is part of this recorded text and not composed here, so the
    /// assertion below compares Ferroan against the pin and not against a
    /// literal copied out of production.
    catch_log: Option<String>,
    /// What the catch appended to `m_errorMessage` (573).
    error_message: String,
    oar_file_loaded: Vec<OarFileLoadedFired>,
    calls: Vec<String>,
    /// What the scene holds afterwards: the member placed before the throw.
    entities_after: usize,
    /// The tail's `Loaded` line, which an abort must not write.
    tail_ran: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OarFileLoadedFired {
    scenes: usize,
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TelehubExpected {
    is_zero_after: bool,
    is_a_placed_root: bool,
    saves: usize,
    spawn_points_after: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlacedObject {
    /// The root part's name, which survives the reset and is what the placed
    /// objects are matched on. The root's own uuid is not recorded: it is one
    /// `ResetIDs` drew at random.
    name: String,
    parts: Vec<PlacedPart>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlacedPart {
    name: String,
    link_num: i32,
    /// The serial the placed part carries, which is the archived value plus the one
    /// `ResetInventoryIDs` steps at 201 for a part that holds items and plus
    /// nothing for one that holds none (171-175). The viewer reads this one:
    /// `RequestInventoryFile` (1529-1533) answers serial 0 with an empty task
    /// inventory and returns before it looks at the items.
    inventory_serial: u32,
    group_position: [f32; 3],
    offset_position: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    local_id_is_non_zero: bool,
    owner_id: String,
    creator_id: String,
    last_owner_id: String,
    group_id: String,
    items: Vec<PlacedItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlacedItem {
    /// The id the document carried, which `TaskInventoryItem.ResetIDs` keeps in
    /// `OldItemID`. The item's own new id is not recorded for the same reason.
    old_item_id: String,
    name: String,
    inv_type: i32,
    asset_id: String,
    parent_is_part_root: bool,
}

/// The grid the fixture's own service rows describe, so the owner rewrite in these
/// cases runs against the same accounts and groups the pin's oracle asked. The
/// strangers the objects are owned by are deliberately absent from `users`, which
/// is what makes `unknown-owner` a case.
struct FixtureGrid {
    users: HashSet<Uuid>,
    groups: HashSet<Uuid>,
    calls: Vec<String>,
}

impl FixtureGrid {
    fn new(fixture: &LoadFixture) -> Self {
        let parse = |id: &str| Uuid::parse_str(id).expect("the fixture's ids are uuids");
        Self {
            users: fixture
                .users
                .iter()
                .map(String::as_str)
                .map(parse)
                .collect(),
            groups: fixture
                .groups
                .iter()
                .map(String::as_str)
                .map(parse)
                .collect(),
            calls: Vec::new(),
        }
    }
}

impl OwnerLookups for FixtureGrid {
    fn user_exists(&mut self, id: Uuid) -> impl Future<Output = bool> + Send {
        self.calls.push(format!("GetUserAccount {id}"));
        let exists = self.users.contains(&id);
        async move { exists }
    }
    fn group_exists(&mut self, id: Uuid) -> impl Future<Output = bool> + Send {
        self.calls.push(format!("GetGroupRecord {id}"));
        let exists = self.groups.contains(&id);
        async move { exists }
    }
    fn alias_user(&mut self, alias: Uuid) -> impl Future<Output = Option<Uuid>> + Send {
        self.calls.push(format!("GetUserForAlias {alias}"));
        let user: Option<Uuid> = None;
        async move { user }
    }
    fn add_creator_user(&mut self, id: Uuid, creator_data: &str) {
        self.calls
            .push(format!("AddCreatorUser {id} {creator_data}"));
    }
}

fn load_fixture() -> LoadFixture {
    serde_json::from_str(LOAD_FIXTURE).expect("the recorded fixture reads")
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{text} is not a uuid: {error}"))
}

/// The archive one case loads: the control file, then each member the case names,
/// in order, under the `objects/` prefix the walk keeps.
fn case_archive(fixture: &LoadFixture, input: &CaseInput) -> Vec<u8> {
    let members: Vec<(String, Vec<u8>)> = input
        .members
        .iter()
        .enumerate()
        .map(|(index, member)| {
            let text = if member == &fixture.unreadable {
                fixture.unreadable_xml.clone()
            } else {
                fixture
                    .objects
                    .get(member)
                    .unwrap_or_else(|| {
                        panic!(
                            "case {} names {member}, which the fixture has no document for",
                            input.name
                        )
                    })
                    .clone()
            };
            (format!("objects/{index}.xml"), text.into_bytes())
        })
        .collect();
    archive(&members)
}

/// The options one case drives, built the way `ArchiverModule` builds them: the
/// bounding options only when the case has one, and `--no-objects` never, because
/// that gate is `DearchiveRegion`'s at 477 and `LoadObjects` does not read it.
fn case_options(fixture: &LoadFixture, input: &CaseInput) -> ObjectOptions {
    let side = [fixture.region_size, fixture.region_size];
    let mut options = ObjectOptions::new(side);
    options.merge = input.merge;
    options.merge_replace_objects = input.merge_replace_objects;
    options.displacement = input.displacement;
    options.rotation = input.rotation;
    if let Some(origin) = input.bounding_origin {
        options = options.with_bounding_origin(origin);
    }
    if let Some(size) = input.bounding_size {
        options = options.with_bounding_size(size);
    }
    options
}

/// The live state one case seeds: the telehub the case names, its spawn points,
/// and the roots of the objects it puts in the scene graph before the load.
fn case_live(fixture: &LoadFixture, input: &CaseInput) -> HashMap<Uuid, SceneObjects> {
    let telehub = input.telehub.as_deref().map(uuid).unwrap_or_else(Uuid::nil);
    let roots = input
        .seed_live
        .iter()
        .map(|name| {
            let archived = fixture.archived.get(name).unwrap_or_else(|| {
                panic!(
                    "case {} seeds {name}, which the fixture has no view for",
                    input.name
                )
            });
            archived
                .parts
                .first()
                .expect("an archived object has a root")
                .uuid
                .as_str()
        })
        .map(uuid)
        .collect();
    let spawn_points = input
        .spawn_points
        .iter()
        .map(|point| SpawnPoint {
            yaw: point.yaw,
            pitch: point.pitch,
            distance: point.distance,
        })
        .collect();
    let mut live = HashMap::new();
    live.insert(
        region().id,
        SceneObjects {
            telehub,
            spawn_points,
            roots,
        },
    );
    live
}

/// What one case's run leaves behind, so the test can compare the load's own
/// result against the scene state and the lookups it made.
struct CaseRun {
    load: ObjectLoad,
    state: SceneObjects,
    calls: Vec<String>,
}

async fn run_case(fixture: &LoadFixture, case: &CaseRow) -> CaseRun {
    let estate_owner = uuid(&fixture.estate_owner);
    let grid = FixtureGrid::new(fixture);
    let mut resolver = OwnerResolver::new(grid, OwnerOptions::new(None, estate_owner));
    let root = region();
    let bytes = case_archive(fixture, &case.input);
    let mut live = case_live(fixture, &case.input);
    let options = case_options(fixture, &case.input);
    let load = load_oar_objects(
        &mut resolver,
        &root,
        &[root],
        &bytes,
        OarSource::TarNoSeek,
        &mut live,
        &options,
    )
    .await;
    let calls = resolver.into_lookups().calls;
    let state = live
        .remove(&root.id)
        .expect("the load left the scene's state");
    CaseRun { load, state, calls }
}

fn assert_close(got: &[f32], want: &[f32], tolerance: f32, at: &str) {
    assert_eq!(got.len(), want.len(), "{at}: length");
    for axis in 0..got.len() {
        assert!(
            (got[axis] - want[axis]).abs() <= tolerance,
            "{at} component {axis}: Ferroan {} and the pin {} differ by more than {tolerance:e}",
            got[axis],
            want[axis]
        );
    }
}

/// The tail's own line, which an abort never reaches: `ArchiveReadRequest.cs` 791
/// writes it after the loop, and the two `unreadable-*` cases throw inside the
/// loop, so their null counts are the abort's doing and not a figure of zero. This
/// is the fact the recording carries for them instead, and the same substring the
/// oracle's `tailRan` reads out of the dearchive run's logs.
fn assert_no_tail_line(case: &str, logs: &[String]) {
    assert!(
        !logs.iter().any(|line| line.contains("[ARCHIVER]: Loaded ")),
        "case {case}: an aborting load logged the tail's line, so its null counts are \
         not the abort's doing: {logs:?}"
    );
}

/// One placed object against the recording, with the ids folded: the archived root
/// through [`OarObject::archived_root`], the part order through the archived view,
/// and the item's own archived id through the `OldItemID` the pin keeps.
fn compare_placed(case: &str, object: &OarObject, want: &PlacedObject, fixture: &LoadFixture) {
    let archived = fixture
        .archived
        .get(&want.name)
        .unwrap_or_else(|| panic!("case {case}: no archived view for {}", want.name));
    let archived_root = uuid(&archived.parts.first().expect("an object has a root").uuid);
    assert_eq!(
        object.archived_root, archived_root,
        "case {}: the archived root the fold keys on",
        want.name
    );
    let new_root = object
        .group
        .parts
        .first()
        .expect("a placed group has a root")
        .uuid;
    assert_ne!(
        new_root, archived_root,
        "case {}: ResetIDs gave the root a new uuid",
        want.name
    );
    assert_eq!(
        object.group.parts.len(),
        want.parts.len(),
        "case {}: part count",
        want.name
    );
    for (index, (part, recorded)) in object.group.parts.iter().zip(&want.parts).enumerate() {
        let at = format!("case {} {} part {index}", want.name, part.name);
        assert_eq!(part.name, recorded.name, "{at}: name");
        // `SceneObjectPart.ResetIDs` (3242-3249) keeps the link number and zeroes the
        // local id, which the caller's commit reallocates.
        assert_eq!(part.link_num, recorded.link_num, "{at}: link num");
        // The reset zeroes the local id and `AttachToScene` reallocates it when the
        // caller commits the group, so the pin's placed part carries one and this
        // side's does not until then.
        assert_eq!(part.local_id, 0, "{at}: local id");
        assert!(
            recorded.local_id_is_non_zero,
            "{at}: the pin's AttachToScene allocated a local id"
        );
        // `SceneObjectPart.ResetIDs` takes the inventory serial up twice on a part
        // that holds items — the uuid assignment's `ResetObjectID` increments at
        // `SceneObjectPartInventory.cs` 225 and `ResetInventoryIDs` again at 201 —
        // and not at all on one that holds none, both increments sitting behind a
        // count-zero return at 215-219 and 171-175. Both ends of the relation are
        // the pin's own: `archived` is what `FromXml2Format` left on the part
        // before the load and `recorded` what `LoadObjects` left on it after, and
        // the predicate is the pin's `m_items.Count`.
        let archived_part = &archived.parts[index];
        let stepped = if recorded.items.is_empty() {
            archived_part.inventory_serial
        } else {
            archived_part
                .inventory_serial
                .wrapping_add(1)
                .wrapping_add(1)
        };
        assert_eq!(
            part.inventory_serial,
            Some(recorded.inventory_serial),
            "{at}: inventory serial, against the value the pin's placed part carries"
        );
        assert_eq!(
            part.inventory_serial,
            Some(stepped),
            "{at}: the reset takes the serial of a part that holds items up twice \
             and leaves the serial of one that holds none"
        );
        assert_close(
            &part.group_position,
            &recorded.group_position,
            POSITION_TOLERANCE,
            &format!("{at}: group position"),
        );
        assert_close(
            &part.offset,
            &recorded.offset_position,
            POSITION_TOLERANCE,
            &format!("{at}: offset"),
        );
        assert_close(
            &part.rotation,
            &recorded.rotation,
            ROTATION_TOLERANCE,
            &format!("{at}: rotation"),
        );
        assert_close(
            &part.shape.scale,
            &recorded.scale,
            POSITION_TOLERANCE,
            &format!("{at}: scale"),
        );
        assert_eq!(part.owner_id, uuid(&recorded.owner_id), "{at}: owner");
        assert_eq!(
            part.last_owner_id,
            uuid(&recorded.last_owner_id),
            "{at}: last owner"
        );
        assert_eq!(part.group_id, uuid(&recorded.group_id), "{at}: group");
        assert_eq!(
            crate::xml::part_creator(&part.creator_id).0,
            uuid(&recorded.creator_id),
            "{at}: creator"
        );
        assert_eq!(part.items.len(), recorded.items.len(), "{at}: item count",);
        for (item_index, (item, want_item)) in part.items.iter().zip(&recorded.items).enumerate() {
            let at_item = format!("{at} item {item_index}");
            // `TaskInventoryItem.ResetIDs` (163-170) keeps the archived id in
            // OldItemID and points both parents at the part's new uuid, so the item
            // folds exactly and the link survives.
            let archived_item = &archived.parts[index].items[item_index];
            assert_eq!(
                archived_item.item_id, want_item.old_item_id,
                "{at_item}: the pin's OldItemID is the id the document carried"
            );
            assert_ne!(
                item.item_id,
                uuid(&want_item.old_item_id),
                "{at_item}: the reset gave the item a new id"
            );
            assert!(
                want_item.parent_is_part_root,
                "{at_item}: the pin pointed both parents at the part's new uuid"
            );
            assert_eq!(item.parent_part_id, part.uuid, "{at_item}: parent part");
            assert_eq!(item.parent_id, part.uuid, "{at_item}: parent");
            assert_eq!(
                item.item_id.get_version_num(),
                4,
                "{at_item}: a fresh random id"
            );
            assert_eq!(item.inv_type, want_item.inv_type, "{at_item}: type");
            assert_eq!(item.name, want_item.name, "{at_item}: name");
            assert_eq!(item.asset_id, uuid(&want_item.asset_id), "{at_item}: asset");
        }
    }

    // Every id this side drew is a fresh random one: distinct within the object, and
    // none of them an id the document carried. The pin's own draws cannot be
    // recorded at all — `ResetIDs` takes them from a random source, so two runs of
    // one input disagree and `verify` would refuse them — so what the recording
    // witnesses on its side is that every item folded back to a distinct archived id
    // and that no item was left behind, which is the property the reset has.
    let carried: Vec<Uuid> = archived
        .parts
        .iter()
        .map(|part| uuid(&part.uuid))
        .chain(
            archived
                .parts
                .iter()
                .flat_map(|part| part.items.iter().map(|item| uuid(&item.item_id))),
        )
        .collect();
    let drawn: Vec<Uuid> = std::iter::once(new_root)
        .chain(
            object
                .group
                .parts
                .iter()
                .flat_map(|part| part.items.iter().map(|item| item.item_id)),
        )
        .collect();
    let distinct: HashSet<Uuid> = drawn.iter().copied().collect();
    assert_eq!(
        distinct.len(),
        drawn.len(),
        "case {}: this side drew a repeated uuid",
        want.name
    );
    for id in &drawn {
        assert!(
            !carried.contains(id),
            "case {}: a uuid this side drew is one the document carried",
            want.name
        );
    }
    let folded: Vec<Uuid> = want
        .parts
        .iter()
        .flat_map(|part| part.items.iter().map(|item| uuid(&item.old_item_id)))
        .collect();
    let carried_items: Vec<Uuid> = archived
        .parts
        .iter()
        .flat_map(|part| part.items.iter().map(|item| uuid(&item.item_id)))
        .collect();
    let distinct_folded: HashSet<Uuid> = folded.iter().copied().collect();
    assert_eq!(
        distinct_folded.len(),
        folded.len(),
        "case {}: the pin folded two items onto one archived id",
        want.name
    );
    assert_eq!(
        folded.len(),
        carried_items.len(),
        "case {}: the pin placed every item the document carried",
        want.name
    );
}

#[tokio::test]
async fn every_placement_count_and_folded_row_matches_the_pins_load_objects() {
    let fixture = load_fixture();
    assert_eq!(
        fixture.revision,
        ferroan_diag::TRANQUILLITY_PIN,
        "the fixture was recorded at another revision"
    );
    assert_eq!(fixture.cases.len(), 13, "the oracle records thirteen cases");
    assert_eq!(fixture.objects.len(), 6, "the oracle records six documents");

    for case in &fixture.cases {
        let name = case.input.name.as_str();
        let expected = &case.expected;
        // `mergeskip` and `ignored` below are read out of the pin's own log lines,
        // so a record without them would compare Ferroan against nothing and pass.
        // `loaded` is not one of them: it is the length of the list the pin's
        // `LoadObjects` appended to at 784, the same success that increments the
        // counter the tail's `Loaded` line at 791 states, so an abort — where the
        // pin logs no such line — still records what was placed.
        assert!(
            !expected.logs.is_empty(),
            "case {name}: the oracle recorded no archiver log lines"
        );
        assert!(
            expected.logs[0].starts_with("[ARCHIVER]: Loading "),
            "case {name}: the first line is not LoadObjects' own: {:?}",
            expected.logs[0]
        );

        let run = run_case(&fixture, case).await;
        let load = &run.load;

        // The abort. `FromXml2Format` answers no group for a member that does not
        // parse, `LoadObjects` dereferences it, and the throw reaches
        // `DearchiveRegion`'s catch, whose text Ferroan reports.
        match expected.abort_type.as_deref() {
            None => assert!(
                load.unreadable.is_none(),
                "case {name}: Ferroan reported an unreadable member the pin placed: {:?}",
                load.unreadable
            ),
            Some(kind) => {
                assert_eq!(kind, "NullReferenceException", "case {name}");
                let message = expected
                    .abort_message
                    .as_deref()
                    .expect("the abort carries the message");
                let reported = load.unreadable.as_deref().unwrap_or_else(|| {
                    panic!("case {name}: the pin threw {kind} and Ferroan reported nothing")
                });
                assert!(
                    reported.starts_with(message),
                    "case {name}: Ferroan reported {reported:?}, the pin's message is {message:?}"
                );
                // The abort text, against the pin's own. The oracle drove the same
                // members through `DearchiveRegion`, the caller the console uses,
                // and recorded the line its catch wrote verbatim, so neither half
                // of this string is composed here: the wrapper prefix comes from
                // the pin's source at 572 as executed, and the message from the
                // throw it caught. Composing the two out of a literal copied from
                // `objects.rs` would have compared production against itself.
                let dearchive = expected.dearchive.as_ref().unwrap_or_else(|| {
                    panic!(
                        "case {name}: the pin threw {kind} and the fixture recorded no \
                         DearchiveRegion run"
                    )
                });
                let catch_log = dearchive.catch_log.as_deref().unwrap_or_else(|| {
                    panic!(
                        "case {name}: the pin's DearchiveRegion run wrote no catch line; its \
                         logs are {:?}",
                        dearchive.logs
                    )
                });
                assert!(
                    catch_log.ends_with(message),
                    "case {name}: the pin's catch line does not end with the message the same \
                     run threw: {catch_log:?} vs {message:?}"
                );
                assert_eq!(
                    load.report.error.as_deref(),
                    Some(catch_log),
                    "case {name}: the abort text is not the line the pin's catch wrote"
                );
                // The catch's other three decisions, each from that run. The load
                // ends where the throw was: no tail, one `TriggerOarFileLoaded`
                // answer carrying no scene, and the message it appended to
                // `m_errorMessage` is the one the throw carried.
                assert!(
                    !dearchive.tail_ran,
                    "case {name}: the pin wrote the tail's Loaded line after the abort"
                );
                // The same fact read out of the run's own lines, so the boolean the
                // fixture names cannot drift from the lines it was read from.
                assert!(
                    !dearchive
                        .logs
                        .iter()
                        .any(|line| line.starts_with("[ARCHIVER]: Loaded ")),
                    "case {name}: tailRan says the tail did not run and the run's logs carry \
                     its line"
                );
                assert_eq!(
                    dearchive.oar_file_loaded.len(),
                    1,
                    "case {name}: the catch fires TriggerOarFileLoaded once"
                );
                assert_eq!(
                    dearchive.oar_file_loaded[0].scenes, 0,
                    "case {name}: the catch answers with an empty scene list"
                );
                assert_eq!(
                    dearchive.oar_file_loaded[0].message, message,
                    "case {name}: the event's message"
                );
                assert_eq!(
                    dearchive.error_message, message,
                    "case {name}: what the catch appended to m_errorMessage"
                );
                // The object placed before the throw stays placed, which is the
                // same count the direct run recorded: the two runs place the same
                // members and stop at the same one.
                assert_eq!(
                    dearchive.entities_after, expected.loaded,
                    "case {name}: the DearchiveRegion run placed a different number of objects"
                );
                assert_eq!(
                    load.loaded, dearchive.entities_after,
                    "case {name}: Ferroan placed what the pin's DearchiveRegion run left"
                );
                // The archive the pin consumed, checked on its own terms: the
                // control file carries no `row` element, which is what leaves
                // `MultiRegionFormat` false and sends `GetRegionFromPath` down the
                // single-region branch, and every member is filed under `objects/`,
                // the prefix the 475-479 branch tests. Either one wrong and the run
                // would have proved nothing about the catch.
                assert!(
                    !dearchive.control_file.contains("<row>"),
                    "case {name}: a multi-region control file would take the scene from the \
                     member's path, not from the simulator's list"
                );
                assert_eq!(
                    dearchive.entries.len(),
                    case.input.members.len(),
                    "case {name}: the archive did not carry one member per case"
                );
                assert!(
                    dearchive
                        .entries
                        .iter()
                        .all(|entry| entry.starts_with("objects/")),
                    "case {name}: the archive put a member outside the objects/ branch: {:?}",
                    dearchive.entries
                );
            }
        }

        assert_eq!(load.loaded, expected.loaded, "case {name}: loaded");
        // The pin writes neither of these figures as a number unless the count is
        // positive: `mergeskip` only inside the collision block at 795-800, and
        // `ignoredObjects` — its own `int` subtraction of the loaded count and
        // `mergeskip` from the member count, 792 — only under `if (ignoredObjects > 0)`
        // at 801. So eleven of the thirteen cases record null for each, and a null is
        // the absence of a number, not a zero the pin produced. A substituted zero
        // would read as though the recording carried one, so where it carries none the
        // two claims the recording does support are asserted: Ferroan skipped nothing,
        // and the run's own lines hold no such line, which is also the relation the
        // oracle used to write the null (`Program.cs` 552-553) and so guards the
        // fixture against a log and a count that disagree.
        //
        // Two of those eleven are not of the kind the paragraph above describes. The
        // two `unreadable-*` cases throw inside the loop, so the tail at 791-808
        // never runs and their null is the abort rather than a count of zero: the
        // recording carries no figure for them, and what it does carry is that the
        // run's logs hold no tail line at all. Those two check that, and still check
        // Ferroan's own counts after the stop — against zero, and not against the
        // pin, which recorded nothing.
        match expected.mergeskip {
            Some(number) => assert_eq!(load.mergeskip, number, "case {name}: mergeskip"),
            None if expected.abort_type.is_some() => {
                assert_no_tail_line(name, &expected.logs);
                assert_eq!(
                    load.mergeskip, 0,
                    "case {name}: Ferroan's own collision count for the members it stopped \
                     at, a figure the recording carries none of"
                );
            }
            None => {
                assert_eq!(
                    load.mergeskip, 0,
                    "case {name}: the pin logged no collision line, so it merged no skip"
                );
                assert!(
                    !expected
                        .logs
                        .iter()
                        .any(|line| line.contains("Replaced ") || line.contains("Skipped ")),
                    "case {name}: the fixture's logs carry a collision line its count read as \
                     none: {:?}",
                    expected.logs
                );
            }
        }
        match expected.ignored {
            Some(number) => assert_eq!(load.ignored, number, "case {name}: ignored"),
            None if expected.abort_type.is_some() => {
                assert_no_tail_line(name, &expected.logs);
                assert_eq!(
                    load.ignored, 0,
                    "case {name}: Ferroan's own ignored count for the members it stopped at, a \
                     figure the recording carries none of"
                );
            }
            None => {
                assert_eq!(
                    load.ignored, 0,
                    "case {name}: the pin logged no Ignored line, so it ignored nothing"
                );
                assert!(
                    !expected.logs.iter().any(|line| line.contains("Ignored ")),
                    "case {name}: the fixture's logs carry an Ignored line its count read as \
                     none: {:?}",
                    expected.logs
                );
            }
        }
        // The owner rewrite's own lookups, in order. The pin's list also carries the
        // store's `RemoveObject` for a merge replace, which this side does not call
        // here: `ObjectEvent::Delete` reports it and the caller's commit takes it, so
        // that one line is compared against the events below instead.
        let owner_calls: Vec<String> = expected
            .calls
            .iter()
            .filter(|call| !call.starts_with("SimulationDataService."))
            .cloned()
            .collect();
        assert_eq!(
            run.calls, owner_calls,
            "case {name}: the service calls ModifySceneObject made"
        );
        // The pin's own two runs agree on the owner rewrite: driving the same
        // members through `DearchiveRegion` made the same lookups, in the same
        // order, for the same member placed before the throw. That is what makes
        // the abort a stop *after* a real placement rather than instead of one.
        if let Some(dearchive) = expected.dearchive.as_ref() {
            assert_eq!(
                dearchive.calls, owner_calls,
                "case {name}: the pin's DearchiveRegion run made different service calls"
            );
        }
        let deletes = load
            .events
            .iter()
            .filter(|event| matches!(event, ObjectEvent::Delete { .. }))
            .count();
        let removals = expected
            .calls
            .iter()
            .filter(|call| call.starts_with("SimulationDataService.RemoveObject"))
            .count();
        assert_eq!(
            deletes, removals,
            "case {name}: the deletes the store took for a merge replace"
        );

        // The two owner options this row does not cover. `--lookup-aliases` and
        // `--no-defaultuser` are the alias and default-user paths
        // `fixtures/oar-owners/objects.json` records in its twelve cases; asserting
        // they are off says so in the test rather than leaving a reader to assume
        // the rewrite ran in both of its branches here too.
        assert!(
            !case.input.lookup_aliases,
            "case {name}: the alias path is oar-owners' twelve cases"
        );
        assert!(
            !case.input.no_default_user,
            "case {name}: the default-user path is oar-owners' twelve cases"
        );

        // The telehub seed names the object it stands for, so the recorded id is that
        // document's archived root — or, for the sentinel, an id no member of the
        // archive carries, which is what makes the case the pin's "telehub object not
        // found" branch at 804 rather than its fix-up at 764.
        let archived_roots: Vec<Uuid> = fixture
            .archived
            .values()
            .filter_map(|view| view.parts.first())
            .map(|part| uuid(&part.uuid))
            .collect();
        let seeded_root = case.input.telehub.as_deref().map(uuid);
        match case.input.telehub_object.as_deref() {
            None => assert!(
                seeded_root.is_none(),
                "case {name}: a telehub id with no object named for it"
            ),
            Some(object) => match fixture.archived.get(object) {
                Some(view) => assert_eq!(
                    seeded_root,
                    view.parts.first().map(|part| uuid(&part.uuid)),
                    "case {name}: the telehub seed is {object}'s archived root"
                ),
                None => {
                    let seeded = seeded_root.expect("the sentinel seeds an id");
                    assert!(
                        !archived_roots.contains(&seeded),
                        "case {name}: the telehub seed {seeded} is an archived root, so the load would find it"
                    );
                }
            },
        }

        let got = placed(load);
        assert_eq!(
            got.len(),
            expected.placed.len(),
            "case {name}: the number of objects placed"
        );
        let mut by_name: BTreeMap<&str, Vec<&PlacedObject>> = BTreeMap::new();
        for object in &expected.placed {
            by_name
                .entry(object.name.as_str())
                .or_default()
                .push(object);
        }
        let mut taken: BTreeMap<&str, usize> = BTreeMap::new();
        for object in &got {
            let key = object
                .group
                .parts
                .first()
                .map(|part| part.name.as_str())
                .unwrap_or("");
            let bucket = by_name
                .get(key)
                .unwrap_or_else(|| panic!("case {name}: the pin placed no object named {key:?}"));
            let slot = taken.entry(key).or_insert(0);
            let want = *bucket.get(*slot).unwrap_or_else(|| {
                panic!("case {name}: the pin placed no further object named {key:?}")
            });
            *slot += 1;
            compare_placed(name, object, want, &fixture);
        }
        for (key, bucket) in &by_name {
            assert_eq!(
                taken.get(*key).copied().unwrap_or(0),
                bucket.len(),
                "case {name}: every recorded placement of {key:?} was compared"
            );
        }

        // The telehub fix-up and the tail's zero-and-clear.
        let telehub = &expected.telehub;
        assert_eq!(
            telehub.is_zero_after,
            run.state.telehub.is_nil(),
            "case {name}: the telehub after the load"
        );
        assert_eq!(
            telehub.spawn_points_after,
            run.state.spawn_points.len(),
            "case {name}: the spawn points after the load"
        );
        let saves = load
            .events
            .iter()
            .filter(|event| matches!(event, ObjectEvent::SaveSettings { .. }))
            .count();
        assert_eq!(
            saves, telehub.saves,
            "case {name}: the region settings saves"
        );
        for event in &load.events {
            if let ObjectEvent::SaveSettings { telehub: saved } = event {
                assert!(
                    !saved.is_nil()
                        && got.iter().any(|object| object
                            .group
                            .parts
                            .first()
                            .is_some_and(|part| part.uuid == *saved)),
                    "case {name}: the save points at a root this load placed"
                );
            }
        }
        let mut is_a_placed_root = false;
        if !run.state.telehub.is_nil() {
            is_a_placed_root = got.iter().any(|object| {
                object
                    .group
                    .parts
                    .first()
                    .is_some_and(|part| part.uuid == run.state.telehub)
            });
        }
        assert_eq!(
            is_a_placed_root, telehub.is_a_placed_root,
            "case {name}: whether the telehub is a placed root"
        );

        // The scene graph's own count, and which seeded objects survived.
        assert_eq!(
            run.state.roots.len(),
            expected.entity_count,
            "case {name}: the roots the scene holds"
        );
        let survivors: Vec<Uuid> = expected
            .seed_survivors
            .iter()
            .map(String::as_str)
            .map(uuid)
            .collect();
        for seeded in &case.input.seed_live {
            let root = uuid(
                &fixture.archived[seeded.as_str()]
                    .parts
                    .first()
                    .expect("an archived object has a root")
                    .uuid,
            );
            assert_eq!(
                run.state.roots.contains(&root),
                survivors.contains(&root),
                "case {name}: the seeded root of {seeded}"
            );
        }
    }
}

/// The fold the stored-row compare runs on is positional for parts, so it only
/// means something if both readers produce the same parts in the same order from
/// the same document. This is that check, on every document the fixture carries.
#[test]
fn both_readers_agree_on_the_order_of_every_part_and_item() {
    let fixture = load_fixture();
    assert_eq!(fixture.revision, ferroan_diag::TRANQUILLITY_PIN);
    for (name, document) in &fixture.objects {
        let read = crate::from_xml2(document).unwrap_or_else(|| {
            panic!("{name}: Ferroan's reader answered no group for the pin's own document")
        });
        let pinned = fixture
            .archived
            .get(name)
            .unwrap_or_else(|| panic!("{name}: no archived view"));
        assert_eq!(read.parts.len(), pinned.parts.len(), "{name}: part count");
        for (index, (mine, theirs)) in read.parts.iter().zip(&pinned.parts).enumerate() {
            let at = format!("{name} part {index}");
            assert_eq!(mine.uuid.to_string(), theirs.uuid, "{at}: uuid");
            assert_eq!(mine.link_num, theirs.link_num, "{at}: link num");
            assert_eq!(mine.name, theirs.name, "{at}: name");
            assert_close(
                &mine.group_position,
                &theirs.group_position,
                POSITION_TOLERANCE,
                &format!("{at}: group position"),
            );
            assert_close(
                &mine.rotation,
                &theirs.rotation,
                ROTATION_TOLERANCE,
                &format!("{at}: rotation"),
            );
            assert_eq!(mine.items.len(), theirs.items.len(), "{at}: item count");
            for (item, want) in mine.items.iter().zip(&theirs.items) {
                assert_eq!(item.item_id.to_string(), want.item_id, "{at}: item id");
                assert_eq!(item.name, want.name, "{at}: item name");
                assert_eq!(item.inv_type, want.inv_type, "{at}: item type");
            }
        }
    }
}

/// `LoadObjects` builds its rotation with the pinned library's own
/// `Quaternion.CreateFromAxisAngle` at 686, from `MathF.PI * m_rotation / 180f` at
/// 684. The oracle records what that returned for each case's `--rotation`, so the
/// port's half-angle sine and cosine are compared against the reference's output
/// rather than against another copy of the formula. The tolerance is a seventh of a
/// millionth, not zero: an exactly-rounded transcendental is a libm property, and
/// this repository builds on macOS and Windows too.
#[test]
fn the_rotation_is_the_pins_own_axis_angle_quaternion() {
    let fixture = load_fixture();
    let mut seen = 0;
    for case in &fixture.cases {
        let Some(want) = case.expected.rotation_quaternion else {
            continue;
        };
        seen += 1;
        let mine = super::axis_angle_z(super::rotation_radians(case.input.rotation));
        assert_close(
            &mine,
            &want,
            1e-7,
            &format!(
                "case {}: CreateFromAxisAngle at {} degrees",
                case.input.name, case.input.rotation
            ),
        );
    }
    assert_eq!(seen, 2, "two cases carry a non-zero --rotation");
}
