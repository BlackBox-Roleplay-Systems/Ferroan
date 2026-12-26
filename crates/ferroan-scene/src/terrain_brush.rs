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
//     (StandardTerrainEffects 50-66, client_OnModifyTerrain 1365-1543 — its
//     point branch 1380-1431, its flood branch 1433-1533, its finally
//     1537-1541, EnforceEstateLimits 1052-1071, LimitChannelChanges
//     1078-1114, InstallDefaultEffects 706-746 and the empty StoreUndoState
//     1564-1566)
//   Source/OpenSim.Region.CoreModules/World/Terrain/PaintBrushes/
//     (FlattenSphere.cs, RaiseSphere.cs, LowerSphere.cs, SmoothSphere.cs,
//     NoiseSphere.cs and RevertSphere.cs, each PaintEffect)
//   Source/OpenSim.Region.CoreModules/World/Terrain/FloodBrushes/
//     (FlattenArea.cs, RaiseArea.cs, LowerArea.cs, SmoothArea.cs,
//     NoiseArea.cs and RevertArea.cs, each FloodEffect)
//   Source/OpenSim.Region.Framework/Scenes/TerrainUtil.cs
//     (PerlinNoise2D 110-122 and the noise family it sums: InterpolatedNoise,
//     SmoothedNoise1, Noise, Interpolate)
//   Source/OpenSim.Framework/Constants.cs (MaxTerrainHeightmap 61, LandUnit 56)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Every file above is byte-identical at Pin9 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// (measured with cmp for this row, the six FloodBrushes files included), which
// is the pin the closing evidence compares against.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The viewer's terrain brushes (P5.18k Q624 and P5.18l Q728): the six
//! `StandardTerrainEffects` in both of their forms — the paint sphere a point
//! brush runs and the flood area a rectangle runs — the estate-limit
//! enforcement a non-god brush runs, and the Perlin noise the `Noise` brushes
//! sum.
//!
//! The frame's handler (`Scene::apply_modify_terrain`) owns the cooldown, the
//! `_modifyLock` gate and the per-block walk; this module owns what the pin's
//! two branches compute once the lock is held — the point branch
//! (1380-1431) through [`point_brush`] and the flood branch (1433-1533)
//! through [`flood_brush`]. Every effect writes through [`write_cell`], which
//! refuses what the pin's channel refuses and otherwise goes through
//! [`Heightmap::assign_cell`], the port of `TerrainData`'s indexer
//! (TerrainData.cs 99-112), so a changed cell taints its 16 m patch exactly
//! where the pin's `m_taints.Set` does, and an unchanged cell — the
//! `distancefactor > 0` refusals, the masked-out cells, the `newz <= 0`
//! clamps, a NaN or an infinity the channel's indexer refuses (TerrainChannel.cs
//! 150-155) — writes nothing and taints nothing.

use crate::height::Heightmap;

/// The pin's `(int)(value + 0.5)` on a float `value`: the sum runs in double
/// (the unsuffixed `0.5` is a double literal), and the cast saturates at both
/// ends of the int range and answers 0 for a NaN — docs/found/Q570.md
/// measures that rule on the pinned runtime, and Rust's `as i32` answers it.
fn half_up(value: f32) -> i32 {
    (f64::from(value) + 0.5) as i32
}

/// `StandardTerrainEffects` (TerrainModule.cs 55-63), the brush byte a
/// viewer's `ModifyBlock.Action` carries. The pin's dictionaries hold these
/// six; any other byte is the unknown action whose debug line (1428-1431)
/// the frame logs.
pub mod effects {
    /// `Flatten`: toward `ModifyBlock.Height`, `FlattenSphere.cs`.
    pub const FLATTEN: u8 = 0;
    /// `Raise`: up by `ModifyBlock.Seconds` as strength, `RaiseSphere.cs`.
    pub const RAISE: u8 = 1;
    /// `Lower`: down, clamped at 0, `LowerSphere.cs`.
    pub const LOWER: u8 = 2;
    /// `Smooth`: toward the local average, `SmoothSphere.cs`.
    pub const SMOOTH: u8 = 3;
    /// `Noise`: Perlin noise added inside the sphere, `NoiseSphere.cs`.
    pub const NOISE: u8 = 4;
    /// `Revert`: toward the baked map, `RevertSphere.cs`.
    pub const REVERT: u8 = 5;
}

/// One `ModifyBlock`'s worth of brush input, as
/// `client_OnModifyTerrain` receives it (TerrainModule.cs 1365): the packet's
/// `ModifyBlock` fields, the `ParcelData` block's four corners and its
/// `LocalID`. `height` is the pin's `rz` (the flatten target), `strength` the
/// pin's `seconds` — the viewer's brush strength rides the `Seconds` field —
/// the point's corners are `west`/`north` and `south`/`east`, and
/// `parcel_local_id` is the pin's `parcelLocalID` (`LLClientView.cs`
/// 9305). The point branch tests `north == south && east == west` before any
/// of this runs and never reads `parcel_local_id`; the flood branch (1471)
/// splits on it, `-1` asking every cell of the selection and any other id
/// asking that one parcel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrushInput {
    pub action: u8,
    pub height: f32,
    pub strength: f32,
    pub brush_size: f32,
    pub north: f32,
    pub west: f32,
    pub south: f32,
    pub east: f32,
    pub parcel_local_id: i32,
}

/// `Constants.MaxTerrainHeightmap` (Constants.cs 61): the flatten target's
/// upper clamp, which `FlattenArea.cs` 41-44 applies before it blends. The
/// point branch's `FlattenSphere` has no such clamp — the two forms of the
/// effect are not the same code.
pub const MAX_TERRAIN_HEIGHT: f32 = 4000.0;

/// What a branch computed, for the frame's log and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrushOutcome {
    /// A known action: the pin reached the mask walk (1382-1427 for the point
    /// branch, 1435-1528 for the flood). An unknown action logs its own debug
    /// line — the brush's at 1428-1431, the flood's at 1529-1532 — and changes
    /// nothing; a walk with no admitted cell paints nothing and runs no estate
    /// limit (the pin's `if (allowed)`, 1416 and 1518).
    pub known_action: bool,
    /// At least one cell was admitted — `CanTerraformLand` on the point
    /// branch's per-cell walk (1409-1413), the named parcel's bitmap on the
    /// flood's (1477-1513) — so the pin painted and enforced (1416-1426,
    /// 1518-1527).
    pub painted: bool,
}

/// The world one brush reads and writes. `may_terraform` is the pin's
/// `m_scene.Permissions.CanTerraformLand(user, new Vector3(x, y, -1))`
/// (PermissionsModule.cs 2029-2072, ported at
/// [`crate::parcels::edit::can_terraform_land`]), asked per cell; `baked` is
/// the pin's `m_baked`, the estate-limit baseline and the `Revert` brush's
/// revert map; the two limits are `(float)RegionSettings.TerrainLowerLimit`
/// and `(float)RegionSettings.TerrainRaiseLimit` (TerrainModule.cs 1081-1082).
pub struct BrushWorld<'a> {
    pub map: &'a mut Heightmap,
    pub baked: &'a Heightmap,
    pub may_terraform: &'a dyn Fn(i32, i32) -> bool,
    /// `bool god = m_scene.Permissions.IsGod(user)` (TerrainModule.cs 1378),
    /// the flag `if (!god) EnforceEstateLimits(...)` (1424-1425) reads — and
    /// **not** the administrator rule the admission fold takes. The facade
    /// answers true when `OnIsAdministrator` has no handler
    /// (Scene.Permissions.cs 883-895), which is a region with no
    /// `DefaultPermissionsModule` (`PermissionsModule.cs` 150-151 returns
    /// before 257 subscribes it), and the loaded module's handler answers
    /// `m_bypassPermissionsValue` under the bypass key (640-643, whose
    /// initializer is true at 82), so both configurations are god for a
    /// stranger and the estate clamp never runs for them.
    pub god: bool,
    pub raise_limit: f32,
    pub lower_limit: f32,
}

/// `client_OnModifyTerrain`'s point branch (TerrainModule.cs 1380-1431) for
/// one block, with the lock and the cooldown already taken by the caller.
///
/// The caller has established `north == south && east == west`; a packet that
/// is not a point belongs to [`flood_brush`] (1433-1533).
pub fn point_brush(input: &BrushInput, world: &mut BrushWorld<'_>) -> BrushOutcome {
    let effect = match input.action {
        effects::FLATTEN => Effect::Flatten,
        effects::RAISE => Effect::Raise,
        effects::LOWER => Effect::Lower,
        effects::SMOOTH => Effect::Smooth,
        effects::NOISE => Effect::Noise,
        effects::REVERT => Effect::Revert,
        _ => {
            // `m_log.LogDebug("Unknown terrain brush type " + action)`
            // (1430). The frame logs the line; nothing here changes.
            return BrushOutcome {
                known_action: false,
                painted: false,
            };
        }
    };

    // The bounds (1388-1401): each corner is the float corner minus or plus
    // the brush size — float arithmetic, both operands float — then `+ 0.5`
    // in double, C#'s unsuffixed `0.5` being a double literal that widens
    // the float sum before it. The `(int)` cast that follows saturates at
    // both ends of the int range and answers 0 for a NaN
    // (docs/found/Q570.md, measured on the pinned runtime), the rule Rust's
    // `as i32` already answers. The X pair reads `west`, the Y pair reads
    // `north` — the pin's own fields, equal to the south/east pair for a
    // point but read as written.
    let width = world.map.width();
    let height = world.map.height();
    let mut start_x = half_up(input.west - input.brush_size);
    if start_x < 0 {
        start_x = 0;
    }
    let mut end_x = half_up(input.west + input.brush_size);
    if end_x >= width {
        end_x = width - 1;
    }
    let mut start_y = half_up(input.north - input.brush_size);
    if start_y < 0 {
        start_y = 0;
    }
    let mut end_y = half_up(input.north + input.brush_size);
    if end_y >= height {
        end_y = height - 1;
    }

    // The allow mask (1384-1415): the pin allocates a full-map `bool[,]` and
    // marks each admitted cell of the bound box; the box-local vector is the
    // same mask, and the `allowed` flag is its any-bit. A NaN bound
    // (`start_x`/`end_x` from a NaN corner) casts to 0 and the clamps still
    // hold, as the pin's casts and clamps do.
    let mut mask = Vec::new();
    let mut allowed = false;
    if start_x <= end_x && start_y <= end_y {
        let box_w = (end_x - start_x + 1) as usize;
        let box_h = (end_y - start_y + 1) as usize;
        mask = vec![false; box_w * box_h];
        for x in start_x..=end_x {
            for y in start_y..=end_y {
                if (world.may_terraform)(x, y) {
                    mask[(y - start_y) as usize * box_w + (x - start_x) as usize] = true;
                    allowed = true;
                }
            }
        }
    }
    if !allowed {
        return BrushOutcome {
            known_action: true,
            painted: false,
        };
    }

    // `StoreUndoState()` (1418) is empty at the pin (1564-1566): the `Revert`
    // effect blends toward `m_baked`, which `RevertSphere` took at
    // construction (714), not toward an undo snapshot. There is nothing to
    // store, so the port stores nothing either.

    let ctx = PaintCtx {
        west: input.west,
        south: input.south,
        height: input.height,
        size: input.brush_size,
        strength: input.strength,
        start_x,
        end_x,
        start_y,
        end_y,
    };
    match effect {
        Effect::Flatten => flatten(&ctx, world.map, &mask),
        Effect::Raise => raise(&ctx, world.map, &mask),
        Effect::Lower => lower(&ctx, world.map, &mask),
        Effect::Smooth => smooth(&ctx, world.map, &mask),
        Effect::Noise => noise(&ctx, world.map, &mask),
        Effect::Revert => revert(&ctx, world, &mask),
    }

    // `if (!god) EnforceEstateLimits(startX, endX, startY, endY)` (1424-1425).
    if !world.god {
        enforce_estate_limits(world, start_x, end_x, start_y, end_y);
    }

    BrushOutcome {
        known_action: true,
        painted: true,
    }
}

