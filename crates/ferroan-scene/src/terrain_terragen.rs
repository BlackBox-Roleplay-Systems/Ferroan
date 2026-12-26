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
//   Source/OpenSim.Region.CoreModules/World/Terrain/FileLoaders/Terragen.cs
//     (SupportedHeight 44-47, LoadStream 156-212, SaveStream 223-304,
//      FileExtension 306-309, ToString 321-324, SupportsTileSave 327-330,
//      SupportsExtendedTileSave 332-335, ToLittleEndian 343-357)
//   Source/OpenSim.Region.CoreModules/World/Terrain/TerrainModule.cs
//     (the loader table's `.ter` row 737, LoadFromStream 440-478,
//      SaveToStream 562-580)
//   Source/OpenSim.Framework/TerrainData.cs (the constructor 482-497, the
//      indexer 99-112, ClearLand 238-243)
//   Source/OpenSim.Region.Framework/Scenes/TerrainChannel.cs
//     (MaxHeight 174-187, Merge 221-292)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//     Terragen.cs and TerrainModule.cs are byte-identical at Pin9 41f18f983b,
//     which the row's closing clause names, and at Pin10, whose lines it cites:
//     the two pins name one body of code for this loader.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The terrain Terragen loader (Q732, P5.18p).
//!
//! The pin registers one extension here: `TerrainModule.InstallDefaultEffects`
//! (`TerrainModule.cs` 737) puts one `Terragen` at `.ter`. The file format is
//! the Terragen terrain spec's, built from
//! `http://www.planetside.co.uk/terragen/dev/tgterrain.html` as the class's own
//! comment says, and it is plain binary: a 16-byte magic, four-byte chunk tags
//! and little-endian `Int16` data.
//!
//! What [`load_terrain_terragen`] ports, statement for statement:
//!
//! * **The magic gate answers, it does not refuse.** `LoadStream` (168) reads
//!   16 bytes and compares them with `"TERRAGENTERRAIN "`; a body the magic
//!   refuses — short, wrong, or merely different — answers the dummy channel
//!   the method built before the gate: `TerrainChannel(256, 256)` over
//!   `ClearLand(0f)` (`TerrainData.cs` 482-497), every cell zero and no taint
//!   set. `BinaryReader.ReadBytes` answers the bytes it has at the end of a
//!   stream without throwing (measured on net10.0), so a ten-byte body takes
//!   this path too.
//! * **The chunk walk skips in eights.** SIZE (177-181) sets `w = ReadInt16()
//!   + 1` and `h = w`, then eats a padding short; XPTS (182-185) and YPTS
//!   (186-189) set the two edges the same way; every other tag — the default
//!   arm (204-206) — eats one `Int32` after the tag. The pin's own saver writes
//!   a `SCAL` chunk of three floats, and the walk consumes it as the tag plus
//!   two garbage-tag iterations that land exactly on ALTW, because every
//!   iteration eats eight bytes and SCAL is sixteen with its tag. A hand-built
//!   body carries the same block (`fixtures/terrain-terragen/ter-body.bin`),
//!     and the recording's channel settles the alignment.
//! * **ALTW builds the channel, then reads it.** (190-203) builds
//!   `TerrainChannel(w, h)` — the edges the chunks have set, the default 256
//!   when no size chunk came — takes `heightScale = ReadInt16() / 65536.0f`
//!   and `baseHeight = (float)ReadInt16()`, and fills the channel cell by cell
//!   with `baseHeight + ReadInt16() * heightScale`, y outer and x inner, every
//!   step in `float` as the C# types make it. A stream that ends inside the
//!   data throws `EndOfStreamException` from `ReadInt16`; so does the loop at a
//!   true end of file, whose zero-byte tag falls to the default arm and its
//!   `ReadInt32`.
//! * **The save is arithmetic on the whole map.** `SaveStream` (223-304) scans
//!   the max and the min, takes `baseHeight = floor(0.5 * (max + min))` and
//!   `horizontalScale = ceil(max - min)` in `float`, lifts a completely flat
//!   map to a 0.01 range to avoid the NaN division (247-249), and writes the
//!   magic, SIZE, XPTS, YPTS, SCAL (three `1.0f` floats in Intel order, per
//!   `ToLittleEndian` 337-357), ALTW with the scale and base as `Int16`, one
//!   `Int16` per cell and `"EOF "`. A cell's elevation is
//!   `(float)((cell - baseHeight) * factor)` with `factor = 65536.0 /
//!   horizontalScale` a `double` (282-288), clamped to the `Int16` extremes
//!   (290-294) and written by `Convert.ToInt16`, which rounds half to even and
//!   throws `OverflowException` on what it cannot hold (296; measured on
//!   net10.0: 0.5 answers 0, 1.5 answers 2, 2.5 answers 2, NaN and 32767.6
//!   throw).
//!
//! Two bounds this repository adds and the pin does not have. The pin builds
//! the channel from whatever edges the chunks declare, so a body can size an
//! allocation: [`check_edge`] refuses an edge outside
//! [`MIN_TERRAGEN_EDGE`] and [`MAX_TERRAGEN_EDGE`] before the cell buffer
//! exists, reporting through [`ferroan_diag`] under `terrain.terragen-edge`
//! ([docs/limits/terrain.terragen-edge.md](../../../docs/limits/terrain.terragen-edge.md)).
//! The floor is `Constants.TerrainPatchSize`: `TerrainData` sizes its taint
//! array `SizeX / 16 * SizeY / 16` words (`TerrainData.cs` 486-493), zero words
//! under the floor, so the pin's own indexer throws `IndexOutOfRangeException`
//! on the first cell — the throw [Q730](../../../docs/found/Q730.md) measured
//! on a 4 by 1 image, and the one `fixtures/terrain-terragen/ter-tiny.bin`
//! measures here. A negative edge never reaches an array at all: the pin's
//! `new float[-5, 5]` throws `OverflowException`, measured the same way. The
//! ceiling is `Constants.MaximumRegionSize`, the side [`crate::height`]'s
//! `terrain.edge` gives the heightmap. No body-length cap: the loader copies
//! nothing from the body and keeps only the cells, and the edge bound already
//! caps the one allocation; a length cap would refuse files the pin loads —
//! chunk prefixes of any length, bytes trailing the last cell — without
//! stopping anything this bound does not.
//!
//! The divergences the pin's own answers force, each measured by
//! [tools/terrain-terragen-oracle](../../../tools/terrain-terragen-oracle/README.md)
//! and none of them a silent change of behaviour:
//!
//! * A zero edge the pin answers (`ter-zero-width.bin`: `XPTS 0` builds a
//!   0 by 5 channel whose loops never run) is refused here, the edge floor
//!   taking 0 with the rest.
//! * An edge past the ceiling, which the pin would build at up to its own
//!   memory limit, is refused here at 4096.
//! * A save the pin throws on partway — NaN or overflow, after the header and
//!   chunks are already in the caller's stream — answers [`TerrainError`]
//!   here and writes nothing. The pin's partial bytes are an artifact of its
//!   `BinaryWriter` buffering; no caller of `SaveToStream` reads a stream the
//!   call threw on.
//! * The pin's writer emits `Int16` in the platform's byte order and its
//!   reader reads it back the same way (the SCAL floats are the one place the
//!   class forces Intel order, 337-357); this port writes explicit
//!   little-endian, which is the pin's intent on every host and the order the
//!   recording was made in.
//!
//! The loader table itself, `LoadFromStream`'s `Merge` and `SaveToStream`'s
//! `SupportedHeight > MaxHeight()` gate are P5.18i (Q733), and the download and
//! upload that feed these bytes are P5.18e (Q737) and P5.18g (Q738). Nothing
//! here calls them. The upload is [`load_terrain_terragen`]'s first production
//! caller — [`crate::terrain_formats::decode_from_stream`] walks the table and the
//! `.ter` row answers it — while [`save_terrain_terragen`] has no row a
//! production name selects: it is called from
//! [`crate::terrain_formats::save_to_stream`]'s table, and that function's one
//! production caller, the download, names `terrain.raw`. The same is true of
//! [`crate::terrain_image`]'s savers.

use ferroan_diag::{Kind, TERRAIN_TERRAGEN_EDGE, refuse};

use crate::error::TerrainError;
use crate::height::{Heightmap, MAX_EDGE};

/// The route name a terrain Terragen refusal readout carries.
const ROUTE: &str = "terrain.terragen";

/// `Constants.RegionSize` (Constants.cs 46): the edge the dummy channel gets
/// when the magic refuses, and the edge a body with no size chunk builds.
const DEFAULT_EDGE: i32 = 256;

