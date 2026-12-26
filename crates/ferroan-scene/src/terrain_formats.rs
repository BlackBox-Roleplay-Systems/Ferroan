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
//     (LoadFromStream 440-448 and 450-478, SaveToStream 562-580, LoadFromFile
//      355-400 and SaveToFile 406-427, the supported-extension builder
//      275-300, the loader table 735-745 inside InstallDefaultEffects
//      706-750, AddRegion 236-274 and the LoadPlugins self-scan 627-682)
//   Source/OpenSim.Region.CoreModules/World/Terrain/FileLoaders/RAW32.cs
//     (LoadFile 48-57, the file-level open the `.r32` and `.f32` rows answer)
//   Source/OpenSim.Region.CoreModules/World/Terrain/FileLoaders/Terragen.cs
//     (LoadFile 49-58)
//   Source/OpenSim.Region.CoreModules/World/Terrain/FileLoaders/LLRAW.cs
//     (LoadFile 76-86)
//   Source/OpenSim.Region.CoreModules/World/Terrain/FileLoaders/JPEG.cs
//     (LoadFile 42-45, the refusal the `.jpg` and `.jpeg` rows answer at file
//      level as `LoadStream` 52-55 does at stream level)
//   Source/OpenSim.Region.CoreModules/World/Terrain/FileLoaders/GenericSystemDrawing.cs
//     (the `.gsd` row's loader: FileExtension 44-47, SupportedHeight 49-52,
//      LoadFile 62-70, SaveStream 156-165, ToString 247-250, SupportsTileSave
//      253-256)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The terrain loader table and its dispatch methods (Q733, P5.18i; the
//! file-level siblings are Q734, P5.77a).
//!
//! `TerrainModule.InstallDefaultEffects` (735-745) registers eleven extension
//! keys over eight loader instances — `.f32`, `.jpeg` and `.tiff` are aliases
//! that hold the same instance as `.r32`, `.jpg` and `.tif` — and `AddRegion`
//! (236-274) ends with `LoadPlugins()` (274). Its parameterless overload
//! (627-650) scans `Assembly.GetCallingAssembly()` — this module's own
//! assembly, `AddRegion` being its caller — and re-registers a fresh instance
//! of every **public** `ITerrainLoader` type under the *interface*
//! `FileExtension` (658 skips abstract and non-public types; BMP, PNG, GIF,
//! TIFF and Terragen are `internal`). The table the three dispatch loops walk
//! therefore holds **twelve** keys — 735-745's eleven plus `.gsd`: `.r32`,
//! `.raw` and `.jpg` carry the self-scan's fresh instances while `.f32` and
//! `.jpeg` keep the registration's, and `GenericSystemDrawing` itself
//! registers under its own `.gsd` (44-47). The fixture measures the split —
//! `.f32`/`.r32` and `.jpeg`/`.jpg` are different instances, `.tiff`/`.tif`
//! still one — and the loaders being stateless, a fresh instance behaves as
//! its class does. The port's table holds the recorded order and the recorded
//! per-row facts; the shared [`Loader`] variants carry the behaviour the
//! instances share.
//!
//! The two methods the row cites walk that table:
//!
//! * [`load_from_stream`] is `LoadFromStream` (440-443), the thin overload
//!   every one of the pin's production callers uses (`EstateManagementModule.cs`
//!   1751, `RemoteAdminPlugin.cs` 2687, `ArchiveReadRequest.cs` 1284); it delegates
//!   to the five-argument form (450-478) with zero displacement and rotation,
//!   which [`load_from_stream_displaced`] ports in full: the first row whose
//!   key the filename ends with decodes the body and [`crate::merge::merge`]
//!   installs it. A loader's `NotImplementedException` becomes the wrap at
//!   465-468, [`TerrainError::ParserUnsupported`], with the loader's
//!   `ToString()` name; the default table's only such loader is `JPEG`, whose
//!   loader-level refusal [`TerrainError::JpegLoadUnsupported`] the dispatch
//!   maps. A name no key matches logs 476 and throws the `TerrainException`
//!   at 477, [`TerrainError::NoLoader`] here, with the channel untouched.
//!   Every other loader error propagates as the pin's own catch lets it. Those
//!   three callers are the pin's, and none of the three is called in this
//!   workspace outside this module's tests. The two production calls that
//!   decode a body and leave the merge to the caller both go through
//!   [`decode_from_stream`]: the remote-admin URL path's, and the region's
//!   terrain upload, which runs it off the frame thread and merges on it
//!   (Q738, P5.18g).
//! * [`save_to_stream`] is `SaveToStream` (562-580): the first row whose key
//!   matches **and** whose `SupportedHeight` is above the channel's
//!   [`Heightmap::max_height`] (568, strict — a channel of exactly 256 m
//!   writes nothing through a 256 loader) writes the bytes; a table that
//!   selects no loader writes nothing and throws nothing, which is `None`.
//!   The pin's `catch (NotImplementedException)` at 575-579 has no observable
//!   case in the default table: the two savers the pin's Skia cannot run
//!   throw `NullReferenceException` instead, which that catch does not cover
//!   and which reaches the caller (the fixture records both through the
//!   module, TB391 and TB393), and Ferroan's own savers write bodies for them
//!   (D263, D267). The gate's other recorded edge is the cast: `MaxHeight()`
//!   over a 3e9 channel saturates to `int.MaxValue` and the `+ 1` wraps to
//!   `int.MinValue`, so every gate opens again — the fixture holds the value.
//!
//! Q734 (P5.77a) adds the file-level siblings the remote-admin methods reach
//! through, each the same walk over the same table:
//!
//! * [`load_from_file`] is `LoadFromFile` (355-400) without the scene half:
//!   the extension walk matches before any open, so a name no key matches is
//!   [`TerrainError::NoLoader`] even when the file is missing, and the open
//!   failure maps as [`open_failure`] records — a missing name is
//!   [`TerrainError::FileMissing`] on the three `FileInfo` rows and
//!   [`TerrainError::ImageDecode`] on the image rows, whose `SKBitmap.Decode`
//!   answers null instead of throwing, and the JPEG row refuses before its
//!   open (`JPEG.cs` 42-45). The size check, the channel assignment and
//!   `UpdateBakedMap` (366-376) are the frame's; the log lines are the body's;
//!   and the read is [`read_heightmap_file`]'s, charged under
//!   `terrain.file-bytes` before a byte of it is kept, which is one bound the
//!   pin does not have.
//! * [`decode_from_stream`] is the decode-only half of `LoadFromStream`
//!   (440-478): the remote-admin URL path fetches the body itself and hands
//!   the channel to the frame's merge door, the pin's `m_channel.Merge` with
//!   zero displacement and rotation (463) being [`crate::merge::merge`]'s
//!   zero branch.
//! * [`save_to_file`] is `SaveToFile` (406-427) without the log lines: the
//!   gate and the body are [`save_to_stream`]'s, the write is the row's
//!   `SaveFile`, and the pin's `catch (IOException)` fall-through (420-423)
//!   is [`FileSave::Io`] — the missing-parent `DirectoryNotFoundException`,
//!   which extends `IOException`, included — while the one exception the
//!   catch does not take, `UnauthorizedAccessException`, maps to
//!   [`TerrainError::IoText`].
//! * [`supported_file_extensions`] renders `m_supportedFileExtensions`, the
//!   text the `AddRegion` builder (275-300) leaves and the `SaveToFile`
//!   failure line (425-426) interpolates.
//!
//! The `.gsd` row's loader is `GenericSystemDrawing` itself: its `LoadStream`
//! is the image family's decode (SKBitmap → brightness × 128) and its
//! `SaveStream` (156-165) encodes the grayscale bitmap as PNG at quality 100,
//! which no descendant overrides — so all five image rows write the pin's one
//! body, which the fixture's identical save shas measure. `JPEG` re-declares
//! `ITerrainLoader` (JPEG.cs 33) and `new`s `FileExtension` to `.jpg` (37-40);
//! the recording's interface-typed read answers `.jpg` for both JPEG rows and
//! `.gsd` for the four internal descendants. `SupportsTileSave` is true for
//! JPEG and PNG alone (JPEG.cs 182-185, PNG.cs 80-83); the tile lists these
//! flags feed are not this row's.
//!
//! The match is the pin's `String.EndsWith`, which is culture-sensitive; the
//! suffix is matched ordinally and a name that matches only through an ICU
//! ignorable code point is refused, as [`crate::raw32::is_raw32_name`] records
//! for `.r32` (TB214, D153). At most one key can end a given filename — no
//! key is a suffix of another, `.gsd` included — so the walk's order decides
//! nothing about which loader runs; the recorded order is still the table's,
//! and the port holds it.
//!
//! What the port does **not** carry: `UpdateBakedMap` (463, 752-759) and the
//! `lock(m_scene)` around the merge are the frame's — the baked copy is
//! `Heightmap::baked_copy`'s and the store row write is Q739's
//! `apply_bake_terrain`, and the `&mut` channel is the lock's type-system
//! half. The stream methods' log lines (467, 472, 476, 577) are the frame's
//! diagnostics, and the file methods' (372, 379, 384, 389, 393, 398, 415,
//! 422, 425-426) are the remote-admin body's. The tile forms (769, 810, 867) and
//! the bounding overload (480-501, whose merge [`crate::merge::merge_with_bounding`]
//! already carries) belong to the OAR rows, not to these. The sizes the
//! loaders keep come from the loaders, each of which keeps its own limit row,
//! and the table is static. Against the pin, which caps neither read nor
//! write, one bound is new: the file read is charged under `terrain.file-bytes`
//! before a byte of it is kept, because the remote admin passes its `filename`
//! parameter straight through and `LoadFromFile` reads whatever it names whole.
//! The write is the pin's own and bounded here only by the map it writes, as
//! there, and the remote-admin URL fetch carries its own bounds
//! (`remote-admin.url-fetch-bytes`, `remote-admin.url-fetch-timeout`) in the
//! caller that fetched, not here.
//!
//! The evidence channel is [fixtures/terrain-formats](../../../fixtures/terrain-formats/README.md),
//! recorded at Pin10 by [tools/terrain-formats-oracle](../../../tools/terrain-formats-oracle/README.md).

use crate::error::TerrainError;
use crate::height::Heightmap;
use crate::{llraw, merge, raw32, terrain_image, terrain_terragen};
use ferroan_diag::{Kind, TERRAIN_FILE_BYTES, refuse};
use std::io::Read as _;

/// One of the loader classes the table's twelve rows map to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loader {
    /// `RAW32` (`.r32`, `.f32`), supported height 4096.
    Raw32,
    /// `Terragen` (`.ter`), supported height 4096.
    Terragen,
    /// `LLRAW` (`.raw`), supported height 4096.
    Llraw,
    /// `JPEG` (`.jpg`, `.jpeg`), supported height 256; the pin refuses its load
    /// and its save is dead without the palette file (TB391).
    Jpeg,
    /// `BMP` (`.bmp`), supported height 256.
    Bmp,
    /// `PNG` (`.png`), supported height 256.
    Png,
    /// `GIF` (`.gif`), supported height 256.
    Gif,
    /// `TIFF` (`.tif`, `.tiff`), supported height 256.
    Tiff,
    /// `GenericSystemDrawing` itself — the `.gsd` row's loader, public and the
    /// one key the self-scan adds rather than replaces
    /// (GenericSystemDrawing.cs 40).
    /// Its `LoadStream` is the image family's decode and its `SaveStream`
    /// (156-165) encodes the grayscale bitmap as PNG at quality 100, which no
    /// descendant overrides; `ToString()` answers `"SYS.DRAWING"` (247-250).
    SysDrawing,
}