/// `parcel.GetLandBitmap()` (TerrainModule.cs 1496-1498) as the flood's walk
/// reads it: the bitmap's two bounds and the per-cell membership
/// `parcelmap[px, py]`.
///
/// The pin's bitmap is the parcel's own `bool[regionSizeX / LandUnit,
/// regionSizeY / LandUnit]` (`LandObject.cs` 346 and 357, the null-scene and
/// the real branch of one constructor; the `LandObject(LandData, Scene)` one at
/// 323-337 allocates no bitmap at all), filled from
/// `LandData.Bitmap` on load (`SetLandBitmapFromByteArray` 1195-1198, reached
/// from `LandManagementModule.IncomingLandObjectFromStorage` 1986-1992) and
/// kept in step with the region's cell grid by every mutation. Ferroan holds
/// one grid for the whole region — [`crate::parcels::ParcelMap`]'s cells, each
/// naming the local id of the parcel that owns it — so the caller answers this
/// from there: the two bounds are the grid's, and a cell belongs to the
/// parcel when the grid names it. A parcel no cell names marks nothing, which
/// is what an all-false bitmap answers too.
pub struct ParcelCells<'a> {
    /// `parcelmap.GetLength(0)` (1497): the bitmap's x bound in cells.
    pub cells_x: i32,
    /// `parcelmap.GetLength(1)` (1498): the bitmap's y bound in cells.
    pub cells_y: i32,
    /// `parcelmap[px, py]` (1509), for the bounds the caller read above.
    pub filled: &'a dyn Fn(i32, i32) -> bool,
}

/// The flood branch's own reads (TerrainModule.cs 1487-1515), beside the
/// [`BrushWorld`] both branches share.
pub struct FloodWorld<'a> {
    /// `m_scene.Permissions.CanTerraformLand(user, new Vector3(-1, -1,
    /// parcelLocalID))` (1487), asked **once** for the parcel the packet names;
    /// the selection's own cells never enter it. The pin resolves that position
    /// through its own encoding (`PermissionsModule.cs` 2043-2053): an id at or
    /// above 0 reaches `GetLandObject(id)`, and a lower one — every id but the
    /// -1 the other arm answers — reaches `GetLandObjectClippedXY(-1, -1)`, the
    /// parcel at the region's south-west cell.
    pub may_terraform: &'a dyn Fn(i32) -> bool,
    /// `m_scene.LandChannel.GetLandObject(parcelLocalID)` (1490-1492), the
    /// interface member `ILandChannel.cs` 78 declares and `LandChannel.cs`
    /// 109-112 hands to the land management module: the
    /// named parcel by its id alone and never clipped, and nothing for an id
    /// the land channel does not hold — which returns the branch before a
    /// single cell is marked.
    pub parcel: Option<ParcelCells<'a>>,
}

/// `client_OnModifyTerrain`'s flood branch (TerrainModule.cs 1433-1533) for
/// one block, with the lock and the cooldown already taken by the caller.
///
/// The caller has established the corners differ (`north != south || east !=
/// west`), which is the pin's own split at 1380.
pub fn flood_brush(
    input: &BrushInput,
    world: &mut BrushWorld<'_>,
    flood: &FloodWorld<'_>,
) -> BrushOutcome {
    let effect = match input.action {
        effects::FLATTEN => Effect::Flatten,
        effects::RAISE => Effect::Raise,
        effects::LOWER => Effect::Lower,
        effects::SMOOTH => Effect::Smooth,
        effects::NOISE => Effect::Noise,
        effects::REVERT => Effect::Revert,
        _ => {
            // `m_log.LogDebug("Unknown terrain flood type " + action)`
            // (1531): the flood branch's own line, not the point branch's
            // (1430). The frame logs it; nothing here changes.
            return BrushOutcome {
                known_action: false,
                painted: false,
            };
        }
    };

    let width = world.map.width();
    let height = world.map.height();

    // The refusal at 1437-1440: a selection with no part in the region changes
    // nothing, because clamped into it the pin would have changed the edge's
    // row or column. Four comparisons, and a NaN corner fails every one of
    // them, so it refuses too — the same nothing the pin's `!(...)` answers.
    // Every return in this branch passes through the `finally` (1535-1542),
    // whose cooldown stamp and lock release the caller's loop already took.
    if !(input.east >= 0.0
        && input.north >= 0.0
        && input.west < width as f32
        && input.south < height as f32)
    {
        return BrushOutcome {
            known_action: true,
            painted: false,
        };
    }

    // The bound box (1445-1468): each corner truncated to an int — `(int)` on a
    // float truncates toward zero and saturates, and answers 0 for a NaN
    // (docs/found/Q570.md), the rule Rust's `as i32` already answers — then
    // clamped into the map, the low corner first and the high second, the
    // pin's if/else-if. This is the plain truncation and not the point
    // branch's `+ 0.5` (1388), so a corner at 12.9 opens the box at 12. The X
    // pair reads `west`/`east`, the Y pair `south`/`north`, as the pin's do.
    let mut start_x = input.west as i32;
    if start_x < 0 {
        start_x = 0;
    } else if start_x >= width {
        start_x = width - 1;
    }
    let mut end_x = input.east as i32;
    if end_x < 0 {
        end_x = 0;
    } else if end_x >= width {
        end_x = width - 1;
    }
    let mut start_y = input.south as i32;
    if start_y < 0 {
        start_y = 0;
    } else if start_y >= height {
        start_y = height - 1;
    }
    let mut end_y = input.north as i32;
    if end_y < 0 {
        end_y = 0;
    } else if end_y >= height {
        end_y = height - 1;
    }

    // The allow mask (1442-1443 and 1470-1516): the pin allocates a full-map
    // `bool[,]` and marks each admitted cell of the bound box; the box-local
    // vector is the same mask, and `allowed` is its any-bit. The allocation is
    // bounded by the box, which the clamps above keep inside the map, so it
    // never exceeds the region's own cell count — one byte per cell, the same
    // bound the point branch's mask takes at 1384-1386. An inverted box
    // (`west` past `east`) allocates nothing and admits nothing, as the pin's
    // empty loops do.
    let mut mask = Vec::new();
    let mut allowed = false;
    if start_x <= end_x && start_y <= end_y {
        let box_w = (end_x - start_x + 1) as usize;
        let box_h = (end_y - start_y + 1) as usize;
        mask = vec![false; box_w * box_h];
        if input.parcel_local_id == -1 {
            // 1471-1484: `parcelLocalID == -1` asks every cell of the selection
            // on its own, and the region's parcels answer it through the
            // clipped lookup — the same fold the point branch runs (1409).
            for x in start_x..=end_x {
                for y in start_y..=end_y {
                    if (world.may_terraform)(x, y) {
                        mask[(y - start_y) as usize * box_w + (x - start_x) as usize] = true;
                        allowed = true;
                    }
                }
            }
        } else {
            // 1487-1492: any other id asks the permission **once**, for the
            // parcel it names, and a refusal — or a parcel the land channel
            // does not hold — returns the whole branch.
            if !(flood.may_terraform)(input.parcel_local_id) {
                return BrushOutcome {
                    known_action: true,
                    painted: false,
                };
            }
            let Some(parcel) = flood.parcel.as_ref() else {
                return BrushOutcome {
                    known_action: true,
                    painted: false,
                };
            };
            // 1494-1515: each metre of the selection by the 4 m cell it is in,
            // so only the parcel's own land changes whatever the selection's
            // alignment. The two `break`s are the pin's: the outer leaves the
            // walk on the first column past the bitmap, the inner the row walk
            // on the first row past it. `x` and `y` are non-negative here, so
            // the shift is the pin's `>> 2` and not an arithmetic one.
            for x in start_x..=end_x {
                let px = x >> 2;
                if px >= parcel.cells_x {
                    break;
                }
                for y in start_y..=end_y {
                    let py = y >> 2;
                    if py >= parcel.cells_y {
                        break;
                    }
                    if (parcel.filled)(px, py) {
                        mask[(y - start_y) as usize * box_w + (x - start_x) as usize] = true;
                        allowed = true;
                    }
                }
            }
        }
    }
    if !allowed {
        return BrushOutcome {
            known_action: true,
            painted: false,
        };
    }

    // `StoreUndoState()` (1520) is empty at the pin (1564-1566), as it is for
    // the point branch: `RevertArea` blends toward the revert map it took at
    // construction (722, rebuilt at 756), not toward an undo snapshot.

    let ctx = FloodCtx {
        height: input.height,
        strength: input.strength,
        start_x,
        end_x,
        start_y,
        end_y,
    };
    match effect {
        Effect::Flatten => flood_flatten(&ctx, world.map, &mask),
        Effect::Raise => flood_raise(&ctx, world.map, &mask),
        Effect::Lower => flood_lower(&ctx, world.map, &mask),
        Effect::Smooth => flood_smooth(&ctx, world.map, &mask),
        Effect::Noise => flood_noise(&ctx, world.map, &mask),
        Effect::Revert => flood_revert(&ctx, world, &mask),
    }

    // `if (!god) EnforceEstateLimits(startX, endX, startY, endY)`
    // (1525-1526), over the flood's own bound box and behind the same
    // `IsGod` fold the point branch reads (1378).
    if !world.god {
        enforce_estate_limits(world, start_x, end_x, start_y, end_y);
    }

    BrushOutcome {
        known_action: true,
        painted: true,
    }
}

