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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (sendRegionHandshakeToAll 205-208, SetEstateTerrainBaseTexture 635-683,
//      SetEstateTerrainTextureHeights 686-712, SendRegionHandshake 2211-2214)
//   Source/OpenSim.Framework/RegionSettings.cs (the terrain texture and
//     elevation properties 225-339)
//   Source/OpenSim.Framework/Constants.cs (MinTerrainHeightmap 60,
//     MaxTerrainHeightmap 61)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendRegionHandshake 930-1049)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The clamp the elevation properties make is measured, not read:
// fixtures/region-write/cases/terrain260.txt carries the pin's own
// `RegionSettings` assignments, generated at that pin through
// tools/region-write-oracle.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The terrain half of `Scene.RegionInfo.RegionSettings` a viewer write moves
//! (Q621), and the packet the write resends.
//!
//! `SetEstateTerrainBaseTexture` (`EstateManagementModule.cs` 635-683) and
//! `SetEstateTerrainTextureHeights` (686-712) are the two viewer terrain
//! writes. Both assign one corner of `RegionSettings`, then run the same three
//! tail steps: `RegionSettings.Save()`, `TriggerRegionInfoChange()` and
//! `sendRegionHandshakeToAll()` (205-208), which is
//! `Scene.ForEachClient(SendRegionHandshake)` and so reaches every client the
//! `ClientManager` holds, root and child, with no hide check.
//!
//! The pin's `RegionSettings` is one object and its properties are not plain
//! fields: `Elevation1SW` to `Elevation2NE` (286-339) clamp to
//! `Constants.MinTerrainHeightmap` and `MaxTerrainHeightmap`
//! (`Constants.cs` 60-61, −100 m and 4000 m), and `TerrainTexture1` to `_4`
//! (225-254) replace a zero UUID with the region's default texture while
//! `TerrainPBR1` to `_4` (257-282) do not. [`TerrainWrite::apply`] is that
//! assignment, clamp and rule included; the fixture's `terrain260` rows are
//! the pin's own answers for the clamp. The classic substitution is
//! unreachable from either viewer path — both return on a zero UUID first
//! (637-638) — so [`TerrainWrite::apply`] does not carry it, and the console
//! setter (228-253), which is not this row, keeps its own.
//!
//! The handshake packet itself is built by the region, which owns the
//! `HandshakeConfig` the circuit sends at login: [`HandshakeBuilder`] is that
//! seam. The frame owns the fan-out, because `Scene.ForEachClient` does, and
//! the circuit owns the socket.
//!
//! # Divergences
//!
//! [docs/found/Q621.md](../../../docs/found/Q621.md) records every departure
//! this module makes from the pin.

use std::sync::Arc;

use ferroan_protocol::msgs;
use uuid::Uuid;

use crate::settings::{DEFAULT_TEXTURES, MAX_TERRAIN, MIN_TERRAIN, RegionSettings, clamp_csharp};

/// The live terrain fields of `Scene.RegionInfo.RegionSettings` (Q621).
///
/// [`crate::region_info::RegionInfoSettings`] is the `RegionInfo` packet's half
/// of the same object and does not carry these; the stored row
/// ([`RegionSettings`]) is the persistence half. This is the half the two
/// viewer terrain writes move and the resent handshake reads, installed from
/// the loaded row before logins.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainSettings {
    /// `TerrainTexture1` to `_4` (`RegionSettings.cs` 225-254).
    pub textures: [Uuid; 4],
    /// `TerrainPBR1` to `_4` (257-282).
    pub pbr: [Uuid; 4],
    /// `Elevation1SW`, `_NW`, `_SE`, `_NE` (`RegionSettings.cs` 286-339,
    /// declared NW, NE and SE before SW), the wire order the handshake sends
    /// (996-1002).
    pub start_heights: [f64; 4],
    /// `Elevation2SW`, `_NW`, `_SE`, `_NE` (286-339). It is not Elevation2
    /// minus Elevation1; the pin sends it as it stands (1004-1010).
    pub height_ranges: [f64; 4],
}