/// One row of the table `AddRegion` leaves (the registration 735-745 plus the
/// self-scan 627-682): the dictionary key, the loader class it maps to, and
/// the identity facts the pin publishes through `ITerrainLoader` and the
/// recording reads back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoaderRow {
    /// The dictionary key, matched with `EndsWith`.
    pub key: &'static str,
    /// The loader the key maps to — the dispatch target. The three alias
    /// rows' instance facts the fixture measures (`.f32` and `.jpeg` keep the
    /// registration's instances while `.r32` and `.jpg` hold the self-scan's
    /// fresh ones, and `.tiff` still shares `.tif`'s); the loaders are
    /// stateless, so the shared [`Loader`] variant carries the behaviour each
    /// pair shares.
    pub loader: Loader,
    /// The loader's runtime type name (`GetType().Name`).
    pub loader_type: &'static str,
    /// The loader's `ToString()` — the name the pin's `TerrainException` at
    /// 468 interpolates. `LLRAW` overrides it to `"LL/SL RAW"` (LLRAW.cs
    /// 272-275) and `GenericSystemDrawing` to `"SYS.DRAWING"`
    /// (GenericSystemDrawing.cs 247-250), which the `.gsd` row carries; every
    /// other loader's `ToString` is its own name.
    pub loader_name: &'static str,
    /// The loader's `FileExtension` property — **not** the dispatch key.
    /// `RAW32` publishes `.r32` (RAW32.cs 38-41), `Terragen` `.ter`
    /// (Terragen.cs 306-309), `LLRAW` `.raw` (LLRAW.cs 252-255) and
    /// `GenericSystemDrawing` `.gsd` (44-47), which its four `internal`
    /// descendants inherit; `JPEG` re-declares `ITerrainLoader` (JPEG.cs 33)
    /// and `new`s the property to `.jpg` (37-40), and the recording's
    /// interface-typed read answers `.jpg` for both JPEG rows and `.gsd` for
    /// the four internal descendants.
    pub file_extension: &'static str,
    /// The loader's `SupportedHeight`: 4096 for `RAW32` (RAW32.cs 43-46),
    /// `Terragen` (Terragen.cs 44-47) and `LLRAW` (LLRAW.cs 256-259); 256 for
    /// the five `GenericSystemDrawing` rows, which inherit the base's 256
    /// (49-52) — `BMP`, `PNG` and `GIF` override it with the same 256
    /// (BMP.cs 41-44, PNG.cs 39-42, GIF.cs 40-43) and `JPEG` and `TIFF` do
    /// not override it at all. The save gate at 568 compares it against the
    /// channel's `MaxHeight()`, strictly.
    pub supported_height: i32,
    /// `SupportsTileSave()` — `true` for `JPEG` (JPEG.cs 182-185) and `PNG`
    /// (PNG.cs 80-83), false for the rest: the base virtual answers false
    /// (GenericSystemDrawing.cs 253-256), and the tile lists these flags feed
    /// are not this row's.
    pub tile_save: bool,
    /// `SupportsExtendedTileSave()` — false for every registered row (the
    /// base's 258-261 and PNG's 85-88).
    pub extended_tile_save: bool,
}

/// The pin's loader table as `AddRegion` leaves it, in the dictionary's
/// iteration order — the order the recording reads back and the three dispatch
/// loops walk. The twelve rows are 735-745's eleven in registration order
/// with the self-scan's `.gsd` row last, the position its key took; `.f32`,
/// `.jpeg` and `.tiff` repeat their loader class on purpose, and the port's
/// table repeats the variant.
pub const LOADER_TABLE: &[LoaderRow] = &[
    LoaderRow {
        key: ".r32",
        loader: Loader::Raw32,
        loader_type: "RAW32",
        loader_name: "RAW32",
        file_extension: ".r32",
        supported_height: 4096,
        tile_save: false,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".f32",
        loader: Loader::Raw32,
        loader_type: "RAW32",
        loader_name: "RAW32",
        file_extension: ".r32",
        supported_height: 4096,
        tile_save: false,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".ter",
        loader: Loader::Terragen,
        loader_type: "Terragen",
        loader_name: "Terragen",
        file_extension: ".ter",
        supported_height: 4096,
        tile_save: false,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".raw",
        loader: Loader::Llraw,
        loader_type: "LLRAW",
        loader_name: "LL/SL RAW",
        file_extension: ".raw",
        supported_height: 4096,
        tile_save: false,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".jpg",
        loader: Loader::Jpeg,
        loader_type: "JPEG",
        loader_name: "JPEG",
        file_extension: ".jpg",
        supported_height: 256,
        tile_save: true,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".jpeg",
        loader: Loader::Jpeg,
        loader_type: "JPEG",
        loader_name: "JPEG",
        file_extension: ".jpg",
        supported_height: 256,
        tile_save: true,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".bmp",
        loader: Loader::Bmp,
        loader_type: "BMP",
        loader_name: "BMP",
        file_extension: ".gsd",
        supported_height: 256,
        tile_save: false,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".png",
        loader: Loader::Png,
        loader_type: "PNG",
        loader_name: "PNG",
        file_extension: ".gsd",
        supported_height: 256,
        tile_save: true,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".gif",
        loader: Loader::Gif,
        loader_type: "GIF",
        loader_name: "GIF",
        file_extension: ".gsd",
        supported_height: 256,
        tile_save: false,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".tif",
        loader: Loader::Tiff,
        loader_type: "TIFF",
        loader_name: "TIFF",
        file_extension: ".gsd",
        supported_height: 256,
        tile_save: false,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".tiff",
        loader: Loader::Tiff,
        loader_type: "TIFF",
        loader_name: "TIFF",
        file_extension: ".gsd",
        supported_height: 256,
        tile_save: false,
        extended_tile_save: false,
    },
    LoaderRow {
        key: ".gsd",
        loader: Loader::SysDrawing,
        loader_type: "GenericSystemDrawing",
        loader_name: "SYS.DRAWING",
        file_extension: ".gsd",
        supported_height: 256,
        tile_save: false,
        extended_tile_save: false,
    },
];

/// `TerrainModule.LoadFromStream` (440-448), the thin overload: it delegates
/// to the five-argument form at 450-478 with `Vector3.Zero`, `0f` and
/// `Vector2.Zero`, so the loaded channel is merged cell for cell into
/// `channel` — the write is `TerrainData`'s setter, an equal cell is skipped
/// and a changed one taints its 16 m patch.
///
/// `bytes` is the stream the pin reads; each loader keeps its own bounds and
/// its own refusal ([`crate::raw32::load_raw32`],
/// [`crate::terrain_terragen::load_terrain_terragen`],
/// [`crate::llraw::load_llraw`], [`terrain_image::load_terrain_image`], and
/// the JPEG loader's refusal, which the dispatch wraps). A filename no key
/// matches is [`TerrainError::NoLoader`], the `TerrainException` at 477, and
/// the channel is untouched.
pub fn load_from_stream(
    filename: &str,
    bytes: &[u8],
    channel: &mut Heightmap,
) -> Result<(), TerrainError> {
    load_from_stream_displaced(filename, bytes, channel, [0.0; 3], 0.0, [0.0; 2])
}

/// `TerrainModule.LoadFromStream` (450-478) in full: the first row whose key
/// `filename` ends with decodes the body and [`crate::merge::merge`] installs
/// it at the given displacement, radian rotation and rotation displacement.
/// The rotation branch's smoothing and its final write without the Z are the
/// pin's (TerrainChannel.cs 244-290).
///
/// The pin holds `lock(m_scene)` across the load and the merge (457-470);
/// the exclusive borrow of `channel` is the same guarantee here. The pin
/// updates the baked map at 462 — that half belongs to the frame's wiring
/// (Q739's `apply_bake_terrain` carries the mechanism), not to this function.
pub fn load_from_stream_displaced(
    filename: &str,
    bytes: &[u8],
    channel: &mut Heightmap,
    displacement: [f32; 3],
    radian_rotation: f32,
    rotation_displacement: [f32; 2],
) -> Result<(), TerrainError> {
    for row in LOADER_TABLE {
        if !filename.ends_with(row.key) {
            continue;
        }
        let loaded = decode_row(row, bytes)?;
        merge::merge(
            channel,
            &loaded,
            displacement,
            radian_rotation,
            rotation_displacement,
        );
        return Ok(());
    }
    // 476-477: log, then the TerrainException the pin throws.
    Err(TerrainError::NoLoader)
}

/// The decode one table row runs over a body: the `loader.Value.LoadStream`
/// call the stream loops make (462) and, behind their opens, the file rows'
/// `LoadFile`. RAW32, Terragen and LLRAW decode their own body; the image
/// family decodes through [`terrain_image::load_terrain_image`]; and the JPEG
/// row refuses without touching it — `JPEG.LoadStream` (52-55) throws
/// `NotImplementedException` as its first statement, `JPEG.LoadFile` (42-45)
/// likewise, and 465-468 wraps either, interpolating the loader's
/// `ToString()`.
fn decode_row(row: &LoaderRow, bytes: &[u8]) -> Result<Heightmap, TerrainError> {
    match row.loader {
        Loader::Raw32 => raw32::load_raw32(bytes),
        Loader::Terragen => terrain_terragen::load_terrain_terragen(bytes),
        Loader::Llraw => llraw::load_llraw(bytes),
        Loader::Jpeg => terrain_image::load_terrain_jpeg(bytes).map_err(|error| match error {
            TerrainError::JpegLoadUnsupported => {
                TerrainError::ParserUnsupported(row.loader_name.to_owned())
            }
            other => other,
        }),
        Loader::Bmp | Loader::Png | Loader::Gif | Loader::Tiff | Loader::SysDrawing => {
            terrain_image::load_terrain_image(bytes)
        }
    }
}