/// The `FloodEffect` argument bundle (TerrainModule.cs 1521-1522): the flatten
/// target `height`, the strength the event's `seconds` carries, and the bound
/// box the mask is indexed by. The map and the mask travel beside it, as they
/// do for the point branch's [`PaintCtx`], because `Revert` reads the world's
/// baked map too.
struct FloodCtx {
    height: f32,
    strength: f32,
    start_x: i32,
    end_x: i32,
    start_y: i32,
    end_y: i32,
}

impl FloodCtx {
    fn masked(&self, mask: &[bool], x: i32, y: i32) -> bool {
        let box_w = (self.end_x - self.start_x + 1) as usize;
        mask[(y - self.start_y) as usize * box_w + (x - self.start_x) as usize]
    }
}

/// `RaiseArea.FloodEffect` (RaiseArea.cs 36-49): the strength added where the
/// mask admits — `map[x, y] += strength;` at 45, with no clamp of either end.
/// There is no cos-sphere falloff and no brush size here — the selection's
/// shape is the mask, and the estate limits are the caller's.
fn flood_raise(ctx: &FloodCtx, map: &mut Heightmap, mask: &[bool]) {
    let strength = ctx.strength;
    for x in ctx.start_x..=ctx.end_x {
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let current = map.cell_height(x, y);
            write_cell(map, x, y, current + strength);
        }
    }
}

/// `LowerArea.FloodEffect` (LowerArea.cs 36-51): the strength subtracted
/// (45), and a result **below** 0 written as exactly 0 (46-47). There is no
/// cos-sphere falloff and no `distancefactor > 0` gate here, which is the
/// difference from the point branch's `LowerSphere`; the fixture's
/// `flood-lower-clamps-at-zero` records the clamp.
///
/// The compare reads `< 0f` where `LowerSphere.cs` 56 reads `<= 0f`. That is
/// **not** an observable difference and is not recorded as one: a result of
/// exactly 0 ends at 0 either way, because the `< 0f` branch leaves the cell
/// already holding 0 and the `<= 0f` branch writes 0 over it. The only input
/// that could separate them is a `-0.0` result, which the subtraction reaches
/// only if the cell already holds one. [`flood_write_clamped`] keeps the pin's
/// own `< 0.0` rather than the point brush's `<= 0.0` for that reason.
///
/// The pin writes and then re-reads the cell (45-47), so a value the channel's
/// indexer refuses (TerrainChannel.cs 150-155) leaves the cell where it was and
/// the compare reads that: [`flood_write_clamped`] is the read-back.
fn flood_lower(ctx: &FloodCtx, map: &mut Heightmap, mask: &[bool]) {
    let strength = ctx.strength;
    for x in ctx.start_x..=ctx.end_x {
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let current = map.cell_height(x, y);
            flood_write_clamped(map, x, y, current - strength);
        }
    }
}

/// `FlattenArea.FloodEffect` (FlattenArea.cs 38-71): the target clamped into
/// `[0, Constants.MaxTerrainHeightmap]` (41-44), the strength scaled by 0.04
/// (46), then the outright assignment at a factor of 1 or above (47-58, the
/// write at 54 and the `return` at 57), nothing below the 1e-3 floor (60-61),
/// or the linear blend between the two (63-70, the write at 68). The clamp is
/// this form's own: the point branch's `FlattenSphere` has none, and its
/// `distancefactor` falloff is not here.
fn flood_flatten(ctx: &FloodCtx, map: &mut Heightmap, mask: &[bool]) {
    // The pin's two assignments (41-44) rather than a chain kept beside them:
    // at these bounds `clamp` answers bit for bit the same — `-0.0` is not
    // below `0.0` and a NaN fails both tests, so both forms hand each back
    // unchanged, measured over `-0.0`, `0.0`, NaN, `-1.0` and `5000.0`.
    let height = ctx.height.clamp(0.0, MAX_TERRAIN_HEIGHT);
    let strength = ctx.strength * 0.04;
    // `.999f` (47): the pin's literal is suffixed, so the comparison runs at
    // float width and the unsuffixed `0.999` here is inferred as f32 to match.
    // Of the six flood brushes the pin leaves one threshold unsuffixed,
    // `1e-3` (60), and it is widened below.
    if strength >= 0.999 {
        for x in ctx.start_x..=ctx.end_x {
            for y in ctx.start_y..=ctx.end_y {
                if ctx.masked(mask, x, y) {
                    write_cell(map, x, y, height);
                }
            }
        }
        return;
    }
    // `if(strength < 1e-3)` (60): the unsuffixed literal is a double, so the
    // comparison widens the float exactly rather than narrowing the literal.
    if f64::from(strength) < 1e-3 {
        return;
    }
    for x in ctx.start_x..=ctx.end_x {
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let current = map.cell_height(x, y);
            write_cell(
                map,
                x,
                y,
                (current * (1.0 - strength)) + (height * strength),
            );
        }
    }
}

/// `SmoothArea.FloodEffect` (SmoothArea.cs 36-81): the averaging box is half
/// the selection's own span on each axis, capped at 4 (39-45) — not the brush
/// size the point branch's `SmoothSphere` uses — the strength scaled by 0.002
/// (47) and refused below 1e-4 (48-49), clamped at 1 above (50-51), and each
/// admitted cell blended toward the box average (54-79, the write at 78). The
/// box always contains the cell itself, which is in range, so `avgsteps`
/// cannot be 0 here; a selection whose span is empty never reaches this effect
/// at all, because its mask is empty and `allowed` stays false.
fn flood_smooth(ctx: &FloodCtx, map: &mut Heightmap, mask: &[bool]) {
    let mut sx = (ctx.end_x - ctx.start_x + 1) / 2;
    if sx > 4 {
        sx = 4;
    }
    let mut sy = (ctx.end_y - ctx.start_y + 1) / 2;
    if sy > 4 {
        sy = 4;
    }
    let mut strength = ctx.strength * 0.002;
    if strength < 1e-4_f32 {
        return;
    }
    if strength > 1.0 {
        strength = 1.0;
    }
    let one_minus = 1.0 - strength;
    for x in ctx.start_x..=ctx.end_x {
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let mut average = 0.0_f32;
            let mut avgsteps = 0_i32;
            let mut n = x - sx;
            while n <= x + sx {
                if n >= 0 && n < map.width() {
                    let mut l = y - sy;
                    while l <= y + sy {
                        if l >= 0 && l < map.height() {
                            avgsteps += 1;
                            average += map.cell_height(n, l);
                        }
                        l += 1;
                    }
                }
                n += 1;
            }
            let current = map.cell_height(x, y);
            write_cell(
                map,
                x,
                y,
                one_minus * current + strength * average / avgsteps as f32,
            );
        }
    }
}

/// `NoiseArea.FloodEffect` (NoiseArea.cs 37-56): the strength scaled by 0.08
/// (40) and refused below 1e-4 (41-42), then the pin's Perlin field at the
/// cell's normalized position — `PerlinNoise2D(x / (double)Width,
/// y / (double)Height, 8, 1.0)` at 49, the same call the point branch's
/// `NoiseSphere` makes — added through a float cast (50), and the cell's own
/// read-back clamp at 0 (51-52) as `LowerArea` takes it.
fn flood_noise(ctx: &FloodCtx, map: &mut Heightmap, mask: &[bool]) {
    let strength = ctx.strength * 0.08;
    if strength < 1e-4_f32 {
        return;
    }
    let width = f64::from(map.width());
    let height = f64::from(map.height());
    for x in ctx.start_x..=ctx.end_x {
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let n = perlin_noise_2d(f64::from(x) / width, f64::from(y) / height, 8, 1.0);
            let noise_value = n as f32;
            let current = map.cell_height(x, y);
            flood_write_clamped(map, x, y, current + noise_value * strength);
        }
    }
}

/// `RevertArea.FloodEffect` (RevertArea.cs 49-82): the strength **doubled**
/// (52) — the point branch's `RevertSphere` does not double it — then the
/// outright assignment at a factor of 1 or above (53-66, the write at 61 and
/// the `return` at 65), nothing below the 1e-4 floor (68-69), or the blend
/// toward the revert map (71-81, the write at 78). There is no clamp on the
/// strength here either: `RevertSphere.cs` 46-47 refuses a negative one and
/// 49-50 caps it at 1, and this does neither, so a strength of 4 assigns
/// outright where the point brush blends at 1.
fn flood_revert(ctx: &FloodCtx, world: &mut BrushWorld<'_>, mask: &[bool]) {
    let strength = ctx.strength * 2.0;
    // `.999f` (53) is suffixed in the pin, as is the `1e-4f` floor (68) below,
    // so both comparisons run at float width; the unsuffixed `0.999` here is
    // inferred as f32 to match.
    if strength >= 0.999 {
        for x in ctx.start_x..=ctx.end_x {
            for y in ctx.start_y..=ctx.end_y {
                if ctx.masked(mask, x, y) {
                    let reverted = world.baked.cell_height(x, y);
                    write_cell(world.map, x, y, reverted);
                }
            }
        }
        return;
    }
    if strength < 1e-4_f32 {
        return;
    }
    let one_minus = 1.0 - strength;
    for x in ctx.start_x..=ctx.end_x {
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let current = world.map.cell_height(x, y);
            let reverted = world.baked.cell_height(x, y);
            write_cell(world.map, x, y, current * one_minus + reverted * strength);
        }
    }
}