impl Default for TerrainSettings {
    /// A region whose store gave nothing: the four default terrain textures on
    /// both sets and the fresh elevation pair.
    ///
    /// Neither set is a Ferroan choice. A nil `TerrainTexture` takes
    /// `DEFAULT_TERRAIN_TEXTURE_n` through its setter (`RegionSettings.cs` 230,
    /// 238, 246, 254; the constants at 109-112), and a row whose four
    /// `TerrainPBR` are all nil takes the classics in their place (`Scene.cs`
    /// 923-931) — the fill `crate::settings` applies on load, measured by
    /// `regionstore_empty_pbr_matches_the_csharp_scene_save` against
    /// `fixtures/regionstore/settings.json`. The elevations are
    /// `RegionSettings.cs` 286-340, and the test below reads the eight and the
    /// four detail ids off the capture. `HandshakeConfig::for_region`
    /// (`ferroan-client`) is the same region written by the other builder, and
    /// `ferroan-region`'s `the_default_and_the_login_config_start_from_one_region`
    /// asserts the two agree.
    fn default() -> Self {
        let textures = DEFAULT_TEXTURES.map(Uuid::from_u128);
        Self {
            textures,
            pbr: textures,
            start_heights: [10.0; 4],
            height_ranges: [60.0; 4],
        }
    }
}

impl TerrainSettings {
    /// The loaded row's terrain fields, with the clamps and the substitution
    /// its load already applied.
    pub fn from_stored(settings: &RegionSettings) -> Self {
        Self {
            textures: settings.terrain_textures,
            pbr: settings.terrain_pbr,
            start_heights: settings.terrain_start_heights,
            height_ranges: settings.terrain_height_ranges,
        }
    }
}

/// One viewer terrain write (Q621), already converted at the circuit and
/// already past the pin's `CanIssueEstateCommand` gate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TerrainWrite {
    /// `SetEstateTerrainBaseTexture` (635-683): `texture` at `corner`, into
    /// the PBR set when the requesting viewer carried `ViewerFlags.TPBR`
    /// (640) and into the classic set otherwise.
    Texture {
        /// The packet's corner, 0 to 3 (`LLClientView.cs` 11065).
        corner: i32,
        /// The texture id the packet named (11066).
        texture: Uuid,
        /// `(remoteClient.ViewerFlags & ViewerFlags.TPBR) != 0` (640).
        pbr: bool,
    },
    /// `SetEstateTerrainTextureHeights` (686-712): `low` and `high` at
    /// `corner`. The method clamps neither; the elevation property does.
    Heights {
        /// The packet's corner, 0 to 3 (`LLClientView.cs` 11083).
        corner: i32,
        /// `Convert.ToSingle(splitField[1], en-US)` (11084).
        low: f32,
        /// `Convert.ToSingle(splitField[2], en-US)` (11085).
        high: f32,
    },
}

/// What applying one write did to the settings.
#[derive(Clone, Debug, PartialEq)]
pub enum TerrainApplied {
    /// The settings moved, so the pin's `Save()`, trigger and
    /// `sendRegionHandshakeToAll()` run. The answer is the post-write state,
    /// which the region's worker persists and hands to the handshake builder.
    Moved(TerrainSettings),
    /// The pin returned before the assignment: a zero UUID (637-638) or a
    /// corner outside 0 to 3 (656-657, 676-677, 706-707). Nothing is stored
    /// and no handshake goes out.
    Ignored,
}

