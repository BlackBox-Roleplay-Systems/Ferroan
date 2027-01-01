// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs
//   Source/OpenSim.Framework/RegionSettings.cs
//   Source/OpenSim.Region.CoreModules/World/LegacyMap/MapImageModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneBase.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The one reading of the scene the region's map upload draws from
//! (Q675, P5.59).
//!
//! `WorldMapModule.GenerateMaptile` (`WorldMapModule.cs` 1526–1549) draws the
//! tile on whatever thread calls it and hands the bitmap to
//! `MapImageServiceModule.UploadMapTile` (1547), and the pin's own call site
//! — `Scene.RegenerateMaptile` (6427–6431) from `RegisterRegionWithGrid`
//! (2401–2426) — runs on the scene's thread. Ferroan's scene runs on its own
//! thread and does no I/O (D6), while the drawing and the upload both do:
//! `create_map_tile` fetches terrain textures through the asset service and
//! the upload posts to the map image service over HTTP. So the frame thread
//! takes one reading here — the heightmap cells, the region's geometry fields
//! and every part — and hands the owned [`MapTileSnapshot`] to the region's
//! upload worker, which draws, cuts and posts from it. The frame never waits
//! for any of it: the request answers on a one-shot channel the worker reads
//! asynchronously, and a second request while one is in flight is refused by
//! the worker and not queued, which is what `mapupload.busy` reports.
//!
//! What the snapshot carries and why each field is the pin's:
//!
//! - `terrain` is `Scene.Heightmap` as a [`ferroan_modules::Terrain`], the
//!   grid `create_map_tile` draws and the four elevation pairs and water
//!   height `RegionInfo.RegionSettings` answers (`RegionSettings.cs`
//!   286–343), widened the way the pin widens them. The pin reads the live
//!   heightmap; this reads the map the frame loop owns, which is the live one
//!   — a brush, a terraform and a rez between two refreshes are all in it.
//! - `prims` is [`StoredScene::map_prims`], the parts `DrawObjectVolume`
//!   walks (`MapImageModule.cs` 288, 297–305).
//! - `region_size`, `region_loc` and `scope_id` are `RegionInfo.RegionSizeX`
//!   and `Y`, `RegionLocX` and `Y` and `RegionInfo.ScopeID` — the three
//!   `UploadMapTile` (194–279) and `ConvertAndUploadMaptile` (282–314) read,
//!   and the last of the three is the only one that reaches the wire beyond
//!   `X` and `Y`.
//! - `region_name` is `RegionInfo.RegionName`, the one name every log line in
//!   the upload path carries. The pin reads it two ways — `RegionInfo.RegionName`
//!   at 196 and 237, `scene.Name` at 234, 243, 271 and 273 — and `Scene.Name`
//!   is `SceneBase.cs` 55's `RegionInfo.RegionName`, so both read the same
//!   string and Ferroan carries one.
//!
//! A region with no heightmap answers `None`, the pin's
//! `if (m_scene.Heightmap == null) return` at 1529–1530.

use std::borrow::Cow;

use uuid::Uuid;

use crate::height::Heightmap;
use crate::region_info::RegionInfoSettings;
use crate::stored_scene::StoredScene;
use crate::terrain_handshake::TerrainSettings;
use ferroan_modules::{Prim, Terrain};

/// One reading of the scene, owned, for the region's map upload worker to
/// draw, cut and post. See the module documentation for what each field is.
#[derive(Clone, Debug)]
pub struct MapTileSnapshot {
    /// `Scene.Heightmap` and the four elevation pairs, the water height and
    /// the four terrain texture ids, as the drawing module's `Terrain`.
    pub terrain: Terrain<'static>,
    /// Every part of every `SceneObjectGroup`, in the scene's order.
    pub prims: Vec<Prim>,
    /// `RegionInfo.RegionSizeX` and `RegionSizeY`, the bounds the prim pass
    /// reads and the cell count the cut divides by.
    pub region_size: [i32; 2],
    /// `RegionInfo.RegionLocX` and `RegionLocY`, the grid location the first
    /// cell's `X` and `Y` are.
    pub region_loc: [u32; 2],
    /// `RegionInfo.ScopeID`, the `SCOPE` field of the POST.
    pub scope_id: Uuid,
    /// `RegionInfo.RegionName`, the one name every upload log line carries.
    pub region_name: String,
}