/// The write-then-read-back a `LowerArea` (45-47) and a `NoiseArea` (50-52)
/// cell takes, and then the clamp at 0 both end with: `requested` goes in, and
/// when the channel's indexer refuses it — a NaN or an infinity
/// (TerrainChannel.cs 150-155) — the cell keeps what it held, which is the
/// value the clamp below compares. A write of the cell's own current value is
/// the no-op [`Heightmap::assign_cell`] already is, so the pin's "do nothing"
/// branch and this one agree on the taints too.
fn flood_write_clamped(map: &mut Heightmap, x: i32, y: i32, requested: f32) {
    let current = map.cell_height(x, y);
    let stored = if requested.is_finite() {
        requested
    } else {
        current
    };
    if stored < 0.0 {
        write_cell(map, x, y, 0.0);
    } else {
        write_cell(map, x, y, stored);
    }
}

/// The `PaintEffect` argument bundle: `rx`, `ry`, `rz`, `size` and `strength`
/// as the point branch passes them (1419-1421) — `west`, `south`, `height`,
/// `brushSize`, `seconds` — beside the bound box and the mask.
struct PaintCtx {
    west: f32,
    south: f32,
    height: f32,
    size: f32,
    strength: f32,
    start_x: i32,
    end_x: i32,
    start_y: i32,
    end_y: i32,
}

impl PaintCtx {
    /// `dx2 = (x - rx) * (x - rx)` (1404 and each effect): the int column
    /// minus the float centre, in float, squared in float.
    fn dx2(&self, x: i32) -> f32 {
        let d = x as f32 - self.west;
        d * d
    }

    /// `(dx2 + (y - ry) * (y - ry))`, the float sum the effects square-root
    /// (RaiseSphere 52, LowerSphere 51) or divide by the brush size
    /// (FlattenSphere 54, NoiseSphere 55, RevertSphere 65, SmoothSphere 61).
    fn d2(&self, dx2: f32, y: i32) -> f32 {
        let d = y as f32 - self.south;
        dx2 + d * d
    }

    fn masked(&self, mask: &[bool], x: i32, y: i32) -> bool {
        let box_w = (self.end_x - self.start_x + 1) as usize;
        mask[(y - self.start_y) as usize * box_w + (x - self.start_x) as usize]
    }
}

enum Effect {
    Flatten,
    Raise,
    Lower,
    Smooth,
    Noise,
    Revert,
}

/// `RaiseSphere.PaintEffect`: `size = 0.5f * (float)Math.PI / size`, then a
/// cos-sphere added where the factor is positive. The radius is a double
/// square root of the float sum, the cosine a double, and both narrow to
/// float before the compare and the add (RaiseSphere.cs 37-58).
/// One cell write, behind the pin's channel guard: `TerrainChannel`'s
/// indexer refuses NaN and the infinities before they reach the heightmap
/// (`TerrainChannel.cs` 150-155), so a value that is not finite changes
/// nothing and taints nothing. [`Heightmap::assign_cell`] is the
/// `TerrainData` indexer itself, which taints only on a change
/// (TerrainData.cs 99-112).
fn write_cell(map: &mut Heightmap, x: i32, y: i32, value: f32) {
    if value.is_finite() {
        map.assign_cell(x, y, value);
    }
}

fn raise(ctx: &PaintCtx, map: &mut Heightmap, mask: &[bool]) {
    let size = 0.5_f32 * std::f32::consts::PI / ctx.size;
    for x in ctx.start_x..=ctx.end_x {
        let dx2 = ctx.dx2(x);
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let r = f64::from(ctx.d2(dx2, y)).sqrt();
            let distancefactor = (r * f64::from(size)).cos() as f32;
            if distancefactor > 0.0 {
                let current = map.cell_height(x, y);
                write_cell(map, x, y, current + distancefactor * ctx.strength);
            }
        }
    }
}

/// `LowerSphere.PaintEffect`: the same cos-sphere subtracted, and a result at
/// or below 0 clamps to exactly 0 (LowerSphere.cs 36-63).
fn lower(ctx: &PaintCtx, map: &mut Heightmap, mask: &[bool]) {
    let size = 0.5_f32 * std::f32::consts::PI / ctx.size;
    for x in ctx.start_x..=ctx.end_x {
        let dx2 = ctx.dx2(x);
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let r = f64::from(ctx.d2(dx2, y)).sqrt();
            let distancefactor = (r * f64::from(size)).cos() as f32;
            if distancefactor > 0.0 {
                let current = map.cell_height(x, y);
                let newz = current - distancefactor * ctx.strength;
                if newz <= 0.0 {
                    write_cell(map, x, y, 0.0);
                } else {
                    write_cell(map, x, y, newz);
                }
            }
        }
    }
}

/// `FlattenSphere.PaintEffect`: `size *= 2 * size` first (FlattenSphere.cs
/// 43) — written as the same association in one assignment, the pin's two-step
/// float product `size = size * (2 * size)` — then a linear falloff to the
/// target height, the target assigned outright once the factor reaches 1
/// (FlattenSphere.cs 36-65).
fn flatten(ctx: &PaintCtx, map: &mut Heightmap, mask: &[bool]) {
    let mut size = ctx.size;
    size = size * (2.0 * size);
    for x in ctx.start_x..=ctx.end_x {
        let dx2 = ctx.dx2(x);
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let mut distancefactor = ctx.d2(dx2, y) / size;
            if distancefactor > 1.0 {
                continue;
            }
            distancefactor = ctx.strength * (1.0 - distancefactor);
            let current = map.cell_height(x, y);
            if distancefactor >= 1.0 {
                write_cell(map, x, y, ctx.height);
            } else {
                write_cell(map, x, y, current + (ctx.height - current) * distancefactor);
            }
        }
    }
}

/// `SmoothSphere.PaintEffect`: a delta map over the admitted cells — each
/// inside the squared-size sphere toward the local average of the
/// `ssize`-box — blended in a second mask-free pass that only writes a
/// positive result (SmoothSphere.cs 36-102). `ssize` is the pin's
/// `(int)(size + 0.5)` of the unsquared size, capped at 4; a negative size
/// leaves it negative, the average loops run empty, `avgsteps` stays 0 and
/// the tweak goes NaN, which the blend's `tz != 0.0` admits but its
/// `newz > 0.0` refuses — the same nothing the pin paints.
fn smooth(ctx: &PaintCtx, map: &mut Heightmap, mask: &[bool]) {
    let mut ssize = half_up(ctx.size);
    if ssize > 4 {
        ssize = 4;
    }
    let mut size = ctx.size;
    size *= size;
    let mut strength = ctx.strength;
    if strength > 1.0 {
        strength = 1.0;
    }

    let box_w = (ctx.end_x - ctx.start_x + 1) as usize;
    let box_h = (ctx.end_y - ctx.start_y + 1) as usize;
    // `float[,] tweak = new float[endX - startX + 1, endY - startY + 1]`
    // (42): zeros where the mask refused or the sphere passed.
    let mut tweak = vec![0.0_f32; box_w * box_h];

    // The delta map (52-87).
    for (i, x) in (ctx.start_x..=ctx.end_x).enumerate() {
        let dx2 = ctx.dx2(x);
        for (j, y) in (ctx.start_y..=ctx.end_y).enumerate() {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let mut distancefactor = ctx.d2(dx2, y) / size;
            if distancefactor <= 1.0 {
                distancefactor = strength * (1.0 - distancefactor);
                let mut average = 0.0_f32;
                let mut avgsteps = 0_i32;
                let mut n = x - ssize;
                while n <= x + ssize {
                    if n >= 0 && n < map.width() {
                        let mut l = y - ssize;
                        while l <= y + ssize {
                            if l >= 0 && l < map.height() {
                                avgsteps += 1;
                                average += map.cell_height(n, l);
                            }
                            l += 1;
                        }
                    }
                    n += 1;
                }
                average /= avgsteps as f32;
                let current = map.cell_height(x, y);
                tweak[j * box_w + i] = distancefactor * (current - average);
            }
        }
    }

    // The blend (88-101): no mask check — a refused cell's tweak stays 0 and
    // the `tz != 0.0` refuses it.
    for (i, x) in (ctx.start_x..=ctx.end_x).enumerate() {
        for (j, y) in (ctx.start_y..=ctx.end_y).enumerate() {
            let tz = tweak[j * box_w + i];
            if tz != 0.0 {
                let current = map.cell_height(x, y);
                let newz = current - tz;
                if newz > 0.0 {
                    write_cell(map, x, y, newz);
                }
            }
        }
    }
}

/// `NoiseSphere.PaintEffect`: the squared size, the linear falloff, and the
/// pin's Perlin noise at the cell's normalized position —
/// `PerlinNoise2D(x / (double)Width, y / (double)Height, 8, 1.0)` — added
/// through a float cast (NoiseSphere.cs 37-64).
fn noise(ctx: &PaintCtx, map: &mut Heightmap, mask: &[bool]) {
    let mut size = ctx.size;
    size *= size;
    let width = f64::from(map.width());
    let height = f64::from(map.height());
    for x in ctx.start_x..=ctx.end_x {
        let dx2 = ctx.dx2(x);
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let mut distancefactor = ctx.d2(dx2, y) / size;
            if distancefactor > 1.0 {
                continue;
            }
            distancefactor = ctx.strength * (1.0 - distancefactor);
            let n = perlin_noise_2d(f64::from(x) / width, f64::from(y) / height, 8, 1.0);
            let noise_value = n as f32;
            let current = map.cell_height(x, y);
            write_cell(map, x, y, current + noise_value * distancefactor);
        }
    }
}

/// `RevertSphere.PaintEffect`: the unsquared size in the falloff, the
/// strength refusals up front, and the blend toward the revert map — the
/// baked map `RevertSphere` took at construction (TerrainModule.cs 714,
/// RevertSphere.cs 43-73). A negative strength returns before any cell;
/// above 1 it clamps to 1.
fn revert(ctx: &PaintCtx, world: &mut BrushWorld<'_>, mask: &[bool]) {
    let mut strength = ctx.strength;
    if strength < 0.0 {
        return;
    }
    if strength > 1.0 {
        strength = 1.0;
    }
    let size = ctx.size;
    for x in ctx.start_x..=ctx.end_x {
        let dx2 = ctx.dx2(x);
        for y in ctx.start_y..=ctx.end_y {
            if !ctx.masked(mask, x, y) {
                continue;
            }
            let mut distancefactor = ctx.d2(dx2, y) / size;
            if distancefactor > 1.0 {
                continue;
            }
            distancefactor = strength * (1.0 - distancefactor);
            let current = world.map.cell_height(x, y);
            let reverted = world.baked.cell_height(x, y);
            let next = current * (1.0 - distancefactor) + reverted * distancefactor;
            write_cell(world.map, x, y, next);
        }
    }
}