impl TerrainWrite {
    /// The write onto the live settings, in the pin's order: the zero-UUID
    /// return first (637-638), then the PBR-or-classic branch (640-679) or the
    /// corner switch (688-708), then the elevation property's clamp.
    pub fn apply(self, settings: &mut TerrainSettings) -> TerrainApplied {
        match self {
            Self::Texture {
                corner,
                texture,
                pbr,
            } => {
                // 637-638: `if (texture.IsZero()) return;`
                if texture.is_nil() {
                    return TerrainApplied::Ignored;
                }
                let Some(index) = corner_index(corner) else {
                    // The `default: return;` of both switches (656-657,
                    // 676-677), which is before the tail steps.
                    return TerrainApplied::Ignored;
                };
                // 642-658 and 662-678: the PBR set when the viewer carried the
                // flag, the classic set otherwise. `TerrainTexture1` to `_4`
                // (227-254) would replace a zero with the default, which 637
                // has already refused, so the id is assigned as it stands.
                let set = if pbr {
                    &mut settings.pbr
                } else {
                    &mut settings.textures
                };
                set[index] = texture;
                TerrainApplied::Moved(settings.clone())
            }
            Self::Heights { corner, low, high } => {
                let Some(index) = corner_index(corner) else {
                    // 706-707: the `default: return;`.
                    return TerrainApplied::Ignored;
                };
                // The method assigns the properties, whose setters clamp
                // (`RegionSettings.cs` 290, 297, 304, 311, 318, 325, 332,
                // 339). `low` is Elevation1 and `high` is Elevation2 of the
                // same corner; the pin checks neither their order nor their
                // relation, and sends Elevation2 as it stands (1004-1010).
                settings.start_heights[index] = terrain_height(f64::from(low));
                settings.height_ranges[index] = terrain_height(f64::from(high));
                TerrainApplied::Moved(settings.clone())
            }
        }
    }
}

/// The pin's corner, 0 to 3, as an index; `None` is its `default:`.
///
/// The console setters (Q727) reach this too: `EstateManagementCommands.cs`
/// 106-120 and 220-235 carry the same four cases, and 210-219 adds −1 for all
/// four, which [`crate::estate_console::ALL_CORNERS`] tests before this is
/// called.
pub(crate) fn corner_index(corner: i32) -> Option<usize> {
    usize::try_from(corner).ok().filter(|index| *index < 4)
}

/// One elevation assignment: `Utils.Clamp(value,
/// Constants.MinTerrainHeightmap, Constants.MaxTerrainHeightmap)` as the eight
/// elevation properties run it (`RegionSettings.cs` 290, 297, 304, 311, 318,
/// 325, 332, 339; `Constants.cs` 60-61). [`clamp_csharp`] is the pin's
/// comparison, already measured for the settings load; a NaN ranks above every
/// value there and so returns the maximum.
///
/// A packet can hand the clamp a NaN or an infinity, and the clamp answers the
/// maximum for both. `Convert.ToSingle` under `Float | AllowThousands` takes
/// the culture's `nan` symbol word
/// (`fixtures/region-write/cases/terrain260.txt`, the
/// `terrain260 single [nan]` and `[1e400]` rows) and saturates past the `float`
/// range, so a field of `nan` or `1e400` reaches the property;
/// `terrain260 heights low_nan` and `high_infinite` are the pin's own answers,
/// 4000 for each.
pub(crate) fn terrain_height(value: f64) -> f64 {
    clamp_csharp(value, MIN_TERRAIN, MAX_TERRAIN)
}

