// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q675 (P5.59) — the door the region's map upload reads the scene through:
//! `TerrainFrame::map_tile_snapshot`, the `Request::MapTileSnapshot` answer arm
//! and the `MapTileSnapshot` it hands back.
//!
//! The pin draws on whatever thread calls it — `WorldMapModule.GenerateMaptile`
//! (`WorldMapModule.cs` 1526-1549) ends at `UploadMapTile(m_scene, mapbmp)`
//! 1547, reached from `Scene.RegenerateMaptile` 6427-6431 inside
//! `RegisterRegionWithGrid` 2401-2426 — on the scene's own thread. Ferroan's
//! frame does no I/O (D6) and both the textured draw and the upload do, so the
//! frame takes one reading and the region's worker draws, cuts and posts from
//! the owned snapshot.
//!
//! What these tests measure is the content of that reading and the fact that
//! the frame answers it, not its scheduling: the door posts the request and
//! hands back a `Pending` the caller reads asynchronously, and the drawing is
//! in `ferroan-region` after the answer, so nothing on this side can wait for
//! it. The walk's six fields per part are measured in
//! `crate::map_tile_snapshot`'s own tests over a store it admits itself; what
//! is measured here is the frame's half — the live heightmap rather than
//! `scene.baked`, the region's own geometry fields, and the `None` a region
//! with no heightmap answers.

use super::*;

use crate::height::Heightmap;

/// A box part with a default face, so the reading has a prim to carry. `pcode`
/// 9 with a zero state is the pin's box and not an attachment
/// (`crate::stored_scene` 2395), and the scale is inside every default
/// `PhysicsScaleLimits` bound, so admission leaves it alone.
fn box_part(group_position: [f32; 3]) -> crate::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.shape.pcode = 9;
    part.shape.state = 0;
    part.shape.scale = [1.0, 2.0, 3.0];
    part.group_position = group_position;
    let mut entry = ferroan_types::TextureEntry::new(Uuid::nil());
    entry.apply_default(&ferroan_types::TextureFaceSet {
        rgba: Some(ferroan_types::Color4::from_bytes(200, 100, 50, 255)),
        ..ferroan_types::TextureFaceSet::default()
    });
    part.shape.texture = entry.to_bytes();
    part
}

fn group(parts: Vec<crate::ObjectPart>) -> crate::ObjectGroup {
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// A region open on a 16 by 16 heightmap of 12 m, holding one group with one
/// visible prim, named as the test's. `region_name` is the reading's name
/// field, which is `RegionInfo.RegionName` (`region_info.rs` 616-618) and
/// which the pin reads two ways at `MapImageServiceModule.cs` 196, 234, 237,
/// 243, 271 and 273 and Ferroan carries once.
fn region() -> TerrainFrame {
    let frame = TerrainFrame::with_object_settings(
        Some(Heightmap::from_cells(16, 16, vec![12.0f32; 256])),
        None,
        Arc::new(vec![group(vec![box_part([10.0, 20.0, 30.0])])]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        "Test region".to_owned(),
        default_jolt_config().unwrap(),
    )
    .unwrap();
    // `with_object_settings`'s `region_name` argument is the wind module's
    // console text (`scene_open.rs` 140-144), not the model's `sim_name`, and
    // the reading carries the model's. The region installs the model in
    // `stage_estate` (`ferroan-region`'s `startup.rs` 1668-1684) before
    // `stage_register` raises the registration request at 2016, so the test
    // installs it the same way and in the same order rather than reading a
    // frame that never got one. The two capacities are the model's defaults
    // (`region_info.rs` 640-648) and the two stored rows are `None`, as they
    // are for a region whose store gave nothing.
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel::new(
            "Test region",
            "",
            100,
            15_000,
            None,
            None,
        ))
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the frame installs the model");
    frame
}

fn reading(frame: &TerrainFrame) -> Option<crate::map_tile_snapshot::MapTileSnapshot> {
    frame
        .map_tile_snapshot()
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the frame answers it")
}

/// A region with one visible prim answers one reading of it: the prim, the
/// heightmap the loop owns, and the region's own geometry. The local id is not
/// asserted here because `admit` allocates it (`crate::stored_scene` 2401,
/// 2427) and this test does not hold the allocator;
/// `map_prims_carries_the_six_fields_the_pin_reads` holds one and reads it.
#[test]
fn a_region_with_one_visible_prim_answers_one_reading() {
    let frame = region();
    let snapshot = reading(&frame).expect("a region with a heightmap answers one");
    assert_eq!(snapshot.prims.len(), 1, "the one visible prim");
    let prim = &snapshot.prims[0];
    assert_eq!(prim.position, [10.0, 20.0, 30.0]);
    assert_eq!(prim.rotation, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(prim.scale, [1.0, 2.0, 3.0]);
    assert_eq!(prim.pcode, 9);
    assert!(
        prim.texture_rgba.is_some(),
        "the part's default face carries a colour"
    );
    // The live heightmap, not `scene.baked`: the cells, the grid and the
    // water height the region's own settings row answers.
    assert_eq!((snapshot.terrain.width, snapshot.terrain.height), (16, 16));
    assert_eq!(snapshot.terrain.cells.len(), 256);
    assert!(
        snapshot.terrain.cells.iter().all(|cell| *cell == 12.0),
        "the cells the heightmap was built from"
    );
    assert_eq!(snapshot.region_name, "Test region");
    // `SimulatorGeo::default()` (simulator_data.rs 301-312) is the region
    // geometry a frame opens on before the region installs its own.
    assert_eq!(snapshot.region_size, [256, 256]);
    assert_eq!(snapshot.scope_id, Uuid::nil());
    // The test frame installs no script clock, so the reading carries the idle
    // clock's location (`frame/scene_state.rs` 1164) and not a region's.
    assert_eq!(snapshot.region_loc, [0, 0]);
}

/// A region with no heightmap answers `None`: the pin's
/// `if (m_scene.Heightmap == null) return` at `WorldMapModule.cs` 1529-1530,
/// and the reason the upload worker logs nothing and posts nothing for a region
/// whose terrain row never loaded.
#[test]
fn a_region_with_no_heightmap_answers_none() {
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![group(vec![box_part([0.0, 0.0, 0.0])])]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        "Test region".to_owned(),
        default_jolt_config().unwrap(),
    )
    .unwrap();
    assert!(reading(&frame).is_none());
}