/// The smallest edge a `.ter` body may declare (`terrain.terragen-edge`):
/// `Constants.TerrainPatchSize`, below which the pin's own taint array is zero
/// words and its indexer throws on the first cell.
pub const MIN_TERRAGEN_EDGE: i32 = 16;

/// The largest edge a `.ter` body may declare (`terrain.terragen-edge`):
/// `Constants.MaximumRegionSize`, the side [`MAX_EDGE`] gives the heightmap.
pub const MAX_TERRAGEN_EDGE: i32 = MAX_EDGE;

/// `LoadStream`'s magic (168): sixteen ASCII bytes, the trailing space included.
const MAGIC: &[u8; 16] = b"TERRAGENTERRAIN ";

/// `SaveStream`'s scale divisor (282): `65536.0 / horizontalScale`, a `double`.
const CELLS_PER_UNIT: f64 = 65536.0;

/// `SaveStream`'s flat-map floor (248-249): `0.01f`.
const FLAT_FLOOR: f32 = 0.01;

/// The loader table's `.ter` entry: `m_loaders[".ter"] = new Terragen()`
/// (`TerrainModule.cs` 737).
///
/// The pin matches with `String.EndsWith`, which is culture-sensitive; Ferroan
/// matches the suffix ordinally and refuses a name that matches only through an
/// ICU ignorable code point, as [`crate::terrain_image::is_jpeg_name`] does
/// (TB214, D153).
pub fn is_terragen_name(filename: &str) -> bool {
    filename.ends_with(".ter")
}

/// `Terragen.LoadStream` (156-212).
///
/// The body ends mid-chunk, mid-`ALTW` or with no `ALTW` at all when the pin's
/// `BinaryReader` would throw `EndOfStreamException`; that is
/// [`TerrainError::TerragenTruncated`]. An edge outside
/// [`MIN_TERRAGEN_EDGE`] and [`MAX_TERRAGEN_EDGE`] is refused before the cell
/// buffer is allocated, reported through `terrain.terragen-edge` as
/// [`TerrainError::TerragenEdge`]; the pin answers those bodies with its own
/// throws or, for a zero edge, with an empty channel, and the fixture records
/// which. A body the magic refuses answers the dummy 256 by 256 zero channel,
/// as the pin's does.
///
/// The channel starts at zero the way the pin's does — `ClearLand(0f)` — and
/// every cell is then overwritten by the `ALTW` data through the channel's
/// indexer, so the base never shows. A stored cell that is not that zero
/// taints its 16 m patch, and [`Heightmap::from_loader_cells`] carries those
/// taints, as [`crate::raw32::load_raw32`] does. A cell the sum leaves
/// non-finite is dropped by the pin's indexer and taints nothing here either.
pub fn load_terrain_terragen(bytes: &[u8]) -> Result<Heightmap, TerrainError> {
    let mut body = Body::new(bytes);
    // `bs.ReadBytes(16)` answers the bytes it has; a short read compares
    // unequal and takes the dummy path below, as the pin's does.
    if body.read(MAGIC.len()) != &MAGIC[..] {
        return Ok(dummy_channel());
    }
    let mut width = DEFAULT_EDGE;
    let mut height = DEFAULT_EDGE;
    loop {
        // A zero-byte tag at the true end of the file is not any case, falls
        // to the default arm, and its `ReadInt32` throws — the pin included.
        let tag = body.read(4);
        if tag == b"SIZE" {
            // `w = bs.ReadInt16() + 1` (178): the short promotes to `int`
            // before the addition, so `i16::MAX` is 32768 and not an overflow,
            // and the edge bound refuses it at ALTW.
            width = i32::from(body.read_i16()?) + 1;
            height = width;
            body.read_i16()?;
        } else if tag == b"XPTS" {
            width = i32::from(body.read_i16()?);
            body.read_i16()?;
        } else if tag == b"YPTS" {
            height = i32::from(body.read_i16()?);
            body.read_i16()?;
        } else if tag == b"ALTW" {
            // The pin builds the channel here, before a data byte is read
            // (193), so the refusal lands at the same point.
            check_edge(width, height)?;
            let scale = body.read_i16()? as f32 / 65536.0f32;
            let base = body.read_i16()? as f32;
            let width_us = usize::try_from(width).map_err(|_| TerrainError::TerragenEdge)?;
            let height_us = usize::try_from(height).map_err(|_| TerrainError::TerragenEdge)?;
            let count = width_us
                .checked_mul(height_us)
                .ok_or(TerrainError::TerragenEdge)?;
            let mut cells = vec![0.0f32; count];
            for y in 0..height_us {
                for x in 0..width_us {
                    let short = body.read_i16()? as f32;
                    // `baseHeight + ReadInt16() * heightScale`, every step
                    // a `float` as the C# types make it (200).
                    cells[y * width_us + x] = base + short * scale;
                }
            }
            return Ok(Heightmap::from_loader_cells(width, height, cells));
        } else {
            // The default arm (204-206): the tag, then one `Int32` of data.
            body.read_i32()?;
        }
    }
}

/// The dummy channel `LoadStream` builds before the magic gate (162-163):
/// `TerrainChannel(256, 256)` over `ClearLand(0f)`, every cell zero. Nothing
/// is written into it, so it takes `from_cells` and not
/// `from_loader_cells`. The allocation is the bounded default edge — 65536
/// cells, a constant — never a body-declared one.
fn dummy_channel() -> Heightmap {
    Heightmap::from_cells(DEFAULT_EDGE, DEFAULT_EDGE, vec![0.0f32; 65536])
}

/// `Terragen.SaveStream` (223-304): the exact bytes, or the refusal the pin's
/// own `Convert.ToInt16` throws become.
///
/// The scan seeds max and min from cell `[0, 0]` and compares every cell with
/// the pin's strict comparisons (228-241), so a NaN cell moves neither bound —
/// every comparison against it is false — and reaches the elevation loop, where
/// the clamp's comparisons are false too and `Convert.ToInt16(NaN)` throws at
/// the pin. [`TerrainError::TerragenRange`] is that throw, and the two
/// overflow maps the fixture records are its other faces. A NaN at the seed
/// cell `[0, 0]` poisons both bounds, so the scale conversion at ALTW (279) is
/// the first to throw and the refusal names the scale; a NaN off the seed cell
/// throws at that cell's elevation instead (`save Terragen nan-seed` and
/// `save Terragen nan`). An empty map seeds both bounds from 0 - the pin reads
/// `map[0, 0]` through the channel indexer, whose getter answers 0 for an
/// out-of-bounds `[0, 0]` (`TerrainChannel.cs` 146-149) - so the fill loops
/// never run, the flat guard lifts the scale to 0.01, and the pin writes its
/// 68-byte header and EOF rather than throwing (`save Terragen empty`), which
/// this matches byte for byte.
///
/// The elevation is `(float)((cell - baseHeight) * factor)` with the subtract,
/// the multiply and the cast in the pin's precisions (288), clamped to the
/// `Int16` extremes in `float` (290-294) and written by [`to_i16`], which is
/// `Convert.ToInt16`'s measured rounding. The `SCAL` floats are `1.0f` in
/// little-endian, the order `ToLittleEndian` (343-357) forces regardless of the
/// host.
pub fn save_terrain_terragen(map: &Heightmap) -> Result<Vec<u8>, TerrainError> {
    let cells = map.cells();
    // `find the max and min heights on the map` (227-241), seeded from
    // `map[0,0]` and compared strictly, so a NaN cell moves neither bound. The
    // pin reads `map[0, 0]` through the channel indexer, whose getter answers 0
    // for an out-of-bounds `[0, 0]` (`TerrainChannel.cs` 146-149), so an empty
    // map seeds both bounds from 0 and saves its 68-byte header rather than
    // being refused - measured at the pin (`save Terragen empty`).
    let first = cells.first().copied().unwrap_or(0.0);
    let mut height_max = first;
    let mut height_min = first;
    for &current in cells {
        if height_max < current {
            height_max = current;
        }
        if height_min > current {
            height_min = current;
        }
    }

    let base_height = (0.5f32 * (height_max + height_min)).floor();
    let mut horizontal_scale = (height_max - height_min).ceil();
    // if we are completely flat add 1cm range to avoid NaN divisions (247-249)
    if horizontal_scale < FLAT_FLOOR {
        horizontal_scale = FLAT_FLOOR;
    }
    let factor = CELLS_PER_UNIT / f64::from(horizontal_scale);

    let mut out = Vec::with_capacity(68 + cells.len() * 2);
    out.extend_from_slice(MAGIC);
    write_chunk(&mut out, b"SIZE", map.width())?;
    // The XPTS and YPTS chunks are not needed for square regions
    // but L3DT won't load the terrain file properly without them. (259-260)
    write_chunk(&mut out, b"XPTS", map.width())?;
    write_chunk(&mut out, b"YPTS", map.height())?;
    out.extend_from_slice(b"SCAL");
    for _ in 0..3 {
        out.extend_from_slice(&1.0f32.to_le_bytes());
    }
    out.extend_from_slice(b"ALTW");
    out.extend_from_slice(&to_i16(horizontal_scale, "scale")?.to_le_bytes());
    out.extend_from_slice(&to_i16(base_height, "base")?.to_le_bytes());
    for &cell in cells {
        // `see LoadStream for inverse` (288): the subtract is a `float`, the
        // multiply a `double` against `factor`, and the cast back a `float`.
        let elevation = (f64::from(cell - base_height) * factor) as f32;
        // clamp rounding issues (290-294), in `float` against the promoted
        // `Int16` extremes.
        let elevation = if elevation > i16::MAX as f32 {
            i16::MAX as f32
        } else if elevation < i16::MIN as f32 {
            i16::MIN as f32
        } else {
            elevation
        };
        out.extend_from_slice(&to_i16(elevation, "elevation")?.to_le_bytes());
    }
    // This is necessary for older versions of Terragen. (300-301)
    out.extend_from_slice(b"EOF ");
    Ok(out)
}