/// The reading [`build`] takes: everything the frame thread owns that the
/// drawing needs and nothing it does not.
//
// The eight are the eight values the frame thread owns for one reading, and no
// struct in this crate holds them together: `Scene` is `pub(super)` to the frame
// module (`frame/scene_state.rs` 31), so it cannot be passed here, and a bundle
// written only to satisfy the lint would carry the same eight fields under
// different names. The caller is `frame.rs`'s `Request::MapTileSnapshot` arm,
// which holds all eight.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build(
    map: Option<&Heightmap>,
    terrain_settings: &TerrainSettings,
    settings: &RegionInfoSettings,
    size: (u32, u32),
    location: [u32; 2],
    scope_id: Uuid,
    region_name: &str,
    objects: &StoredScene,
) -> Option<MapTileSnapshot> {
    // 1528–1530: the comment "Cannot create a map for a nonexistent
    // heightmap", then the test and the return.
    let map = map?;
    let terrain = Terrain {
        cells: Cow::Owned(map.cells().to_vec()),
        width: map.width(),
        height: map.height(),
        // The water height the `RegionInfo` packet half carries; the terrain
        // half (`TerrainSettings`) does not carry it. Both are installed from
        // the same loaded `RegionSettings` row (`region_info.rs` 318).
        water_height: settings.water_height,
        start_heights: terrain_settings.start_heights,
        height_ranges: terrain_settings.height_ranges,
        terrain_textures: terrain_settings.textures,
    };
    let region_size = [size.0 as i32, size.1 as i32];
    let prims = objects.map_prims();
    Some(MapTileSnapshot {
        terrain,
        prims,
        region_size,
        region_loc: location,
        scope_id,
        region_name: region_name.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_types::{Color4, TextureEntry, TextureFaceSet};

    /// A region whose store gave nothing: the fresh `RegionSettings` the pin's
    /// `Scene` holds before a row is loaded, with the water height and the
    /// elevations `RegionSettings.cs` 286–343 declares as its defaults.
    fn settings() -> RegionInfoSettings {
        RegionInfoSettings::default()
    }

    #[test]
    fn a_region_with_no_heightmap_answers_no_snapshot() {
        // 1529–1530, and the reason the worker logs nothing and posts nothing
        // for a region whose terrain row never loaded.
        let objects = StoredScene::admit(
            std::sync::Arc::new(Vec::new()),
            None,
            crate::stored_scene::PhysicsScaleLimits::default(),
            true,
            false,
            || 1,
        );
        assert!(
            build(
                None,
                &TerrainSettings::default(),
                &settings(),
                (256, 256),
                [1000, 1000],
                Uuid::nil(),
                "Test",
                &objects,
            )
            .is_none()
        );
    }

    /// A box part with a default face, so the walk has something to read the
    /// six fields off. `pcode` 9 with a zero state is the pin's box and not an
    /// attachment (`stored_scene.rs` 2395), and the scale is inside every
    /// default `PhysicsScaleLimits` bound, so admission leaves it alone.
    fn box_part(group_position: [f32; 3], scale: [f32; 3]) -> crate::ObjectPart {
        let mut part = crate::xml::blank_part();
        part.shape.pcode = 9;
        part.shape.state = 0;
        part.shape.scale = scale;
        part.group_position = group_position;
        let mut entry = TextureEntry::new(Uuid::nil());
        entry.apply_default(&TextureFaceSet {
            rgba: Some(Color4::from_bytes(200, 100, 50, 255)),
            ..TextureFaceSet::default()
        });
        part.shape.texture = entry.to_bytes();
        part
    }

    /// A store this test admits, so the local ids are the closure's: `admit`
    /// allocates every group's root id (`stored_scene.rs` 2401, 2427) and
    /// zeroes the root's `parent_id`, which is the branch `world_pose` takes
    /// (`obb.rs` 222-227), so the pose is the part's own group position and
    /// rotation unchanged.
    fn admitted(groups: Vec<crate::ObjectGroup>) -> StoredScene {
        let mut next = 10u32;
        StoredScene::admit(
            std::sync::Arc::new(groups),
            None,
            crate::stored_scene::PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        )
    }

    fn group(parts: Vec<crate::ObjectPart>) -> crate::ObjectGroup {
        crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }
    }

    /// The six fields `DrawObjectVolume` reads per part — `LocalId` (557–558),
    /// `GetWorldPosition` (365), `GetWorldRotation` (397), `Shape.Scale` (390,
    /// the read the one-metre test at 311 gates), `Shape.PCode` (325, the only
    /// read of it) and `Shape.Textures.DefaultTexture.RGBA` (330, 332, 335) —
    /// over a one-part group, each read off the part this test built and not
    /// off the walk's own answer.
    #[test]
    fn map_prims_carries_the_six_fields_the_pin_reads() {
        let scene = admitted(vec![group(vec![box_part(
            [10.0, 20.0, 30.0],
            [1.0, 2.0, 3.0],
        )])]);
        let prims = scene.map_prims();
        assert_eq!(prims.len(), 1, "one group of one part is one prim");
        let prim = prims[0];
        assert_eq!(prim.local_id, 10);
        assert_eq!(prim.position, [10.0, 20.0, 30.0]);
        assert_eq!(prim.rotation, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(prim.scale, [1.0, 2.0, 3.0]);
        assert_eq!(prim.pcode, 9);
        // The entry stores the colour as the four bytes `Color4.GetBytes`
        // writes and `map_prim` reads back through the same `1/255` multiply
        // (`ferroan-types`' `wire.rs` 376–412), which is lossless at every
        // byte, so the comparison is exact and not to a quantum.
        let want = Color4::from_bytes(200, 100, 50, 255);
        assert_eq!(
            prim.texture_rgba,
            Some([want.r, want.g, want.b, want.a]),
            "the default face's colour"
        );
    }

    /// A part whose stored texture buffer is empty carries the zero texture's
    /// default face and not `None`. That is `parsed_entry`'s documented
    /// correspondence (`prim_appearance.rs` 401–413): "A short buffer is `new
    /// TextureEntry(bytes, 0, length)` with a zero texture, not a null default
    /// face", so the pin's `textureEntry == null || DefaultTexture == null`
    /// skip at `MapImageModule.cs` 332–333 is a different input, and a stored
    /// buffer — a `Vec<u8>`, never null — does not produce it. The face is
    /// white, and `ferroan-modules`' pass draws the inverse of white as the
    /// default grey (`prim_pass.rs` 262–266), which is the pin's
    /// `SKColor(128, 128, 128)` at 303 and its "Default gray when prim color
    /// is white" test at 343, so the drawn tile agrees and the field carries
    /// the colour rather than the skip.
    #[test]
    fn a_short_texture_buffer_carries_the_zero_faces_colour() {
        let mut part = box_part([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        part.shape.texture = Vec::new();
        let scene = admitted(vec![group(vec![part])]);
        let prims = scene.map_prims();
        assert_eq!(prims.len(), 1);
        assert_eq!(prims[0].texture_rgba, Some([1.0, 1.0, 1.0, 1.0]));
    }

    /// Every group is walked, in the store's order, and a group with no parts
    /// contributes nothing — `DrawObjectVolume` loops `whichScene.GetEntities()`
    /// (288) and each group's parts (305), so an empty group is not an error
    /// and a second group's parts are not dropped.
    ///
    /// The last group's second part is a linkset child, and the walk carries
    /// the pose the child answers rather than the position stored beside it:
    /// `admit` gives a group's first part the root id and `parent_id` 0 and
    /// every later part a fresh id with `parent_id` the root
    /// (`stored_scene.rs` 2426–2435), and `world_pose` answers a child as the
    /// root's position plus its rotated offset and reads no `group_position`
    /// of its own (`obb.rs` 228–233). The child here stores the absolute
    /// `[3, 0, 0]` and the offset `[1, 0, 0]` against a root at `[2, 0, 0]`,
    /// the two agreeing as they do in a stored linkset, so the reading is
    /// `[3, 0, 0]` either way.
    #[test]
    fn every_group_is_walked_in_the_stores_order() {
        let mut child = box_part([3.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        child.offset = [1.0, 0.0, 0.0];
        let scene = admitted(vec![
            group(vec![box_part([1.0, 0.0, 0.0], [1.0, 1.0, 1.0])]),
            group(Vec::new()),
            group(vec![box_part([2.0, 0.0, 0.0], [1.0, 1.0, 1.0]), child]),
        ]);
        let prims = scene.map_prims();
        assert_eq!(
            prims
                .iter()
                .map(|prim| prim.position[0])
                .collect::<Vec<_>>(),
            [1.0, 2.0, 3.0]
        );
        // Three prims and not four: the empty group allocates nothing, because
        // `admit` reaches `split_first` before the id (`stored_scene.rs`
        // 2389-2391) and skips the group, so the last group's root and its
        // child take 11 and 12.
        assert_eq!(
            prims.iter().map(|prim| prim.local_id).collect::<Vec<_>>(),
            [10, 11, 12]
        );
    }
}