/// `EnforceEstateLimits(startX, endX, startY, endY)` (TerrainModule.cs
/// 1052-1071): every 16th cell of the bound box — the pin steps by
/// `Constants.TerrainPatchSize` from `startX`, so the walk is not patch
/// aligned and folds several steps onto one patch — whose patch is tainted
/// gets its block clamped.
fn enforce_estate_limits(
    world: &mut BrushWorld<'_>,
    start_x: i32,
    end_x: i32,
    start_y: i32,
    end_y: i32,
) {
    let mut x = start_x;
    while x <= end_x {
        let mut y = start_y;
        while y <= end_y {
            if world.map.is_tainted_at(x, y) {
                limit_channel_changes(world, x, y);
            }
            y += crate::height::PATCH_SIZE;
        }
        x += crate::height::PATCH_SIZE;
    }
}

/// `LimitChannelChanges(terrData, xStart, yStart)` (TerrainModule.cs
/// 1078-1114): each cell of the 16 m block starting at `(xStart, yStart)`,
/// cut at the map's edge, whose delta from the baked map leaves
/// `[TerrainLowerLimit, TerrainRaiseLimit]` is rewritten to the limit —
/// through the indexer, so a clamp re-taints the patch like any write.
fn limit_channel_changes(world: &mut BrushWorld<'_>, x_start: i32, y_start: i32) {
    let BrushWorld {
        map,
        baked,
        raise_limit: max_delta,
        lower_limit: min_delta,
        ..
    } = world;
    let max_delta = *max_delta;
    let min_delta = *min_delta;
    // The pin declares `endx`/`endy` floats and compares `x < endx`; both
    // sides are small exact integers, so the int comparison answers the same.
    let end_x = (x_start + crate::height::PATCH_SIZE).min(map.width());
    let end_y = (y_start + crate::height::PATCH_SIZE).min(map.height());
    let mut x = x_start;
    while x < end_x {
        let mut y = y_start;
        while y < end_y {
            let requested = map.cell_height(x, y);
            let baked_height = baked.cell_height(x, y);
            let requested_delta = requested - baked_height;
            if requested_delta > max_delta {
                write_cell(map, x, y, baked_height + max_delta);
            } else if requested_delta < min_delta {
                write_cell(map, x, y, baked_height + min_delta);
            }
            y += 1;
        }
        x += 1;
    }
}

/// `TerrainUtil.PerlinNoise2D` (TerrainUtil.cs 110-122): the octaves summed,
/// each `InterpolatedNoise(x * 2^i, y * 2^i) * persistence^i`. The pin's
/// `Math.Pow(2, i)` and `Math.Pow(persistence, i)` are exact at these
/// exponents, so `powi` answers the same doubles.
fn perlin_noise_2d(x: f64, y: f64, octaves: i32, persistence: f64) -> f64 {
    let mut total = 0.0;
    for i in 0..octaves {
        let frequency = 2.0_f64.powi(i);
        let amplitude = persistence.powi(i);
        total += interpolated_noise(x * frequency, y * frequency) * amplitude;
    }
    total
}

/// `TerrainUtil.InterpolatedNoise` (91-108): the four smoothed corners at the
/// integer cell, bilinearly interpolated by the fractional offsets. The
/// `(int)` casts truncate toward zero and saturate, as the pin's do
/// (docs/found/Q570.md); the noise arguments stay small — a normalized cell
/// over 128 octaves — so no cast leaves the range here.
fn interpolated_noise(x: f64, y: f64) -> f64 {
    let integer_x = x as i32;
    let fractional_x = x - f64::from(integer_x);
    let integer_y = y as i32;
    let fractional_y = y - f64::from(integer_y);

    let v1 = smoothed_noise_1(integer_x, integer_y);
    let v2 = smoothed_noise_1(integer_x + 1, integer_y);
    let v3 = smoothed_noise_1(integer_x, integer_y + 1);
    let v4 = smoothed_noise_1(integer_x + 1, integer_y + 1);

    let i1 = interpolate(v1, v2, fractional_x);
    let i2 = interpolate(v3, v4, fractional_x);
    interpolate(i1, i2, fractional_y)
}

/// `TerrainUtil.SmoothedNoise1` (78-84): the four corners over 16, the four
/// sides over 8, the centre over 4.
fn smoothed_noise_1(x: i32, y: i32) -> f64 {
    let corners = (noise_at(x - 1, y - 1)
        + noise_at(x + 1, y - 1)
        + noise_at(x - 1, y + 1)
        + noise_at(x + 1, y + 1))
        / 16.0;
    let sides =
        (noise_at(x - 1, y) + noise_at(x + 1, y) + noise_at(x, y - 1) + noise_at(x, y + 1)) / 8.0;
    let center = noise_at(x, y) / 4.0;
    corners + sides + center
}

/// `TerrainUtil.Noise` (71-76): the integer hash, in the pin's unchecked
/// arithmetic — every product and sum wraps, the shift drops its high bits,
/// and `& 0x7fffffff` clears the sign before the divide. Rust's wrapping
/// operations are the C# `unchecked` block.
fn noise_at(x: i32, y: i32) -> f64 {
    let mut n = x.wrapping_add((f64::from(y) * 749.0) as i32);
    n = n.wrapping_shl(13) ^ n;
    // `n * (n * n * 15731 + 789221) + 1376312589`: the final add sits outside
    // the product, exactly where the C# writes it.
    let hashed = n
        .wrapping_mul(n.wrapping_mul(n).wrapping_mul(15731).wrapping_add(789221))
        .wrapping_add(1376312589)
        & 0x7fff_ffff;
    1.0 - (hashed as f64) / 1073741824.0
}

