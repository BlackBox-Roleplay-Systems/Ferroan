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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementCommands.cs
//     (consoleSetTerrainTexture 89-127, consoleSetTerrainPBR 128-165,
//      consoleSetWaterHeight 166-188, consoleSetTerrainHeights 189-243)
//   Source/OpenSim.Framework/RegionSettings.cs
//     (TerrainTexture1 to _4 225-254, TerrainPBR1 to _4 257-282, the eight
//      elevation properties 286-339, WaterHeight 342-347)
//   Source/OpenSim.Framework/Constants.cs
//     (MinTerrainHeightmap 60, MaxTerrainHeightmap 61, MinWaterHeight 62,
//      MaxWaterHeight 63)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The clamps and the classic substitution are measured, not read: the
// `console` group of fixtures/region-write carries the pin's own
// `RegionSettings` assignments for the four console setters, generated at that
// pin through tools/region-write-oracle.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The four estate console setters' half of `Scene.RegionInfo.RegionSettings`
//! (Q727).
//!
//! `EstateManagementCommands.cs` 89-243 is the region's console surface for
//! the terrain and water writes: `set terrain texture`, `set terrain pbr`,
//! `set water height` and `set terrain heights`. Each one parses its arguments,
//! applies the region-coordinate filter (96-99, 135-138, 173-176, 197-200),
//! assigns one or more `RegionSettings` properties, and then runs the same
//! three tail steps the two viewer terrain methods run (122-124, 160-162,
//! 183-185, 238-240): `RegionSettings.Save()`, `TriggerRegionInfoChange()` and
//! `sendRegionHandshakeToAll()` (205-208). This module is the assignment; the
//! region's worker owns the tail, and [`crate::TerrainFrame::write_console`]
//! moves the model on the frame thread.
//!
//! The console setters are **not** the viewer methods with the arguments
//! rearranged. Three differences decide the whole module, and each has a
//! fixture row in the `console` group:
//!
//! - **The tail runs whatever the switch did.** The console switches have no
//!   `default:` case (106-120, 144-158, 208-236), so a corner outside the
//!   cases assigns nothing and 122-124 still saves and still resends the
//!   handshake. Both viewer methods answer `default: return;` before their
//!   tail (656-657, 676-677, 706-707), which is what
//!   [`crate::terrain_handshake::TerrainApplied::Ignored`] carries.
//! - **The classic zero substitution is reachable.** `TerrainTexture1` to `_4`
//!   (225-254) replace a zero id with the region's default texture. Both
//!   viewer paths return on a zero UUID first (637-638), so the substitution
//!   is unreachable from them and [`crate::terrain_handshake::TerrainWrite`]
//!   does not carry it; the console setters have no such return, so they do.
//!   `TerrainPBR1` to `_4` (257-282) assign the id as it stands.
//! - **Water is the property's clamp and nothing else.** 181 assigns the
//!   command's own `double.Parse` answer (177) to `WaterHeight`, whose setter
//!   clamps to `Constants.MinWaterHeight` and `MaxWaterHeight` — 0 m and
//!   8000 m (`Constants.cs` 62-63), **not** the viewer panel's 100 m
//!   (`EstateManagementModule.cs` 67, applied at 730 before the property ever
//!   sees the value). The console command also does not run 747-748's
//!   `SetWaterLevel`, and its tail resends the handshake where the viewer
//!   water path sends `RegionInfo` to every client instead (753-755).
//!   [Q12 of the plan](../../../docs/plans/PHASE5-LAND-ESTATES-GROUPS.md)
//!   decided both paths ship; this is the console one.
//!
//! Corner −1 on `set terrain heights` is the one value the console adds: 210-219
//! assigns all four corners' Elevation1 to the low value and all four
//! Elevation2 to the high one. The viewer methods' corner has no such case.
//!
//! # Divergences
//!
//! [docs/found/Q727.md](../../../docs/found/Q727.md) records every departure
//! this module and the region's console surface make from the pin.

use uuid::Uuid;

use crate::region_info::{EstateInfo, RegionInfoSettings};
use crate::settings::{DEFAULT_TEXTURES, MAX_WATER, MIN_WATER, clamp_utils};
use crate::terrain_handshake::{TerrainSettings, corner_index, terrain_height};

