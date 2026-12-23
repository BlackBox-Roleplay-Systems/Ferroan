// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The tests for [`super::load_oar_objects`].
//!
//! The object XML is the pin's own: `fixtures/oar-owners/objects.json` carries
//! the two `SceneObjectSerializer.ToXml2Format` documents
//! `OarOwnersOracle` wrote at the revision the file records, and
//! `the_fixture_is_the_pins_and_the_references_know_it` checks that revision is
//! still one [docs/REFERENCES.md](../../../../../docs/REFERENCES.md) names. The
//! decisions each test asserts are the ones `ArchiveReadRequest.cs` 678-810
//! makes at that revision, read line by line; the counts are the pin's
//! `sceneObjectsLoadedCount`, `mergeskip` and `ignoredObjects`.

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