/// One `SIZE`/`XPTS`/`YPTS` chunk: the tag, the edge as `Int16`, and the
/// necessary padding zero (256-267). `Convert.ToInt16(map.Width)` is the int
/// overload — no rounding, only the range — so a width outside the `Int16` is
/// [`TerrainError::TerragenRange`].
fn write_chunk(out: &mut Vec<u8>, tag: &[u8; 4], value: i32) -> Result<(), TerrainError> {
    out.extend_from_slice(tag);
    let held = i16::try_from(value).map_err(|_| {
        TerrainError::TerragenRange(format!("{}={value}", String::from_utf8_lossy(tag)))
    })?;
    out.extend_from_slice(&held.to_le_bytes());
    out.extend_from_slice(&0i16.to_le_bytes());
    Ok(())
}

/// `Convert.ToInt16` over a `float`: round half to even, then the range check.
/// Measured on net10.0, the runtime the oracle builds: `0.5` answers `0`,
/// `1.5` answers `2`, `2.5` answers `2`, `-1.5` answers `-2`, `16383.5` answers
/// `16384`, `32767.4` answers `32767`; NaN, both infinities, `32767.6` and
/// `40000` throw `OverflowException`. The rounding is of the `float` itself —
/// widening to `double` is exact, so the two readings agree — and the range
/// check follows the rounding, which is what makes `32767.6` a throw and not a
/// `32767`.
fn to_i16(value: f32, what: &str) -> Result<i16, TerrainError> {
    if !value.is_finite() {
        return Err(TerrainError::TerragenRange(format!("{what}={value}")));
    }
    let rounded = value.round_ties_even();
    if rounded < i16::MIN as f32 || rounded > i16::MAX as f32 {
        return Err(TerrainError::TerragenRange(format!("{what}={value}")));
    }
    // `rounded` is an integer-valued `float` inside the range, so the cast is
    // exact and cannot wrap.
    Ok(rounded as i16)
}

/// Refuse an edge outside [`MIN_TERRAGEN_EDGE`] and [`MAX_TERRAGEN_EDGE`],
/// reported through `terrain.terragen-edge`, or admit it.
fn check_edge(width: i32, height: i32) -> Result<(), TerrainError> {
    match edge_readout(width, height) {
        None => Ok(()),
        Some((configured, observed)) => {
            refuse(
                TERRAIN_TERRAGEN_EDGE,
                Kind::Hard,
                configured,
                observed,
                ROUTE,
            );
            Err(TerrainError::TerragenEdge)
        }
    }
}

/// The bound a `terrain.terragen-edge` refusal reads out and the edge that
/// crossed it, or `None` while both edges are inside
/// [`MIN_TERRAGEN_EDGE`] and [`MAX_TERRAGEN_EDGE`].
///
/// The shape [`crate::terrain_image`]'s `edge_readout` gives: the first field
/// is the bound **actually crossed** — the floor for an edge under the floor,
/// the ceiling for one past the ceiling, the floor tested first — and the
/// second is the edge itself clamped at zero, never a sentinel. A negative
/// edge reaches this directly here, because a `.ter` body declares its edges
/// as signed `Int16` and no probe saturates them first; it reads `0` against
/// the floor.
fn edge_readout(width: i32, height: i32) -> Option<(u64, u64)> {
    let in_range = |edge: i32| (MIN_TERRAGEN_EDGE..=MAX_TERRAGEN_EDGE).contains(&edge);
    if in_range(width) && in_range(height) {
        return None;
    }
    let (configured, edge) = if width < MIN_TERRAGEN_EDGE || height < MIN_TERRAGEN_EDGE {
        (MIN_TERRAGEN_EDGE as u64, width.min(height))
    } else {
        (MAX_TERRAGEN_EDGE as u64, width.max(height))
    };
    Some((configured, u64::try_from(edge.max(0)).unwrap_or(0)))
}