/// `consoleSetTerrainHeights`' all-corners case (210-219): the one corner value
/// the console accepts and the viewer's corner does not.
pub const ALL_CORNERS: i32 = -1;

/// One estate console setter, as the command's arguments have been converted
/// (Q727).
///
/// The conversion is the region's, not this enum's: `int.Parse` for the corner
/// and the two region coordinates, `UUID.Parse` for the texture id,
/// `float.Parse` under `Culture.NumberFormatInfo` for the two heights and
/// `double.Parse` for the water height
/// (`EstateManagementCommands.cs` 91-94, 130-133, 168-171, 177, 191-195,
/// 201-203). Each of those throws on a bad argument, which is TB219 and the
/// observed outcome; [question 19 of the plan](../../../docs/plans/PHASE5-LAND-ESTATES-GROUPS.md)
/// decided what Ferroan prints instead, and `crates/ferroan-region`'s
/// `estate_console` holds that answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConsoleWrite {
    /// `consoleSetTerrainTexture` (89-127) into the classic set and
    /// `consoleSetTerrainPBR` (128-165) into the PBR set. The two handlers are
    /// the same code over a different property, so one variant carries both
    /// and `pbr` says which.
    Texture {
        /// `int.Parse(args[3])`, the `<number>` (100, 139). 0 is SW, 1 NW,
        /// 2 SE and 3 NE; any other value the switch has no case for.
        corner: i32,
        /// `UUID.Parse(args[4])`, the `<uuid>` (101, 140).
        texture: Uuid,
        /// Which set the handler writes: `TerrainPBR1` to `_4` for
        /// `set terrain pbr` (147-156) and `TerrainTexture1` to `_4` for
        /// `set terrain texture` (109-118).
        pbr: bool,
    },
    /// `consoleSetTerrainHeights` (189-243): `low` and `high` at `corner`, or
    /// at all four corners when `corner` is [`ALL_CORNERS`].
    Heights {
        /// `int.Parse(args[3])`, the `<corner>` (201).
        corner: i32,
        /// `float.Parse(args[4], Culture.NumberFormatInfo)`, the `<min>`
        /// (202). It is `Elevation1` of the corner or corners.
        low: f32,
        /// `float.Parse(args[5], Culture.NumberFormatInfo)`, the `<max>`
        /// (203). It is `Elevation2`, and the pin checks neither their order
        /// nor their relation.
        high: f32,
    },
    /// `consoleSetWaterHeight` (166-188): the water height the command was
    /// given.
    Water {
        /// `double.Parse(args[3])`, the `<height>` (177). The command clamps
        /// nothing; the property does.
        height: f64,
    },
}

/// What one console setter left behind (Q727).
///
/// There is no refusal variant. Every console handler that passes the
/// coordinate filter runs its tail (122-124, 160-162, 183-185, 238-240), and a
/// corner the switch has no case for leaves the model as it was and still
/// saves and still resends, so the answer is always a model.
#[derive(Clone, Debug, PartialEq)]
pub struct ConsoleMoved {
    /// The post-write terrain half. The worker stores its four fields and the
    /// handshake packet is built from it, whichever setter ran: `set water
    /// height` resends the handshake too (185), and the pin's
    /// `SendRegionHandshake` reads the terrain settings, not the water height.
    pub terrain: TerrainSettings,
    /// The post-write water half, and only for [`ConsoleWrite::Water`]. The
    /// console water command assigns `WaterHeight` alone (181), so the other
    /// three setters never reach it and the worker stores no water row for
    /// them.
    pub water: Option<RegionInfoSettings>,
}

/// What `estate show` (245-263) reads off the live `Scene.RegionInfo`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConsoleRegion {
    /// `RegionInfo.RegionName` (`RegionInfo.cs` 351), which 251 prints.
    pub sim_name: String,
    /// `RegionInfo.RegionLocX` and `RegionLocY`, in map tiles
    /// (`RegionInfo.cs` 397-412, the getters over `WorldLocX` and `WorldLocY`
    /// divided by `Constants.RegionSize`). The four setters' coordinate filter
    /// compares these against the command's `<x>` and `<y>` (96-99, 135-138,
    /// 173-176, 197-200).
    pub location: [u32; 2],
    /// `RegionInfo.EstateSettings` (249), whose three fields 258-260 print.
    pub estate: EstateInfo,
}

