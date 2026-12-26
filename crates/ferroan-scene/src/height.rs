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
//   Source/OpenSim.Framework/TerrainData.cs
//     (GetHeight, FromCompressedTerrainSerializationV2D,
//      FromCompressedTerrainSerializationV2DGZip, GetPatchMinMax, GetPatchBlock)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs (MakeRootAgent)
//   KanikaBreed/OpenSim-Tranquillity @ c70fee205f64ee8672a8d607cef6a733931da951
//   Source/OpenSim.Framework/TerrainData.cs
//     (GetDatabaseBlob, ToCompressedTerrainSerializationV2DGzip)
//   KanikaBreed/OpenSim-Tranquillity @ c401bceecd1684832ae8ba86a31b5ee01a4ded7b
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (TriangleNormal, NormalToSlope, CellCorners and TriangleNormalAt,
//      10210-10251: the four triangle helpers llGroundSlope's answer runs,
//      ported from Halcyon's TerrainChannel.cs as the pin's own comments
//      name them; GroundPoint's clamp is the frame handler's own, inline in
//      frame.rs's scene_ground_slope)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//
// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite LSLSystemAPI.cs 1-7 and 9-37. The full Halcyon terms are also in
// licenses/Halcyon.txt.
//
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Heightmap stored the way `TerrainData` serializes it: Y outer, X inner.
//! A truncated or unknown blob fails closed. C# would `ClearLand()` to 21
//! and keep running; this row refuses to start on a damaged store.

use std::io::{Read, Write};

use ferroan_diag::{Kind, TERRAIN_BLOB, TERRAIN_EDGE};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use crate::error::TerrainError;

/// `TerrainData.DefaultTerrainHeight`.
pub const DEFAULT_HEIGHT: f32 = 21.0;

/// `Constants.MaximumRegionSize`.
pub const MAX_EDGE: i32 = 4096;

/// Eight-byte header plus one float for every cell of a 4096 metre map.
pub const BLOB_CAP: usize = 8 + 4096 * 4096 * 4;

const PATCH: i32 = 16;
/// `Constants.TerrainPatchSize` (Constants.cs), the 16 m patch edge the
/// taint bits, the estate-limit walk and the viewer's `LayerData` patches
/// step by.
pub(crate) const PATCH_SIZE: i32 = PATCH;
const REVISION_V2: i32 = 22;
/// `DBTerrainRevision.Variable2DGzip`, the revision `GetDatabaseBlob` writes.
pub const REVISION_V2_GZIP: i32 = 23;

/// One region's heightmap. Index is `y * width + x`.
///
/// `patch_tainted` is `TerrainData`'s 16 m taint bits, clear on construction
/// the way a decoded blob calls `ClearTaint`. `save_pending` is
/// `TerrainModule.m_tainted`: the patch check sets it, and the terrain tick
/// clears it and stores the row.
#[derive(Clone, Debug)]
pub struct Heightmap {
    width: i32,
    height: i32,
    cells: Vec<f32>,
    patch_tainted: Vec<bool>,
    save_pending: bool,
}

/// The shape the frame's terrain tick hands the region's store worker: one
/// cell changed over the default height, the patch check run, and the save
/// flag raised — [`Heightmap::check_terrain_updates`]'s answer to a taint.
/// The region crate's store worker tests compile this crate as a dependency,
/// so `cfg(test)` would hide them, and no public constructor sets the flag:
/// `from_blob` clears it and `assign_cell` stays crate-private until the
/// terrain editor (P5.18k, Q624) is the first writer of the running map.
/// Not a production path: no production caller exists, and the contract is
/// positive dimensions from the test callers' literals — the assert below
/// refuses anything else loudly instead of letting it wrap through
/// `as usize` into an allocation-sized overflow.
#[doc(hidden)]
pub fn heightmap_with_pending_save(
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    value: f32,
) -> Heightmap {
    // The assert is the contract and the refusal: the workspace lints deny
    // `expect` in library code — this `#[doc(hidden)]` helper is compiled
    // for every target, test or not — so the size math carries no loud form
    // of its own. With both factors positive, `as usize` carries the same
    // value, and the product of two positive `i32`s cannot wrap a 64-bit
    // `usize`; `saturating_mul` keeps a narrower target's residual loud —
    // the allocation-sized overflow the canary's mutation measured — rather
    // than silent.
    assert!(
        width > 0 && height > 0,
        "the test helper needs positive dimensions, got {width}x{height}"
    );
    let len = (width as usize).saturating_mul(height as usize).max(1);
    let mut map = Heightmap::from_cells(width, height, vec![DEFAULT_HEIGHT; len]);
    map.assign_cell(x, y, value);
    map.check_terrain_updates();
    map
}

impl Heightmap {
    /// A map of `width * height` cells, `y * width + x`. The caller checks
    /// the edges and the length. Patch taints start clear, which matches a
    /// serialized row read back (`Clone` builds a fresh `TerrainData` and the
    /// heightfield is copied over it) and `TerrainData(int, int, int)`. Pin8's
    /// `PinHeadIsland` writes through the indexer, so a newly generated
    /// island starts tainted and the first tick after startup stores the
    /// same row again. `from_cells` does not taint; a heightmap file's
    /// decoded channel does, and takes [`Self::from_loader_cells`].
    pub fn from_cells(width: i32, height: i32, cells: Vec<f32>) -> Self {
        Self::with_cells(width, height, cells)
    }

    /// The channel a heightmap file loader builds: [`Self::from_cells`]'s
    /// cells plus the taints the pin's loaders leave on them.
    ///
    /// Every loader writes its samples through `TerrainChannel`'s indexer
    /// (`TerrainChannel.cs` 143–155), which drops a non-finite value and
    /// otherwise reaches `TerrainData`'s indexer (`TerrainData.cs` 105–109):
    /// the 16 m patch goes tainted when the written cell differs from the one
    /// already stored. The channel starts at `ClearLand(0f)` (238–242), which
    /// writes the heightfield directly and leaves the taint bits clear, so
    /// "differs from the stored one" here is "is not zero". −0.0 compares
    /// equal to +0.0 in both languages and so taints in neither.
    ///
    /// Without those bits the frame's terrain check finds no patch to send,
    /// the save flag stays clear and the tick stores no terrain row, so the
    /// next start reloads the row the previous live terrain left
    /// (`TerrainModule.cs` 355–400 installs the channel, 907–942 and
    /// 949–971 are the check and the tick). An all-zero file matches the pin
    /// either way, because the indexer taints nothing there.
    pub fn from_loader_cells(width: i32, height: i32, cells: Vec<f32>) -> Self {
        let mut map = Self::with_cells(width, height, cells);
        map.taint_loader_patches();
        map
    }

    fn with_cells(width: i32, height: i32, cells: Vec<f32>) -> Self {
        let patches_x = width / PATCH;
        let patches_y = height / PATCH;
        let count = if patches_x > 0 && patches_y > 0 {
            usize::try_from(patches_x)
                .unwrap_or(0)
                .saturating_mul(usize::try_from(patches_y).unwrap_or(0))
        } else {
            0
        };
        Self {
            width,
            height,
            cells,
            patch_tainted: vec![false; count],
            save_pending: false,
        }
    }

    /// `TerrainData.Clone` (`TerrainData.cs` 327–333) builds a new map and
    /// copies the heightfield. The new map's taints start clear. Derived
    /// `Clone` would copy `patch_tainted` and `save_pending`.
    pub(crate) fn baked_copy(&self) -> Self {
        Self::with_cells(self.width, self.height, self.cells.clone())
    }

    /// `TerrainData.GetDatabaseBlob`: revision 23 and
    /// `ToCompressedTerrainSerializationV2DGzip`. The plain stream is the X
    /// and Y sizes, then every cell (Y outer, X inner) after
    /// `MathF.Round(h, 3, MidpointRounding.AwayFromZero)`. C# copies its
    /// gzip member out before the trailer is written; this one is complete,
    /// which `GZipStream` reads the same.
    pub fn to_blob(&self) -> Result<(i32, Vec<u8>), TerrainError> {
        let mut plain = Vec::with_capacity(8 + self.cells.len() * 4);
        plain.extend_from_slice(&self.width.to_le_bytes());
        plain.extend_from_slice(&self.height.to_le_bytes());
        for value in &self.cells {
            plain.extend_from_slice(&round3_away(*value).to_le_bytes());
        }
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(&plain)
            .map_err(|error| TerrainError::Store(format!("gzip: {error}")))?;
        let blob = encoder
            .finish()
            .map_err(|error| TerrainError::Store(format!("gzip: {error}")))?;
        Ok((REVISION_V2_GZIP, blob))
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn cells(&self) -> &[f32] {
        &self.cells
    }

    /// `TerrainData`'s setter. `MergeWithBounding` writes that field, so a
    /// non-finite sum is stored. IEEE-equal cells, including −0 and +0, stay.
    /// A change sets the 16 m patch taint (`x / 16 + (y / 16) * patches_x`).
    /// NaN is never equal to NaN, so writing it taints again.
    pub(crate) fn assign_cell(&mut self, x: i32, y: i32, value: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let index = (y as usize) * (self.width as usize) + (x as usize);
        let Some(cell) = self.cells.get_mut(index) else {
            return;
        };
        if *cell != value {
            *cell = value;
            self.taint_patch(x, y);
        }
    }

    /// `TerrainData` indexer: `m_taints.Set(x / 16 + (y / 16) * m_taintSizeX)`.
    /// A map with no 16 m patch (the edge divides to zero) has nowhere to
    /// record it. `TerrainTaintsArray.Set` would throw; this load does not.
    fn taint_patch(&mut self, x: i32, y: i32) {
        let patches_x = self.width / PATCH;
        let patches_y = self.height / PATCH;
        if patches_x <= 0 || patches_y <= 0 {
            return;
        }
        let px = x / PATCH;
        let py = y / PATCH;
        if px < 0 || py < 0 || px >= patches_x || py >= patches_y {
            return;
        }
        let index = (py as usize) * (patches_x as usize) + (px as usize);
        if let Some(patch) = self.patch_tainted.get_mut(index) {
            *patch = true;
        }
    }

    /// The taints a heightmap file loader's writes leave behind
    /// ([`Self::from_loader_cells`]): every patch holding a cell the
    /// `ClearLand(0f)` base did not already hold. The fold is the indexer's,
    /// `x / 16 + (y / 16) * patches_x`, and a cell outside the patch grid — a
    /// buffer longer than `width * height`, or an edge that does not divide by
    /// 16 — taints nothing, as [`Self::taint_patch`]'s bound does.
    fn taint_loader_patches(&mut self) {
        let patches_x = self.width / PATCH;
        let patches_y = self.height / PATCH;
        if patches_x <= 0 || patches_y <= 0 {
            return;
        }
        let patches_x = patches_x as usize;
        let patches_y = patches_y as usize;
        // Both factors are at least `PATCH` once the guard above has passed,
        // so neither `as` goes negative and the row width is never zero.
        let width = self.width as usize;
        for (index, cell) in self.cells.iter().enumerate() {
            // A non-finite cell never reached the pin's heightfield: the
            // `TerrainChannel` indexer drops it (`TerrainChannel.cs`
            // 152-153). The guard is not redundant, because NaN does not
            // compare equal to zero and would taint here.
            if *cell == 0.0 || !cell.is_finite() {
                continue;
            }
            let px = (index % width) / (PATCH as usize);
            let py = (index / width) / (PATCH as usize);
            if px >= patches_x || py >= patches_y {
                continue;
            }
            let patch = py * patches_x + px;
            if let Some(tainted) = self.patch_tainted.get_mut(patch) {
                *tainted = true;
            }
        }
    }

    /// `TerrainTaintsArray.TaitedCount()` (`TerrainTaintsArray.cs` 74-77): how
    /// many of the 16 m patches are marked. The read the C# oracle takes after
    /// a load, and what a replay of that reading compares against.
    pub fn tainted_patches(&self) -> usize {
        self.patch_tainted
            .iter()
            .filter(|tainted| **tainted)
            .count()
    }

    /// `ITerrainModule.TaintTerrain`'s half (`TerrainModule.cs` 584-594,
    /// Q519): every 16 m patch marked tainted, so the frame's next terrain
    /// check sends the whole map to every open viewer — the `LayerData`
    /// `osTerrainFlush`'s live clause names. The pin sets the per-client
    /// patch-update flags; Ferroan's viewer-visible taint is the map's own
    /// bits, which `terrain_check` walks. The save flag is left alone: the
    /// pin's `TaintTerrain` does not set `m_tainted`, and
    /// [`Self::check_terrain_updates`] raises it when the check walks these
    /// bits — the save the pin's flush does not make is recorded in
    /// docs/found/Q519.md.
    pub(crate) fn taint_all_patches(&mut self) {
        for patch in self.patch_tainted.iter_mut() {
            *patch = true;
        }
    }

    /// `EventManager_TerrainCheckUpdatesAsync`'s taint walk (Q624): the
    /// pin's walk loops on `terrData.GetAndClearNextTaint(nextChanged)` until
    /// it answers -1 (`while((nextChanged = ...) >= 0)`), answering each
    /// tainted patch index in ascending order and clearing it as it goes
    /// (`TerrainTaintsArray.GetAndClearNextTrue`, TerrainTaintsArray.cs 291).
    /// Every tainted patch is cleared; if one was set, `m_tainted` becomes
    /// true. The returned indices are the patches the pin's `SendToClients`
    /// sends, in the pin's order; the other callers keep the save-flag half
    /// alone.
    pub fn check_terrain_updates(&mut self) -> Vec<i32> {
        let mut found = Vec::new();
        for (index, patch) in self.patch_tainted.iter_mut().enumerate() {
            if *patch {
                *patch = false;
                found.push(index as i32);
            }
        }
        if !found.is_empty() {
            self.save_pending = true;
        }
        found
    }

    /// `TerrainData.IsTaintedAt(xx, yy)` (TerrainData.cs 263-267), the
    /// clearing-free read `EnforceEstateLimits` takes: the cell folds into
    /// its 16 m patch, and the patch index is the pin's
    /// `xx / 16 + (yy / 16) * patches_x`. The pin's `Get` (TerrainTaintsArray.cs
    /// 86-91) indexes without a bound, so a folded index past the array throws;
    /// the pin's own caller cannot reach it (`EnforceEstateLimits` walks
    /// `startX..=endX`, both clamped inside the map). The Rust guard answers
    /// false for a fold past the map instead of panicking, on an input the
    /// ported call sites never produce.
    pub(crate) fn is_tainted_at(&self, x: i32, y: i32) -> bool {
        let patches_x = self.width / PATCH;
        let patches_y = self.height / PATCH;
        if patches_x <= 0 || patches_y <= 0 {
            return false;
        }
        let px = x / PATCH;
        let py = y / PATCH;
        if px < 0 || py < 0 || px >= patches_x || py >= patches_y {
            return false;
        }
        let index = (py as usize) * (patches_x as usize) + (px as usize);
        self.patch_tainted.get(index).copied().unwrap_or(false)
    }

    /// The terrain tick reads `m_tainted` and clears it before `SaveTerrain`.
    pub(crate) fn take_terrain_tick(&mut self) -> bool {
        let pending = self.save_pending;
        self.save_pending = false;
        pending
    }

    /// `EventManager_OnTerrainTick`'s `if (m_tainted)` (`TerrainModule.cs`
    /// 955): the read-only look the frame's tick takes before it hands the
    /// map to the region's store worker. A clear flag hands nothing, as the
    /// pin's clear flag stores nothing.
    pub(crate) fn terrain_tick_pending(&self) -> bool {
        self.save_pending
    }

    #[cfg(test)]
    pub(crate) fn taints_are_clear(&self) -> bool {
        !self.save_pending && self.patch_tainted.iter().all(|tainted| !*tainted)
    }

    #[cfg(test)]
    pub(crate) fn any_patch_tainted(&self) -> bool {
        self.patch_tainted.iter().any(|tainted| *tainted)
    }

    #[cfg(test)]
    pub(crate) fn decompress_v2(blob: &[u8]) -> Result<Vec<u8>, TerrainError> {
        gunzip(blob)
    }

    /// `TerrainData.CreateFromDatabaseBlobFactory` for revisions 22 and 23.
    ///
    /// `width` and `height` are the region size. A blob that names a smaller
    /// map leaves the rest at 21. A larger blob is clipped to the region.
    pub fn from_blob(
        revision: i32,
        blob: &[u8],
        width: i32,
        height: i32,
    ) -> Result<Self, TerrainError> {
        check_edge(width)?;
        check_edge(height)?;
        if blob.len() > BLOB_CAP {
            refuse_blob(blob.len());
            return Err(TerrainError::Blob);
        }
        let plain = match revision {
            REVISION_V2 => blob.to_vec(),
            REVISION_V2_GZIP => gunzip(blob)?,
            other => return Err(TerrainError::Revision(other)),
        };
        if plain.len() > BLOB_CAP {
            refuse_blob(plain.len());
            return Err(TerrainError::Blob);
        }
        decode_v2(&plain, width, height)
    }

    /// `TerrainData.GetHeight`. Edges clamp. Interior cells split on `dy > dx`.
    pub fn height_at(&self, x: f32, y: f32) -> f32 {
        let mix = self.width - 1;
        let miy = self.height - 1;
        if x <= 0.0 {
            return self.edge_y(0, y, miy);
        }
        let ix = x as i32;
        if ix >= mix {
            return self.edge_y(mix, y, miy);
        }
        let dx = x - ix as f32;
        if y <= 0.0 {
            let h = self.cell(ix, 0);
            return h + (self.cell(ix + 1, 0) - h) * dx;
        }
        let iy = y as i32;
        if iy >= miy {
            let h = self.cell(ix, miy);
            return h + (self.cell(ix + 1, miy) - h) * dx;
        }
        let dy = y - iy as f32;
        let h0 = self.cell(ix, iy);
        if dy > dx {
            let h2 = self.cell(ix, iy + 1);
            let h1 = (h2 - h0) * dy;
            let h2 = (self.cell(ix + 1, iy + 1) - h2) * dx;
            h0 + h1 + h2
        } else {
            let h2 = self.cell(ix + 1, iy);
            let h1 = (h2 - h0) * dx;
            let h2 = (self.cell(ix + 1, iy + 1) - h2) * dy;
            h0 + h1 + h2
        }
    }

    /// `GetPatchMinMax`, including the last cell of the first column.
    pub(crate) fn patch_min_max(&self, px: i32, py: i32) -> (f32, f32) {
        let x0 = px * PATCH;
        let y0 = py * PATCH;
        let mut min = self.cell(x0, y0);
        let mut max = min;
        for x in x0..x0 + PATCH {
            for y in y0..y0 + PATCH {
                let value = self.cell(x, y);
                if value > max {
                    max = value;
                } else if value < min {
                    min = value;
                }
            }
        }
        (min, max)
    }

    /// `GetPatchBlock`: Y outer, X inner, after the DC and scale.
    pub(crate) fn patch_block(&self, px: i32, py: i32, sub: f32, premult: f32) -> [f32; 256] {
        let mut block = [0.0; 256];
        let mut k = 0;
        let x0 = px * PATCH;
        let y0 = py * PATCH;
        for y in y0..y0 + PATCH {
            for x in x0..x0 + PATCH {
                block[k] = (self.cell(x, y) - sub) * premult;
                k += 1;
            }
        }
        block
    }

    fn edge_y(&self, x: i32, y: f32, miy: i32) -> f32 {
        if y <= 0.0 {
            return self.cell(x, 0);
        }
        let iy = y as i32;
        // The right edge compares `y`, the top edge compares `iy`. Both are C#.
        if x == self.width - 1 {
            if y >= miy as f32 {
                return self.cell(x, miy);
            }
        } else if iy >= miy {
            return self.cell(x, miy);
        }
        let dy = y - iy as f32;
        let h = self.cell(x, iy);
        h + (self.cell(x, iy + 1) - h) * dy
    }

    fn cell(&self, x: i32, y: i32) -> f32 {
        let index = (y as usize) * (self.width as usize) + (x as usize);
        self.cells.get(index).copied().unwrap_or(DEFAULT_HEIGHT)
    }

    /// Integer cell under a standing avatar, `y * width + x`. Out of range is 0.
    /// [`Heightmap::height_at`] still interpolates.
    pub fn standing_cell(&self, x: i32, y: i32) -> f32 {
        self.cell_height(x, y)
    }

    pub(crate) fn cell_height(&self, x: i32, y: i32) -> f32 {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return 0.0;
        }
        let index = (y as usize) * (self.width as usize) + (x as usize);
        self.cells.get(index).copied().unwrap_or(0.0)
    }

    /// `TerrainChannel.MaxHeight()` (TerrainChannel.cs 174-186): the highest
    /// cell plus one. The scan starts at `float.MinValue` and replaces only
    /// on a strict `>`, so NaN and negative infinity never win the maximum
    /// and an all-NaN or empty map keeps the starting value, while positive
    /// infinity wins it. The `(int)` cast saturates on the runtime the pin's
    /// recordings were made on —
    /// [`float_to_i32`] — and the `+ 1` is an unchecked int add, so it wraps:
    /// a flat 3e9 channel answers `int.MaxValue + 1`, which is
    /// `int.MinValue`, as the fixture records, and a flat positive-infinity
    /// channel saturates the same way. `SaveToStream`'s gate
    /// (TerrainModule.cs 568) compares every loader's `SupportedHeight`
    /// against this, strictly.
    pub fn max_height(&self) -> i32 {
        let mut max = f32::MIN;
        for &current in &self.cells {
            if current > max {
                max = current;
            }
        }
        float_to_i32(max).wrapping_add(1)
    }

    /// `TerrainChannel.CalculateNormalAt`, as the pin's `TriangleNormalAt`
    /// runs it (`LSLSystemAPI.cs` 10244-10251 at Pin10, from Halcyon's
    /// `TerrainChannel.cs` as the pin's comments name it): the normal of the
    /// triangle the point is in. Cells split like [/] — the upper-left
    /// (NW) triangle when `xOffset + (1 - yOffset) < 1`, the lower-right
    /// (SE) otherwise, the comparison strict, so a point exactly on the
    /// diagonal takes the SE triangle. The cell's four corners are
    /// `CellCorners` (10229-10238): the point's cell and its east and north
    /// neighbours, the last column and row repeating themselves, which is
    /// what makes `TriangleNormal`'s zero-delta arms reachable at the right
    /// and top edges.
    ///
    /// The point must already be held on the map: `GroundPoint`
    /// (`LSLSystemAPI.cs` 10200-10207) clamps it into
    /// `[0, Width - 0.01] × [0, Height - 0.01]` before the call, and that
    /// clamp is the frame handler's, not this one's. A NaN offset survives
    /// the pin's `Math.Clamp` and reaches the `(int)` casts, where the
    /// runtime's answer is undefined and Rust's cast saturates to 0 and reads
    /// cell 0 — a divergence recorded in `docs/found/Q457.md`, and the
    /// recording carries no NaN case.
    pub(crate) fn triangle_normal_at(&self, x: f32, y: f32) -> [f32; 3] {
        let cx = x as i32;
        let cy = y as i32;
        let x1 = (cx + 1).min(self.width - 1);
        let y1 = (cy + 1).min(self.height - 1);
        let p0 = [cx as f32, cy as f32, self.cell(cx, cy)];
        let p1 = [x1 as f32, cy as f32, self.cell(x1, cy)];
        let p2 = [cx as f32, y1 as f32, self.cell(cx, y1)];
        let p3 = [x1 as f32, y1 as f32, self.cell(x1, y1)];
        let x_offset = x - cx as f32;
        let y_offset = y - cy as f32;
        if x_offset + (1.0 - y_offset) < 1.0 {
            triangle_normal(&sub(&p2, &p3), &sub(&p0, &p2))
        } else {
            triangle_normal(&sub(&p0, &p1), &sub(&p1, &p3))
        }
    }
}

/// `TerrainChannel.TriangleNormal` (`LSLSystemAPI.cs` 10210-10218): the cross
/// product of two edge deltas, with Halcyon's two zero-delta arms. An arm
/// answers when a delta is exactly zero — the right and top edges' repeated
/// corner columns and rows make that reachable there — and the first arm's Y
/// is `delta2.Y * -delta1.Z` over a zero `delta1.Z`, a signed zero the
/// recording's exact text carries. The array equality is the pin's
/// component-wise `Vector3` equality: a delta built by subtracting corner
/// coordinates and heights is never `-0.0` in a component, so the two agree
/// on every input the callers produce.
fn triangle_normal(d1: &[f32; 3], d2: &[f32; 3]) -> [f32; 3] {
    if *d1 == [0.0; 3] {
        return [0.0, d2[1] * -d1[2], 1.0];
    }
    if *d2 == [0.0; 3] {
        return [d1[0] * -d1[2], 0.0, 1.0];
    }
    [
        d1[1] * d2[2] - d1[2] * d2[1],
        d1[2] * d2[0] - d1[0] * d2[2],
        d1[0] * d2[1] - d1[1] * d2[0],
    ]
}

/// `TerrainChannel.NormalToSlope` (`LSLSystemAPI.cs` 10221-10226): the
/// downhill vector of the normal, not normalised. A zero Z answers 1;
/// otherwise Z is the squared horizontal length over `-Z` — the pin writes
/// the divisor as `-1f * normal.Z`, and `-normal[2]` is that product bit for
/// bit, both being exact sign flips — so flat ground's `(0, 0, 1)` normal
/// answers the slope `(0, 0, -0)`: `0.0 / -1.0` is negative zero in .NET and
/// in Rust alike, and the recording's exact text carries the sign.
pub(crate) fn normal_to_slope(normal: [f32; 3]) -> [f32; 3] {
    let mut slope = normal;
    slope[2] = if normal[2] == 0.0 {
        1.0
    } else {
        (normal[0] * normal[0] + normal[1] * normal[1]) / -normal[2]
    };
    slope
}

/// One corner vector minus another, component by component: the pin's
/// `Vector3 - Vector3`.
fn sub(a: &[f32; 3], b: &[f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `MakeRootAgent` with no appearance and no physics: half-height is 0.8.
/// The avatar is lifted only when `height + 0.01 + 0.8` is above the start Z.
pub fn movement_z(start_z: f32, ground: f32) -> f32 {
    let lifted = ground + 0.01 + 0.8;
    if lifted > start_z { lifted } else { start_z }
}

/// `MathF.Round(x, 3, MidpointRounding.AwayFromZero)` in .NET 10: scale by
/// 1000 in `float`, add `0.5` less one ulp with the sign of the value,
/// truncate, and divide. Values at or beyond 1e8 are returned unchanged.
pub(crate) fn round3_away(x: f32) -> f32 {
    if x.is_nan() || x.abs() >= 1.0e8 {
        return x;
    }
    let scaled = x * 1000.0;
    let half = f32::from_bits(0.5f32.to_bits() - 1);
    (scaled + half.copysign(scaled)).trunc() / 1000.0
}

/// C#'s `(int)` of a float, as measured on the .NET 10 x64 runtime the
/// oracle builds against (Q733's cast probe, corroborated by the fixture's
/// own `save scene 3e9 max-height -2147483648`): the conversion **saturates**
/// — `3e9` answers `int.MaxValue`, `float.MinValue` answers `int.MinValue`,
/// each infinity answers the nearer bound — and NaN answers 0. An in-range
/// value truncates toward zero. That is exactly Rust's own `as` cast, so the
/// helper is the cast with the measured contract written down; the terrain
/// numerics that carry the pin's casts go through it ([`Heightmap::max_height`]
/// and `crate::merge`), and the recorded gate value proves the saturating
/// reading: `MaxHeight()` over a flat 3e9 channel is `int.MaxValue + 1`,
/// which wraps to `int.MinValue`.
pub(crate) fn float_to_i32(value: f32) -> i32 {
    value as i32
}

/// The same `(int)` of a double, for `TerrainChannel.Merge`'s rotation casts
/// (`TerrainChannel.cs` 249-255): the same saturating, NaN-answers-0
/// conversion the probe measured for floats, which is Rust's `as` cast again.
/// The rotation casts' inputs are bounded by the displacement's magnitude, so
/// the saturation never fires there; the helper carries the measured contract
/// regardless.
pub(crate) fn double_to_i32(value: f64) -> i32 {
    value as i32
}

pub(crate) fn check_edge(side: i32) -> Result<(), TerrainError> {
    if (16..=MAX_EDGE).contains(&side) && side % PATCH == 0 {
        return Ok(());
    }
    ferroan_diag::refuse(
        TERRAIN_EDGE,
        Kind::Hard,
        MAX_EDGE as u64,
        u64::try_from(side).unwrap_or(u64::MAX),
        "terrain",
    );
    Err(TerrainError::Edge)
}

pub(crate) fn refuse_blob(observed: usize) {
    ferroan_diag::refuse(
        TERRAIN_BLOB,
        Kind::Hard,
        BLOB_CAP as u64,
        observed as u64,
        "terrain",
    );
}

fn gunzip(blob: &[u8]) -> Result<Vec<u8>, TerrainError> {
    let mut decoder = GzDecoder::new(blob);
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match decoder.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if out.len().saturating_add(n) > BLOB_CAP {
                    refuse_blob(out.len().saturating_add(n));
                    return Err(TerrainError::Blob);
                }
                out.extend_from_slice(&buf[..n]);
            }
            // ToCompressedTerrainSerializationV2DGzip copies the member and
            // calls ToArray before GZipStream.Dispose writes the trailer.
            // A complete heightmap is the blob a region saved.
            Err(_) if v2_complete(&out) => break,
            Err(_) => return Err(TerrainError::Damaged),
        }
    }
    if !v2_complete(&out) {
        return Err(TerrainError::Damaged);
    }
    Ok(out)
}

