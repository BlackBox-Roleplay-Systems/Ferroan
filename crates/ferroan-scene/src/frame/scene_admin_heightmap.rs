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
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//     (LoadFromFile 355-400: the size gate 366-371, the `LogDebug` 372, the
//      channel assignment 373-374 and `UpdateBakedMap()` 375; LoadFromStream
//      440-443 and 450-478: the zero-vector forward at 442, the ungated
//      `m_channel.Merge` at 462 and `UpdateBakedMap()` at 463; SaveToFile
//      406-427: the `m_channel` source the save's gate 412 and write 414
//      walk; UpdateBakedMap 752-758)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The frame half of the Q734 admin heightmap install: the gate a load goes
//! through, the queue the answered request leaves, and the apply the run
//! loop's drain calls.
//!
//! The pin's `TerrainModule.LoadFromFile` (355-400) decodes, gates and
//! assigns inside one `lock(m_scene)`, and its `LoadFromStream` (440-478)
//! decodes and merges the same way with no size gate; `SaveToFile` (406-427)
//! reads `m_channel` as its source. Ferroan splits the three across the
//! threads the region runs on: the body fetches and decodes the channel
//! ([`crate::terrain_formats`]'s `load_from_file` and `decode_from_stream`),
//! the frame gates the decoded channel against the live map and queues the
//! install here, and [`super::run`]'s drain applies it after `answer` — the
//! map is a local of that loop and `answer` holds it immutably (D39), so the
//! same iteration is as close to the pin's synchronous order as the threads
//! allow.
//!
//! The gate's target is a divergence the pin cannot show: the pin compares
//! against `m_scene.RegionInfo.RegionSizeX/Y` (366-368), figures `[Startup]`
//! forces to 256 (P2.0d), and its module always holds a channel after
//! `AddRegion` (243-250). Ferroan compares against the live map's own
//! dimensions, or `walk::DEFAULT_EXTENT` — the same 256 — when the region
//! holds no map at all, which is the store having no `terrain` row. A replace
//! against no map therefore installs the channel as `Some` where the pin's
//! assignment would have had a channel to replace; the merge against no map
//! refuses, standing in for the null-reference the pin's `m_channel.Merge`
//! (462) would throw on a null channel, which the body maps to its own text.
//! `docs/found/Q734.md` records both.
//!
//! The apply is `UpdateBakedMap`'s counterpart (752-758, Q624): the baked
//! copy, the terrain layers and the region's extent all re-read off the map
//! the install left, and the baked row posts as `apply_bake_terrain` does for
//! the startup baseline. No physics field is resubmitted — the pin's
//! `UpdateBakedMap` touches no physics, and the frame's startup terrain
//! submission is one-time (Q217).
//!
//! The queue is one slot because the run loop answers one request per
//! iteration and drains after each: a second install cannot arrive before the
//! first lands, and admin installs never arrive through `drain_inbound`, the
//! path script posts take.

use super::*;

use crate::merge;

/// The install an admin heightmap load answers and the frame loop applies
/// (Q734): `TerrainModule.LoadFromFile`'s channel assignment (355-400) and
/// `LoadFromStream`'s merge (440-478).
#[derive(Debug)]
pub enum HeightmapInstall {
    /// `LoadFromFile`'s `m_scene.Heightmap = channel; m_channel = channel;`
    /// (373-374): the whole live channel is replaced.
    Replace(Heightmap),
    /// `LoadFromStream`'s `m_channel.Merge(channel, Vector3.Zero, 0f,
    /// Vector2.Zero)` (442, 462): the decoded channel's cells are written
    /// into the live channel at their own offsets, the pin's two-argument
    /// overload's zero vectors — [`crate::merge::merge`]'s zero-rotation
    /// branch, which assigns the incoming height to every in-bounds cell
    /// rather than adding to it.
    Merge(Heightmap),
}

/// The gate's verdict (Q734): the body maps each to the pin's own throw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeightmapInstallRefusal {
    /// `LoadFromFile`'s size gate (366-371): the decoded channel is not the
    /// region's size, and the refusal carries the gate's own target — the
    /// figures the pin's `ArgumentException` names at 369-370.
    WrongSize { width: i32, height: i32 },
    /// `LoadFromStream`'s null channel: the pin merges into `m_channel`
    /// whatever it holds, and a merge onto a null channel is the
    /// null-reference the body reports. The pin's module always holds a
    /// channel after its first load; Ferroan's region can hold no map at all
    /// when the store has no `terrain` row.
    NoChannel,
}

impl Scene {
    /// The install half of the admin heightmap load (Q734): the gate against
    /// the live map, then the queue [`super::run`]'s drain takes. The answer
    /// is the gate's verdict alone; the install waits for the drain, because
    /// `answer` holds the loop's map immutably (D39). One slot is enough: the
    /// loop answers one request per iteration and drains after each.
    pub(super) fn admin_install_heightmap(
        &mut self,
        install: HeightmapInstall,
        map: Option<&Heightmap>,
    ) -> Result<(), HeightmapInstallRefusal> {
        gate(&install, map)?;
        self.pending_terrain_install = Some(install);
        Ok(())
    }
}