/// The body as a cursor: `BinaryReader`'s two read shapes over one slice.
/// [`Body::read`] is `ReadBytes`, which answers the bytes it has at the end of
/// a stream; [`Body::read_i16`] and [`Body::read_i32`] are the typed reads,
/// which throw `EndOfStreamException` when the bytes are not there.
struct Body<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Body<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    /// `ReadBytes`: the bytes up to `count`, or the ones the stream has left
    /// at its end. It never fails — the pin's does not either — and the typed
    /// reads below are where `EndOfStreamException` comes from.
    fn read(&mut self, count: usize) -> &'a [u8] {
        let end = self.at.saturating_add(count).min(self.bytes.len());
        let slice = &self.bytes[self.at..end];
        self.at = end;
        slice
    }

    fn read_i16(&mut self) -> Result<i16, TerrainError> {
        let slice = self.read(2);
        let [low, high] = slice
            .try_into()
            .map_err(|_| TerrainError::TerragenTruncated)?;
        Ok(i16::from_le_bytes([low, high]))
    }

    fn read_i32(&mut self) -> Result<i32, TerrainError> {
        let slice = self.read(4);
        let bytes: [u8; 4] = slice
            .try_into()
            .map_err(|_| TerrainError::TerragenTruncated)?;
        Ok(i32::from_le_bytes(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_the_one_the_table_registers() {
        assert!(is_terragen_name("terrain.ter"));
        assert!(is_terragen_name("/a/b/terrain.ter"));
        // The pin's dispatch is `filename.EndsWith(loader.Key)`
        // (`TerrainModule.cs` 455 and 568), the single-argument overload, and
        // it is case sensitive: Q730 measured the same call on net10.0 to
        // answer False for ".JPG" against ".jpg" under the current culture,
        // under Ordinal and under InvariantCulture alike, and the fixture's
        // `module load .TER` line measures it for this loader.
        assert!(!is_terragen_name("/a/b/terrain.TER"));
        assert!(!is_terragen_name("/a/b/terrain.Ter"));
        assert!(!is_terragen_name("terrain.tif"));
        assert!(!is_terragen_name("terrain.raw"));
        // The pin's `EndsWith` is culture-sensitive and Ferroan's is not, the
        // same choice `is_jpeg_name` records (TB214, D153).
        assert!(!is_terragen_name("terrain.ter\u{200b}"));
    }

    #[test]
    fn convert_to_int16_rounds_half_to_even_and_refuses_what_the_pin_refuses() {
        // The probe the oracle's runtime answers, cell for cell (net10.0):
        // half to even, the range check after the rounding, and a throw on
        // what neither holds.
        assert_eq!(to_i16(0.5, "t").unwrap(), 0, "0.5 rounds to even 0");
        assert_eq!(to_i16(1.5, "t").unwrap(), 2);
        assert_eq!(to_i16(2.5, "t").unwrap(), 2, "2.5 rounds to even 2");
        assert_eq!(to_i16(3.5, "t").unwrap(), 4);
        assert_eq!(to_i16(-0.5, "t").unwrap(), 0);
        assert_eq!(to_i16(-1.5, "t").unwrap(), -2);
        assert_eq!(to_i16(-2.5, "t").unwrap(), -2);
        assert_eq!(to_i16(16383.5, "t").unwrap(), 16384);
        assert_eq!(to_i16(0.4999, "t").unwrap(), 0);
        assert_eq!(to_i16(2.0001, "t").unwrap(), 2);
        assert_eq!(to_i16(32767.4, "t").unwrap(), 32767);
        assert_eq!(to_i16(i16::MIN as f32, "t").unwrap(), i16::MIN);
        assert!(to_i16(32767.6, "t").is_err(), "32768 is out of Int16");
        assert!(to_i16(40000.0, "t").is_err());
        assert!(to_i16(-32768.6, "t").is_err());
        assert!(
            to_i16(f32::NAN, "t").is_err(),
            "the pin throws OverflowException"
        );
        assert!(to_i16(f32::INFINITY, "t").is_err());
        assert!(to_i16(f32::NEG_INFINITY, "t").is_err());
    }

    #[test]
    fn the_edge_bound_reads_out_the_end_it_crossed() {
        // The in-range admissions, through the gate itself. The refusals are
        // not called here: a refusal reports the id into the process-wide
        // ring, and `an_edge_outside_the_bound_is_refused_and_reported` reads
        // the ring's first line for this id — the tests run in parallel and
        // that test must be the only reporter. The Err arm is exercised there
        // on the three committed bodies instead.
        assert!(check_edge(MIN_TERRAGEN_EDGE, MIN_TERRAGEN_EDGE).is_ok());
        assert!(check_edge(MAX_TERRAGEN_EDGE, MAX_TERRAGEN_EDGE).is_ok());
        assert!(check_edge(MIN_TERRAGEN_EDGE, MAX_TERRAGEN_EDGE).is_ok());
        // A `.ter` body declares signed edges, so a negative one reaches the
        // readout here where the image probe saturated it away first; it reads
        // 0 against the floor and never a sentinel.
        assert_eq!(edge_readout(-5, 5), Some((16, 0)));
        assert_eq!(edge_readout(0, 0), Some((16, 0)));
        assert_eq!(edge_readout(15, 16), Some((16, 15)));
        assert_eq!(edge_readout(5000, 16), Some((4096, 5000)));
        assert_eq!(
            edge_readout(MAX_TERRAGEN_EDGE + 1, 1),
            Some((16, 1)),
            "the floor is tested first"
        );
        assert_eq!(edge_readout(16, 16), None);
        assert_eq!(edge_readout(4096, 4096), None);
    }

    // -----------------------------------------------------------------------
    // The recording. `fixtures/terrain-terragen/cases.txt` is what the pinned
    // Terragen loader answered at Pin10 `7dbaf74dd6`, written by
    // `cargo xtask terrain-terragen generate`, and the eleven `.bin` bodies
    // and five `ter-save-*.bin` bytes beside it are its inputs and the pin's
    // own save output. Every assertion below compares Ferroan with that
    // recording; none compares Ferroan with Ferroan.
    // -----------------------------------------------------------------------

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/terrain-terragen")
            .join(name)
    }

    fn cases() -> String {
        std::fs::read_to_string(fixture("cases.txt"))
            .unwrap_or_else(|error| panic!("cases.txt: {error}"))
    }

    fn input(name: &str) -> Vec<u8> {
        std::fs::read(fixture(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    /// The taints an `ALTW` load leaves on the channel it returns:
    /// `Terragen.LoadStream` writes every sample through the channel's
    /// indexer, so a height that is not the `ClearLand(0f)` base taints its
    /// 16 m patch. The count is the pin's rule recomputed from the decoded
    /// cells — a second implementation, not a call into the pass under test.
    #[test]
    fn an_altw_load_taints_the_patches_its_non_zero_samples_touched() {
        let map = load_terrain_terragen(&input("ter-body.bin"))
            .unwrap_or_else(|error| panic!("the load: {error}"));
        let expected = crate::height::tainted_patches_from_cells(&map);
        assert!(expected > 0, "the recording's body is not all zeros");
        assert_eq!(map.tainted_patches(), expected);
        // The magic-refusal path answers the dummy channel, which is zero
        // throughout and so taints nothing.
        let dummy = load_terrain_terragen(&input("ter-bad-magic.bin")).unwrap();
        assert_eq!(dummy.tainted_patches(), 0, "the dummy channel is zero");
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The recording's whitespace-separated fields on the line that starts with
    /// `prefix`. Panics when no line does, so a renamed or dropped measurement
    /// fails the test instead of quietly skipping it.
    fn recorded(cases: &str, prefix: &str) -> Vec<String> {
        cases
            .lines()
            .find(|line| line.starts_with(prefix))
            .unwrap_or_else(|| panic!("the recording has no line starting {prefix:?}"))
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }

    /// The `(x,y)=value` entries a recording line wrote after its `cells` key.
    fn cells_after(fields: &[String]) -> Vec<String> {
        let at = fields
            .iter()
            .position(|field| field == "cells")
            .unwrap_or_else(|| panic!("the recording line has no `cells`"))
            + 1;
        fields[at..].to_vec()
    }

    /// `Oracle.ChannelDigest`: SHA-256 over every cell's little-endian float
    /// bits, y outer and x inner, which is the order [`Heightmap::cells`] keeps.
    fn channel_digest(map: &Heightmap) -> String {
        let mut bytes = Vec::with_capacity(map.cells().len() * 4);
        for value in map.cells() {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        sha256_hex(&bytes)
    }

    /// Compare a channel's cells with the entries a recording line wrote. The
    /// values are C#'s round-trip format, so the comparison is exact and a cell
    /// one ulp off fails.
    fn assert_recorded_cells(map: &Heightmap, entries: &[String]) {
        assert!(!entries.is_empty(), "the recording line carried no cells");
        for entry in entries {
            let (point, value) = entry
                .split_once('=')
                .unwrap_or_else(|| panic!("cell entry {entry} has no `=`"));
            let (x, y) = point
                .trim_start_matches('(')
                .trim_end_matches(')')
                .split_once(',')
                .unwrap_or_else(|| panic!("cell entry {entry} has no pair"));
            let x: usize = x
                .parse()
                .unwrap_or_else(|error| panic!("x of {entry}: {error}"));
            let y: usize = y
                .parse()
                .unwrap_or_else(|error| panic!("y of {entry}: {error}"));
            let got = map
                .cells()
                .get(y * map.width() as usize + x)
                .copied()
                .unwrap_or_else(|| panic!("cell ({x},{y}) is off the channel"));
            let want: f32 = value
                .parse()
                .unwrap_or_else(|error| panic!("value of {entry}: {error}"));
            assert_eq!(
                got.to_bits(),
                want.to_bits(),
                "cell ({x},{y}): the recording says {value}, Ferroan answered {got}"
            );
        }
    }

    /// One load case: the committed body, compared with the recording's line
    /// for it — the channel's size, its digest over every cell and its eight
    /// sample cells. The line reads `load Terragen <name> channel WxH <digest>
    /// cells (x,y)=v ...`, so the fields are the four prefix words, then the
    /// answer.
    fn assert_load_matches(body: &str, line: &str) {
        let cases = cases();
        let bytes = input(body);
        let fields = recorded(&cases, &format!("{line} "));
        // The input's own length and digest, as the recording's header wrote
        // them: the fixture cannot have drifted from what was measured.
        let key = body[..body.len() - 4].to_owned();
        let header = recorded(&cases, &key);
        assert_eq!(
            header[1],
            bytes.len().to_string(),
            "{body}: the length moved"
        );
        assert_eq!(header[2], sha256_hex(&bytes), "{body}: the digest moved");
        assert_eq!(fields[3], "channel", "{line}: no channel answered");
        let map = load_terrain_terragen(&bytes).unwrap_or_else(|error| panic!("{line}: {error}"));
        assert_eq!(
            format!("{}x{}", map.width(), map.height()),
            fields[4],
            "{line}: the channel's size moved"
        );
        assert_eq!(
            channel_digest(&map),
            fields[5],
            "{line}: the channel's digest moved"
        );
        assert_recorded_cells(&map, &cells_after(&fields[6..]));
    }

    /// A map tiled from recorded values: `values[(x + stride * y) % len]`, the
    /// tiling the oracle's `Map` builds and the recording's values line carries.
    fn tiled_map(cases: &str, values_line: &str, stride: usize) -> Heightmap {
        let fields = recorded(cases, values_line);
        let values: Vec<f32> = fields[1]
            .split(':')
            .map(|value| {
                value
                    .parse::<f32>()
                    .unwrap_or_else(|error| panic!("{values_line} value {value}: {error}"))
            })
            .collect();
        let mut cells = vec![0.0f32; 16 * 16];
        for y in 0..16 {
            for x in 0..16 {
                cells[y * 16 + x] = values[(x + stride * y) % values.len()];
            }
        }
        Heightmap::from_cells(16, 16, cells)
    }

    fn ladder_map() -> Heightmap {
        tiled_map(&cases(), "ladder-values ", 2)
    }

    fn ties_map() -> Heightmap {
        tiled_map(&cases(), "ties-values ", 3)
    }

    /// One save case: the map rebuilt from the recording's values, saved, and
    /// compared with the bytes the pin's own `SaveStream` wrote — whole, by
    /// digest and head, and the fixture file beside them.
    fn assert_save_matches(pattern: &str, fixture_name: &str, map: &Heightmap) {
        let cases = cases();
        // `save Terragen <pattern> wrote <n> bytes <sha>`, so the answer starts
        // at field 3.
        let fields = recorded(&cases, &format!("save Terragen {pattern} "));
        assert_eq!(fields[3], "wrote", "{pattern}: the pin did not save");
        let saved = save_terrain_terragen(map).unwrap_or_else(|error| panic!("{pattern}: {error}"));
        assert_eq!(
            saved.len().to_string(),
            fields[4],
            "{pattern}: the length moved"
        );
        assert_eq!(sha256_hex(&saved), fields[6], "{pattern}: the digest moved");
        let head = recorded(&cases, &format!("save Terragen {pattern} head "));
        let head_hex: Vec<u8> = (0..head[4].len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&head[4][at..at + 2], 16).unwrap())
            .collect();
        assert_eq!(
            saved[..head_hex.len()],
            head_hex,
            "{pattern}: the head moved"
        );
        let stored = input(fixture_name);
        assert_eq!(
            saved, stored,
            "{pattern}: Ferroan's bytes differ from the fixture the pin wrote"
        );
        assert_eq!(
            sha256_hex(&stored),
            fields[6],
            "{fixture_name}: the fixture is not what the line records"
        );
    }

    #[test]
    fn the_hand_built_bodies_are_the_layouts_they_claim() {
        // The fixture README describes each body's bytes; a body that drifted
        // from its description would answer a different question than the one
        // the recording measured, so every committed body is parsed here and
        // held to it. The generator stays in `.scratch`, which the workspace
        // does not keep (Q730's precedent).
        let body = input("ter-body.bin");
        assert_eq!(&body[..16], MAGIC, "the magic");
        assert_eq!(&body[16..20], b"PROJ", "the unknown chunk's tag");
        assert_eq!(&body[20..24], &0i32.to_le_bytes(), "its i32 of data");
        assert_eq!(&body[24..28], b"SIZE");
        assert_eq!(i16::from_le_bytes(body[28..30].try_into().unwrap()), 16);
        assert_eq!(&body[32..36], b"XPTS");
        assert_eq!(&body[40..44], b"YPTS");
        assert_eq!(&body[48..52], b"SCAL");
        // The three SCAL floats are 1.0f each — 0x3F800000 little-endian,
        // 00 00 80 3F — the block the walk consumes as two garbage-tag
        // iterations before it lands on ALTW.
        assert_eq!(&body[52..56], &1.0f32.to_le_bytes(), "SCAL's first float");
        assert_eq!(&body[56..60], &1.0f32.to_le_bytes(), "SCAL's second float");
        assert_eq!(&body[60..64], &1.0f32.to_le_bytes(), "SCAL's third float");
        assert_eq!(&body[64..68], b"ALTW");
        assert_eq!(
            i16::from_le_bytes(body[68..70].try_into().unwrap()),
            32767,
            "the scale"
        );
        assert_eq!(
            i16::from_le_bytes(body[70..72].try_into().unwrap()),
            -100,
            "the base"
        );
        assert_eq!(body.len(), 72 + 512, "16x16 shorts and nothing after");
        let pattern = [
            32767i16, -32768, 32766, -32767, 16384, -16383, 1, -1, 0, 12345, -12346, 30000,
        ];
        for (i, short) in body[72..].as_chunks::<2>().0.iter().enumerate() {
            let x = i % 16;
            let y = i / 16;
            assert_eq!(
                i16::from_le_bytes(*short),
                pattern[(x + 3 * y) % pattern.len()],
                "cell ({x},{y})"
            );
        }

        let size_only = input("ter-size-only.bin");
        assert_eq!(&size_only[..16], MAGIC);
        assert_eq!(&size_only[16..20], b"SIZE");
        assert_eq!(
            i16::from_le_bytes(size_only[20..22].try_into().unwrap()),
            15,
            "SIZE 15, so w = 16"
        );
        assert_eq!(&size_only[24..28], b"ALTW");
        assert_eq!(
            i16::from_le_bytes(size_only[28..30].try_into().unwrap()),
            1000
        );
        assert_eq!(
            i16::from_le_bytes(size_only[30..32].try_into().unwrap()),
            50
        );
        assert_eq!(size_only.len(), 32 + 512, "256 shorts, no EOF chunk");

        let altw_first = input("ter-altw-first.bin");
        assert_eq!(&altw_first[..16], MAGIC);
        assert_eq!(
            &altw_first[16..20],
            b"ALTW",
            "ALTW with no size chunk at all"
        );
        assert_eq!(
            i16::from_le_bytes(altw_first[20..22].try_into().unwrap()),
            2048
        );
        assert_eq!(
            i16::from_le_bytes(altw_first[22..24].try_into().unwrap()),
            21
        );
        assert_eq!(
            altw_first.len(),
            24 + 131072,
            "the default 256x256 of shorts"
        );

        let bad_magic = input("ter-bad-magic.bin");
        assert_ne!(&bad_magic[..16], MAGIC, "the wrong magic");
        assert_eq!(&bad_magic[16..20], b"SIZE");
        assert_eq!(
            i16::from_le_bytes(bad_magic[20..22].try_into().unwrap()),
            3,
            "w would be 4, under the floor"
        );

        assert_eq!(
            input("ter-short-header.bin").len(),
            10,
            "ten bytes, no magic"
        );

        let truncated = input("ter-truncated.bin");
        assert_eq!(&truncated[..16], MAGIC);
        assert_eq!(&truncated[16..20], b"SIZE");
        assert_eq!(truncated.len(), 24, "one chunk and then the end");

        let truncated_altw = input("ter-truncated-altw.bin");
        assert_eq!(&truncated_altw[16..20], b"SIZE");
        assert_eq!(&truncated_altw[24..28], b"XPTS");
        assert_eq!(&truncated_altw[32..36], b"YPTS");
        assert_eq!(&truncated_altw[40..44], b"ALTW");
        assert_eq!(truncated_altw.len(), 48 + 200, "100 of the 256 shorts");

        let tiny = input("ter-tiny.bin");
        assert_eq!(&tiny[16..20], b"XPTS");
        assert_eq!(
            i16::from_le_bytes(tiny[20..22].try_into().unwrap()),
            15,
            "under the taint floor"
        );
        assert_eq!(&tiny[24..28], b"YPTS");
        assert_eq!(i16::from_le_bytes(tiny[28..30].try_into().unwrap()), 15);
        assert_eq!(&tiny[32..36], b"ALTW");
        assert_eq!(tiny.len(), 40 + 450, "225 shorts, one past the first write");

        let negative = input("ter-negative.bin");
        assert_eq!(&negative[16..20], b"XPTS");
        assert_eq!(i16::from_le_bytes(negative[20..22].try_into().unwrap()), -5);
        assert_eq!(&negative[24..28], b"YPTS");
        assert_eq!(i16::from_le_bytes(negative[28..30].try_into().unwrap()), 5);
        assert_eq!(&negative[32..36], b"ALTW");
        assert_eq!(negative.len(), 40, "no data: the construction throws first");

        let zero_width = input("ter-zero-width.bin");
        assert_eq!(&zero_width[16..20], b"XPTS");
        assert_eq!(
            i16::from_le_bytes(zero_width[20..22].try_into().unwrap()),
            0
        );
        assert_eq!(&zero_width[24..28], b"YPTS");
        assert_eq!(
            i16::from_le_bytes(zero_width[28..30].try_into().unwrap()),
            5
        );
        assert_eq!(&zero_width[32..36], b"ALTW");
        assert_eq!(zero_width.len(), 40);

        let rounding = input("ter-rounding.bin");
        assert_eq!(&rounding[..16], MAGIC);
        assert_eq!(&rounding[16..20], b"XPTS");
        assert_eq!(i16::from_le_bytes(rounding[20..22].try_into().unwrap()), 16);
        assert_eq!(&rounding[24..28], b"YPTS");
        assert_eq!(i16::from_le_bytes(rounding[28..30].try_into().unwrap()), 16);
        assert_eq!(&rounding[32..36], b"ALTW");
        assert_eq!(
            i16::from_le_bytes(rounding[36..38].try_into().unwrap()),
            32767,
            "the scale"
        );
        assert_eq!(
            i16::from_le_bytes(rounding[38..40].try_into().unwrap()),
            -100,
            "the base"
        );
        assert_eq!(rounding.len(), 40 + 512, "16x16 shorts and nothing after");
        // The body's whole claim, checked against both chains: the first six
        // tiles are the shorts for which the pin's float chain — a float
        // product and then a float add (Terragen.cs 200) — answers a different
        // float than one exact double chain cast once, and the last six are
        // controls on which both chains agree, ter-body's extremes among them.
        // A regeneration that traded a discriminator for a control fails here
        // and not only in the digest the load line carries.
        let tiles = [
            -32703i16, -16351, -8017, 513, 8201, 16401, 0, 1, -1, 32767, -32768, 12345,
        ];
        let scale = 32767.0f32 / 65536.0f32;
        for (index, &short) in tiles.iter().enumerate() {
            let float_chain = -100.0f32 + f32::from(short) * scale;
            let double_chain = (-100.0f64 + f64::from(short) * f64::from(scale)) as f32;
            if index < 6 {
                assert_ne!(
                    float_chain, double_chain,
                    "tile {index} (short {short}) no longer discriminates the chain"
                );
            } else {
                assert_eq!(
                    float_chain, double_chain,
                    "tile {index} (short {short}) is no longer a control"
                );
            }
        }
        for (i, short) in rounding[40..].as_chunks::<2>().0.iter().enumerate() {
            let x = i % 16;
            let y = i / 16;
            assert_eq!(
                i16::from_le_bytes(*short),
                tiles[(x + 3 * y) % tiles.len()],
                "cell ({x},{y})"
            );
        }
    }

    #[test]
    fn a_load_answers_the_channel_the_pin_answered() {
        // The main hand-built body: the SCAL alignment, the unknown-chunk skip,
        // the extremes' f32 products, all in one channel digest.
        assert_load_matches("ter-body.bin", "load Terragen ter-body");
        // SIZE alone: w = 15 + 1 = 16 and h = w, the coupling and the +1.
        assert_load_matches("ter-size-only.bin", "load Terragen size-only");
        // ALTW with no size chunk: the default 256 by 256.
        assert_load_matches("ter-altw-first.bin", "load Terragen altw-first");
        // The magic gate answers the dummy channel and reads nothing after it.
        assert_load_matches("ter-bad-magic.bin", "load Terragen bad-magic");
        assert_load_matches("ter-short-header.bin", "load Terragen short-header");
        // The rounding body: the float chain's answers on the six tiles where
        // a double chain differs, and its own controls on the other six.
        assert_load_matches("ter-rounding.bin", "load Terragen rounding");
    }

    #[test]
    fn the_dummy_channel_is_256_by_256_of_zeroes() {
        let map = load_terrain_terragen(&input("ter-bad-magic.bin")).unwrap();
        assert_eq!((map.width(), map.height()), (256, 256));
        assert!(map.cells().iter().all(|&cell| cell == 0.0));
        // The short-header body takes the same path: ReadBytes answers the ten
        // bytes it has and the compare fails.
        let short = load_terrain_terragen(&input("ter-short-header.bin")).unwrap();
        assert_eq!((short.width(), short.height()), (256, 256));
        assert!(short.cells().iter().all(|&cell| cell == 0.0));
    }

    #[test]
    fn the_pin_save_round_trip_matches_cell_for_cell() {
        // The bytes the pin's own saver wrote, loaded by the pin's own loader:
        // the row's "the heightmap matches", one body and two implementations.
        let cases = cases();
        let saved = input("ter-save-ladder.bin");
        let map = load_terrain_terragen(&saved)
            .unwrap_or_else(|error| panic!("the pin's save does not load: {error}"));
        let fields = recorded(&cases, "load Terragen pin-save ");
        assert_eq!(fields[4], format!("{}x{}", map.width(), map.height()));
        assert_eq!(
            channel_digest(&map),
            fields[5],
            "the round trip's digest moved"
        );
        assert_recorded_cells(&map, &cells_after(&fields[6..]));
        // And the module path lands on the same channel: `Merge` with the zero
        // displacement and rotation `LoadFromStream` passes (TerrainModule.cs
        // 462, TerrainChannel.cs 221-292) copies the loaded channel over the
        // scene's cell for cell at equal sizes, so the channel read after the
        // load is what the viewer's LayerData will carry.
        let after = recorded(&cases, "module channel after .ter load ");
        assert_eq!(channel_digest(&map), after[5], "the module's channel moved");
        let module_cells = recorded(&cases, "module cells after .ter load ");
        assert_recorded_cells(&map, &module_cells[5..]);
    }

    #[test]
    fn a_flat_save_reads_back_as_the_floored_base_the_pin_answers() {
        // The save's flat guard (Terragen.cs 247-249) lifts the scale to
        // 0.01f, `Convert.ToInt16(0.01f)` truncates it to a scale short of 0,
        // and the loader reads that short as 0/65536: every cell answers the
        // floored base and the elevation shorts carry nothing. `load Terragen
        // flat-save` is the lossless case — flat at an integer height.
        // `load Terragen flat-fractional-save` is the loss measured: the map
        // was flat at 100.5 and the pin's own loader answers 100, the two
        // lines carrying the one digest. TB392 records it; Ferroan's loader
        // matches the answer on both bodies.
        let cases = cases();
        for (body, line) in [
            ("ter-save-flat.bin", "load Terragen flat-save "),
            (
                "ter-save-flat-fractional.bin",
                "load Terragen flat-fractional-save ",
            ),
        ] {
            let map = load_terrain_terragen(&input(body))
                .unwrap_or_else(|error| panic!("{body}: {error}"));
            let fields = recorded(&cases, line);
            assert_eq!(
                fields[4],
                format!("{}x{}", map.width(), map.height()),
                "{body}: the channel's size moved"
            );
            assert_eq!(
                channel_digest(&map),
                fields[5],
                "{body}: the channel's digest moved"
            );
            assert_recorded_cells(&map, &cells_after(&fields[6..]));
            // Every cell, not only the eight sampled: the loss is whole-map.
            assert!(
                map.cells().iter().all(|&cell| cell == 100.0),
                "{body}: every cell answers the floored base 100"
            );
        }
        // The fractional save is the one `a_save_writes_the_bytes_the_pin_wrote`
        // ties to `flat_map(100.5)`, so the round trip above is that map's: its
        // fraction went out clamped to Int16.MaxValue and came back as the base.
        let flat = recorded(&cases, "load Terragen flat-save ");
        let fractional = recorded(&cases, "load Terragen flat-fractional-save ");
        assert_eq!(
            flat[5], fractional[5],
            "the two flat saves read back to the one channel"
        );
    }

    #[test]
    fn a_truncated_body_is_refused_where_the_pin_threw() {
        let cases = cases();
        // The header with no ALTW: the loop's zero-byte tag falls to the
        // default arm and its ReadInt32 throws.
        for (body, line) in [
            ("ter-truncated.bin", "load Terragen truncated "),
            ("ter-truncated-altw.bin", "load Terragen truncated-altw "),
        ] {
            let recorded_line = recorded(&cases, line).join(" ");
            assert!(
                recorded_line.contains("EndOfStreamException"),
                "the pin's own answer: {recorded_line}"
            );
            let error = load_terrain_terragen(&input(body)).unwrap_err();
            assert!(
                matches!(error, TerrainError::TerragenTruncated),
                "{body}: {error}"
            );
        }
    }

    #[test]
    fn an_edge_outside_the_bound_is_refused_and_reported() {
        let cases = cases();
        let _guard = crate::parcels::limits_lock();
        let before = crate::parcels::limit_hits("terrain.terragen-edge", "refuse");
        // The recording's 15 by 15 body. The pin's own `TerrainData` sizes its
        // taint array `SizeX / 16 * SizeY / 16` words and answers zero for it,
        // so the pin throws IndexOutOfRangeException on its first cell; Ferroan
        // refuses the edge before a cell buffer exists; its row is
        // `docs/limits/terrain.terragen-edge.md`.
        let tiny_line = recorded(&cases, "load Terragen tiny ").join(" ");
        assert!(
            tiny_line.contains("IndexOutOfRangeException"),
            "the pin's own answer: {tiny_line}"
        );
        let error = load_terrain_terragen(&input("ter-tiny.bin")).unwrap_err();
        assert!(matches!(error, TerrainError::TerragenEdge), "{error}");
        assert_eq!(
            crate::parcels::limit_hits("terrain.terragen-edge", "refuse"),
            before + 1,
            "the refusal is reported through the limit"
        );
        // The readout names the bound that was crossed and not the ceiling:
        // 15 against the floor of 16. Only this test reports the id in the
        // binary, so the line it keeps is this test's first refusal —
        // `ferroan_diag` logs one line per id per minute and keeps the first.
        let reported = "limit terrain.terragen-edge hard refuse configured=16 observed=15 route=terrain.terragen";
        let rendered = ferroan_diag::render();
        assert!(
            rendered.contains(reported),
            "the ring carries the floor refusal; looking for\n{reported}\nin\n{rendered}"
        );
        // The negative edge the pin's construction throws OverflowException on
        // (measured) is refused at the same point, reading 0 against the floor
        // rather than a sentinel.
        let negative_line = recorded(&cases, "load Terragen negative ").join(" ");
        assert!(
            negative_line.contains("OverflowException"),
            "the pin's own answer: {negative_line}"
        );
        let error = load_terrain_terragen(&input("ter-negative.bin")).unwrap_err();
        assert!(matches!(error, TerrainError::TerragenEdge), "{error}");
        // The zero edge the pin answers with an empty channel is refused here;
        // the divergence is the fixture README's, and the refusal is reported.
        let error = load_terrain_terragen(&input("ter-zero-width.bin")).unwrap_err();
        assert!(matches!(error, TerrainError::TerragenEdge), "{error}");
        assert_eq!(
            crate::parcels::limit_hits("terrain.terragen-edge", "refuse"),
            before + 3
        );
    }

    #[test]
    fn a_save_writes_the_bytes_the_pin_wrote() {
        let cases = cases();
        assert_save_matches("ladder", "ter-save-ladder.bin", &ladder_map());
        assert_save_matches("ties", "ter-save-ties.bin", &ties_map());
        // The flat maps: the guard's scale converts to 0 in the file and every
        // elevation is 0 — or, for the fractional flat map, the base drops the
        // half metre and every elevation clamps to Int16.MaxValue. The bytes
        // carry both facts, so the assertions read them off the pin's output.
        let flat = save_terrain_terragen(&flat_map(100.0)).unwrap();
        assert_eq!(
            flat[60..62],
            0i16.to_le_bytes(),
            "the guard's scale converts to 0"
        );
        assert_eq!(flat[62..64], 100i16.to_le_bytes(), "the base is 100");
        assert!(
            flat[64..flat.len() - 4]
                .as_chunks::<2>()
                .0
                .iter()
                .all(|s| *s == [0u8, 0u8]),
            "every cell is 0"
        );
        assert_save_matches("flat:100", "ter-save-flat.bin", &flat_map(100.0));
        let fractional = save_terrain_terragen(&flat_map(100.5)).unwrap();
        assert_eq!(
            fractional[62..64],
            100i16.to_le_bytes(),
            "the base drops the half"
        );
        assert!(
            fractional[64..fractional.len() - 4]
                .as_chunks::<2>()
                .0
                .iter()
                .all(|s| *s == i16::MAX.to_le_bytes()),
            "every elevation clamps to Int16.MaxValue"
        );
        assert_save_matches(
            "flat:100.5",
            "ter-save-flat-fractional.bin",
            &flat_map(100.5),
        );
        // The factor map settles the save's one `double`: `double factor =
        // 65536.0 / horizontalScale` (282), against a base of 127 and a scale
        // of 255 its (0,0) cell's exact product -127 * 65536/255 lands just
        // under the half, where a float factor's product lands just over it,
        // and `Convert.ToInt16` answers -32639 for one and -32640 for the
        // other. The fixture carries the double factor's short, and the two
        // chains are checked to differ so the identification cannot go quiet.
        assert_save_matches("factor", "ter-save-factor.bin", &factor_map());
        let factor_saved = input("ter-save-factor.bin");
        assert_eq!(
            &factor_saved[60..62],
            255i16.to_le_bytes(),
            "the scale is 255"
        );
        assert_eq!(
            &factor_saved[62..64],
            127i16.to_le_bytes(),
            "the base is 127"
        );
        let cell0 = i16::from_le_bytes(factor_saved[64..66].try_into().unwrap());
        let double_factor = CELLS_PER_UNIT / 255.0f64;
        let float_factor = f64::from(CELLS_PER_UNIT as f32 / 255.0f32);
        let elevation = |factor: f64| (f64::from(0.0f32 - 127.0f32) * factor) as f32;
        let via_double = to_i16(elevation(double_factor), "elevation").unwrap();
        let via_float = to_i16(elevation(float_factor), "elevation").unwrap();
        assert_ne!(
            via_double, via_float,
            "the factor map no longer identifies the double factor"
        );
        assert_eq!(cell0, via_double, "the saved short is the double factor's");
        // The ladder's two extreme cells, both at row y = 1 under the
        // (x + 2y) mod 18 tiling: (15,1) carries 1000, the maximum, and the
        // even range (1100) with the base at 450 puts its elevation at
        // exactly 32768, which the clamp (290-294) takes down to
        // Int16.MaxValue; (0,1) carries -100, the minimum, and lands on
        // exactly -32768, which the clamp does not touch. Both are in the
        // pin's bytes.
        let ladder_saved = input("ter-save-ladder.bin");
        // (15,1) sits at 64 + 2 * (1 * 16 + 15), row 1 under the tiling.
        let top_at = 64 + 2 * (16 + 15);
        assert_eq!(
            i16::from_le_bytes(ladder_saved[top_at..top_at + 2].try_into().unwrap()),
            i16::MAX,
            "the ladder's maximum cell clamps"
        );
        // (0,1) sits at 64 + 2 * (1 * 16 + 0), the same row at column 0.
        let bottom_at = 64 + 2 * 16;
        assert_eq!(
            i16::from_le_bytes(ladder_saved[bottom_at..bottom_at + 2].try_into().unwrap()),
            i16::MIN,
            "the ladder's minimum cell lands on Int16.MinValue"
        );
        // The module path writes the same bytes the direct save wrote: the
        // recording's line and the fixture are one body.
        let module_line = recorded(&cases, "module save .ter wrote");
        assert_eq!(
            module_line[6],
            sha256_hex(&ladder_saved),
            "the module's save moved"
        );
    }

    fn flat_map(value: f32) -> Heightmap {
        Heightmap::from_cells(16, 16, vec![value; 16 * 16])
    }

    /// The save's factor map: 100 everywhere, 0 at (0, 0) and 255 at
    /// (15, 15), so the range is 255 and the base 127 — the pair whose exact
    /// product at (0, 0) separates the save's double factor from a float one.
    fn factor_map() -> Heightmap {
        let mut cells = vec![100.0f32; 16 * 16];
        cells[0] = 0.0;
        cells[15 * 16 + 15] = 255.0;
        Heightmap::from_cells(16, 16, cells)
    }

    #[test]
    fn the_tie_cells_round_half_to_even_as_the_pins_bytes_say() {
        let cases = cases();
        let saved = input("ter-save-ties.bin");
        let line = recorded(&cases, "save Terragen ties elevations ");
        // Every entry is four fields: `vN=(x,y)`, `value=`, `elevation=`,
        // `short=`. The short is the byte the pin's own save wrote at the
        // cell, the elevation is the formula's with the clamp, and the value
        // is the map's, all at full round-trip precision.
        let entries = &line[4..];
        assert!(
            entries.len().is_multiple_of(4),
            "the elevations line carries whole entries"
        );
        assert_eq!(entries.len() / 4, 10, "the tie map carries ten values");
        for chunk in entries.as_chunks::<4>().0 {
            let (id, cell) = chunk[0].split_once('=').unwrap();
            assert!(id.starts_with('v'), "{} is not a tie entry", chunk[0]);
            let value = chunk[1].split_once('=').unwrap().1;
            let elevation = chunk[2].split_once('=').unwrap().1;
            let short = chunk[3].split_once('=').unwrap().1;
            let (point, _rest) = cell.split_once(')').unwrap();
            let point = point.trim_start_matches('(');
            let (x, y) = point.split_once(',').unwrap();
            let x: usize = x.parse().unwrap();
            let y: usize = y.parse().unwrap();
            let at = 64 + 2 * (y * 16 + x);
            let written = i16::from_le_bytes(saved[at..at + 2].try_into().unwrap());
            assert_eq!(
                written.to_string(),
                short,
                "the fixture's short for {} is not what the line records",
                chunk[0]
            );
            let value: f32 = value.parse().unwrap();
            let elevation: f32 = elevation.parse().unwrap();
            // The tie map's own base and factor: range 4 (0 to 3.5), base 1.
            let base = 1.0f32;
            let factor = 16384.0f64;
            let mut computed = ((value - base) as f64 * factor) as f32;
            if computed > i16::MAX as f32 {
                computed = i16::MAX as f32;
            } else if computed < i16::MIN as f32 {
                computed = i16::MIN as f32;
            }
            assert_eq!(
                computed.to_bits(),
                elevation.to_bits(),
                "the elevation the line records is not the formula's for {value}"
            );
            assert_eq!(to_i16(computed, "elevation").unwrap(), written);
        }
        // The six ties and the rule each one lands on, stated plainly: the
        // half-integers round to even, the controls are exact, and the range's
        // own two cells are the min and the clamp.
        let short_at = |value: f32| -> i16 {
            let map = ties_map();
            let at = map
                .cells()
                .iter()
                .position(|&cell| cell.to_bits() == value.to_bits())
                .expect("the tie map carries the value");
            let x = at % 16;
            let y = at / 16;
            i16::from_le_bytes(
                saved[64 + 2 * (y * 16 + x)..64 + 2 * (y * 16 + x) + 2]
                    .try_into()
                    .unwrap(),
            )
        };
        assert_eq!(short_at(1.0 + 1.0 / 32768.0), 0, "+0.5 rounds to even 0");
        assert_eq!(short_at(1.0 + 3.0 / 32768.0), 2, "+1.5 rounds to even 2");
        assert_eq!(short_at(1.0 + 5.0 / 32768.0), 2, "+2.5 rounds to even 2");
        assert_eq!(short_at(1.0 - 1.0 / 32768.0), 0, "-0.5 rounds to even 0");
        assert_eq!(short_at(1.0 - 3.0 / 32768.0), -2, "-1.5 rounds to even -2");
        assert_eq!(short_at(1.0 - 5.0 / 32768.0), -2, "-2.5 rounds to even -2");
        assert_eq!(short_at(1.25), 4096, "the control is exact");
        assert_eq!(short_at(0.75), -4096, "the control is exact");
        assert_eq!(short_at(0.0), -16384, "the range's minimum");
        assert_eq!(short_at(3.5), i16::MAX, "the range's maximum clamps");
    }

    #[test]
    fn a_save_the_pin_refuses_is_refused_and_writes_nothing() {
        let cases = cases();
        // The NaN cell: the scan's strict comparisons move neither bound, the
        // clamp's comparisons are false against NaN, and `Convert.ToInt16(NaN)`
        // throws OverflowException at the pin (296; measured on net10.0). The
        // cell reaches the pin's `SaveStream` through `GetTerrainData()`,
        // because the channel's own indexer discards NaN and infinity on the
        // way in (`TerrainChannel.cs` 150-155) — the recording's next line is
        // that discarding measured: the cell answers its old 21 and the map
        // digests to exactly the all-21 map Ferroan builds here.
        let nan_line = recorded(&cases, "save Terragen nan ").join(" ");
        assert!(
            nan_line.contains("OverflowException"),
            "the pin's own answer: {nan_line}"
        );
        let mut cells = vec![21.0f32; 16 * 16];
        cells[3 * 16 + 7] = f32::NAN;
        let error = save_terrain_terragen(&Heightmap::from_cells(16, 16, cells)).unwrap_err();
        // Off the seed cell the bounds stay finite (21 and 21), the scale and
        // base convert, and the refusal is the NaN cell's own elevation at 296 -
        // not the scale. `a_nan_at_the_seed_cell_refuses_naming_the_scale` is
        // the other half: a NaN at `[0, 0]` poisons the bounds and refuses at
        // the scale instead, so the two together pin the seed's effect.
        assert!(
            matches!(error, TerrainError::TerragenRange(ref what) if what.starts_with("elevation")),
            "a NaN off the seed cell throws at that cell's elevation: {error}"
        );
        // The discarding indexer: the pin's channel after `map[7, 3] = NaN`
        // holds the cell's old 21, so its digest is the plain all-21 map's.
        let discard = recorded(&cases, "channel indexer discards nan ");
        // `channel indexer discards nan cell 21 digest <sha>`: the cell, the
        // value it kept and the map's digest.
        assert_eq!(discard[4], "cell");
        assert_eq!(discard[5], "21", "the NaN never landed");
        let plain = Heightmap::from_cells(16, 16, vec![21.0f32; 16 * 16]);
        assert_eq!(
            channel_digest(&plain),
            discard[7],
            "the pin's discarded channel is the plain map's"
        );
        // The two overflow maps: the scale first (279 before 280), then the
        // base. Both are throws at the pin and refusals here, and neither
        // writes the partial bytes the pin's buffered stream held.
        let scale_line = recorded(&cases, "save Terragen overflow-scale ").join(" ");
        assert!(
            scale_line.contains("OverflowException"),
            "the pin's own answer: {scale_line}"
        );
        let cells = [(0, 0, 0.0f32), (15, 15, 40000.0)].into_iter().fold(
            vec![100.0f32; 16 * 16],
            |mut cells, (x, y, value)| {
                cells[y * 16 + x] = value;
                cells
            },
        );
        let error = save_terrain_terragen(&Heightmap::from_cells(16, 16, cells)).unwrap_err();
        assert!(
            matches!(error, TerrainError::TerragenRange(ref what) if what.starts_with("scale")),
            "{error}"
        );
        let base_line = recorded(&cases, "save Terragen overflow-base ").join(" ");
        assert!(
            base_line.contains("OverflowException"),
            "the pin's own answer: {base_line}"
        );
        let cells = [(0, 0, -70000.0f32), (15, 15, -40000.0)].into_iter().fold(
            vec![-55000.0f32; 16 * 16],
            |mut cells, (x, y, value)| {
                cells[y * 16 + x] = value;
                cells
            },
        );
        let error = save_terrain_terragen(&Heightmap::from_cells(16, 16, cells)).unwrap_err();
        assert!(
            matches!(error, TerrainError::TerragenRange(ref what) if what.starts_with("base")),
            "{error}"
        );
    }

    #[test]
    fn an_empty_map_saves_the_68_bytes_the_pin_saves() {
        // The pin reads `map[0, 0]` through the channel indexer, whose getter
        // answers 0 for an out-of-bounds `[0, 0]` (`TerrainChannel.cs`
        // 146-149), so a 0-by-0 map seeds both bounds from 0, the fill loops
        // never run, the flat guard lifts the scale to 0.01 and
        // `Convert.ToInt16` truncates it and the base to 0, and the pin writes
        // its 68-byte header and EOF rather than throwing - measured:
        // `save Terragen empty wrote 68 bytes`. No production map is empty (the
        // loader's edge floor and the store's own bounds keep it so), but the
        // save matches the pin however degenerate the map is.
        let cases = cases();
        let fields = recorded(&cases, "save Terragen empty ");
        assert_eq!(fields[3], "wrote", "the pin did not save: {fields:?}");
        let saved = save_terrain_terragen(&Heightmap::from_cells(0, 0, vec![]))
            .unwrap_or_else(|error| panic!("the empty map: {error}"));
        assert_eq!(saved.len().to_string(), fields[4], "the length moved");
        assert_eq!(sha256_hex(&saved), fields[6], "the digest moved");
    }

    #[test]
    fn a_nan_at_the_seed_cell_refuses_naming_the_scale() {
        // The scan seeds both bounds from `map[0, 0]` (`Terragen.cs` 228-229),
        // so a NaN there moves neither and both stay NaN: the scale conversion
        // at ALTW (279) is the first to throw and Ferroan's refusal names the
        // scale. The fixture's `save Terragen nan-seed` line is credited with
        // the refusal only - it carries the same Int32 message as the [7, 3]
        // line, and a sentinel-seeded scan refuses both maps too. What tells a
        // [0, 0]-seeded scan apart from a sentinel-seeded one is the named
        // value asserted here, standing on the pin's write order: 279 precedes
        // every elevation write at 296, so a sentinel-seeded scan - skipping
        // the NaN, finding finite bounds from the rest of the map - refuses at
        // an elevation instead, which the [7, 3] NaN test above asserts.
        let cases = cases();
        let nan_seed_line = recorded(&cases, "save Terragen nan-seed ").join(" ");
        assert!(
            nan_seed_line.contains("OverflowException"),
            "the pin's own answer: {nan_seed_line}"
        );
        let mut cells = vec![21.0f32; 16 * 16];
        cells[0] = f32::NAN;
        let error = save_terrain_terragen(&Heightmap::from_cells(16, 16, cells)).unwrap_err();
        assert!(
            matches!(error, TerrainError::TerragenRange(ref what) if what.starts_with("scale")),
            "a NaN at the seed cell poisons the scale: {error}"
        );
    }

    #[test]
    fn the_module_load_refuses_the_upper_case_name_as_the_pin_does() {
        let cases = cases();
        let line = recorded(&cases, "module load .TER ").join(" ");
        assert!(
            line.contains("TerrainException") && line.contains("no loader available"),
            "the pin's own answer: {line}"
        );
        // Ferroan's predicate is the table's row, ordinally (TB214, D153):
        // the upper-case name matches no loader here either.
        assert!(!is_terragen_name("terrain.TER"));
    }
}