fn v2_complete(plain: &[u8]) -> bool {
    if plain.len() < 8 {
        return false;
    }
    let Ok(x_bytes) = plain[0..4].try_into() else {
        return false;
    };
    let Ok(y_bytes) = plain[4..8].try_into() else {
        return false;
    };
    let sx = i32::from_le_bytes(x_bytes);
    let sy = i32::from_le_bytes(y_bytes);
    if sx <= 0 || sy <= 0 {
        return false;
    }
    let need = 8_u64.saturating_add((sx as u64).saturating_mul(sy as u64).saturating_mul(4));
    plain.len() as u64 >= need && need <= BLOB_CAP as u64
}

fn decode_v2(plain: &[u8], width: i32, height: i32) -> Result<Heightmap, TerrainError> {
    if plain.len() < 8 {
        return Err(TerrainError::Damaged);
    }
    let hm_x = i32::from_le_bytes(plain[0..4].try_into().map_err(|_| TerrainError::Damaged)?);
    let hm_y = i32::from_le_bytes(plain[4..8].try_into().map_err(|_| TerrainError::Damaged)?);
    if hm_x <= 0 || hm_y <= 0 {
        return Err(TerrainError::Damaged);
    }
    let floats = (hm_x as u64).saturating_mul(hm_y as u64);
    if floats.saturating_mul(4).saturating_add(8) > BLOB_CAP as u64 {
        refuse_blob(BLOB_CAP.saturating_add(1));
        return Err(TerrainError::Blob);
    }
    Ok(Heightmap::with_cells(
        width,
        height,
        read_clipped(plain, width, height)?,
    ))
}