/// `LLClientView.SendRegionHandshake`'s packet for one agent (Q621).
///
/// The region installs this: it owns the `HandshakeConfig` the circuit sends at
/// login, the estate owner the `isEstateManager` byte compares against (938)
/// and the caps registry that holds each viewer's terrain-PBR flag (972). The
/// frame calls it once per open client, on the frame thread, and queues what it
/// answers.
///
/// `agent` is the viewer's id. `terrain` is the post-write settings.
pub type HandshakeBuilder =
    Arc<dyn Fn(Uuid, &TerrainSettings) -> msgs::RegionHandshake + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;

    /// The default is the pin's fresh region, and the capture measures it.
    ///
    /// `RegionSettings.cs` 286-340 declares all four `Elevation1*` at 10 and
    /// all four `Elevation2*` at 60, and the C# region's own handshake —
    /// `fixtures/circuit/region-handshake.bin`, whose manifest records
    /// `terrain_start_heights` and `terrain_height_ranges` — carries those eight
    /// values and its own four detail ids on the wire. A region whose store gave
    /// nothing starts from this default, so none of it is a Ferroan choice, and
    /// reading the values off the capture rather than off `Default`'s own
    /// literals is what makes each assertion below able to fail. The `pbr` half
    /// has no capture to read: the pin's `TerrainPBR1` to `_4` start at
    /// `UUID.Zero` (257-282) and only the fill at `Scene.cs` 923-931 puts the
    /// classics in their place, which `crate::settings` measures in
    /// `regionstore_empty_pbr_matches_the_csharp_scene_save`. So this test does
    /// not assert it, and `ferroan-region`'s cross-crate test pins it against
    /// `HandshakeConfig::for_region`, the other place the pair is written.
    #[test]
    fn the_default_is_the_fresh_region_the_handshake_starts_from() {
        let capture = include_bytes!("../../../fixtures/circuit/region-handshake.bin");
        let packet = ferroan_protocol::packet::parse_packet(capture).expect("the capture parses");
        let sent = packet
            .decode::<msgs::RegionHandshake>()
            .expect("the capture is a RegionHandshake");
        let settings = TerrainSettings::default();

        // 286-340 and the wire's eight elevations, SW, NW, SE, NE.
        let heights = [
            sent.region_info.terrain_start_height00,
            sent.region_info.terrain_start_height01,
            sent.region_info.terrain_start_height10,
            sent.region_info.terrain_start_height11,
        ];
        let ranges = [
            sent.region_info.terrain_height_range00,
            sent.region_info.terrain_height_range01,
            sent.region_info.terrain_height_range10,
            sent.region_info.terrain_height_range11,
        ];
        for index in 0..4 {
            assert_eq!(
                settings.start_heights[index], heights[index] as f64,
                "Elevation1 corner {index}"
            );
            assert_eq!(
                settings.height_ranges[index], ranges[index] as f64,
                "Elevation2 corner {index}"
            );
        }
        // 225-254: the capture's four detail ids, which `DEFAULT_TEXTURES`
        // also carries.
        let details = [
            sent.region_info.terrain_detail0,
            sent.region_info.terrain_detail1,
            sent.region_info.terrain_detail2,
            sent.region_info.terrain_detail3,
        ];
        for index in 0..4 {
            assert_eq!(settings.textures[index], details[index], "corner {index}");
        }
    }

    #[test]
    fn a_corner_picks_the_same_field_the_pin_names() {
        // 643-678: level 0 to 3 are TerrainPBR1 to _4 or TerrainTexture1 to _4.
        for corner in 0..4i32 {
            let mut settings = TerrainSettings::default();
            let texture = Uuid::from_u128(0x1000 + u128::try_from(corner).unwrap_or(0));
            let TerrainApplied::Moved(moved) = TerrainWrite::Texture {
                corner,
                texture,
                pbr: false,
            }
            .apply(&mut settings) else {
                panic!("corner {corner} assigns");
            };
            assert_eq!(moved.textures[usize::try_from(corner).unwrap()], texture);
            assert_eq!(moved.pbr, TerrainSettings::default().pbr);
        }
    }

    #[test]
    fn a_corner_outside_zero_to_three_assigns_nothing() {
        // 656-657 and 676-677: the `default: return;` is before the tail.
        let mut settings = TerrainSettings::default();
        for corner in [i32::MIN, -1, 4, i32::MAX] {
            assert_eq!(
                TerrainWrite::Texture {
                    corner,
                    texture: Uuid::from_u128(7),
                    pbr: false,
                }
                .apply(&mut settings),
                TerrainApplied::Ignored
            );
            assert_eq!(
                TerrainWrite::Heights {
                    corner,
                    low: 1.0,
                    high: 2.0,
                }
                .apply(&mut settings),
                TerrainApplied::Ignored
            );
        }
        assert_eq!(settings, TerrainSettings::default());
    }

    #[test]
    fn a_zero_uuid_is_ignored_before_the_corner() {
        // 637-638: the zero check is the first statement, so a zero at a corner
        // that would not assign is refused the same way.
        let mut settings = TerrainSettings::default();
        for corner in [0, 3, 9] {
            assert_eq!(
                TerrainWrite::Texture {
                    corner,
                    texture: Uuid::nil(),
                    pbr: true,
                }
                .apply(&mut settings),
                TerrainApplied::Ignored
            );
        }
        assert_eq!(settings, TerrainSettings::default());
    }

    #[test]
    fn the_viewer_flag_picks_the_set() {
        // 640: `(remoteClient.ViewerFlags & ViewerFlags.TPBR) != 0`.
        let texture = Uuid::from_u128(0xabad);
        let mut pbr_viewer = TerrainSettings::default();
        let TerrainApplied::Moved(moved) = TerrainWrite::Texture {
            corner: 2,
            texture,
            pbr: true,
        }
        .apply(&mut pbr_viewer) else {
            panic!("a PBR viewer assigns");
        };
        assert_eq!(moved.pbr[2], texture);
        assert_ne!(moved.textures[2], texture);

        let mut plain_viewer = TerrainSettings::default();
        let TerrainApplied::Moved(moved) = TerrainWrite::Texture {
            corner: 2,
            texture,
            pbr: false,
        }
        .apply(&mut plain_viewer) else {
            panic!("an ordinary viewer assigns");
        };
        assert_eq!(moved.textures[2], texture);
        assert_ne!(moved.pbr[2], texture);
    }

    #[test]
    fn heights_land_on_their_own_corner_and_clamp_to_the_constants() {
        // 688-708: corner 0 is SW, 1 NW, 2 SE, 3 NE, in both the Elevation1
        // and the Elevation2 field.
        let mut settings = TerrainSettings::default();
        let TerrainApplied::Moved(moved) = TerrainWrite::Heights {
            corner: 1,
            low: -250.0,
            high: 9_000_000.0,
        }
        .apply(&mut settings) else {
            panic!("a corner assigns");
        };
        assert_eq!(moved.start_heights[1], MIN_TERRAIN, "−250 clamps to −100");
        assert_eq!(moved.height_ranges[1], MAX_TERRAIN, "9e6 clamps to 4000");
        assert_eq!(moved.start_heights[0], 10.0, "the other corners stay");
        assert_eq!(moved.height_ranges[3], 60.0);
        settings = moved;

        // The method clamps nothing itself, so a value inside the range is the
        // value, and the two heights of one corner are independent.
        let TerrainApplied::Moved(moved) = TerrainWrite::Heights {
            corner: 3,
            low: 12.5,
            high: -3.25,
        }
        .apply(&mut settings) else {
            panic!("a corner assigns");
        };
        assert_eq!(moved.start_heights[3], 12.5);
        assert_eq!(moved.height_ranges[3], -3.25);
    }

    #[test]
    fn a_height_past_the_constants_clamps_and_one_inside_stays() {
        // The property setter is the only clamp on this path: the method
        // itself (686-712) checks nothing, so 5000 arrives as 4000 and 12.5
        // arrives as 12.5. The fixture's `terrain260 heights low_below`,
        // `low_above`, `high_below` and `high_above` rows are the pin's own
        // assignments, and `low_nan` and `high_infinite` are the two forms a
        // packet can produce that the clamp answers the maximum for.
        assert_eq!(terrain_height(5000.0), MAX_TERRAIN);
        assert_eq!(terrain_height(-5000.0), MIN_TERRAIN);
        assert_eq!(terrain_height(12.5), 12.5);
        assert_eq!(terrain_height(f64::NAN), MAX_TERRAIN, "the pin's ranking");
    }
}