/// `TerrainUtil.Interpolate` (86-89): `x * (1 - z) + y * z`.
fn interpolate(x: f64, y: f64, z: f64) -> f64 {
    x * (1.0 - z) + y * z
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client_flags::PermissionMode;
    use crate::parcels::Parcel;
    use serde::Deserialize;
    use uuid::Uuid;

    /// A flat 32x32 map at 20, the test maps' base.
    fn flat() -> Heightmap {
        Heightmap::from_cells(32, 32, vec![20.0; 32 * 32])
    }

    fn allow_all(_x: i32, _y: i32) -> bool {
        true
    }

    /// `FloodWorld::may_terraform`'s own signature, the parcel id alone (1487)
    /// rather than a cell's.
    fn allow_parcel(_id: i32) -> bool {
        true
    }

    fn raise_input() -> BrushInput {
        BrushInput {
            action: effects::RAISE,
            height: 20.0,
            strength: 2.0,
            brush_size: 3.0,
            north: 16.0,
            west: 16.0,
            south: 16.0,
            east: 16.0,
            parcel_local_id: -1,
        }
    }

    #[test]
    fn an_unknown_action_changes_nothing_and_reports_itself_unknown() {
        let mut map = flat();
        let baked = flat();
        let mut world = BrushWorld {
            map: &mut map,
            baked: &baked,
            may_terraform: &allow_all,
            god: false,
            raise_limit: 100.0,
            lower_limit: -100.0,
        };
        let mut input = raise_input();
        input.action = 6;
        let outcome = point_brush(&input, &mut world);
        assert!(!outcome.known_action && !outcome.painted);
        assert!(map.cells().iter().all(|cell| *cell == 20.0));
        assert!(!map.any_patch_tainted());
    }

    #[test]
    fn a_raise_brush_adds_the_cos_sphere_and_taints_only_changed_cells() {
        let mut map = flat();
        let baked = flat();
        let mut world = BrushWorld {
            map: &mut map,
            baked: &baked,
            may_terraform: &allow_all,
            god: false,
            raise_limit: 100.0,
            lower_limit: -100.0,
        };
        let outcome = point_brush(&raise_input(), &mut world);
        assert!(outcome.known_action && outcome.painted);
        let centre = map.cell_height(16, 16);
        assert!(centre > 20.0, "the centre rose: {centre}");
        assert!(map.any_patch_tainted());
    }

    /// The flood's four corners are the packet's own floats, so the extremes of
    /// the range reach this branch and not only the in-region metres the 21
    /// recorded rows carry, and no recorded row carries one. The guard (1439-
    /// 1440) refuses a NaN corner on all four of its comparisons at once — `>=`
    /// and `<` are both false of a NaN, so the pin's `!(...)` is true — and the
    /// truncations (1445-1448) saturate at both ends of the int range, Rust's
    /// `as i32` answering `i32::MAX`, `i32::MIN` and 0 for a NaN exactly where
    /// the pin's `(int)` cast does (docs/found/Q570.md, measured on the pinned
    /// runtime), so the clamps that follow hold the box inside the map and the
    /// mask allocation at or below the region's own cell count. What this test
    /// asserts is the painted result and those clamps, not the size of the mask:
    /// an unclamped box would saturate each corner at an end of the int range,
    /// so one axis alone spans 2^32 cells and the two multiply to 2^64 bytes.
    #[test]
    fn a_flood_selection_at_the_extremes_of_the_float_range_is_clamped_not_allocated() {
        let flood = FloodWorld {
            may_terraform: &allow_parcel,
            parcel: None,
        };

        // A NaN in any one corner refuses the whole selection: that corner's
        // comparison is false of a NaN, so the guard takes and nothing is
        // marked, no cell moves and no patch is tainted. The action is known,
        // so this is not the unknown-action road.
        for corner in 0..4 {
            let mut map = flat();
            let baked = flat();
            let mut world = BrushWorld {
                map: &mut map,
                baked: &baked,
                may_terraform: &allow_all,
                god: false,
                raise_limit: 100.0,
                lower_limit: -100.0,
            };
            let mut input = raise_input();
            match corner {
                0 => input.west = f32::NAN,
                1 => input.east = f32::NAN,
                2 => input.south = f32::NAN,
                _ => input.north = f32::NAN,
            }
            let outcome = flood_brush(&input, &mut world, &flood);
            assert!(
                outcome.known_action && !outcome.painted,
                "a NaN in the {corner}th corner refuses the selection"
            );
            assert!(
                map.cells().iter().all(|cell| *cell == 20.0),
                "a NaN in the {corner}th corner changed a cell"
            );
            assert!(
                !map.any_patch_tainted(),
                "a NaN in the {corner}th corner tainted a patch"
            );
        }

        // The far end of both axes at once: the guard admits an infinity on each
        // side it reads as non-negative or below the map, the truncations
        // saturate to both ends of the int range and the clamps bring them back
        // to 0 and to the last row and column, so the box is the whole map. The
        // mask is then the region's own 1024 cells, one byte each, and every
        // cell rises by the strength.
        {
            let mut map = flat();
            let baked = flat();
            let mut world = BrushWorld {
                map: &mut map,
                baked: &baked,
                may_terraform: &allow_all,
                god: false,
                raise_limit: 100.0,
                lower_limit: -100.0,
            };
            let mut input = raise_input();
            input.west = f32::NEG_INFINITY;
            input.east = f32::INFINITY;
            input.south = f32::NEG_INFINITY;
            input.north = f32::INFINITY;
            let outcome = flood_brush(&input, &mut world, &flood);
            assert!(
                outcome.known_action && outcome.painted,
                "a selection spanning every float paints"
            );
            assert!(
                map.cells().iter().all(|cell| *cell == 22.0),
                "the saturating corners clamp to the whole map, each cell raised by the strength"
            );
        }

        // The same saturation on one axis alone: `west` inside the region and
        // `east` past every float the map can hold, so the box is the last
        // column and its 32 cells and not the region's 1024. `f32::MAX` on
        // `west` instead would fail the guard's `west < width` and refuse.
        {
            let mut map = flat();
            let baked = flat();
            let mut world = BrushWorld {
                map: &mut map,
                baked: &baked,
                may_terraform: &allow_all,
                god: false,
                raise_limit: 100.0,
                lower_limit: -100.0,
            };
            let mut input = raise_input();
            input.west = 31.5;
            input.east = f32::MAX;
            input.south = 0.0;
            input.north = 31.0;
            let outcome = flood_brush(&input, &mut world, &flood);
            assert!(
                outcome.known_action && outcome.painted,
                "a high-side saturation inside the guard paints"
            );
            assert_eq!(
                map.cells().iter().filter(|cell| **cell != 20.0).count(),
                32,
                "the saturating east corner opens one column of 32 cells"
            );
        }
    }

    // ---- The fixture replay: fixtures/terrain-brush/observations.json ----

    /// The pin the fixture was generated at (REFERENCES.md, Pin10). The replay
    /// proves this row against this fixture only; a fixture from another
    /// revision fails here first, and `cargo xtask terrain-brush verify`
    /// rebuilds it byte for byte at the same pin.
    const FIXTURE_REVISION: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    #[derive(Deserialize)]
    struct Fixture {
        revision: String,
        #[serde(rename = "mapSize")]
        map_size: i32,
        #[serde(rename = "patchSize")]
        patch_size: i32,
        users: Users,
        cases: Vec<Row>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Users {
        estate_owner: String,
        manager: String,
        parcel_owner: String,
        landlord: String,
        stranger: String,
        parcel_group: String,
    }

    #[derive(Deserialize)]
    struct Row {
        observed: Observed,
        input: Input,
    }

    /// The case's `input` section, read only for what the `observed` section
    /// does not echo: the after-bake brushes' specs (Q739). The observed
    /// section resolves `brushes` and `baked` against their defaults; the
    /// after-bake list has no observed echo, so the replay reads it here
    /// where the oracle recorded it (`AfterBake`, null where the case fired
    /// none).
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Input {
        after_bake: Option<Vec<BrushSpec>>,
    }

    /// One case as the oracle recorded it. The `input` section can leave
    /// `brushes` and `baked` null where the case took a default, so the replay
    /// reads the resolved `observed` section, which carries the inputs and the
    /// observations together.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Observed {
        id: String,
        map: MapSpec,
        baked: MapSpec,
        parcels: Vec<ParcelSpec>,
        actor: String,
        user_level: i32,
        member: bool,
        member_group: Option<String>,
        powers: u64,
        estate_managers: bool,
        block_terraform: bool,
        bypass: bool,
        no_module: bool,
        /// `m_scene.Permissions.IsGod(actor)` (TerrainModule.cs 1378) as the pin
        /// answered it for this case, and the brush's `if (!god)` gate
        /// (1424-1425). The three keys above do not derive it through the
        /// administrator rule: `IsGod` is true with no handler at all
        /// (Scene.Permissions.cs 883-895) and under the bypass key
        /// (PermissionsModule.cs 640-643, whose value is true at 82).
        is_god: bool,
        raise_limit: f64,
        lower_limit: f64,
        wiring: bool,
        wait_ms_before: Option<Vec<i64>>,
        brushes: Vec<BrushSpec>,
        start_digest: String,
        steps: Vec<Step>,
        kind: u8,
        patches: Vec<[i32; 2]>,
        bodies: Vec<Body>,
        unknown_action_logs: Vec<String>,
        /// The flood branch's own unknown-action line (`TerrainModule.cs`
        /// 1531), recorded under its own key because the two branches' lines
        /// differ in one word and a reader that took either for the other would
        /// not see which branch the case reached.
        flood_unknown_logs: Vec<String>,
        tainted_event: bool,
        /// Q739: the bake block, recorded where the case's `Bake` fired the
        /// delegate and null where it did not. The two `CanIssueEstateCommand`
        /// verdicts ride on every case beside it; the region's gate replay
        /// (`crates/ferroan-region/src/main.rs`) is what reads them, and this
        /// replay reads the block's observations of the bake itself.
        bake: Option<BakeBlock>,
    }

    /// What the pin recorded of one bake: the `Scene.Bakedmap` digest before
    /// the delegate and after it, every `StoreBakedTerrain` call
    /// `UpdateBakedMap` ends with (`TerrainModule.cs` 757, `Scene.cs`
    /// 2291-2296) with the stored map's digest, the live map's fate through
    /// the bake, and the after-bake brushes' steps — each brush's changed
    /// cells and the map's digest after it, 30 ms apart.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct BakeBlock {
        baked_before: String,
        baked_after: String,
        store_calls: Vec<StoreCall>,
        live_changed: Vec<Changed>,
        live_digest: String,
        after_brushes: Vec<Step>,
    }

    /// One `StoreBakedTerrain` call. The digest is what the mirror reads —
    /// the stored map is the baked map — and the region the call stored
    /// under is recorded evidence neither replay compares: the pin's
    /// `SaveBakedTerrain` passes the scene's `RegionInfo.RegionID`
    /// (`Scene.cs` 2291-2296), and Ferroan stamps the row's region in the
    /// store worker, from the id captured at `terrain_save::spawn` — the
    /// claim `terrain_save.rs`'s worker test reads back from the store — so
    /// this struct does not carry it.
    #[derive(Deserialize)]
    struct StoreCall {
        digest: String,
    }

    #[derive(Deserialize)]
    struct MapSpec {
        kind: String,
        value: f32,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ParcelSpec {
        cells: String,
        owner: String,
        group_id: Option<String>,
        group_owned: bool,
        flags: u32,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct BrushSpec {
        action: u8,
        height: f32,
        seconds: f32,
        brush_size: f32,
        brush_index: u8,
        use_extended: bool,
        north: f32,
        west: f32,
        south: f32,
        east: f32,
        /// The packet block's `LocalID`, the event's tenth argument
        /// (`LLClientView.cs` 9306) and the flood branch's `parcelLocalID`.
        /// The point branch never reads it, so a point row's value is recorded
        /// and unused; a flood row's decides which of the branch's two mask
        /// walks runs (`TerrainModule.cs` 1471 against 1487-1515).
        local_id: i32,
    }

    #[derive(Deserialize)]
    struct Step {
        changed: Vec<Changed>,
        digest: String,
    }

    /// One changed cell: the position and the new value's exact `f32` bits,
    /// eight lowercase hex digits.
    ///
    /// The fixture records each cell as the three-element JSON array
    /// `[x, y, bits]`, which is what the oracle's `Changed` writes
    /// (`tools/terrain-brush-oracle/Program.cs`), and not as an object. serde
    /// reads that positionally: the visitor the derive generates for a struct
    /// with named fields implements `visit_seq` and takes the fields in
    /// declaration order (serde_derive's `de/struct_.rs`, which generates it
    /// for every struct that is neither untagged nor flattened), and
    /// `serde_json`'s `deserialize_struct` sends a `[` to it. So the order is
    /// part of the recorded shape: a field added or reordered here would read
    /// the array's elements against the wrong names, and
    /// `cargo xtask terrain-brush verify` is what proves the file this struct
    /// reads is the one the pin's C# writes.
    #[derive(Deserialize, Debug, PartialEq)]
    struct Changed {
        x: i32,
        y: i32,
        bits: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        patch_x: i32,
        patch_y: i32,
        bits: String,
        bit_pos: u32,
    }

    fn fixture() -> Fixture {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/terrain-brush/observations.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{} reads: {error}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("the fixture parses: {error}"))
    }

    /// The named generator in the pin's double arithmetic and raster order (y
    /// outer, x inner), cast to float as `TerrainData`'s constructor casts it.
    fn heights(spec: &MapSpec, size: i32) -> Vec<f32> {
        let mut cells = Vec::with_capacity((size * size) as usize);
        for y in 0..size {
            for x in 0..size {
                let value = match spec.kind.as_str() {
                    "flat" => f64::from(spec.value),
                    "slope" => f64::from(spec.value) + f64::from(x) * 0.5,
                    "bump" => {
                        if (8..16).contains(&x) && (8..24).contains(&y) {
                            f64::from(spec.value) + 6.0
                        } else {
                            f64::from(spec.value)
                        }
                    }
                    other => panic!("unknown map {other}"),
                };
                cells.push(value as f32);
            }
        }
        cells
    }

    /// SHA-256 over every cell's four little-endian bits in raster order, the
    /// oracle's digest: it proves the unchanged cells as well as the changed.
    fn digest(cells: &[f32]) -> String {
        use sha2::{Digest, Sha256};
        let mut bytes = Vec::with_capacity(cells.len() * 4);
        for cell in cells {
            bytes.extend_from_slice(&cell.to_le_bytes());
        }
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The cells whose bits changed, in raster order, with the new value's
    /// exact bits.
    fn changed_cells(before: &[f32], after: &[f32], size: i32) -> Vec<Changed> {
        let mut out = Vec::new();
        for (index, (old, new)) in before.iter().zip(after).enumerate() {
            if old.to_bits() != new.to_bits() {
                let index = index as i32;
                out.push(Changed {
                    x: index % size,
                    y: index / size,
                    bits: format!("{:08x}", new.to_bits()),
                });
            }
        }
        out
    }

    fn uuid(text: &str) -> Uuid {
        text.parse()
            .unwrap_or_else(|error| panic!("the fixture's {text} parses: {error}"))
    }

    fn actor_id(users: &Users, name: &str) -> Uuid {
        let text = match name {
            "owner" => &users.parcel_owner,
            "landlord" => &users.landlord,
            "estate-owner" => &users.estate_owner,
            "manager" => &users.manager,
            "stranger" => &users.stranger,
            other => panic!("unknown actor {other}"),
        };
        uuid(text)
    }

    /// `InCells`, the recording channel's rectangle test, in the same float
    /// comparison the oracle made. The pin's rectangles split on x alone.
    fn in_cells(cells: &str, x: f32, size: i32) -> bool {
        match cells {
            "all" => true,
            "west" => x < size as f32 / 2.0,
            "east" => x >= size as f32 / 2.0,
            other => panic!("unknown cells {other}"),
        }
    }

    /// `HandlerModifyLand`'s brush-size rule (LLClientView.cs 9296-9300) and
    /// the event's argument order: the pin's `rz` slot is `height`, and the
    /// event's `seconds` is the `strength` every brush reads (RaiseSphere.cs
    /// 55, LowerSphere.cs 55).
    fn brush_input(spec: &BrushSpec) -> BrushInput {
        let brush_size = if spec.use_extended {
            spec.brush_size
        } else {
            f32::from(1u8 << spec.brush_index.min(2))
        };
        BrushInput {
            action: spec.action,
            height: spec.height,
            strength: spec.seconds,
            brush_size,
            north: spec.north,
            west: spec.west,
            south: spec.south,
            east: spec.east,
            parcel_local_id: spec.local_id,
        }
    }

    /// The pin's own split between the two branches (`TerrainModule.cs` 1380):
    /// equal corners are a point, anything else a flood. A NaN corner fails
    /// every comparison, so it is a flood and the flood's own guard at
    /// 1437-1440 refuses it.
    fn is_point(spec: &BrushSpec) -> bool {
        spec.north == spec.south && spec.east == spec.west
    }

    /// What the flood branch reads from a recorded case: the parcels the
    /// recording channel handed back and their rectangles, the region's grid in
    /// cells, and the ask the branch makes for a named parcel.
    ///
    /// `cells` is the region's size over `Constants.LandUnit`, the pair
    /// `LandObject.cs` 357 allocates every parcel's `LandBitmap` at from the
    /// sizes 355-356 read, so the replay's two bounds are the pin's own and not
    /// a number this test chose.
    struct Replay<'a> {
        parcels: &'a [Parcel],
        specs: &'a [ParcelSpec],
        size: i32,
        cells: i32,
        /// `CanTerraformLand` for the parcel the flood branch names (1487-1488),
        /// through the pin's own id encoding (PermissionsModule.cs 2043-2053).
        parcel_ask: &'a dyn Fn(i32) -> bool,
    }

    /// One recorded brush, dispatched the way the pin splits the two branches
    /// (`TerrainModule.cs` 1380).
    ///
    /// The flood's named parcel is resolved per brush and not once for the case,
    /// because one packet's blocks may name different parcels: `GetLandObject`
    /// (1490-1492) answers nothing for an id the channel does not hold, and the
    /// branch returns before a single cell is marked.
    fn replay_brush(
        spec: &BrushSpec,
        world: &mut BrushWorld<'_>,
        replay: &Replay<'_>,
    ) -> BrushOutcome {
        let input = brush_input(spec);
        if is_point(spec) {
            return point_brush(&input, world);
        }
        let named = replay
            .parcels
            .iter()
            .position(|parcel| parcel.local_id == spec.local_id);
        // The named parcel's `LandBitmap` (1494-1515). The oracle fills it cell
        // by cell from the case's own rectangle at each cell's origin metre
        // (`tools/terrain-brush-oracle/Program.cs`), so the replay answers the
        // same test at the same metre; the rectangle splits on x alone
        // (`in_cells`), which is why `py` goes unread.
        let filled = move |px: i32, _py: i32| -> bool {
            named.is_some_and(|position| {
                in_cells(&replay.specs[position].cells, (px * 4) as f32, replay.size)
            })
        };
        flood_brush(
            &input,
            world,
            &FloodWorld {
                may_terraform: replay.parcel_ask,
                parcel: named.map(|_| ParcelCells {
                    cells_x: replay.cells,
                    cells_y: replay.cells,
                    filled: &filled,
                }),
            },
        )
    }

    /// Every fixture case, end to end: the generators rebuild the pin's map,
    /// each brush changes exactly the pin's cells to exactly the pin's bits,
    /// where a case baked the bake moves the baseline and the stored row the
    /// way the pin's block records, the after-bake brushes land on exactly
    /// the pin's cells and digests, the taint walk finds exactly the pin's
    /// patches in the pin's order, and each patch's `LayerData` body is byte
    /// for byte the pinned compressor's.
    #[test]
    fn every_case_matches_the_pin() {
        let fixture = fixture();
        assert_eq!(
            fixture.revision, FIXTURE_REVISION,
            "the fixture was generated at the row's pin"
        );
        assert_eq!(fixture.map_size, 32);
        assert_eq!(fixture.patch_size, 16);
        // The census the oracle's case list carries: the 43 point rows Q624 and
        // Q739 recorded and the 21 flood rows Q728 adds. The floor is a
        // truncation guard — every case is replayed below whatever the count
        // turns out to be — and the flood count is what proves the flood branch
        // is walked against the pin at all, and not only by the unit tests
        // beside this one.
        assert!(
            fixture.cases.len() >= 64,
            "the fixture carries {} cases",
            fixture.cases.len()
        );
        let floods = fixture
            .cases
            .iter()
            .filter(|row| row.observed.brushes.iter().any(|brush| !is_point(brush)))
            .count();
        assert!(floods >= 21, "the fixture carries {floods} flood rows");
        for row in &fixture.cases {
            check_case(&fixture, row);
        }
    }

    fn check_case(fixture: &Fixture, row: &Row) {
        let obs = &row.observed;
        let id = obs.id.as_str();
        // The after-bake brushes' specs: null where the case fired none.
        let after_bake: &[BrushSpec] = row.input.after_bake.as_deref().unwrap_or(&[]);
        let size = fixture.map_size;
        let mut map = Heightmap::from_cells(size, size, heights(&obs.map, size));
        assert_eq!(
            digest(map.cells()),
            obs.start_digest,
            "{id}: the generators rebuild the pin's map"
        );
        let baked = Heightmap::from_cells(size, size, heights(&obs.baked, size));

        // The permission fold, exactly as the oracle wired it. `allow_grid_gods
        // = true` with no presence in the scene reaches `IsGridAdministrator`
        // through the account service's `UserLevel` (PermissionsModule.cs
        // 640-660); the bypass startup key answers the bypass value before any
        // rule (2032, set at 158); the estate override is
        // `IsEstateManagerOrOwner` (EstateSettings.cs 376-379, read at 674-680),
        // so the estate owner is estate staff whatever the config.
        //
        // `administrator` is the fold `CanTerraformLand`'s estate override
        // reads — `GenericEstatePermission` (2035-2036), `IsEstateManager` or
        // `IsAdministrator` — and only Enforce mode reaches it: the other two
        // answer before any rule (2032, and the handler-less facade at
        // Scene.Permissions.cs 833-845). `god` is a different question, and the
        // recording carries the pin's own answer in `isGod`
        // (`m_scene.Permissions.IsGod`, TerrainModule.cs 1378): true with no
        // handler at all (Scene.Permissions.cs 883-895) and true under the
        // bypass key (PermissionsModule.cs 640-643, whose value is true at 82),
        // so a stranger is god in both configurations and `if (!god)`
        // (1424-1425) skips the estate clamp. Deriving it from `administrator`
        // instead clamps the two `*-skips-limits` rows: the pin records their
        // 45 cells whole, the centre at `41b00000`, where that fold writes
        // `41940000` in all 45, the value `limits-clamp-nongod` records.
        let mode = if obs.no_module {
            PermissionMode::NoModule
        } else if obs.bypass {
            PermissionMode::Bypass
        } else {
            PermissionMode::Enforce
        };
        let administrator = match (obs.no_module, obs.bypass) {
            (true, _) => false,
            (false, true) => true,
            (false, false) => obs.user_level >= 200,
        };
        let estate_staff = match obs.actor.as_str() {
            "estate-owner" => true,
            "manager" => obs.estate_managers,
            _ => false,
        };
        let actor = actor_id(&fixture.users, &obs.actor);
        let member_group = obs
            .member_group
            .as_deref()
            .map(uuid)
            .unwrap_or_else(|| uuid(&fixture.users.parcel_group));

        // The parcels: the recording channel's rectangles as real parcels, in
        // the channel's order, the first match answering the clipped lookup
        // (PermissionsModule.cs 2052). Each carries the local id the oracle's
        // own `LandData` gives it (`LocalID = i + 1`), which is what the
        // flood's named-parcel lookup answers.
        let parcels: Vec<Parcel> = obs
            .parcels
            .iter()
            .enumerate()
            .map(|(index, spec)| {
                let mut parcel = crate::parcels::edit::terraform_parcel(
                    actor_id(&fixture.users, &spec.owner),
                    spec.group_id.as_deref().map(uuid).unwrap_or_default(),
                    spec.group_owned,
                    spec.flags,
                );
                parcel.local_id = index as i32 + 1;
                parcel
            })
            .collect();

        // `GetLandObjectClippedXY`, which `LandChannel.cs` 133-136 hands to the
        // land management module (985-1018) and which rounds the metre and
        // clips a negative one to 0: the recording channel answers the first
        // rectangle that covers the metre, so the replay's parcels are read in
        // the same order and the first match answers. The y argument is not
        // read because the pin's rectangles split on x alone
        // (`InCells`, `tools/terrain-brush-oracle/Program.cs`).
        let clipped = |x: f32| -> Option<&Parcel> {
            obs.parcels
                .iter()
                .zip(&parcels)
                .find(|(spec, _)| in_cells(&spec.cells, x, size))
                .map(|(_, parcel)| parcel)
        };
        let ask = |parcel: Option<&Parcel>| -> bool {
            crate::parcels::edit::can_terraform_land(
                actor,
                &|group: Uuid| (obs.member && group == member_group).then_some(obs.powers),
                administrator,
                estate_staff,
                mode,
                parcel,
                obs.block_terraform,
            )
        };
        // The `parcelLocalID == -1` arm's per-cell ask (1477), and the named
        // arm's single ask (1487) — the latter through the pin's own encoding
        // (PermissionsModule.cs 2043-2053), which sends an id at or above 0 to
        // `GetLandObject(id)` and a lower one to `GetLandObjectClippedXY(-1,
        // -1)`, the region's south-west cell.
        let may_terraform = |x: i32, _y: i32| -> bool { ask(clipped(x as f32)) };
        let may_terraform_parcel = |local_id: i32| -> bool {
            let parcel = if local_id >= 0 {
                parcels.iter().find(|parcel| parcel.local_id == local_id)
            } else {
                clipped(-1.0)
            };
            ask(parcel)
        };
        // The named parcel's `LandBitmap` (1494-1515): the replay answers the
        // oracle's own fill, cell by cell from the case's rectangle at each
        // cell's origin metre, over the region's grid. `LandObject.cs` 357
        // allocates every parcel's bitmap at `regionSize /
        // Constants.LandUnit` on both axes, from the sizes 355-356 read, and
        // `Constants.LandUnit` is 4 (Constants.cs 56), so the region's own size
        // is the bitmap's bound.
        let replay = Replay {
            parcels: &parcels,
            specs: &obs.parcels,
            size,
            cells: size / 4,
            parcel_ask: &may_terraform_parcel,
        };

        let mut world = BrushWorld {
            map: &mut map,
            baked: &baked,
            may_terraform: &may_terraform,
            // The pin's own `IsGod` answer for this case, not the fold above:
            // the two differ exactly where the handler is absent or bypassing,
            // and there the pin skips `EnforceEstateLimits` (1424-1425).
            god: obs.is_god,
            raise_limit: obs.raise_limit as f32,
            lower_limit: obs.lower_limit as f32,
        };

        // The steps. A block that is not the first and whose wait is zero or
        // absent the pin's cooldown skipped (1369-1370, stamped in the finally
        // at 1537-1541): the replay paints nothing for it, and the case's own
        // observation — the map untouched — is what it recorded.
        assert_eq!(
            obs.steps.len(),
            obs.brushes.len(),
            "{id}: one step per brush"
        );
        let mut before = world.map.cells().to_vec();
        for (index, spec) in obs.brushes.iter().enumerate() {
            let step = &obs.steps[index];
            let skipped = index > 0
                && obs
                    .wait_ms_before
                    .as_ref()
                    .and_then(|waits| waits.get(index))
                    .copied()
                    .unwrap_or(0)
                    == 0;
            if !skipped {
                let outcome = replay_brush(spec, &mut world, &replay);
                assert_eq!(
                    outcome.known_action,
                    spec.action <= effects::REVERT,
                    "{id} step {index}: the action's knownness"
                );
            }
            let after = world.map.cells().to_vec();
            assert_eq!(
                changed_cells(&before, &after, size),
                step.changed,
                "{id} step {index}: the changed cells"
            );
            assert_eq!(digest(&after), step.digest, "{id} step {index}: the map");
            before = after;
        }

        // Q739's bake: where the case fired the delegate after its brushes
        // (LLClientView.cs 11243-11245), the replay performs what the pin
        // recorded of it — `UpdateBakedMap` (TerrainModule.cs 752-759) copies
        // the live map into `m_baked` and `Scene.SaveBakedTerrain` (2291-2296)
        // stores the copy — then fires the after-bake brushes against the
        // baseline the bake left, so the walk below reads the same map the
        // pin's walk ran over. The live map stands: the pin's bake copies it
        // and never writes it, and the copy the bake installs is the
        // heightfield with the taints cleared (`TerrainData.Clone`, 327-333)
        // — the digest the block records as `bakedAfter`.
        if let Some(bake) = &obs.bake {
            assert!(
                bake.live_changed.is_empty(),
                "{id}: the bake leaves the live map alone"
            );
            assert_eq!(
                digest(map.cells()),
                bake.live_digest,
                "{id}: the live map at the bake"
            );
            assert_eq!(
                digest(baked.cells()),
                bake.baked_before,
                "{id}: the recorded baseline is the row's baked map"
            );
            let installed = map.baked_copy();
            let baseline: &Heightmap = if bake.store_calls.is_empty() {
                // The owner gate refused — or the packet gate never fired the
                // delegate — so the pin installs nothing: the recorded
                // baseline stands and no row is stored. Which of the two it
                // was, the region's gate replay says from the case's verdicts.
                assert_eq!(
                    bake.baked_after, bake.baked_before,
                    "{id}: a refused bake leaves the baseline"
                );
                &baked
            } else {
                assert_eq!(
                    digest(installed.cells()),
                    bake.baked_after,
                    "{id}: the installed copy is the live map's"
                );
                for call in &bake.store_calls {
                    assert_eq!(
                        call.digest, bake.baked_after,
                        "{id}: the stored row is the baked map"
                    );
                }
                &installed
            };
            let mut world_after = BrushWorld {
                map: &mut map,
                baked: baseline,
                // The bake moves the estate-limit baseline and `Revert`'s
                // blend target, never the admission rule: the same world,
                // over the moved baseline.
                may_terraform: &may_terraform,
                god: obs.is_god,
                raise_limit: obs.raise_limit as f32,
                lower_limit: obs.lower_limit as f32,
            };
            assert_eq!(
                bake.after_brushes.len(),
                after_bake.len(),
                "{id}: one step per after-bake brush"
            );
            let mut before_after = world_after.map.cells().to_vec();
            for (index, spec) in after_bake.iter().enumerate() {
                let step = &bake.after_brushes[index];
                let outcome = replay_brush(spec, &mut world_after, &replay);
                assert_eq!(
                    outcome.known_action,
                    spec.action <= effects::REVERT,
                    "{id} after-bake step {index}: the action's knownness"
                );
                let after = world_after.map.cells().to_vec();
                assert_eq!(
                    changed_cells(&before_after, &after, size),
                    step.changed,
                    "{id} after-bake step {index}: the changed cells"
                );
                assert_eq!(
                    digest(&after),
                    step.digest,
                    "{id} after-bake step {index}: the map"
                );
                before_after = after;
            }
        }

        // The walk: the taints the steps — and the after-bake brushes — left
        // are the patches the pin sent, in
        // the pin's order — `GetAndClearNextTaint` walks the taint array
        // ascending (907-943), and `SendToClients` folds each index to its
        // patch the way the replay does (1126-1165).
        let indices = map.check_terrain_updates();
        let columns = size / fixture.patch_size;
        let pairs: Vec<[i32; 2]> = indices
            .iter()
            .map(|&index| {
                let py = index / columns;
                [index - py * columns, py]
            })
            .collect();
        assert_eq!(pairs, obs.patches, "{id}: the patches in the walk's order");
        assert_eq!(
            obs.bodies.len(),
            obs.patches.len(),
            "{id}: one body per patch"
        );

        // The bodies: the port's single-patch `LayerData` for each patch the
        // pin sent, byte for byte against the pinned compressor's output — the
        // same `CreatePatchFromTerrainData` call `SendLayerData` makes per
        // patch (LLClientView.cs 1826), and the same layer type it computes
        // for a map this size (1800-1801: `Land`, 0x4c).
        for body in &obs.bodies {
            let layer = crate::compress::land_patch_layer(&map, body.patch_x, body.patch_y);
            assert_eq!(
                layer.kind, obs.kind,
                "{id}: patch ({},{}) layer type",
                body.patch_x, body.patch_y
            );
            // The recorded bits are `CreatePatchFromTerrainData`'s own output —
            // the patch between the stride, count, type and end-marker bytes
            // `SendLayerData` frames them with (LLClientView.cs 1826) — so they
            // compare against the port's patch bits for the same patch.
            // `BytePos` steps back one byte when the packing ends byte-aligned
            // — the getter `crate::bits`'s `bytes()` mirrors, and the pin's own
            // framing shows the `+ 1` at LLClientView.cs 1837 and 1865 — so the
            // hex runs one byte past it and the total is
            // `BitPos == 0 ? bytes * 8 : (bytes - 1) * 8 + BitPos`.
            let hex_bytes = body.bits.len() / 2;
            let total = if body.bit_pos == 0 {
                hex_bytes * 8
            } else {
                (hex_bytes - 1) * 8 + body.bit_pos as usize
            };
            let mut recorded = Vec::with_capacity(total);
            for character in body.bits.chars() {
                let value = character
                    .to_digit(16)
                    .unwrap_or_else(|| panic!("{id}: the body's hex is hex"));
                for bit in (0..4).rev() {
                    recorded.push(value >> bit & 1 == 1);
                }
            }
            recorded.truncate(total);
            let (_, rust_bits) = crate::compress::land_patch_bits(&map)
                .into_iter()
                .find(|((px, py), _)| *px == body.patch_x && *py == body.patch_y)
                .unwrap_or_else(|| {
                    panic!(
                        "{id}: patch ({},{}) is in the map",
                        body.patch_x, body.patch_y
                    )
                });
            assert_eq!(
                rust_bits, recorded,
                "{id}: patch ({},{}) bits",
                body.patch_x, body.patch_y
            );
        }

        // The unknown action's captured debug line, and the taint event only
        // the wiring case's public trigger fires (932-935). Each branch logs its
        // own line for the same action: the point's at 1430, the flood's at
        // 1531, and a brush that is not a point never reaches the point's.
        let unknown: Vec<&BrushSpec> = obs
            .brushes
            .iter()
            .filter(|brush| brush.action > effects::REVERT)
            .collect();
        for brush in &unknown {
            let (logs, kind) = if is_point(brush) {
                (&obs.unknown_action_logs, "brush")
            } else {
                (&obs.flood_unknown_logs, "flood")
            };
            let line = format!("Unknown terrain {kind} type {}", brush.action);
            assert!(
                logs.contains(&line),
                "{id}: the pin logged the unknown action"
            );
        }
        if unknown.is_empty() {
            assert!(
                obs.unknown_action_logs.is_empty(),
                "{id}: no unknown action, no point debug line"
            );
            assert!(
                obs.flood_unknown_logs.is_empty(),
                "{id}: no unknown action, no flood debug line"
            );
        }
        assert_eq!(obs.tainted_event, obs.wiring, "{id}: the taint event");
    }
}