fn read_clipped(plain: &[u8], width: i32, height: i32) -> Result<Vec<f32>, TerrainError> {
    // `decode_v2` returns `TerrainError::Damaged` when `plain` is shorter
    // than eight bytes. `gunzip` does the same unless `v2_complete` already
    // saw a header. The two slices below are that header.
    debug_assert!(plain.len() >= 8);
    let mut hm_x = i32::from_le_bytes(plain[0..4].try_into().map_err(|_| TerrainError::Damaged)?);
    let mut hm_y = i32::from_le_bytes(plain[4..8].try_into().map_err(|_| TerrainError::Damaged)?);
    if hm_x <= 0 || hm_y <= 0 {
        return Err(TerrainError::Damaged);
    }
    let stored_x = hm_x as usize;
    let stored_y = hm_y as usize;
    let need = 8usize
        .checked_add(
            stored_x
                .checked_mul(stored_y)
                .and_then(|n| n.checked_mul(4))
                .ok_or(TerrainError::Damaged)?,
        )
        .ok_or(TerrainError::Damaged)?;
    if plain.len() < need {
        return Err(TerrainError::Damaged);
    }
    // `BinaryReader` reads the clipped counts in file order. It does not skip
    // to the next stored row when the blob is wider than the region.
    if hm_x > width {
        hm_x = width;
    }
    if hm_y > height {
        hm_y = height;
    }
    let len = (width as usize)
        .checked_mul(height as usize)
        .ok_or(TerrainError::Edge)?;
    let mut cells = vec![DEFAULT_HEIGHT; len];
    let mut offset = 8;
    for yy in 0..hm_y {
        for xx in 0..hm_x {
            let value = f32::from_le_bytes(
                plain
                    .get(offset..offset + 4)
                    .ok_or(TerrainError::Damaged)?
                    .try_into()
                    .map_err(|_| TerrainError::Damaged)?,
            );
            offset += 4;
            let index = (yy as usize) * (width as usize) + (xx as usize);
            if let Some(slot) = cells.get_mut(index) {
                *slot = value;
            }
        }
    }
    Ok(cells)
}