/// `TerrainModule.SaveToStream` (562-580): the first row whose key `filename`
/// ends with **and** whose `SupportedHeight` is above the channel's
/// [`Heightmap::max_height`] writes the bytes — the gate at 568, strict: a
/// channel whose maximum cell is 255 m has `MaxHeight()` 256 and writes
/// nothing through a 256 loader, and a channel whose maximum cell is 4095 m
/// has `MaxHeight()` 4096 and writes nothing through a 4096 loader, while a
/// maximum past the cast's range saturates — 3e9 m answers `int.MaxValue`,
/// plus one wraps to `int.MinValue`, the recorded `3e9` scene — and every
/// gate opens again. A table that selects no loader — an unknown extension,
/// or the gate closed — writes nothing and throws nothing, which is `Ok(None)`;
/// that is the pin's silent fall-through, the loop at 566-573 selecting
/// nothing and the method returning at 580, and the `Terrain error` a
/// download caller reports for it is Q737's.
///
/// The savers are the rows' own ports: [`raw32::save_raw32`] (the OAR writer's
/// `terrain_body` calls it),
/// [`terrain_terragen::save_terrain_terragen`], [`llraw::save_llraw`] and the
/// image family — `save_terrain_image` is the body of the TIFF, PNG, GIF and
/// `.gsd` saves (the pin's `GenericSystemDrawing.SaveStream` 156-165 encodes
/// the grayscale bitmap as PNG and no descendant overrides it, and SkiaSharp
/// carries no TIFF or GIF encoder, Q729/Q730), `save_terrain_bmp` writes the
/// BMP the pin's encoder cannot (TB393, D267) and
/// [`terrain_image::save_terrain_jpeg`] writes the JPEG the pin's palette file
/// kills (TB391, D263): for those two the pin throws `NullReferenceException`
/// through this method and the port writes the body its own row recorded
/// instead.
pub fn save_to_stream(filename: &str, map: &Heightmap) -> Result<Option<Vec<u8>>, TerrainError> {
    let maximum = map.max_height();
    for row in LOADER_TABLE {
        if filename.ends_with(row.key) && row.supported_height > maximum {
            let bytes = match row.loader {
                Loader::Raw32 => raw32::save_raw32(map),
                Loader::Terragen => terrain_terragen::save_terrain_terragen(map)?,
                Loader::Llraw => llraw::save_llraw(map),
                Loader::Jpeg => terrain_image::save_terrain_jpeg(map)?,
                Loader::Bmp => terrain_image::save_terrain_bmp(map)?,
                Loader::Png => terrain_image::save_terrain_png(map)?,
                Loader::Gif => terrain_image::save_terrain_gif(map)?,
                Loader::Tiff | Loader::SysDrawing => terrain_image::save_terrain_image(map)?,
            };
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

/// The decode-only half of the file walk: the first row whose key `filename`
/// ends with decodes `bytes` into a fresh channel, and a name no key matches
/// is [`TerrainError::NoLoader`]. This is `LoadFromStream` (440-478) without
/// its merge — the remote-admin URL path fetches the body itself and hands
/// the channel to the frame's merge door — and the JPEG row answers the same
/// wrap at 465-468 the displaced loop already carries.
pub fn decode_from_stream(filename: &str, bytes: &[u8]) -> Result<Heightmap, TerrainError> {
    for row in LOADER_TABLE {
        if !filename.ends_with(row.key) {
            continue;
        }
        return decode_row(row, bytes);
    }
    Err(TerrainError::NoLoader)
}

/// The most bytes one file-level heightmap load may read
/// (`terrain.file-bytes`). The value is the 250 MiB this repository gives the
/// other two whole outside bodies it keeps — `iar.local-file-bytes` over a
/// local archive and `remote-admin.url-fetch-bytes` over a fetched one, the
/// last being this same load's URL branch — and it sits above the widest file
/// the table can decode: an LLRAW square at the 4096 ceiling is 218,103,808
/// bytes at the format's 13 bytes a cell, a RAW32 square 67,108,864, and an
/// image body is refused past `terrain.image-bytes`'s 16 MiB before it decodes.
pub const MAX_HEIGHTMAP_FILE_BYTES: u64 = 250 * 1024 * 1024;

/// The route the `terrain.file-bytes` readout carries, the image family's own
/// route's shape.
const FILE_ROUTE: &str = "terrain.file";

/// `TerrainModule.LoadFromFile` (355-400) without the scene half: the
/// extension walk matches before any open, so a name no key matches is
/// [`TerrainError::NoLoader`] even when the file is missing, and the JPEG row
/// refuses before its open — `JPEG.LoadFile` (42-45) throws
/// `NotImplementedException` as its first statement, so the refusal precedes
/// the read here as the wrap at 377-381 carries it. The size check (366-371),
/// the channel assignment and `UpdateBakedMap` (373-376) are the caller's;
/// the log lines (372, 379, 384, 389, 393, 398) are the remote-admin body's.
/// An open failure maps through [`open_failure`]; the read itself is
/// [`read_heightmap_file`]'s, bounded where the pin's is not.
pub fn load_from_file(filename: &str) -> Result<Heightmap, TerrainError> {
    for row in LOADER_TABLE {
        if !filename.ends_with(row.key) {
            continue;
        }
        if row.loader == Loader::Jpeg {
            return Err(TerrainError::ParserUnsupported(row.loader_name.to_owned()));
        }
        let bytes = read_heightmap_file(filename, row.loader)?;
        return decode_row(row, &bytes);
    }
    Err(TerrainError::NoLoader)
}

/// Read the file a file-level load named, under [`MAX_HEIGHTMAP_FILE_BYTES`],
/// with every open and read failure mapped as [`open_failure`] maps it.
///
/// The pin caps the length nowhere — `RAW32.cs` 48-57 hands the caller's name
/// to `FileInfo.Open` and reads the stream the loaders then decode — and the
/// remote admin passes its `filename` parameter straight through, so an
/// unbounded read here would let one request name a multi-gigabyte path and
/// have the region allocate it whole before any loader bound could refuse it.
/// The declared length is therefore charged before the file is opened, and the
/// read is bounded too and not only the declared length, because a regular
/// file's metadata can under-state what it reads: a `/proc` file reports a
/// zero length, and one being written grows between the two calls. The read
/// takes at most one byte past the ceiling, so the refusal's observed count is
/// that one byte past it — the convention `iar.local-file-bytes` records and
/// this row's XML sibling `remote-admin.scene-xml-bytes` follows.
fn read_heightmap_file(filename: &str, loader: Loader) -> Result<Vec<u8>, TerrainError> {
    let declared = match std::fs::metadata(filename) {
        Ok(metadata) => metadata.len(),
        Err(error) => return Err(open_failure(&error, filename, loader)),
    };
    if declared > MAX_HEIGHTMAP_FILE_BYTES {
        refuse(
            TERRAIN_FILE_BYTES,
            Kind::Hard,
            MAX_HEIGHTMAP_FILE_BYTES,
            declared,
            FILE_ROUTE,
        );
        return Err(TerrainError::FileTooLarge { bytes: declared });
    }
    let mut file = match std::fs::File::open(filename) {
        Ok(file) => file,
        Err(error) => return Err(open_failure(&error, filename, loader)),
    };
    // The reserve is the length `std::fs::read` reserved from for free; without
    // it a kept body grows geometrically and peaks above the ceiling it was
    // charged against. `declared` is at or under the ceiling here, which fits a
    // `usize` on every host this crate builds for, and the fallback keeps a
    // 32-bit host's conversion from being the one place a file the bound
    // already accepted is refused.
    let reserve = usize::try_from(declared).unwrap_or(0);
    let mut kept = Vec::with_capacity(reserve);
    file.by_ref()
        .take(MAX_HEIGHTMAP_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut kept)
        .map_err(|error| open_failure(&error, filename, loader))?;
    let read = u64::try_from(kept.len()).unwrap_or(u64::MAX);
    if read > MAX_HEIGHTMAP_FILE_BYTES {
        refuse(
            TERRAIN_FILE_BYTES,
            Kind::Hard,
            MAX_HEIGHTMAP_FILE_BYTES,
            read,
            FILE_ROUTE,
        );
        return Err(TerrainError::FileTooLarge { bytes: read });
    }
    Ok(kept)
}

/// Whether `loader` is one of the image family, whose `LoadFile` decodes with
/// `SKBitmap.Decode(filename)` (`GenericSystemDrawing.cs` 62-70) instead of a
/// `FileInfo` open.
fn is_image(loader: Loader) -> bool {
    matches!(
        loader,
        Loader::Bmp | Loader::Png | Loader::Gif | Loader::Tiff | Loader::SysDrawing
    )
}

/// The open failure of a file-level load, mapped the way the pin's catches
/// map it. The exception shapes are the ones net10.0 on this host answers at
/// the pin's own SkiaSharp 4.157.0 (measured for Q734):
///
/// * an image row never reaches an `errno`-shaped failure —
///   `SKBitmap.Decode` answers null on a missing name, a name without read
///   permission, a directory and a path whose component is a file alike — so
///   the loader throws its own `IOException("Failed to load image from
///   {filename}")` (62-70), which none of `LoadFromFile`'s three catches
///   covers and the dispatch reports verbatim:
///   [`TerrainError::ImageDecode`].
/// * [`std::io::ErrorKind::NotFound`] on the three `FileInfo` rows is the
///   `FileNotFoundException` the catch at 382-386 logs and wraps:
///   [`TerrainError::FileMissing`].
/// * `NotADirectory` is the `DirectoryNotFoundException` .NET answers an
///   `ENOTDIR` component with — "Could not find a part of the path
///   '{filename}'." — and `PermissionDenied` or `IsADirectory` the
///   `UnauthorizedAccessException` of "Access to the path '{filename}' is
///   denied."; `LoadFromFile`'s three catches (377, 382, 387) are typed —
///   `NotImplementedException`, `FileNotFoundException`, `ArgumentException`
///   — so neither propagates into one: the `DirectoryNotFoundException`
///   extends `IOException` but is not the `FileNotFoundException` the catch
///   at 382 names, and `UnauthorizedAccessException` extends
///   `SystemException`. Both reach the body as [`TerrainError::IoText`].
/// * any other `errno` propagates the same way with its `strerror` text,
///   which [`io_message`] cuts of Rust's suffix.
fn open_failure(error: &std::io::Error, filename: &str, loader: Loader) -> TerrainError {
    if is_image(loader) {
        return TerrainError::ImageDecode;
    }
    match error.kind() {
        std::io::ErrorKind::NotFound => TerrainError::FileMissing,
        std::io::ErrorKind::NotADirectory => {
            TerrainError::IoText(format!("Could not find a part of the path '{filename}'."))
        }
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::IsADirectory => {
            TerrainError::IoText(format!("Access to the path '{filename}' is denied."))
        }
        _ => TerrainError::IoText(io_message(error)),
    }
}

/// The `strerror` text of an `io::Error` with Rust's ` (os error N)` suffix
/// cut, because the pin interpolates .NET's message — the bare `strerror`
/// text — and never the number.
fn io_message(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(at) => text[..at].to_owned(),
        None => text,
    }
}

/// What a `SaveToFile` (406-427) file write answered. The pin's
/// `catch (IOException)` (420-423) logs "Unable to save to {filename},
/// {ioe.Message}" and falls through to the failure line at 425-426, so every
/// `errno` failure that exception shapes — the missing or file-topped parent
/// directory included, whose .NET shape `DirectoryNotFoundException` extends
/// `IOException` — is [`FileSave::Io`] carrying the message the two log lines
/// interpolate; the gate selecting no loader — an unknown extension, or the
/// gate closed — reaches the same failure line without a throw, which is
/// [`FileSave::Unsupported`]; a written body is [`FileSave::Saved`]. The one
/// exception the catch does not cover — `UnauthorizedAccessException`, a
/// `SystemException` — propagates to the caller as [`TerrainError::IoText`],
/// never as a `FileSave`.
#[derive(Debug)]
pub enum FileSave {
    /// The row's `SaveFile` wrote the body; the success line (415) follows.
    Saved,
    /// The walk selected no loader, or the gate closed; the failure line
    /// (425-426) follows with no throw.
    Unsupported,
    /// The write failed with an `IOException` the catch at 420-423 takes; the
    /// payload is its message, the catch's log line (422) interpolating it
    /// before the fall-through line (425-426).
    Io(String),
}

/// `TerrainModule.SaveToFile` (406-427) without the log lines: the gate and
/// the body are [`save_to_stream`]'s, the write is the row's `SaveFile`, and
/// the failure mapping follows the catch at 420: a read-only or directory
/// destination is the `UnauthorizedAccessException` of "Access to the path
/// '{filename}' is denied." — a `SystemException` the catch does not take,
/// [`TerrainError::IoText`] — while a missing or file-topped parent directory
/// is the `DirectoryNotFoundException` of "Could not find a part of the path
/// '{filename}'.", which extends `IOException` so the catch takes it and its
/// message rides [`FileSave::Io`]; every other `errno` is the caught
/// `IOException` the same way. The success line (415) and the two failure
/// lines (422, 425-426) are the remote-admin body's.
pub fn save_to_file(filename: &str, map: &Heightmap) -> Result<FileSave, TerrainError> {
    let Some(bytes) = save_to_stream(filename, map)? else {
        return Ok(FileSave::Unsupported);
    };
    match std::fs::write(filename, &bytes) {
        Ok(()) => Ok(FileSave::Saved),
        Err(error) => match error.kind() {
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::IsADirectory => Err(
                TerrainError::IoText(format!("Access to the path '{filename}' is denied.")),
            ),
            // The `DirectoryNotFoundException` extends `IOException`, so the
            // catch at 420-423 takes it: its .NET message rides the `Io` arm
            // and the remote-admin body logs it and still answers `success`
            // true — the recording's case 18 witnesses exactly that.
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => Ok(FileSave::Io(
                format!("Could not find a part of the path '{filename}'."),
            )),
            _ => Ok(FileSave::Io(io_message(&error))),
        },
    }
}

/// `m_supportedFileExtensions`, the text the `AddRegion` builder (275-300)
/// leaves and `SaveToFile`'s failure line (425-426) interpolates: per row in
/// the recorded order, the key, the loader's `ToString()` name in
/// parentheses, and the altitude clause its `SupportedHeight` carries —
/// below 257 writes " Terrain max altitude: 256", above 256 " Terrain max
/// altitude: 4096" — joined with ", " from an empty separator. The
/// tile-save list (277, 296-300) is not this row's.
pub fn supported_file_extensions() -> String {
    let mut text = String::new();
    let mut separator = "";
    for row in LOADER_TABLE {
        text.push_str(separator);
        text.push_str(row.key);
        text.push_str(" (");
        text.push_str(row.loader_name);
        text.push(')');
        if row.supported_height < 257 {
            text.push_str(" Terrain max altitude: 256");
        } else if row.supported_height > 256 {
            text.push_str(" Terrain max altitude: 4096");
        }
        separator = ", ";
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::height::{double_to_i32, float_to_i32};

    // -----------------------------------------------------------------------
    // The recording. `fixtures/terrain-formats/cases.txt` is what the pin's
    // module answered at Pin10 `7dbaf74dd6`, written by
    // `cargo xtask terrain-formats generate`; `bmp-body.bmp` is the committed
    // hand-built input and `body.r32`, `body.ter`, `body.raw` and `body.png`
    // are the pin's own savers' bytes over the ladder map, committed whole.
    // Every assertion below compares Ferroan with that recording; none
    // compares Ferroan with Ferroan, except where the pin's own bytes cannot
    // exist — the image savers' encoders are not Skia's (D263) — and there
    // the assertion is the recorded verdict plus the routing to the row's own
    // saver, which is what the table decides.
    // -----------------------------------------------------------------------

    const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/terrain-formats")
            .join(name)
    }

    fn cases() -> String {
        std::fs::read_to_string(fixture("cases.txt"))
            .unwrap_or_else(|error| panic!("cases.txt: {error}"))
    }

    fn input(name: &str) -> Vec<u8> {
        std::fs::read(fixture(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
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

    /// Every line of the recording whose first field is `tag`, in order.
    fn lines_tagged(cases: &str, tag: &str) -> Vec<Vec<String>> {
        cases
            .lines()
            .map(|line| {
                line.split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .filter(|fields| fields.first().map(String::as_str) == Some(tag))
            .collect()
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

    /// Compare a channel's cells with the `(x,y)=value` entries a recording
    /// line wrote. The values are the oracle's `"R"` format — the shortest
    /// spelling that round-trips the exact float — so parsing them back
    /// reproduces the pin's bits and the comparison is on values; the digest
    /// beside it carries the bits, including the sign of a zero. The sample
    /// points are a fixed twelve and a small body's channel answers the
    /// getter's 0 for the points past its edge, which `cell_height` models.
    fn assert_recorded_cells(map: &Heightmap, entries: &[String]) {
        assert!(!entries.is_empty(), "the recording named no cells");
        for entry in entries {
            let (point, value) = entry
                .split_once('=')
                .unwrap_or_else(|| panic!("cell {entry} has no '='"));
            let (x, y) = point
                .trim_start_matches('(')
                .trim_end_matches(')')
                .split_once(',')
                .unwrap_or_else(|| panic!("point {point} has no ','"));
            let x: i32 = x.parse().unwrap_or_else(|error| panic!("x {x}: {error}"));
            let y: i32 = y.parse().unwrap_or_else(|error| panic!("y {y}: {error}"));
            let expected: f32 = value
                .parse()
                .unwrap_or_else(|error| panic!("value {value}: {error}"));
            assert_eq!(
                map.cell_height(x, y),
                expected,
                "cell ({x},{y}) is not the {value} the pin answered"
            );
        }
    }

    /// The cells entry group of a recorded line: everything from the first
    /// `(x,y)=value` entry on. The two families differ in where `cells` sits
    /// — a trailing token on the `load … channel … cells …` lines and the
    /// leading one on `module cells after … load …` — so the group is found
    /// by the entries' own shape, not by the word.
    fn cells_after(fields: &[String]) -> Vec<String> {
        let at = fields
            .iter()
            .position(|field| field.starts_with('('))
            .unwrap_or_else(|| panic!("the recording line has no cells"));
        fields[at..].to_vec()
    }

    /// A channel tiling `values` at (x + 2y) mod values.Length — the tiling
    /// `Oracle.Map` writes and the recording's `map` lines pin.
    fn tiled(width: i32, height: i32, values: &[f32]) -> Heightmap {
        let mut cells = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                cells.push(values[((x + 2 * y) as usize) % values.len()]);
            }
        }
        Heightmap::from_cells(width, height, cells)
    }

    /// The values a `ladder-values` or `low-ladder-values` line records: the
    /// colon-joined field, parsed back as floats.
    fn recorded_values(cases: &str, prefix: &str) -> Vec<f32> {
        let fields = recorded(cases, prefix);
        fields[1]
            .split(':')
            .map(|value| {
                value
                    .parse()
                    .unwrap_or_else(|error| panic!("value {value}: {error}"))
            })
            .collect()
    }

    /// The merge scene's channel: every cell at the recorded fill.
    fn merge_scene(cases: &str) -> Heightmap {
        let fill: f32 = recorded(cases, "merge scene fill ")[3]
            .parse()
            .unwrap_or_else(|error| panic!("fill: {error}"));
        Heightmap::from_cells(256, 256, vec![fill; 256 * 256])
    }

    /// The merge scene, held to the digest the recording carries for it.
    fn recorded_merge_scene(cases: &str) -> Heightmap {
        let scene = merge_scene(cases);
        assert_eq!(
            recorded(cases, "merge scene channel before ")[4],
            channel_digest(&scene),
            "the Rust merge scene is not the pin's"
        );
        scene
    }

    /// The recorded merge-case parameters, in the order the line names them:
    /// displacement, the radian rotation, the rotation displacement.
    fn merge_case(cases: &str, tag: &str) -> ([f32; 3], f32, [f32; 2]) {
        let fields = recorded(cases, &format!("merge case {tag} "));
        let at = fields
            .iter()
            .position(|field| field == "disp")
            .expect("the case line has no disp");
        let number = |field: &str| -> f32 {
            field
                .parse()
                .unwrap_or_else(|error| panic!("value {field}: {error}"))
        };
        (
            [
                number(&fields[at + 1]),
                number(&fields[at + 2]),
                number(&fields[at + 3]),
            ],
            number(&fields[at + 5]),
            [number(&fields[at + 7]), number(&fields[at + 8])],
        )
    }

    /// The tail of a recorded `module load`, `module save` or `load jpg` line
    /// after its `prefix`: the verdict, exception text and all.
    fn verdict_after(cases: &str, prefix: &str) -> String {
        let line = cases
            .lines()
            .find(|line| line.starts_with(prefix))
            .unwrap_or_else(|| panic!("the recording has no line starting {prefix:?}"));
        line[prefix.len()..].trim().to_owned()
    }

    /// The sha of a recorded `wrote` verdict.
    fn recorded_wrote_sha(cases: &str, prefix: &str) -> String {
        let tail = verdict_after(cases, prefix);
        let rest = tail
            .strip_prefix("wrote ")
            .unwrap_or_else(|| panic!("{prefix} did not write: {tail}"));
        rest.split_whitespace()
            .next_back()
            .expect("a sha")
            .to_owned()
    }

    /// A zeroed scene channel, the shape the load sweep's scenes start from.
    fn zero_scene() -> Heightmap {
        Heightmap::from_cells(256, 256, vec![0.0; 256 * 256])
    }

    /// A flat scene channel at `value`.
    fn flat_scene(value: f32) -> Heightmap {
        Heightmap::from_cells(256, 256, vec![value; 256 * 256])
    }

    /// The saver the row dispatches to, for the routing assertions: the
    /// recorded verdict says which loader ran at the pin, and the dispatch's
    /// bytes must be the row's own class's saver's bytes.
    fn direct_save(ext: &str, map: &Heightmap) -> Result<Vec<u8>, TerrainError> {
        let row = LOADER_TABLE
            .iter()
            .find(|row| row.key == ext)
            .unwrap_or_else(|| panic!("the table has no {ext} row"));
        match row.loader {
            Loader::Raw32 => Ok(raw32::save_raw32(map)),
            Loader::Terragen => terrain_terragen::save_terrain_terragen(map),
            Loader::Llraw => Ok(llraw::save_llraw(map)),
            Loader::Jpeg => terrain_image::save_terrain_jpeg(map),
            Loader::Bmp => terrain_image::save_terrain_bmp(map),
            Loader::Png => terrain_image::save_terrain_png(map),
            Loader::Gif => terrain_image::save_terrain_gif(map),
            Loader::Tiff | Loader::SysDrawing => terrain_image::save_terrain_image(map),
        }
    }

    /// The extensions whose save bytes the pin's own savers and Ferroan's
    /// produce identically — the formats with no encoder in the picture: the
    /// float dump, the Terragen chunk walk and the LLRAW lookup-table write.
    const BYTE_COMPARABLE: [&str; 4] = [".r32", ".f32", ".ter", ".raw"];

    /// The five rows whose saves the pin wrote as one body: the shared
    /// `GenericSystemDrawing.SaveStream` encodes PNG and no descendant
    /// overrides it. Their bytes are not comparable (D263); the assertion is
    /// the routing plus the recorded identity.
    const IMAGE_GROUP: [&str; 5] = [".png", ".gif", ".tif", ".tiff", ".gsd"];

    // -----------------------------------------------------------------------
    // The recording itself.
    // -----------------------------------------------------------------------

    #[test]
    fn the_recording_is_at_the_pin() {
        let cases = cases();
        let fields = recorded(&cases, "pin ");
        assert_eq!(fields[1], PIN, "the recording was not generated at Pin10");
    }

    /// The inputs' integrity: every body file on disk is the bytes the
    /// recording names, the committed BMP is the layout its README writes out,
    /// and the two ladder maps reconstruct to the digests the recording holds.
    /// A body swapped after the commit, or a recording regenerated at another
    /// pin, reddens here and not only in the oracle's verify.
    #[test]
    fn the_bodies_are_the_bytes_the_recording_names() {
        let cases = cases();
        for (tag, file) in [
            ("r32", "body.r32"),
            ("ter", "body.ter"),
            ("raw", "body.raw"),
            ("png", "body.png"),
            ("bmp", "bmp-body.bmp"),
        ] {
            let fields = recorded(&cases, &format!("body {tag} "));
            let body = input(file);
            assert_eq!(
                fields[2].parse::<usize>().expect("a length"),
                body.len(),
                "{file} is not the length the pin's run recorded"
            );
            assert_eq!(
                fields[3],
                sha256_hex(&body),
                "{file} is not the bytes the pin's run recorded"
            );
        }
        // The BMP is the layout `fixtures/terrain-formats/README.md` writes
        // out: a 16x16 24-bit BI_RGB file, rows bottom-up, the pixel at image
        // row fy and column x gray (x + 15*fy) mod 256 in BGR order — a
        // bijection over the 256 pixels, asymmetric in x and in fy.
        let mut expected = Vec::new();
        expected.extend_from_slice(b"BM");
        expected.extend_from_slice(&(54 + 16 * 48u32).to_le_bytes());
        expected.extend_from_slice(&0u16.to_le_bytes());
        expected.extend_from_slice(&0u16.to_le_bytes());
        expected.extend_from_slice(&54u32.to_le_bytes());
        expected.extend_from_slice(&40u32.to_le_bytes());
        expected.extend_from_slice(&16i32.to_le_bytes());
        expected.extend_from_slice(&16i32.to_le_bytes());
        expected.extend_from_slice(&1u16.to_le_bytes());
        expected.extend_from_slice(&24u16.to_le_bytes());
        expected.extend_from_slice(&0u32.to_le_bytes());
        expected.extend_from_slice(&(16 * 48u32).to_le_bytes());
        expected.extend_from_slice(&2835i32.to_le_bytes());
        expected.extend_from_slice(&2835i32.to_le_bytes());
        expected.extend_from_slice(&0u32.to_le_bytes());
        expected.extend_from_slice(&0u32.to_le_bytes());
        for fy in (0..16).rev() {
            for x in 0..16 {
                let gray = (x + 15 * fy) % 256;
                expected.extend_from_slice(&[gray as u8; 3]);
            }
        }
        assert_eq!(
            input("bmp-body.bmp"),
            expected,
            "the committed BMP is not the layout the README writes out"
        );
        // The two ladder maps, rebuilt from the recorded values.
        let ladder = recorded_values(&cases, "ladder-values ");
        assert_eq!(ladder.len(), 20, "the ladder lost a value");
        let map = tiled(256, 256, &ladder);
        let fields = recorded(&cases, "map ladder ");
        assert_eq!(fields[2], map.width().to_string());
        assert_eq!(fields[3], map.height().to_string());
        assert_eq!(
            fields[4],
            channel_digest(&map),
            "the Rust ladder map is not the pin's"
        );
        let low = recorded_values(&cases, "low-ladder-values ");
        assert_eq!(low.len(), 20, "the low ladder lost a value");
        let low_map = tiled(256, 256, &low);
        assert_eq!(
            recorded(&cases, "map low ")[4],
            channel_digest(&low_map),
            "the Rust low map is not the pin's"
        );
    }

    /// The table: twelve rows in the pin's iteration order, each with the
    /// loader class, type, `FileExtension`, `SupportedHeight`, both tile-save
    /// flags and `ToString()` the recording reads back, and the three alias
    /// pairs' measured instance facts.
    #[test]
    fn the_table_is_the_pins_registration() {
        let cases = cases();
        let rows_line = recorded(&cases, "table rows ");
        let rows: usize = rows_line[2].parse().expect("a row count");
        assert_eq!(rows, LOADER_TABLE.len(), "the table lost or gained a row");
        assert_eq!(rows, 12, "the pin's table holds twelve keys");
        // The key lines are the twelve after the `rows` line; the three alias
        // lines follow them.
        let mut keys = Vec::new();
        for fields in lines_tagged(&cases, "table") {
            if fields.len() > 2 && fields[1].starts_with('.') && fields[2] == "type" {
                keys.push(fields);
            }
        }
        assert_eq!(keys.len(), rows, "the recording holds a row per key");
        for (row, fields) in LOADER_TABLE.iter().zip(&keys) {
            assert_eq!(fields[1], row.key, "the table's order moved");
            assert_eq!(fields[3], row.loader_type, "row {}'s type", row.key);
            assert_eq!(fields[5], row.file_extension, "row {}'s extension", row.key);
            assert_eq!(
                fields[7].parse::<i32>().expect("a height"),
                row.supported_height,
                "row {}'s supported height",
                row.key
            );
            assert_eq!(fields[8], "tile-save");
            assert_eq!(fields[9], if row.tile_save { "true" } else { "false" });
            assert_eq!(fields[10], "extended-tile-save");
            assert_eq!(
                fields[11],
                if row.extended_tile_save {
                    "true"
                } else {
                    "false"
                }
            );
            assert_eq!(fields[12], "tostring");
            assert_eq!(
                fields[13..].join(" "),
                row.loader_name,
                "row {}'s ToString",
                row.key
            );
            // The type name decides the dispatch variant: the self-scan's
            // fresh instances and the registration's are one class, and the
            // class is the variant.
            let expected = match row.loader_type {
                "RAW32" => Loader::Raw32,
                "Terragen" => Loader::Terragen,
                "LLRAW" => Loader::Llraw,
                "JPEG" => Loader::Jpeg,
                "BMP" => Loader::Bmp,
                "PNG" => Loader::Png,
                "GIF" => Loader::Gif,
                "TIFF" => Loader::Tiff,
                "GenericSystemDrawing" => Loader::SysDrawing,
                other => panic!("the recording names an unknown loader {other}"),
            };
            assert_eq!(row.loader, expected, "row {}'s loader", row.key);
        }
        // The three alias pairs, measured: `.f32` and `.jpeg` kept the
        // registration's instances while the self-scan replaced `.r32` and
        // `.jpg`, and `.tiff` still shares `.tif`'s — the internal classes
        // were never re-registered. The loaders are stateless, so the ported
        // rows of each pair carry one behaviour between them.
        for (alias, original, same) in [
            (".f32", ".r32", "false"),
            (".jpeg", ".jpg", "false"),
            (".tiff", ".tif", "true"),
        ] {
            let fields = recorded(
                &cases,
                &format!("table alias {alias} same-instance {original} "),
            );
            assert_eq!(fields[5], same, "the pin's {alias} instance fact");
            let held = LOADER_TABLE
                .iter()
                .find(|row| row.key == alias)
                .unwrap_or_else(|| panic!("the table has no {alias}"));
            let first = LOADER_TABLE
                .iter()
                .find(|row| row.key == original)
                .unwrap_or_else(|| panic!("the table has no {original}"));
            assert_eq!(
                held.loader, first.loader,
                "{alias} behaves as another loader"
            );
            assert_eq!(
                held.loader_type, first.loader_type,
                "{alias} is another class"
            );
            assert_eq!(
                held.supported_height, first.supported_height,
                "{alias} gates at another height"
            );
        }
    }

    // -----------------------------------------------------------------------
    // The load dispatch.
    // -----------------------------------------------------------------------

    /// A name no key matches fails the load with the pin's `TerrainException`
    /// text — an unknown extension, the same extension in upper case (the
    /// match is case-sensitive) and a name with no extension at all — and
    /// leaves the channel untouched, which the recorded channel and cells
    /// after each refusal hold.
    #[test]
    fn an_unknown_extension_fails_the_load() {
        let cases = cases();
        for (tag, name, body) in [
            (".xyz", "terrain.xyz", "body.png"),
            (".TER", "terrain.TER", "body.ter"),
            ("terrain", "terrain", "body.ter"),
        ] {
            let verdict = verdict_after(&cases, &format!("module load {tag} "));
            assert_eq!(
                verdict,
                format!(
                    "TerrainException: unable to load heightmap from file {name}: \
                     no loader available for that format"
                ),
                "the pin's refusal for {name} is not the recorded text"
            );
            let mut channel = zero_scene();
            let error = load_from_stream(name, &input(body), &mut channel)
                .expect_err("a name no key matches must fail the load");
            assert!(
                matches!(error, TerrainError::NoLoader),
                "the refusal is {error:?}, not NoLoader"
            );
            assert_eq!(
                channel_digest(&channel),
                recorded(&cases, &format!("module channel after {tag} load "))[5],
                "the refusal moved the channel the pin left still"
            );
            assert_recorded_cells(
                &channel,
                &cells_after(&recorded(
                    &cases,
                    &format!("module cells after {tag} load "),
                )),
            );
        }
    }

    /// Every registered extension loads through its row: the verdict is the
    /// recorded one, and the channel the merge leaves is the recorded channel
    /// — digest and cells — over a fresh zeroed scene. The JPEG rows answer
    /// the module's wrap of the loader's `NotImplementedException`, naming the
    /// loader the recording interpolates.
    #[test]
    fn every_registered_extension_loads_through_its_row() {
        let cases = cases();
        for row in LOADER_TABLE {
            let ext = row.key;
            let body = match row.loader {
                Loader::Raw32 => "body.r32",
                Loader::Terragen => "body.ter",
                Loader::Llraw => "body.raw",
                Loader::Jpeg | Loader::Png | Loader::Gif | Loader::Tiff | Loader::SysDrawing => {
                    "body.png"
                }
                Loader::Bmp => "bmp-body.bmp",
            };
            let verdict = verdict_after(&cases, &format!("module load {ext} "));
            let mut channel = zero_scene();
            let result = load_from_stream(&format!("terrain{ext}"), &input(body), &mut channel);
            match row.loader {
                Loader::Jpeg => {
                    assert_eq!(
                        verdict,
                        "TerrainException: unable to load heightmap: parser JPEG does not \
                         support loading",
                        "the pin's JPEG wrap is not the recorded text"
                    );
                    let error =
                        result.expect_err("the JPEG row must fail the load through the wrap");
                    assert!(
                        matches!(&error, TerrainError::ParserUnsupported(name) if name == "JPEG"),
                        "the refusal is {error:?}, not the JPEG wrap"
                    );
                }
                _ => {
                    assert_eq!(verdict, "loaded", "the pin's verdict for {ext}");
                    result.unwrap_or_else(|error| panic!("the load of {ext} failed: {error}"));
                }
            }
            assert_eq!(
                channel_digest(&channel),
                recorded(&cases, &format!("module channel after {ext} load "))[5],
                "the channel after {ext} is not the one the pin's merge left"
            );
            assert_recorded_cells(
                &channel,
                &cells_after(&recorded(
                    &cases,
                    &format!("module cells after {ext} load "),
                )),
            );
        }
    }

    /// The bodies decode to the recorded channels straight at the loaders —
    /// the routing evidence beside the module lines: a body that decoded to a
    /// different channel would move the module's digest too, and a row that
    /// routed to another loader would move both.
    #[test]
    fn the_bodies_decode_to_the_recorded_channels() {
        // The five decoders the recording names, behind one fn-pointer type so
        // the table's annotation stays inside clippy's type-complexity bound.
        type Decode = fn(&[u8]) -> Result<Heightmap, TerrainError>;
        let cases = cases();
        let decodes: &[(&str, &str, Decode)] = &[
            ("r32", "body.r32", raw32::load_raw32),
            ("ter", "body.ter", terrain_terragen::load_terrain_terragen),
            ("raw", "body.raw", llraw::load_llraw),
            ("png", "body.png", terrain_image::load_terrain_image),
            ("bmp", "bmp-body.bmp", terrain_image::load_terrain_image),
        ];
        for (tag, file, decode) in decodes {
            let fields = recorded(&cases, &format!("load {tag} channel "));
            let size: Vec<&str> = fields[3].split('x').collect();
            let map = decode(&input(file)).unwrap_or_else(|error| panic!("load {tag}: {error}"));
            assert_eq!(map.width().to_string(), size[0], "the {tag} body's width");
            assert_eq!(map.height().to_string(), size[1], "the {tag} body's height");
            assert_eq!(fields[4], channel_digest(&map), "the {tag} body's channel");
            assert_recorded_cells(&map, &cells_after(&fields));
        }
        // The JPEG loader's throw, over a body it never reads: the loader-level
        // refusal the dispatch wraps. `Oracle.Load` renders the exception raw,
        // without the `threw` the outcome lines carry.
        let verdict = verdict_after(&cases, "load jpg ");
        assert!(
            verdict.starts_with("NotImplementedException:"),
            "the pin's JPEG loader threw {verdict:?}"
        );
        assert!(matches!(
            terrain_image::load_terrain_jpeg(&input("body.png")),
            Err(TerrainError::JpegLoadUnsupported)
        ));
    }

    // -----------------------------------------------------------------------
    // The merge, through the dispatch.
    // -----------------------------------------------------------------------

    /// The zero-rotation branch: the copy at the displacement, the clip where
    /// the destination ends, the wrap that skips a 3e9 displacement entirely
    /// and the Z the cell carries. Each case is a fresh scene, the recorded
    /// parameters and the 16x16 BMP body, and the recorded channel after.
    #[test]
    fn a_merge_copies_with_displacement_and_clips() {
        let cases = cases();
        let before = recorded_merge_scene(&cases);
        let before_digest = channel_digest(&before);
        for tag in ["disp16x8", "disp250x250", "disp-neg", "disp3e9", "z10"] {
            let (displacement, radians, rotation_displacement) = merge_case(&cases, tag);
            assert_eq!(radians, 0.0, "{tag} is not a zero-rotation case");
            assert_eq!(
                rotation_displacement,
                [0.0, 0.0],
                "{tag} rotates about a centre"
            );
            assert_eq!(
                verdict_after(&cases, &format!("module load {tag} ")),
                "loaded",
                "the pin's verdict for {tag}"
            );
            let mut channel = recorded_merge_scene(&cases);
            load_from_stream_displaced(
                "terrain.bmp",
                &input("bmp-body.bmp"),
                &mut channel,
                displacement,
                radians,
                rotation_displacement,
            )
            .unwrap_or_else(|error| panic!("{tag}: {error}"));
            assert_eq!(
                channel_digest(&channel),
                recorded(&cases, &format!("module channel after {tag} load "))[5],
                "the channel after {tag} is not the one the pin's merge left"
            );
            assert_recorded_cells(
                &channel,
                &cells_after(&recorded(
                    &cases,
                    &format!("module cells after {tag} load "),
                )),
            );
            if tag == "disp3e9" {
                assert_eq!(
                    channel_digest(&channel),
                    before_digest,
                    "the wrapping displacement moved a cell"
                );
            }
        }
    }

    /// The rotation branch: the rotation about the recorded centre at the
    /// pin's own promotions — the offset terms in single precision, the
    /// products and sums in double — the smoothing window, and the final
    /// write without the Z the smoothing carried. The `rot90-z` case holds
    /// that quirk beside the `rot90` case it differs from only by the Z;
    /// `rot90-tenth` differs from `rot90` only by the centre, and holds the
    /// single-precision step a representable centre hides — with the offset
    /// terms computed in double instead, this test reddens on that case
    /// alone. `rot90-disp` is the one rotation case with a nonzero X and Y
    /// displacement, (2.5, -1.25), so the branch's composition — the
    /// truncating cast of the displacement, then the wrapping add of the
    /// rotated cell — is pinned against the pin: with the add dropped or the
    /// displacement folded inside the cast, this test reddens on that case
    /// alone, the other four carrying a zero X and Y displacement.
    #[test]
    fn a_merge_rotates_and_smooths() {
        let cases = cases();
        for tag in ["rot90", "rot45", "rot90-z", "rot90-tenth", "rot90-disp"] {
            let (displacement, radians, rotation_displacement) = merge_case(&cases, tag);
            assert_ne!(radians, 0.0, "{tag} is not a rotation case");
            assert_eq!(
                verdict_after(&cases, &format!("module load {tag} ")),
                "loaded",
                "the pin's verdict for {tag}"
            );
            let mut channel = recorded_merge_scene(&cases);
            load_from_stream_displaced(
                "terrain.bmp",
                &input("bmp-body.bmp"),
                &mut channel,
                displacement,
                radians,
                rotation_displacement,
            )
            .unwrap_or_else(|error| panic!("{tag}: {error}"));
            assert_eq!(
                channel_digest(&channel),
                recorded(&cases, &format!("module channel after {tag} load "))[5],
                "the channel after {tag} is not the one the pin's merge left"
            );
            assert_recorded_cells(
                &channel,
                &cells_after(&recorded(
                    &cases,
                    &format!("module cells after {tag} load "),
                )),
            );
        }
    }

    // -----------------------------------------------------------------------
    // The save gate.
    // -----------------------------------------------------------------------

    /// `MaxHeight()` on every recorded scene, and the scan's corners the
    /// recording's scenes cannot reach. The cast is the measured one — it
    /// saturates and a NaN casts to 0 (Q570's rule, re-measured for Q733) —
    /// and the `+ 1` wraps, which is how the recorded `3e9` scene answers
    /// `int.MinValue`: `int.MaxValue` plus one.
    #[test]
    fn max_height_is_the_pins_scan_plus_one() {
        let cases = cases();
        let recorded_max = |prefix: &str, at: usize| -> i32 {
            recorded(&cases, prefix)[at]
                .parse()
                .unwrap_or_else(|error| panic!("max-height: {error}"))
        };
        assert_eq!(
            merge_scene(&cases).max_height(),
            recorded_max("merge scene max-height ", 3)
        );
        let low = tiled(256, 256, &recorded_values(&cases, "low-ladder-values "));
        assert_eq!(
            low.max_height(),
            recorded_max("save scene low max-height ", 4)
        );
        assert_eq!(
            flat_scene(255.0).max_height(),
            recorded_max("save scene 255 max-height ", 4)
        );
        assert_eq!(
            flat_scene(4095.0).max_height(),
            recorded_max("save scene 4095 max-height ", 4)
        );
        assert_eq!(
            flat_scene(3e9).max_height(),
            recorded_max("save scene 3e9 max-height ", 4)
        );
        // The corners, against the scan's own semantics.
        assert_eq!(
            Heightmap::from_cells(0, 0, Vec::new()).max_height(),
            i32::MIN + 1,
            "an empty map keeps float.MinValue through the cast"
        );
        assert_eq!(
            Heightmap::from_cells(2, 2, vec![f32::NAN; 4]).max_height(),
            i32::MIN + 1,
            "an all-NaN map never replaces the maximum"
        );
        assert_eq!(
            flat_scene(f32::INFINITY).max_height(),
            i32::MIN,
            "an infinity wins the scan and saturates the cast; plus one wraps"
        );
        assert_eq!(
            flat_scene(f32::NEG_INFINITY).max_height(),
            i32::MIN + 1,
            "a negative infinity never wins the scan"
        );
        assert_eq!(
            flat_scene(-0.5).max_height(),
            1,
            "-0.5 truncates toward zero"
        );
        assert_eq!(
            flat_scene(255.5).max_height(),
            256,
            "255.5 truncates to 255"
        );
        assert_eq!(flat_scene(-100.0).max_height(), -99);
        // The measured cast contract itself.
        assert_eq!(float_to_i32(3e9), i32::MAX);
        assert_eq!(float_to_i32(f32::NAN), 0);
        assert_eq!(float_to_i32(f32::INFINITY), i32::MAX);
        assert_eq!(float_to_i32(f32::NEG_INFINITY), i32::MIN);
        assert_eq!(float_to_i32(f32::MIN), i32::MIN);
        assert_eq!(float_to_i32(255.5), 255);
        assert_eq!(float_to_i32(-0.5), 0);
        assert_eq!(double_to_i32(3e9), i32::MAX);
        assert_eq!(double_to_i32(f64::NAN), 0);
        assert_eq!(double_to_i32(255.5), 255);
    }

    /// The gate, from four sides: `low` (MaxHeight 252) opens both gates and
    /// every registered saver runs; `255` closes the 256 gate strictly and
    /// opens the 4096 one; `4095` closes both; `3e9` — whose `MaxHeight()` is
    /// `int.MinValue` because the saturating cast wraps through its plus one —
    /// opens every gate again and reaches the savers the tall map refuses.
    /// Each scene sweeps all twelve keys; the byte-comparable rows' saves are
    /// the pin's bytes, and the image rows' are the verdict plus the routing,
    /// their encoders not being the pin's (D263).
    #[test]
    fn the_save_gate_is_strictly_above_the_channel_maximum() {
        let cases = cases();
        let scenes: [(&str, Heightmap); 4] = [
            (
                "low",
                tiled(256, 256, &recorded_values(&cases, "low-ladder-values ")),
            ),
            ("255", flat_scene(255.0)),
            ("4095", flat_scene(4095.0)),
            ("3e9", flat_scene(3e9)),
        ];
        for (tag, map) in &scenes {
            assert_eq!(
                recorded(&cases, &format!("save scene {tag} channel "))[4],
                channel_digest(map),
                "the Rust {tag} scene is not the pin's"
            );
            for row in LOADER_TABLE {
                let ext = row.key;
                let tail = verdict_after(&cases, &format!("module save {tag} {ext} "));
                let result = save_to_stream(&format!("terrain{ext}"), map);
                if let Some(rest) = tail.strip_prefix("wrote ") {
                    let mut words = rest.split_whitespace();
                    let length: usize = words.next().expect("a length").parse().expect("a length");
                    let sha = words.next_back().expect("a sha").to_owned();
                    let bytes = result
                        .unwrap_or_else(|error| panic!("{tag} {ext}: {error}"))
                        .expect("the gate selected no loader");
                    if BYTE_COMPARABLE.contains(&ext) {
                        assert_eq!(bytes.len(), length, "{tag} {ext} wrote another length");
                        assert_eq!(
                            sha256_hex(&bytes),
                            sha,
                            "{tag} {ext} wrote bytes the pin did not"
                        );
                        assert_eq!(
                            bytes,
                            direct_save(ext, map).expect("the direct save"),
                            "{tag} {ext} dispatched elsewhere"
                        );
                    } else {
                        // The image savers: the pin's bytes are Skia's (D263),
                        // so the assertion is the routing — the dispatch's
                        // bytes are the row's own class's saver's — and that a
                        // body was written.
                        assert_eq!(
                            bytes,
                            direct_save(ext, map).expect("the direct save"),
                            "{tag} {ext} dispatched elsewhere"
                        );
                        assert!(!bytes.is_empty(), "{tag} {ext} wrote an empty body");
                    }
                } else if tail.starts_with("gate wrote nothing") {
                    assert!(
                        result
                            .unwrap_or_else(|error| panic!("{tag} {ext}: {error}"))
                            .is_none(),
                        "{tag} {ext} wrote where the pin's gate wrote nothing"
                    );
                } else if tail.starts_with("threw NullReferenceException") {
                    // TB391 and TB393: the pin's JPEG and BMP savers throw for
                    // every map, and the catch at 575 does not cover it; the
                    // gate opened, so the row ran. Ferroan's savers write
                    // bodies (D263, D267), so the dispatch answers the row's
                    // own class's saver's bytes.
                    let bytes = result
                        .unwrap_or_else(|error| panic!("{tag} {ext}: {error}"))
                        .expect("the gate selected no loader");
                    assert_eq!(
                        bytes,
                        direct_save(ext, map).expect("the direct save"),
                        "{tag} {ext} did not run its own saver"
                    );
                } else if tail.starts_with("threw OverflowException") {
                    // The 3e9 scene's Terragen save: the base does not fit the
                    // conversion, as Q732 measured and the recording's Int32
                    // message shows; the port refuses in the same place.
                    assert!(
                        matches!(result, Err(TerrainError::TerragenRange(_))),
                        "{tag} {ext}: the pin's overflow became {result:?}"
                    );
                } else {
                    panic!("{tag} {ext}: the verdict {tail:?} is not a shape this test reads");
                }
            }
        }
        // The five image rows are one operation at the pin: the recorded low
        // and 3e9 scenes' five image saves each carry one sha between them
        // (Q729, and the `.gsd` row joins the group). The identity is mirrored
        // on Ferroan's side below, through the same production dispatch the
        // pin's gate runs: the per-row `direct_save` check above is a copy of
        // `save_to_stream`'s own match, so it only proves the routing and the
        // pin's shas only prove the recording — neither sees a divergence
        // among the three savers the table reaches (`save_terrain_png`,
        // `save_terrain_gif` and `save_terrain_image`), which the pin writes as
        // one grayscale PNG body. A saver that stopped falling back to the
        // shared encoder reddens here.
        for tag in ["low", "3e9"] {
            let shas: Vec<String> = IMAGE_GROUP
                .iter()
                .map(|ext| recorded_wrote_sha(&cases, &format!("module save {tag} {ext} ")))
                .collect();
            assert!(
                shas.windows(2).all(|pair| pair[0] == pair[1]),
                "the pin's image saves are not one body on {tag}: {shas:?}"
            );
        }
        for (tag, map) in &scenes {
            // Only the two scenes whose five image saves the recording carries
            // as written; in the others the gate is closed for some rows.
            if *tag != "low" && *tag != "3e9" {
                continue;
            }
            let mut bodies: Vec<Vec<u8>> = Vec::new();
            for ext in IMAGE_GROUP {
                bodies.push(
                    save_to_stream(&format!("terrain{ext}"), map)
                        .unwrap_or_else(|error| panic!("{tag} {ext}: {error}"))
                        .expect("the gate selected no loader"),
                );
            }
            assert!(
                bodies.windows(2).all(|pair| pair[0] == pair[1]),
                "Ferroan's five image saves are not one body on {tag}"
            );
        }
    }

    /// Every recorded line belongs to a family a test above reads, at the
    /// count the recording's own structure implies: a line added without a
    /// reader, or a reader left behind by a renamed line, reddens here.
    #[test]
    fn every_recorded_line_is_read() {
        let cases = cases();
        let all: Vec<Vec<String>> = cases
            .lines()
            .map(|line| line.split_whitespace().map(str::to_owned).collect())
            .collect();
        assert_eq!(all.len(), 176, "the recording grew or shrank");
        let count = |tag: &str| {
            all.iter()
                .filter(|fields| fields.first().map(String::as_str) == Some(tag))
                .count()
        };
        assert_eq!(count("pin"), 1);
        assert_eq!(count("ladder-values"), 1);
        assert_eq!(count("low-ladder-values"), 1);
        assert_eq!(count("map"), 2, "the two ladder maps");
        assert_eq!(count("table"), 16, "rows, twelve keys, three aliases");
        assert_eq!(count("body"), 5);
        assert_eq!(count("load"), 6, "the five bodies and the JPEG throw");
        assert_eq!(
            count("module"),
            123,
            "12 loads x3, 3 unknown x3, 10 merge x3, 48 saves"
        );
        assert_eq!(count("merge"), 13, "fill, before, max-height, ten cases");
        assert_eq!(count("save"), 8, "four scenes x max-height and channel");
        for fields in &all {
            assert!(
                matches!(
                    fields[0].as_str(),
                    "pin"
                        | "ladder-values"
                        | "low-ladder-values"
                        | "map"
                        | "table"
                        | "body"
                        | "load"
                        | "module"
                        | "merge"
                        | "save"
                ),
                "an unlabelled line: {:?}",
                fields[0]
            );
        }
    }

    // -----------------------------------------------------------------------
    // Q734 (P5.77a): the file-level siblings. The recording's own sweep
    // witnesses them — `module load {ext}` is the pin's `LoadFromFile` verdict
    // and `module channel/cells after {ext} load` the channel it left — and a
    // replace from any starting point lands on the decoded body itself, so the
    // recorded digests serve both paths; the refusals' lines hold the zero
    // scene still.
    // -----------------------------------------------------------------------

    /// A scratch directory under the system temp dir, one per test so the
    /// parallel tests never share a name. The caller removes it.
    fn scratch(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ferroan-terrain-formats-{}-{test}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("scratch {dir:?}: {error}"));
        dir
    }

    /// The body file a sweep row decodes: the committed bodies the pin's own
    /// run wrote its channels from.
    fn sweep_body(loader: Loader) -> &'static str {
        match loader {
            Loader::Raw32 => "body.r32",
            Loader::Terragen => "body.ter",
            Loader::Llraw => "body.raw",
            Loader::Jpeg | Loader::Png | Loader::Gif | Loader::Tiff | Loader::SysDrawing => {
                "body.png"
            }
            Loader::Bmp => "bmp-body.bmp",
        }
    }

    /// The loader-level `load {tag} channel` line that witnesses a row's body
    /// decode: the five bodies the recording loaded straight at the loaders,
    /// by the row's loader. The JPEG arm is unreachable — the JPEG row refuses
    /// before any decode — and carries the image family's line for
    /// exhaustiveness, as [`sweep_body`] carries its body.
    fn sweep_tag(loader: Loader) -> &'static str {
        match loader {
            Loader::Raw32 => "r32",
            Loader::Terragen => "ter",
            Loader::Llraw => "raw",
            Loader::Bmp => "bmp",
            Loader::Jpeg | Loader::Png | Loader::Gif | Loader::Tiff | Loader::SysDrawing => "png",
        }
    }

    /// Every registered extension loads from disk through its row: the verdict
    /// is the pin's for the extension, the channel is the decode the pin left
    /// for the row's body, and the JPEG row refuses before its open — over a
    /// body that sits on disk and would decode if the row read it.
    ///
    /// The verdict and channel witnesses come from two recorded families that
    /// agree on every row this sweep exercises. `module load {ext}` is the
    /// harness's `LoadFromStream` verdict; `LoadFromFile` (355-400) shares the
    /// success log at 393 and the `NotImplementedException` wrap at 377-381
    /// verbatim with it, so a verdict the stream path recorded is the verdict
    /// the file path answers here. The channel witness is the loader-level
    /// `load {tag} channel` line, not the module sweep's `module channel
    /// after` line: the harness's module sweep merges onto a zeroed 256x256
    /// scene channel, and that merge moves the 16x16 BMP body's digest off the
    /// decode — the merge family is witnessed by
    /// `every_registered_extension_loads_through_its_row`, and this test
    /// witnesses what `LoadFile` answers over the same bytes the recording
    /// loaded straight at the loaders.
    #[test]
    fn a_file_load_answers_the_recorded_sweep() {
        let cases = cases();
        let dir = scratch("file-load-sweep");
        for row in LOADER_TABLE {
            let ext = row.key;
            let path = dir.join(format!("terrain{ext}"));
            std::fs::write(&path, input(sweep_body(row.loader))).expect("the body copy");
            let path = path.to_str().expect("a temp path");
            let verdict = verdict_after(&cases, &format!("module load {ext} "));
            if row.loader == Loader::Jpeg {
                assert_eq!(
                    verdict,
                    "TerrainException: unable to load heightmap: parser JPEG does not \
                     support loading",
                    "the pin's JPEG file-level wrap is not the recorded text"
                );
                let error =
                    load_from_file(path).expect_err("the JPEG row must refuse before the open");
                assert!(
                    matches!(&error, TerrainError::ParserUnsupported(name) if name == "JPEG"),
                    "the refusal is {error:?}, not the JPEG wrap"
                );
                continue;
            }
            assert_eq!(verdict, "loaded", "the pin's verdict for {ext}");
            let map = load_from_file(path).unwrap_or_else(|error| panic!("load {ext}: {error}"));
            let fields = recorded(&cases, &format!("load {} channel ", sweep_tag(row.loader)));
            let size: Vec<&str> = fields[3].split('x').collect();
            assert_eq!(map.width().to_string(), size[0], "the {ext} file's width");
            assert_eq!(map.height().to_string(), size[1], "the {ext} file's height");
            assert_eq!(
                fields[4],
                channel_digest(&map),
                "the decode from the {ext} file is not the one the pin left"
            );
            assert_recorded_cells(&map, &cells_after(&fields));
        }
        std::fs::remove_dir_all(&dir).expect("the scratch");
    }

    /// The walk matches before any open, and the open failure maps the way the
    /// pin's catches map it: a name no key matches is `NoLoader` even with the
    /// file absent — the three recorded refusals — a missing name on the
    /// `FileInfo` rows is `FileMissing`, on the image rows the loader's own
    /// `IOException` (`ImageDecode`, `SKBitmap.Decode` answering null), and a
    /// directory is the `UnauthorizedAccessException` text the catches do not
    /// take.
    #[test]
    fn the_file_walk_refuses_before_it_opens() {
        let dir = scratch("file-refusals");
        // No key matches: the three names the recording refuses, absent here
        // as the walk beats the open.
        for name in ["terrain.xyz", "terrain.TER", "terrain"] {
            let error = load_from_file(dir.join(name).to_str().expect("a path"))
                .expect_err("a name no key matches must refuse");
            assert!(
                matches!(error, TerrainError::NoLoader),
                "{name} refused with {error:?}, not NoLoader"
            );
        }
        // A missing name: the `FileInfo` rows answer the `FileNotFoundException`
        // the catch at 382-386 wraps, the image rows the loader's
        // `IOException`.
        let error = load_from_file(dir.join("missing.r32").to_str().expect("a path"))
            .expect_err("a missing file must refuse");
        assert!(
            matches!(error, TerrainError::FileMissing),
            "the missing .r32 is {error:?}, not FileMissing"
        );
        let error = load_from_file(dir.join("missing.png").to_str().expect("a path"))
            .expect_err("a missing file must refuse");
        assert!(
            matches!(error, TerrainError::ImageDecode),
            "the missing .png is {error:?}, not the image loader's IOException"
        );
        // The JPEG row refuses before the open, so the missing name changes
        // nothing.
        let error = load_from_file(dir.join("missing.jpg").to_str().expect("a path"))
            .expect_err("the JPEG row must refuse");
        assert!(
            matches!(&error, TerrainError::ParserUnsupported(name) if name == "JPEG"),
            "the missing .jpg is {error:?}, not the JPEG wrap"
        );
        // A directory: .NET answers `UnauthorizedAccessException`
        // ("Access to the path '...' is denied.", measured on net10.0), which
        // none of the three catches takes.
        let directory = dir.join("a-directory.r32");
        std::fs::create_dir_all(&directory).expect("the directory");
        let error = load_from_file(directory.to_str().expect("a path"))
            .expect_err("a directory is no heightmap");
        assert!(
            matches!(&error, TerrainError::IoText(text)
                if text == &format!("Access to the path '{}' is denied.", directory.display())),
            "the directory refusal is {error:?}"
        );
        std::fs::remove_dir_all(&dir).expect("the scratch");
    }

    /// A file past `terrain.file-bytes` is refused before a byte of it is kept,
    /// and the refusal is reported. The witness is a sparse file, because the
    /// charge reads the declared length and nothing else: it costs the test
    /// nothing the bound does not refuse, and it is the multi-gigabyte path the
    /// pin would read whole that the charge exists to stop. The image row
    /// answers the same refusal, which is the witness that the charge is on the
    /// read and not on the loader the walk selected.
    #[test]
    fn a_file_past_the_read_cap_is_refused_before_the_read() {
        let _guard = crate::parcels::limits_lock();
        let dir = scratch("file-cap");
        for name in ["huge.r32", "huge.png"] {
            let path = dir.join(name);
            let file = std::fs::File::create(&path).expect("the sparse file");
            file.set_len(MAX_HEIGHTMAP_FILE_BYTES + 1)
                .expect("the sparse length");
            drop(file);
        }
        let before = crate::parcels::limit_hits("terrain.file-bytes", "refuse");
        for name in ["huge.r32", "huge.png"] {
            let error = load_from_file(dir.join(name).to_str().expect("a path"))
                .expect_err("a file past the cap must refuse");
            assert!(
                matches!(error, TerrainError::FileTooLarge { bytes }
                    if bytes == MAX_HEIGHTMAP_FILE_BYTES + 1),
                "{name} refused with {error:?}, not FileTooLarge at the cap plus one"
            );
        }
        assert_eq!(
            crate::parcels::limit_hits("terrain.file-bytes", "refuse"),
            before + 2,
            "both refusals are reported through the limit"
        );
        std::fs::remove_dir_all(&dir).expect("the scratch");
    }
    /// map's `.r32` write is the committed `body.r32`, whose length and sha the
    /// recording holds; the low scene's write is the module's recorded `wrote`
    /// verdict. The closed gate and the unknown extension answer `Unsupported`
    /// — the pin's silent fall-through to the 425-426 line, no throw, no file.
    /// The one write failure the `catch (IOException)` at 420 does not take —
    /// the `UnauthorizedAccessException`, on the directory and the read-only
    /// file alike — leaves as .NET's own denied text; the missing parent's
    /// `DirectoryNotFoundException` rides the `Io` arm, and every other
    /// `errno` is the caught `IOException`'s.
    #[test]
    fn a_file_save_writes_the_recorded_bytes_and_maps_the_failures() {
        let cases = cases();
        let dir = scratch("file-save");
        let ladder = tiled(256, 256, &recorded_values(&cases, "ladder-values "));
        let path = dir.join("terrain.r32");
        let path = path.to_str().expect("a path");
        assert!(matches!(
            save_to_file(path, &ladder).expect("the save"),
            FileSave::Saved
        ));
        let wrote = std::fs::read(dir.join("terrain.r32")).expect("the written body");
        let fields = recorded(&cases, "body r32 ");
        assert_eq!(
            wrote.len(),
            fields[2].parse::<usize>().expect("a length"),
            "the file save wrote another length"
        );
        assert_eq!(
            sha256_hex(&wrote),
            fields[3],
            "the file save wrote bytes the pin did not"
        );
        // The low scene's `.r32`, against the module's recorded verdict.
        let low = tiled(256, 256, &recorded_values(&cases, "low-ladder-values "));
        let low_r32 = dir.join("low.r32");
        assert!(matches!(
            save_to_file(low_r32.to_str().expect("a path"), &low).expect("the save"),
            FileSave::Saved
        ));
        let tail = verdict_after(&cases, "module save low .r32 ");
        let rest = tail
            .strip_prefix("wrote ")
            .unwrap_or_else(|| panic!("low .r32 did not write: {tail}"));
        let mut words = rest.split_whitespace();
        let length: usize = words.next().expect("a length").parse().expect("a length");
        let sha = words.next_back().expect("a sha");
        let wrote = std::fs::read(&low_r32).expect("the written body");
        assert_eq!(wrote.len(), length, "the low save wrote another length");
        assert_eq!(
            sha256_hex(&wrote),
            sha,
            "the low save wrote bytes the pin did not"
        );
        // The JPEG row on the low scene: the pin's saver NREs (the recorded
        // verdict), the port writes its own body (D263) — the gate is open and
        // the file holds the row's saver's bytes.
        let low_jpg = dir.join("low.jpg");
        assert!(matches!(
            save_to_file(low_jpg.to_str().expect("a path"), &low).expect("the save"),
            FileSave::Saved
        ));
        assert_eq!(
            std::fs::read(&low_jpg).expect("the written body"),
            direct_save(".jpg", &low).expect("the direct save"),
            "the JPEG file save did not dispatch to its row's saver"
        );
        // The gate closed: the 4095 scene's MaxHeight is 4096 and the 4096
        // gate is strict. The unknown extension selects no row. Both answer
        // `Unsupported`, and neither writes a file.
        let high_r32 = dir.join("high.r32");
        assert!(matches!(
            save_to_file(high_r32.to_str().expect("a path"), &flat_scene(4095.0))
                .expect("the gate fall-through"),
            FileSave::Unsupported
        ));
        assert!(!high_r32.exists(), "the closed gate wrote a file");
        let xyz = dir.join("terrain.xyz");
        assert!(matches!(
            save_to_file(xyz.to_str().expect("a path"), &ladder).expect("the walk"),
            FileSave::Unsupported
        ));
        assert!(!xyz.exists(), "the unknown extension wrote a file");
        // The missing parent is the `DirectoryNotFoundException` ("Could not
        // find a part of the path '...'.", measured): it extends
        // `IOException`, so the catch at 420 takes it and the message rides
        // the `Io` arm — the recording's case 18 witnesses the pin answering
        // `success` true over it. The directory destination is the
        // `UnauthorizedAccessException` of the denied text, which the catch
        // does not take — the pin answers the latter on both paths.
        let missing_parent = dir.join("nodir").join("terrain.r32");
        let missing_text = format!(
            "Could not find a part of the path '{}'.",
            missing_parent.display()
        );
        assert!(matches!(
            save_to_file(missing_parent.to_str().expect("a path"), &ladder)
                .expect("the caught write answers"),
            FileSave::Io(text) if text == missing_text
        ));
        let directory = dir.join("a-directory.r32");
        std::fs::create_dir_all(&directory).expect("the directory");
        let error = save_to_file(directory.to_str().expect("a path"), &ladder)
            .expect_err("a directory destination must propagate");
        assert!(
            matches!(&error, TerrainError::IoText(text)
                if text == &format!("Access to the path '{}' is denied.", directory.display())),
            "the directory failure is {error:?}"
        );
        // A read-only destination: the same denied text. Unix-only — the mode
        // is the mechanism.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let read_only = dir.join("ro.r32");
            std::fs::write(&read_only, Vec::new()).expect("the seed");
            std::fs::set_permissions(&read_only, std::fs::Permissions::from_mode(0o444))
                .expect("the mode");
            let error = save_to_file(read_only.to_str().expect("a path"), &ladder)
                .expect_err("a read-only destination must propagate");
            assert!(
                matches!(&error, TerrainError::IoText(text)
                    if text == &format!("Access to the path '{}' is denied.", read_only.display())),
                "the read-only failure is {error:?}"
            );
        }
        std::fs::remove_dir_all(&dir).expect("the scratch");
    }

    /// The decode half the URL path uses: the body decodes to the recorded
    /// channel with no merge in sight, the JPEG row answers the stream-level
    /// wrap, and a name no key matches is `NoLoader`.
    #[test]
    fn decode_from_stream_answers_the_recorded_loads() {
        let cases = cases();
        for (tag, file, ext) in [
            ("r32", "body.r32", ".r32"),
            ("ter", "body.ter", ".ter"),
            ("raw", "body.raw", ".raw"),
            ("png", "body.png", ".png"),
            ("bmp", "bmp-body.bmp", ".bmp"),
        ] {
            let fields = recorded(&cases, &format!("load {tag} channel "));
            let size: Vec<&str> = fields[3].split('x').collect();
            let map = decode_from_stream(&format!("terrain{ext}"), &input(file))
                .unwrap_or_else(|error| panic!("decode {tag}: {error}"));
            assert_eq!(map.width().to_string(), size[0], "the {tag} body's width");
            assert_eq!(map.height().to_string(), size[1], "the {tag} body's height");
            assert_eq!(fields[4], channel_digest(&map), "the {tag} body's channel");
            assert_recorded_cells(&map, &cells_after(&fields));
        }
        let error = decode_from_stream("terrain.jpg", &input("body.png"))
            .expect_err("the JPEG row must refuse");
        assert!(
            matches!(&error, TerrainError::ParserUnsupported(name) if name == "JPEG"),
            "the refusal is {error:?}, not the JPEG wrap"
        );
        let error = decode_from_stream("terrain.xyz", &input("body.png"))
            .expect_err("a name no key matches must refuse");
        assert!(
            matches!(error, TerrainError::NoLoader),
            "the refusal is {error:?}"
        );
    }

    /// The extension list: the text the `AddRegion` builder (275-300) leaves
    /// and the `SaveToFile` failure line (425-426) interpolates, composed here
    /// from the recording's own key lines — key, `ToString()` name, supported
    /// height — so a moved row, a renamed loader or a changed height reddens
    /// this and the table test alike.
    #[test]
    fn the_extension_list_is_the_recorded_walk() {
        let cases = cases();
        let mut expected = String::new();
        let mut separator = "";
        let mut rows = 0;
        for fields in lines_tagged(&cases, "table") {
            if fields.len() <= 2 || !fields[1].starts_with('.') || fields[2] != "type" {
                continue;
            }
            let height: i32 = fields[7]
                .parse()
                .unwrap_or_else(|error| panic!("height: {error}"));
            rows += 1;
            expected.push_str(separator);
            expected.push_str(&fields[1]);
            expected.push_str(" (");
            expected.push_str(&fields[13..].join(" "));
            expected.push(')');
            if height < 257 {
                expected.push_str(" Terrain max altitude: 256");
            } else if height > 256 {
                expected.push_str(" Terrain max altitude: 4096");
            }
            separator = ", ";
        }
        assert_eq!(rows, 12, "the recording holds twelve key rows");
        assert_eq!(
            supported_file_extensions(),
            expected,
            "the extension list is not the one the pin's builder leaves"
        );
    }
}