/// `LoadFromFile`'s gate (366-371) for a replace and the null-channel test
/// for a merge: the pin compares against `RegionInfo.RegionSizeX/Y`, which
/// `[Startup]` forces to 256 (P2.0d); Ferroan compares against the live
/// map's own dimensions, or `walk::DEFAULT_EXTENT` — the same 256 — when the
/// region holds no map. The merge path carries no size gate at the pin
/// (462), and none here.
fn gate(
    install: &HeightmapInstall,
    map: Option<&Heightmap>,
) -> Result<(), HeightmapInstallRefusal> {
    match install {
        HeightmapInstall::Replace(decoded) => {
            let (width, height) = match map {
                Some(map) => (map.width(), map.height()),
                None => (walk::DEFAULT_EXTENT as i32, walk::DEFAULT_EXTENT as i32),
            };
            if decoded.width() != width || decoded.height() != height {
                return Err(HeightmapInstallRefusal::WrongSize { width, height });
            }
            Ok(())
        }
        HeightmapInstall::Merge(_) => {
            if map.is_none() {
                return Err(HeightmapInstallRefusal::NoChannel);
            }
            Ok(())
        }
    }
}

/// The drain's apply (Q734): the install lands on the loop's map, then the
/// layers, the region's extent and the baked copy re-read off what it left —
/// `UpdateBakedMap` (752-758) and the extent's one start read, whose Q153c
/// comment in [`super::run`] now carries the exception this is. No physics
/// field is resubmitted: the pin's `UpdateBakedMap` touches no physics, and
/// the frame's startup terrain submission is one-time (Q217).
pub(super) fn apply_install(
    map: &mut Option<Heightmap>,
    layers: &mut Vec<TerrainLayer>,
    scene: &mut Scene,
    install: HeightmapInstall,
) {
    match install {
        HeightmapInstall::Replace(decoded) => *map = Some(decoded),
        HeightmapInstall::Merge(decoded) => {
            // The gate refused the null channel at the answer, so the map is
            // present here; the `if let` keeps the merge total without an
            // unwrap.
            if let Some(map) = map.as_mut() {
                merge::merge(map, &decoded, [0.0; 3], 0.0, [0.0; 2]);
            }
        }
    }
    *layers = map.as_ref().map(compress::land_layers).unwrap_or_default();
    scene.character_extent = character::region_extent(map.as_ref());
    scene.apply_bake_terrain(map.as_ref());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(width: i32, height: i32, value: f32) -> Heightmap {
        let count = usize::try_from(width)
            .expect("a width")
            .saturating_mul(usize::try_from(height).expect("a height"));
        Heightmap::from_cells(width, height, vec![value; count])
    }

    /// `LoadFromFile`'s gate (366-371): a replace against a live map compares
    /// with the map's own dimensions, and the refusal names them.
    #[test]
    fn a_replace_gates_against_the_live_map_and_names_its_target() {
        let live = map(4, 4, 0.0);
        assert_eq!(
            gate(&HeightmapInstall::Replace(map(256, 256, 0.0)), Some(&live)),
            Err(HeightmapInstallRefusal::WrongSize {
                width: 4,
                height: 4
            })
        );
        assert_eq!(
            gate(&HeightmapInstall::Replace(map(4, 4, 1.0)), Some(&live)),
            Ok(())
        );
    }

    /// The no-map gate: the region's extent stands in for `RegionInfo`'s
    /// forced 256 (P2.0d), so a 256-metre replace passes and a small one is
    /// the size refusal at 256 x 256.
    #[test]
    fn a_replace_with_no_map_gates_against_the_default_extent() {
        assert_eq!(
            gate(&HeightmapInstall::Replace(map(256, 256, 0.0)), None),
            Ok(())
        );
        assert_eq!(
            gate(&HeightmapInstall::Replace(map(4, 4, 0.0)), None),
            Err(HeightmapInstallRefusal::WrongSize {
                width: 256,
                height: 256
            })
        );
    }

    /// The merge path carries no size gate (462) — only the null channel
    /// refuses, standing in for the pin's null-reference.
    #[test]
    fn a_merge_gates_only_on_a_missing_channel() {
        let live = map(4, 4, 0.0);
        assert_eq!(
            gate(&HeightmapInstall::Merge(map(4, 4, 1.0)), None),
            Err(HeightmapInstallRefusal::NoChannel)
        );
        assert_eq!(
            gate(&HeightmapInstall::Merge(map(256, 256, 1.0)), Some(&live)),
            Ok(())
        );
    }
}