/// The pin's taint rule read off a decoded channel's own cells: a 16 m patch is
/// tainted when it holds a cell the `ClearLand(0f)` base did not already hold.
/// The count [`Heightmap::from_loader_cells`] answers, recomputed here from the
/// cells alone so a loader's own test can compare the two without calling the
/// pass under test. The fold is the indexer's, `x / 16 + (y / 16) * patches_x`.
#[cfg(test)]
pub(crate) fn tainted_patches_from_cells(map: &Heightmap) -> usize {
    let patches_x = map.width / PATCH;
    let patches_y = map.height / PATCH;
    if patches_x <= 0 || patches_y <= 0 {
        return 0;
    }
    let patches_x = patches_x as usize;
    let width = map.width as usize;
    let mut marked = vec![false; patches_x * (patches_y as usize)];
    for (index, cell) in map.cells.iter().enumerate() {
        if *cell == 0.0 || !cell.is_finite() {
            continue;
        }
        let px = (index % width) / (PATCH as usize);
        let py = (index / width) / (PATCH as usize);
        if px < patches_x && py < patches_y as usize {
            marked[py * patches_x + px] = true;
        }
    }
    marked.iter().filter(|marked| **marked).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(side: i32, height: f32) -> Heightmap {
        let n = (side as usize) * (side as usize);
        Heightmap::from_cells(side, side, vec![height; n])
    }

    /// The helper's contract, pinned: a non-positive dimension is refused by
    /// the assert with its own message, not wrapped through `as usize` into
    /// an allocation-sized overflow that aborts the process.
    #[test]
    #[should_panic(expected = "the test helper needs positive dimensions")]
    fn the_pending_save_helper_refuses_non_positive_dimensions() {
        let _ = heightmap_with_pending_save(-1, 16, 0, 0, 22.0);
    }

    #[test]
    fn an_unchanged_cell_does_not_ask_for_a_save() {
        let mut map = flat(16, 21.0);
        map.assign_cell(0, 0, 21.0);
        map.check_terrain_updates();
        assert!(!map.take_terrain_tick());

        // −0 and +0 compare equal, so the patch stays clear.
        let mut zeros = flat(16, 0.0);
        zeros.assign_cell(3, 4, -0.0);
        zeros.check_terrain_updates();
        assert!(!zeros.take_terrain_tick());

        // NaN is not equal to NaN. Writing it over NaN taints, as the indexer does.
        let mut nan = flat(16, f32::NAN);
        nan.assign_cell(0, 0, f32::NAN);
        assert!(!nan.take_terrain_tick());
        nan.check_terrain_updates();
        assert!(nan.take_terrain_tick());
        assert!(!nan.take_terrain_tick());

        let mut changed = flat(32, 21.0);
        changed.assign_cell(16, 0, 22.0);
        assert!(!changed.take_terrain_tick());
        changed.check_terrain_updates();
        assert!(changed.take_terrain_tick());
        changed.check_terrain_updates();
        assert!(!changed.take_terrain_tick());
    }

    /// The loader channel's taints. `ClearLand(0f)`'s base is zero, so the
    /// patch a written cell taints is the one holding a cell that is not that
    /// zero, and the check spends exactly those.
    #[test]
    fn a_loader_channel_taints_only_the_patches_a_non_zero_cell_touched() {
        // 32 by 32 folds to two patches across, so the index is
        // `px + py * 2`.
        let mut cells = vec![0.0f32; 32 * 32];
        cells[0] = 5.0;
        cells[17 * 32 + 17] = 5.0;
        // Off the diagonal, and the only sample that is. A fold that swaps the
        // two factors puts this one in patch 2, which no sample earns, so the
        // index list reads the swap where a count would not.
        cells[17] = 5.0;
        let mut map = Heightmap::from_loader_cells(32, 32, cells);
        assert_eq!(
            map.tainted_patches(),
            3,
            "three patches hold a written cell"
        );
        assert!(map.is_tainted_at(0, 0));
        assert!(map.is_tainted_at(17, 17));
        assert!(map.is_tainted_at(17, 0));
        assert!(!map.is_tainted_at(0, 17), "the patch no sample touched");
        assert!(!map.is_tainted_at(0, 31));
        assert_eq!(
            map.check_terrain_updates(),
            vec![0, 1, 3],
            "the check answers the three patches, ascending"
        );
        assert!(map.terrain_tick_pending(), "the check raised the save flag");
        assert!(map.take_terrain_tick());
    }

    /// What the loader channel does not taint: the zero cell the base already
    /// held, the −0 that compares equal to it, the non-finite the pin's
    /// `TerrainChannel` indexer drops, and every cell of an all-zero file. The
    /// last is the case the review names, where the pin and a clear map agree.
    #[test]
    fn a_loader_channel_taints_nothing_the_base_already_held() {
        let mut cells = vec![0.0f32; 32 * 32];
        cells[0] = -0.0;
        cells[1] = f32::NAN;
        cells[2] = f32::INFINITY;
        let map = Heightmap::from_loader_cells(32, 32, cells);
        assert_eq!(map.tainted_patches(), 0, "nothing differs from the base");
        assert!(!map.any_patch_tainted());

        let mut flat = Heightmap::from_loader_cells(256, 256, vec![0.0f32; 256 * 256]);
        assert_eq!(flat.tainted_patches(), 0, "an all-zero file taints nothing");
        assert_eq!(flat.check_terrain_updates(), Vec::<i32>::new());
        assert!(!flat.terrain_tick_pending());
    }

    /// The loader channel's bounds. A cell buffer longer than the dimensions,
    /// an edge that does not divide by the 16 m patch, a grid taller than wide
    /// and a zero edge all fold past the patch grid, and each answers without
    /// tainting and without panicking — the bound `taint_patch` already carries
    /// for one cell.
    #[test]
    fn a_loader_channel_outside_the_patch_grid_taints_nothing_and_does_not_panic() {
        // 24 by 24 folds to one patch, so only a cell in the first 16 by 16
        // has a patch to taint.
        let mut cells = vec![0.0f32; 24 * 24];
        cells[20 * 24 + 20] = 5.0;
        let outside = Heightmap::from_loader_cells(24, 24, cells);
        assert_eq!(outside.tainted_patches(), 0, "the cell folds past the grid");

        let mut cells = vec![7.0f32; 5 * 5];
        cells[24] = 0.0;
        let short = Heightmap::from_loader_cells(24, 24, cells);
        assert_eq!(
            short.tainted_patches(),
            1,
            "a buffer shorter than the dimensions taints only the patch it covers"
        );

        let cells = vec![7.0f32; 24 * 24 + 64];
        let long = Heightmap::from_loader_cells(24, 24, cells);
        assert_eq!(
            long.tainted_patches(),
            1,
            "the cells inside the first patch taint it, the rest fold past"
        );

        // A grid taller than wide, where a cell past the one patch across folds
        // onto a patch the grid does have. The 24 by 24 case above cannot show
        // it: there the fold lands past the end of a one-patch grid, which the
        // `get_mut` already refuses, so the bound and its absence agree.
        let mut cells = vec![0.0f32; 24 * 48];
        cells[0] = 5.0;
        cells[20] = 5.0;
        let mut tall = Heightmap::from_loader_cells(24, 48, cells);
        assert_eq!(
            tall.check_terrain_updates(),
            vec![0],
            "the column past the grid earns no second patch"
        );

        let empty = Heightmap::from_loader_cells(0, 0, Vec::new());
        assert_eq!(empty.tainted_patches(), 0);
    }

    #[test]
    fn bilinear_matches_the_interior_split() {
        let mut map = flat(16, 10.0);
        map.cells[0] = 10.0;
        map.cells[1] = 20.0;
        map.cells[16] = 30.0;
        map.cells[17] = 40.0;
        let dy_gt = map.height_at(0.2, 0.5);
        let dx_gt = map.height_at(0.5, 0.2);
        assert!((dy_gt - 22.0).abs() < 0.001);
        assert!((dx_gt - 19.0).abs() < 0.001);
        assert_eq!(map.height_at(-1.0, -1.0), 10.0);
        assert_eq!(map.height_at(100.0, 100.0), 10.0);
    }

    #[test]
    fn movement_lifts_only_when_the_ground_is_above_the_start() {
        let lifted = movement_z(10.0, 21.0);
        assert!((lifted - (21.0 + 0.01 + 0.8)).abs() < f32::EPSILON);
        assert_eq!(movement_z(30.0, 21.0), 30.0);
    }

    #[test]
    fn patch_minmax_includes_the_last_cell_of_the_first_column() {
        let mut map = flat(16, 21.0);
        map.cells[15 * 16] = 40.0;
        let (min, max) = map.patch_min_max(0, 0);
        assert_eq!(min, 21.0);
        assert_eq!(max, 40.0);
    }

    #[test]
    fn gzip_roundtrip_keeps_the_extreme_cell() {
        let mut plain = Vec::new();
        plain.extend_from_slice(&16i32.to_le_bytes());
        plain.extend_from_slice(&16i32.to_le_bytes());
        for y in 0..16 {
            for x in 0..16 {
                let h: f32 = if x == 0 && y == 15 { 40.0 } else { 21.0 };
                plain.extend_from_slice(&h.to_le_bytes());
            }
        }
        let mut gzip = Vec::new();
        {
            use flate2::Compression;
            use flate2::write::GzEncoder;
            use std::io::Write;
            let mut enc = GzEncoder::new(&mut gzip, Compression::default());
            enc.write_all(&plain).unwrap();
            enc.finish().unwrap();
        }
        let map = Heightmap::from_blob(23, &gzip, 16, 16).unwrap();
        assert_eq!(map.cells[15 * 16], 40.0);
        assert_eq!(map.cells[0], 21.0);
    }

    #[test]
    fn unknown_revision_and_short_blob_fail_closed() {
        assert!(matches!(
            Heightmap::from_blob(11, &[0; 8], 16, 16),
            Err(TerrainError::Revision(11))
        ));
        assert!(matches!(
            Heightmap::from_blob(22, &[0; 4], 16, 16),
            Err(TerrainError::Damaged)
        ));
        assert!(matches!(
            Heightmap::from_blob(22, &[0; 8], 15, 16),
            Err(TerrainError::Edge)
        ));
    }

    /// Two stored bytes. `from_blob` stops in `decode_v2` and in `gunzip`.
    #[test]
    fn f055_read_clipped() {
        let bytes = [0xd3, 0x36];
        assert!(matches!(
            Heightmap::from_blob(REVISION_V2, &bytes, 256, 256),
            Err(TerrainError::Damaged)
        ));
        assert!(matches!(
            Heightmap::from_blob(REVISION_V2_GZIP, &bytes, 256, 256),
            Err(TerrainError::Damaged)
        ));
        assert!(std::panic::catch_unwind(|| read_clipped(&bytes, 256, 256)).is_err());
    }

    /// Six stored bytes, still short of the eight-byte header.
    #[test]
    fn f056_read_clipped() {
        let bytes = [0x10, 0x00, 0x02, 0x00, 0x00, 0x00];
        assert!(matches!(
            Heightmap::from_blob(REVISION_V2, &bytes, 256, 256),
            Err(TerrainError::Damaged)
        ));
        assert!(matches!(
            Heightmap::from_blob(REVISION_V2_GZIP, &bytes, 256, 256),
            Err(TerrainError::Damaged)
        ));
        assert!(std::panic::catch_unwind(|| read_clipped(&bytes, 256, 256)).is_err());
    }

    /// The pin's own flat-ground answer (`TerrainWindMediaBoxTests.cs`
    /// 86-95, `FlatGroundHasNoSlopeAnUpNormalAndNoContour`): flat ground has
    /// no slope, an up normal and no contour. The normal is `(0, 0, 1)` and
    /// the slope's Z is `0.0 / -1.0` — negative zero, which the pin's test
    /// cannot see through its distance compare and the recording's exact text
    /// can, so this asserts the sign by bits.
    #[test]
    fn a_flat_map_answers_the_pins_flat_ground_vectors() {
        let map = flat(16, 21.0);
        let normal = map.triangle_normal_at(4.5, 4.5);
        assert_eq!(normal, [0.0, 0.0, 1.0]);
        let slope = normal_to_slope(normal);
        assert_eq!(slope[0].to_bits(), 0.0f32.to_bits());
        assert_eq!(slope[1].to_bits(), 0.0f32.to_bits());
        assert_eq!(slope[2].to_bits(), (-0.0f32).to_bits());
    }

    /// The pin's one-in-one slope (`TerrainWindMediaBoxTests.cs` 97-108,
    /// `AOneInOneSlopeGivesHalcyonsVectors`): ground rising one metre per
    /// metre east, the point at (128.3, 128.6) exactly as the pin's `At`
    /// places its prim, answers the NW triangle's normal `(-1, 0, 1)`, the
    /// slope `(-1, 0, -1)`, the contour `(0, -1, 0)` and the normal function's
    /// `(-1, 0, 1)`.
    #[test]
    fn a_one_in_one_slope_answers_the_pins_vectors() {
        let mut cells = vec![0.0f32; 256 * 256];
        for y in 0..256i32 {
            for x in 0..256i32 {
                cells[y as usize * 256 + x as usize] = x as f32;
            }
        }
        let map = Heightmap::from_cells(256, 256, cells);
        let normal = map.triangle_normal_at(128.3, 128.6);
        assert_eq!(normal, [-1.0, 0.0, 1.0]);
        let slope = normal_to_slope(normal);
        assert_eq!(slope, [-1.0, 0.0, -1.0]);
        // llGroundContour's `(-slope.y, slope.x, 0)`.
        assert_eq!([-slope[1], slope[0], 0.0], [0.0, -1.0, 0.0]);
        // llGroundNormal's `(slope.x, slope.y, 1)`.
        assert_eq!([slope[0], slope[1], 1.0], [-1.0, 0.0, 1.0]);
    }

    /// The right edge's repeated corner column: at x = 255.99 the cell's two
    /// east corners coincide, the first delta is exactly zero, and Halcyon's
    /// first arm answers the normal `(0, ±0, 1)` — here `+0`, because the
    /// arm's `delta2.Y * -delta1.Z` is `-1 * -0.0`. The slope is then
    /// `(+0, +0, -0)`, and the sign bits are the point: a mutant that drops
    /// the zero arm cross-products a zero delta and answers a different
    /// vector, and a mutant that loses the signed zeros answers text the
    /// recording refuses.
    #[test]
    fn the_right_edge_answers_the_pins_zero_delta_arm() {
        let mut cells = vec![0.0f32; 256 * 256];
        for y in 0..256i32 {
            for x in 0..256i32 {
                cells[y as usize * 256 + x as usize] = x as f32;
            }
        }
        let map = Heightmap::from_cells(256, 256, cells);
        // (255.99, 100.5): the SE triangle, the first delta zero.
        let normal = map.triangle_normal_at(255.99, 100.5);
        assert_eq!(normal[0], 0.0);
        assert_eq!(normal[1].to_bits(), 0.0f32.to_bits());
        assert_eq!(normal[2], 1.0);
        let slope = normal_to_slope(normal);
        assert_eq!(slope[0].to_bits(), 0.0f32.to_bits());
        assert_eq!(slope[1].to_bits(), 0.0f32.to_bits());
        assert_eq!(slope[2].to_bits(), (-0.0f32).to_bits());
    }
}