impl ConsoleWrite {
    /// The assignments 106-120, 144-158, 181 and 208-236 make, in the pin's
    /// order, each through the property it assigns.
    ///
    /// `terrain` and `water` are the frame's two live halves of the one C#
    /// `RegionSettings` object. A setter that does not name the water height
    /// leaves [`RegionInfoSettings::water_height`] alone, as 109-118, 147-156
    /// and 211-235 leave it alone.
    pub fn apply(
        self,
        terrain: &mut TerrainSettings,
        water: &mut RegionInfoSettings,
    ) -> ConsoleMoved {
        let mut moved_water = None;
        match self {
            Self::Texture {
                corner,
                texture,
                pbr,
            } => {
                // 106-120 and 144-158: the switch has no `default:`, so a
                // corner outside 0 to 3 assigns nothing and the tail still
                // runs. `corner_index` is the pin's case list and nothing
                // more; the viewer methods' `default: return;` is not here.
                if let Some(index) = corner_index(corner) {
                    if pbr {
                        // 257-282: `TerrainPBR1` to `_4` are plain fields
                        // behind their properties, so the id is assigned as it
                        // stands and a zero stays zero.
                        terrain.pbr[index] = texture;
                    } else {
                        // 227-254: `TerrainTexture1` to `_4` replace a zero id
                        // with `DEFAULT_TERRAIN_TEXTURE_n`. Both viewer paths
                        // return on a zero UUID first (637-638), which is why
                        // `TerrainWrite::apply` does not carry this; the
                        // console setters have no such return, so the
                        // substitution is reachable here.
                        terrain.textures[index] = if texture.is_nil() {
                            Uuid::from_u128(DEFAULT_TEXTURES[index])
                        } else {
                            texture
                        };
                    }
                }
            }
            Self::Heights { corner, low, high } => {
                // 202-203 parse, then the switch assigns. The two values are
                // read before the corner is tested, so a `set terrain heights`
                // with a bad `<min>` throws at 202 whatever the corner is;
                // that throw is the region's to answer, not this module's.
                let low = terrain_height(f64::from(low));
                let high = terrain_height(f64::from(high));
                if corner == ALL_CORNERS {
                    // 210-219: all four corners, Elevation1 from the low value
                    // and Elevation2 from the high one. The pin's order is SW,
                    // NW, SE, NE and each corner's two fields are adjacent;
                    // the result does not depend on it.
                    for index in 0..terrain.start_heights.len() {
                        terrain.start_heights[index] = low;
                        terrain.height_ranges[index] = high;
                    }
                } else if let Some(index) = corner_index(corner) {
                    // 220-235: one corner. `low` is Elevation1 and `high` is
                    // Elevation2 of it, and the pin checks neither their order
                    // nor their relation.
                    terrain.start_heights[index] = low;
                    terrain.height_ranges[index] = high;
                }
            }
            Self::Water { height } => {
                // 181: `RegionSettings.WaterHeight = selectedheight`, the
                // command's own `double.Parse` answer and not the viewer
                // panel's clamped one. 730's `Math.Clamp` to 100 m is the
                // viewer method's and is not here; the property's own setter
                // clamps to 0 m and 8000 m (`RegionSettings.cs` 346 over
                // `Constants.cs` 62-63), and `clamp_utils` is that
                // `Utils.Clamp<double>`, so a −0.0 lands on the minimum as it
                // does on the pin.
                water.water_height = clamp_utils(height, MIN_WATER, MAX_WATER);
                moved_water = Some(water.clone());
            }
        }
        ConsoleMoved {
            terrain: terrain.clone(),
            water: moved_water,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{MAX_TERRAIN, MIN_TERRAIN};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn seeded() -> TerrainSettings {
        TerrainSettings {
            textures: [id(0xb1), id(0xb2), id(0xb3), id(0xb4)],
            pbr: [id(0xc1), id(0xc2), id(0xc3), id(0xc4)],
            start_heights: [11.0, 12.0, 13.0, 14.0],
            height_ranges: [21.0, 22.0, 23.0, 24.0],
        }
    }

    fn water_model() -> RegionInfoSettings {
        RegionInfoSettings {
            water_height: 20.0,
            ..Default::default()
        }
    }

    /// 109-118 and 147-156: corners 0 to 3 are SW, NW, SE and NE of the set
    /// the command named, and nothing else moves.
    #[test]
    fn a_corner_names_one_slot_of_the_set_it_named() {
        for (corner, slot) in [(0, 0), (1, 1), (2, 2), (3, 3)] {
            let mut terrain = seeded();
            let mut model = water_model();
            let moved = ConsoleWrite::Texture {
                corner,
                texture: id(0xd1),
                pbr: false,
            }
            .apply(&mut terrain, &mut model);
            assert_eq!(moved.terrain.textures[slot], id(0xd1), "classic {corner}");
            assert_eq!(moved.terrain.pbr, seeded().pbr, "pbr untouched at {corner}");
            assert_eq!(moved.terrain.start_heights, seeded().start_heights);
            assert!(moved.water.is_none(), "no water row for a texture write");
        }
        let mut terrain = seeded();
        let mut model = water_model();
        let moved = ConsoleWrite::Texture {
            corner: 2,
            texture: id(0xd2),
            pbr: true,
        }
        .apply(&mut terrain, &mut model);
        assert_eq!(moved.terrain.pbr[2], id(0xd2));
        assert_eq!(
            moved.terrain.textures,
            seeded().textures,
            "classic untouched"
        );
    }

    /// The console has no zero-UUID return, so a nil id reaches the classic
    /// property and takes the region's default (227-254) — which the two
    /// viewer paths never reach, because 637-638 returns first. The PBR
    /// property (257-282) keeps the nil.
    #[test]
    fn a_nil_texture_takes_the_default_on_the_classic_set_only() {
        let mut terrain = seeded();
        let mut model = water_model();
        let moved = ConsoleWrite::Texture {
            corner: 0,
            texture: Uuid::nil(),
            pbr: false,
        }
        .apply(&mut terrain, &mut model);
        assert_eq!(
            moved.terrain.textures[0],
            Uuid::from_u128(DEFAULT_TEXTURES[0]),
            "the classic property's own substitution"
        );

        let mut terrain = seeded();
        let mut model = water_model();
        let moved = ConsoleWrite::Texture {
            corner: 0,
            texture: Uuid::nil(),
            pbr: true,
        }
        .apply(&mut terrain, &mut model);
        assert_eq!(
            moved.terrain.pbr[0],
            Uuid::nil(),
            "the PBR property keeps it"
        );
    }

    /// 106-120 has no `default:`, so a corner outside 0 to 3 assigns nothing
    /// and the tail still runs — the model comes back unchanged, not refused.
    /// This is the one place the console and the viewer methods part company:
    /// `TerrainWrite::apply` answers `Ignored` for the same corner.
    #[test]
    fn a_corner_outside_the_cases_leaves_the_model_and_runs_the_tail() {
        for corner in [4, -1, i32::MAX, i32::MIN] {
            let mut terrain = seeded();
            let mut model = water_model();
            let moved = ConsoleWrite::Texture {
                corner,
                texture: id(0xd1),
                pbr: false,
            }
            .apply(&mut terrain, &mut model);
            assert_eq!(moved.terrain, seeded(), "corner {corner} assigns nothing");
            assert!(moved.water.is_none());
        }
    }

    /// 210-219: −1 is all four corners, Elevation1 from `<min>` and Elevation2
    /// from `<max>`. The viewer methods' corner has no such case and answers
    /// `Ignored` for it.
    #[test]
    fn corner_minus_one_sets_all_four_height_corners() {
        let mut terrain = seeded();
        let mut model = water_model();
        let moved = ConsoleWrite::Heights {
            corner: ALL_CORNERS,
            low: 5.5,
            high: 66.25,
        }
        .apply(&mut terrain, &mut model);
        assert_eq!(moved.terrain.start_heights, [5.5; 4]);
        assert_eq!(moved.terrain.height_ranges, [66.25; 4]);
        assert_eq!(moved.terrain.textures, seeded().textures);
        assert_eq!(moved.terrain.pbr, seeded().pbr);
    }

    /// 220-235: one corner, and the order of `<min>` and `<max>` is not
    /// checked, so a high below a low is stored as it stands.
    #[test]
    fn one_corner_takes_its_pair_and_the_order_is_not_checked() {
        let mut terrain = seeded();
        let mut model = water_model();
        let moved = ConsoleWrite::Heights {
            corner: 1,
            low: 90.0,
            high: 10.0,
        }
        .apply(&mut terrain, &mut model);
        assert_eq!(moved.terrain.start_heights, [11.0, 90.0, 13.0, 14.0]);
        assert_eq!(moved.terrain.height_ranges, [21.0, 10.0, 23.0, 24.0]);
    }

    /// The property's clamp, not the command's: the console setter clamps
    /// nothing itself, and −100 m and 4000 m are `Constants.MinTerrainHeightmap`
    /// and `MaxTerrainHeightmap` (`Constants.cs` 60-61). A NaN ranks above
    /// every value, as `Double.CompareTo` does, and returns the maximum — the
    /// rank [`crate::settings::clamp_csharp`] already measures for the load.
    #[test]
    fn the_elevation_properties_clamp_what_the_console_command_does_not() {
        let mut terrain = seeded();
        let mut model = water_model();
        let moved = ConsoleWrite::Heights {
            corner: 0,
            low: -5000.0,
            high: 9.0e8,
        }
        .apply(&mut terrain, &mut model);
        assert_eq!(moved.terrain.start_heights[0], MIN_TERRAIN);
        assert_eq!(moved.terrain.height_ranges[0], MAX_TERRAIN);

        let mut terrain = seeded();
        let mut model = water_model();
        let moved = ConsoleWrite::Heights {
            corner: ALL_CORNERS,
            low: f32::NAN,
            high: f32::INFINITY,
        }
        .apply(&mut terrain, &mut model);
        assert_eq!(moved.terrain.start_heights, [MAX_TERRAIN; 4]);
        assert_eq!(moved.terrain.height_ranges, [MAX_TERRAIN; 4]);
    }

    /// 177 and 181: the command saves the number it was given. The viewer
    /// panel's 100 m (`EstateManagementModule.cs` 67, 730) is not applied, so
    /// 250 m is stored as 250 m; the property's own bounds are 0 m and 8000 m
    /// (`Constants.cs` 62-63), so −5 and 9000 land on those.
    #[test]
    fn the_water_command_saves_what_it_was_given_up_to_the_property() {
        for (given, stored) in [
            (20.0, 20.0),
            (250.0, 250.0),
            (100.0, 100.0),
            (0.0, 0.0),
            (-5.0, MIN_WATER),
            (-0.0, MIN_WATER),
            (8000.0, MAX_WATER),
            (9000.0, MAX_WATER),
            (1.5e3, 1.5e3),
        ] {
            let mut terrain = seeded();
            let mut model = water_model();
            model.water_height = 33.0;
            let moved = ConsoleWrite::Water { height: given }.apply(&mut terrain, &mut model);
            let done = moved.water.expect("the water write carries the model");
            assert_eq!(done.water_height, stored, "given {given}");
            assert_eq!(
                moved.terrain,
                seeded(),
                "the water command moves no terrain"
            );
        }
    }

    /// The water write answers the whole water model, so the worker stores the
    /// row the pin's `Save()` would write and not the command's one field.
    #[test]
    fn the_water_write_carries_the_whole_water_model() {
        let mut terrain = seeded();
        let mut model = water_model();
        model.terrain_raise_limit = 100.0;
        model.terrain_lower_limit = -100.0;
        let moved = ConsoleWrite::Water { height: 42.0 }.apply(&mut terrain, &mut model);
        let done = moved.water.expect("the water write carries the model");
        assert_eq!(done.water_height, 42.0);
        assert_eq!(done.terrain_raise_limit, 100.0);
        assert_eq!(done.terrain_lower_limit, -100.0);
    }

    /// The three terrain setters never reach the water model, so the worker
    /// stores no water row for them and the pin's row keeps whatever it held.
    #[test]
    fn the_terrain_setters_leave_the_water_model_alone() {
        for write in [
            ConsoleWrite::Texture {
                corner: 0,
                texture: id(0xd1),
                pbr: false,
            },
            ConsoleWrite::Heights {
                corner: 0,
                low: 1.0,
                high: 2.0,
            },
        ] {
            let mut terrain = seeded();
            let mut model = water_model();
            model.water_height = 77.0;
            let before = model.clone();
            let moved = write.apply(&mut terrain, &mut model);
            assert!(moved.water.is_none());
            assert_eq!(model, before, "the whole water model is not touched");
        }
    }
}
