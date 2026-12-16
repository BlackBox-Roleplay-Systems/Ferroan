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
//   Source/OpenSim.Region.CoreModules/World/LegacyMap/MapImageModule.cs
//     (DrawObjectVolume, the prim half of CreateMapTile)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `MapImageModule.DrawObjectVolume`, 282–631: the legacy generator's prim
//! pass, the half of `CreateMapTile` at 130–132 that runs whenever the scene
//! has entities.
//!
//! The pass walks the scene's `SceneObjectGroup` parts, keeps the ones the
//! pin draws, builds each one's rotated bounding box as six projected faces,
//! sorts the parts by their Z and paints them over the terrain bitmap, lowest
//! first. The pin draws with SkiaSharp; the rasterizer here is `tiny-skia`,
//! the crate [section 5 item 1](../../../docs/plans/PHASE5-REGION-FEATURES.md)
//! names, and the comparison against the pin's pre-encode bitmap is the one
//! that item decided: flat fills channel for channel, every other non-text
//! pixel within 2 per channel. The fixture's cases keep that tolerance
//! reachable: every projected edge of a recorded prim lands on an integer
//! pixel boundary or on a horizontal or vertical fractional one, because at
//! diagonal edges the two rasterizers' coverage conventions part ways by more
//! than the tolerance allows — measured in `docs/found/Q673.md`, which also
//! records why the rotation case keeps its edges axis-aligned.
//!
//! What the pin does and this module does not carry, each because the input
//! cannot express it or the value is not observable in the bitmap:
//!
//! - `lock (objs)` (295) and the `finally` that disposes the brushes
//!   (622–626): the frame loop owns the scene here, and Rust owns the memory.
//! - The two `m_log.LogDebug` lines (287, 628) and `Environment.TickCount`
//!   (286): no observer reads them.
//! - `part == null` and `part.Shape == null` (307, 322): a [`Prim`] always
//!   carries a shape; the pin's nulls are a scene the caller did not build.
//! - The `IndexOutOfRangeException` / `ArgumentOutOfRangeException` catch
//!   around the texture read (356–363): it exists for texture entries whose
//!   face access throws on one runtime and not the other, and a scene the pin
//!   itself can read never throws there, so the input — a colour or nothing —
//!   cannot express it. A part whose access throws is drawn the default grey
//!   at the pin; [`Prim::texture_rgba`] is `None` only for the pin's
//!   `DefaultTexture == null` skip (332–333), which is a different case.
//! - The inner `catch (ArgumentException)` around `new SKColor(...)` (351):
//!   the three-argument constructor validates nothing, so the catch is dead.
//!
//! The rotation is OpenMetaverse's `Vector3.operator *(Vector3, Quaternion)`
//! (`OpenMetaverse.Types/Vector3.cs` 1557–1582 at the libopenmetaverse pin
//! `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`), reproduced with the same
//! intermediate products and the same association so the vertices are the
//! same bits: `1.0 - yy2 - zz2` is `(1.0 - yy2) - zz2` in both languages and
//! the precomputed `xy2`-style products keep the multiply-then-add order the
//! operator uses. Measured bit-identical against the shipped
//! `UtopiaSkye.OpenMetaverse` 1.2.9 assembly over 200,000 random vectors and
//! quaternions, normalised and not.
//!
//! The caller's prim list is the one input the pass bounds itself: the pin
//! walks the scene's entities as they come and caps nothing, and Ferroan
//! refuses a list past `maptile.prim-count` before the loop spends it — a
//! memory guard on caller-supplied data, not a scene policy, and
//! `docs/found/Q673.md` records the divergence.

use tiny_skia::{FillRule, IntSize, Paint, PathBuilder, Pixmap, Transform};

use crate::bitmap::Bitmap;
use crate::colour::Rgba;
use crate::map_tile::{Terrain, TileFailure};

/// One prim the legacy generator draws, at the values `DrawObjectVolume`
/// reads from a scene's `SceneObjectGroup` parts when `CreateMapTile` runs.
///
/// The fields are the ones the C# reads: [`Prim::local_id`] is
/// `part.LocalId`, the key the pin's `z_sort` dictionary uses;
/// [`Prim::position`] is `part.GetWorldPosition()`; [`Prim::rotation`] is
/// `part.GetWorldRotation()`, the normalised quaternion the part holds;
/// [`Prim::scale`] is `part.Shape.Scale`, which `part.Scale` also reads
/// (`SceneObjectPart.cs` 1248–1251); [`Prim::pcode`] is `part.Shape.PCode`;
/// and [`Prim::texture_rgba`] is `part.Shape.Textures.DefaultTexture.RGBA`,
/// or `None` when the texture entry or its default face is null, which the
/// pin skips at 330–333.
///
/// A caller builds one per part of every `SceneObjectGroup` in the scene, in
/// the scene's own order; the pass sorts by Z itself, so the order only
/// matters for parts the pin's unstable sort would leave tied, which the
/// fixture keeps distinct where the draw order is observable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prim {
    /// `part.LocalId`.
    pub local_id: u32,
    /// `part.GetWorldPosition()`, X, Y and Z.
    pub position: [f32; 3],
    /// `part.GetWorldRotation()`, X, Y, Z and W.
    pub rotation: [f32; 4],
    /// `part.Shape.Scale`, X, Y and Z.
    pub scale: [f32; 3],
    /// `part.Shape.PCode`.
    pub pcode: u8,
    /// `part.Shape.Textures.DefaultTexture.RGBA`, or `None` for the pin's
    /// null skip. The alpha is read by neither side: the pin takes R, G and B
    /// only (335–337). A channel this port refuses — NaN or outside `int32`
    /// once scaled — fails the tile as `TileFailure::TextureChannel`; the
    /// pin's own cast throws nothing there and its tile draws the wrapped
    /// dot, so the refusal is Ferroan's, reported through
    /// `maptile.texture-channel`.
    pub texture_rgba: Option<[f32; 4]>,
}

/// `PCode.Tree`, `PCode.NewTree` and `PCode.Grass` —
/// `PrimitiveBaseShape.cs` 62–65 — the three shapes the pass skips at 325,
/// "eliminates trees from this since we don't really have a good tree
/// representation".
const PCODE_TREE: u8 = 255;
const PCODE_NEW_TREE: u8 = 111;
const PCODE_GRASS: u8 = 95;

/// `new SKColor(128, 128, 128)` (307), the grey a prim keeps when its
/// texture's inverse is white.
const DEFAULT_DOT: Rgba = Rgba {
    red: 128,
    green: 128,
    blue: 128,
    alpha: 255,
};

/// The prim-list bound, `maptile.prim-count`. The pin caps nothing —
/// `DrawObjectVolume` walks the scene's entities as they come (297) — and
/// 262,144 is the member count one OAR restore can bring into a scene
/// (`oar.members` in `docs/LIMITS.md`). Every part that passes the filters
/// costs a `Drawn` of six faces by five projected points, one sort slot and
/// one set entry, so the transient at the bound stays beside the tile
/// bitmap's own 64 MiB maximum. The refusal is a memory guard on the
/// caller's list, not a scene policy; `docs/found/Q673.md` records the
/// divergence from the pin it adds.
const MAX_PRIMS: usize = 262_144;

/// One part that passed the filters: the pin's `DrawStruct` plus its sort
/// key.
struct Drawn {
    local_id: u32,
    /// `pos.Z`, the sort key (554).
    z: f32,
    /// `mapdotspot`.
    colour: Rgba,
    /// The six faces, each its five projected points.
    faces: [[[f32; 2]; 5]; 6],
}

/// `MapImageModule.DrawObjectVolume`, 282–631.
///
/// `terrain` is the heightmap the pin reads through `whichScene.Heightmap`
/// for the 256 m check and the projection, `map` is the terrain bitmap the
/// pass paints over, `prims` are the scene's `SceneObjectGroup` parts and
/// `region` is `RegionInfo.RegionSizeX` and `RegionSizeY`, the bounds
/// `PositionIsInCurrentRegion` (`Scene.cs` 3074–3085) reads. The pin reads
/// the region size from `RegionInfo` and the heightmap from the scene, and
/// the two are different numbers in a fixture whose heightmap is smaller
/// than the region it sits in, so both are carried rather than one standing
/// in for the other.
///
/// `map` must be the terrain's own bitmap: the pin builds its surface over
/// the terrain bitmap itself, so there the two are one object and cannot
/// disagree, and a map whose sides are not `terrain.width` and
/// `terrain.height` is refused with `TileFailure::Dimensions` carrying the
/// map's grid — the faces would otherwise be projected on the terrain grid
/// and clipped silently at the map's pixmap edge, a wrong tile with no
/// error.
///
/// The result is a new bitmap: the pin builds an `SKSurface` over the terrain
/// bitmap, draws it at the origin, paints the sorted faces over it and copies
/// the snapshot (593–619). The terrain pixels are treated as premultiplied,
/// as both rasterizers store them; the renderers that feed this pass write
/// every pixel opaque, so the premultiplied and straight readings agree.
///
/// An empty `prims` answers a copy of `map`: the pin never reaches
/// `DrawObjectVolume` with zero entities (130–132 gates the call), and with
/// an empty list the surface round trip changes no pixel.
pub fn draw_object_volume(
    terrain: &Terrain,
    map: &Bitmap,
    prims: &[Prim],
    region: [i32; 2],
) -> Result<Bitmap, TileFailure> {
    // The mismatch `create_map_tile` refuses, for a caller that reaches the
    // pass directly: `cells`, `width` and `height` are three public fields and
    // nothing ties them together, and the Z check reads `terrain.cells` at the
    // prim's cell, which a short buffer would index past its end instead of
    // answering an error.
    if !terrain.holds_its_grid() {
        return Err(TileFailure::Dimensions {
            width: terrain.width,
            height: terrain.height,
        });
    }
    // The two arguments that are one object at the pin: `DrawObjectVolume`
    // builds its surface over the terrain bitmap itself, so there the
    // heightmap and the map cannot disagree, and here they are two arguments
    // a direct caller can mismatch. A `map` of another size would answer a
    // tile of the map's size whose faces — projected on the terrain grid —
    // the pixmap clips silently at its edge: a wrong answer with no error.
    // Refuse the mismatch before a pixel moves, carrying the grid refused.
    if map.width() != terrain.width || map.height() != terrain.height {
        return Err(TileFailure::Dimensions {
            width: map.width(),
            height: map.height(),
        });
    }
    // 297: the pin walks the scene's entities as they come and caps nothing.
    // Ferroan bounds the caller's list before the loop spends it, and reports
    // the refusal through `maptile.prim-count`. See [`MAX_PRIMS`].
    if prims.len() > MAX_PRIMS {
        let observed = prims.len() as u64;
        ferroan_diag::refuse(
            ferroan_diag::MAPTILE_PRIM_COUNT,
            ferroan_diag::Kind::Hard,
            MAX_PRIMS as u64,
            observed,
            "maptile",
        );
        return Err(TileFailure::PrimCount {
            configured: MAX_PRIMS as u64,
            observed,
        });
    }
    let mut drawn: Vec<Drawn> = Vec::new();
    for prim in prims {
        // 310–311: "Draw if the object is at least 1 meter wide in any
        // direction". A part whose every side is 1 or less is not drawn.
        if !(prim.scale[0] > 1.0 || prim.scale[1] > 1.0 || prim.scale[2] > 1.0) {
            continue;
        }
        // 325–326: trees and grass have no good map representation.
        if prim.pcode == PCODE_TREE || prim.pcode == PCODE_NEW_TREE || prim.pcode == PCODE_GRASS {
            continue;
        }
        // 330–333: a null texture entry or default face skips the prim.
        let Some(texture) = prim.texture_rgba else {
            continue;
        };
        // 335–354: the dot is the texture's inverse, or the default grey when
        // the inverse is white. A channel this port refuses fails the tile
        // here, before the position filters; the pin's cast saturates and its
        // tile draws the wrapped dot.
        let colour = dot_colour(texture)?;
        // 365–374: the position filters, in the pin's order.
        // `PositionIsInCurrentRegion` (`Scene.cs` 3074–3085) rejects a
        // coordinate below zero or at or past `RegionInfo.RegionSizeX`/`Y`,
        // which are `uint`s widened to `float` for the comparison; a NaN
        // passes it, because both of its comparisons are false, and is caught
        // by the next check, as at the pin. Z is not checked, as the pin does
        // not check it.
        let pos = prim.position;
        if pos[0] < 0.0 || pos[0] >= region[0] as f32 || pos[1] < 0.0 || pos[1] >= region[1] as f32
        {
            continue;
        }
        if pos[0].is_nan() || pos[1].is_nan() || pos[0].is_infinite() || pos[1].is_infinite() {
            continue;
        }
        // 376–387: under 256 m above the terrain at the prim's cell. The pin's
        // `hm[(int)pos.X, (int)pos.Y]` answers 0 for a cell the heightmap does
        // not hold — `TerrainChannel` 143–149 bounds the read and answers 0
        // rather than throwing — so the pin's Z check there compares against
        // 0 + 256 and an out-of-range cell reaches the pin's edge check, which
        // refuses it: the edge check's own bound `(int)(pos.X + scale.X) <=
        // hm.Width - 1` puts `pos.X` under the width, and the same for Y, so
        // the cell is in range whenever the edge check passes. This check
        // refuses the prims the pin's edge check would refuse, one filter
        // earlier, and the two answer the same bitmap.
        let cell_x = pos[0] as i32;
        let cell_y = pos[1] as i32;
        if cell_x < 0 || cell_x >= terrain.width || cell_y < 0 || cell_y >= terrain.height {
            continue;
        }
        let index = (cell_y as usize) * (terrain.width as usize) + (cell_x as usize);
        // The pin's own shape (377–387): `isBelow256AboveTerrain` starts
        // false, the comparison sets it — NaN included, where every
        // comparison is false and it stays false — and the pin draws only on
        // true. The `continue` is that false.
        let below_256 = pos[2] < terrain.cells[index] + 256.0;
        if !below_256 {
            continue;
        }
        // 389–409: the rotated half-extents and the bounding-box numbers.
        // `lscale` is the shape's scale halved; `extent` is that rotated by
        // the part's world rotation with each component's magnitude, and the
        // four `mapdraw` bounds are the position plus or minus it, truncated.
        let lscale = [
            prim.scale[0] * 0.5,
            prim.scale[1] * 0.5,
            prim.scale[2] * 0.5,
        ];
        let extent = rotate(lscale, prim.rotation);
        let extent = [extent[0].abs(), extent[1].abs(), extent[2].abs()];
        // 406–409: the pin casts each bound `(int)` — its `scale` there being
        // the rotated half-extent, the `extent` above. C#'s cast throws
        // nothing: .NET 9 on x64 saturates a NaN bound to 0, which passes the
        // edge check below and draws the prim with a NaN extent, and an
        // infinite or huge bound to an `int32` end, where the edge check
        // skips the prim and the tile still draws. A bound this port refuses
        // fails the tile here, before the edge check: Ferroan's own bound,
        // reported through `maptile.edge-bound`, in the style of
        // `maptile.prim-count`.
        let bounds = [
            pos[0] - extent[0],
            pos[1] - extent[1],
            pos[0] + extent[0],
            pos[1] + extent[1],
        ];
        for &bound in &bounds {
            if past_the_cast(bound) {
                ferroan_diag::refuse(
                    ferroan_diag::MAPTILE_EDGE_BOUND,
                    ferroan_diag::Kind::Hard,
                    2147483648,
                    bound.to_bits() as u64,
                    "maptile",
                );
                return Err(TileFailure::EdgeBound { value: bound });
            }
        }
        let start_x = bounds[0] as i32;
        let start_y = bounds[1] as i32;
        let end_x = bounds[2] as i32;
        let end_y = bounds[3] as i32;
        // 411–424: "If object is beyond the edge of the map, don't draw it to
        // avoid errors". The bounds are the heightmap's, not the region's.
        if start_x < 0
            || start_x > terrain.width - 1
            || end_x < 0
            || end_x > terrain.width - 1
            || start_y < 0
            || start_y > terrain.height - 1
            || end_y < 0
            || end_y > terrain.height - 1
        {
            continue;
        }
        // 423–555: the eight OBB vertices, the six faces and their projected
        // points.
        let faces = project_faces(pos, lscale, prim.rotation, terrain.width);
        drawn.push(Drawn {
            local_id: prim.local_id,
            z: pos[2],
            colour,
            faces,
        });
    }

    // 588–591: `Array.Sort(sortedZHeights, sortedlocalIds)` sorts by Z
    // ascending. The pin's sort is unstable, so two parts at the same Z draw
    // in an order the pin does not promise; this sort is stable and the
    // fixture keeps the Z distinct wherever the draw order is observable.
    drawn.sort_by(|a, b| a.z.partial_cmp(&b.z).unwrap_or(std::cmp::Ordering::Equal));

    // 593–619: the surface over the terrain bitmap, the bitmap drawn at the
    // origin, then the faces in sorted order. A repeated `LocalId` is refused
    // before any pixel moves: the pin's `z_sort.Add` (557) throws
    // `ArgumentException` there, the throw leaves `DrawObjectVolume` and
    // `CreateMapTile`'s `catch (Exception)` (137–141) turns it into a null
    // tile. A real scene's parts have unique ids, so this is the caller's
    // data, not the scene's.
    let mut seen = std::collections::HashSet::with_capacity(drawn.len());
    for part in &drawn {
        if !seen.insert(part.local_id) {
            return Err(TileFailure::DuplicatePrim {
                local_id: part.local_id,
            });
        }
    }

    let mut pixmap = raster_map(map)?;

    for part in &drawn {
        for face in &part.faces {
            // 604–608: `SKPathBuilder.AddPoly(pts, true)` over the five
            // projected points, then `canvas.DrawPath` with the part's brush.
            // The fifth point repeats the first, so the closing segment is
            // zero length and tiny-skia fills an open and a closed contour
            // the same way; the four distinct points and the close are the
            // same polygon.
            let mut builder = PathBuilder::new();
            builder.move_to(face[0][0], face[0][1]);
            builder.line_to(face[1][0], face[1][1]);
            builder.line_to(face[2][0], face[2][1]);
            builder.line_to(face[3][0], face[3][1]);
            builder.line_to(face[4][0], face[4][1]);
            builder.close();
            let Some(path) = builder.finish() else {
                // An empty or degenerate contour: `finish` refuses only a
                // builder with no points, and every face here carries five.
                continue;
            };
            let mut paint = Paint::default();
            paint.set_color_rgba8(part.colour.red, part.colour.green, part.colour.blue, 255);
            // 532–537: the brush is `SKPaintStyle.Fill` with `IsAntialias =
            // true` and the part's dot colour.
            paint.anti_alias = true;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // 614–617: `surface.Snapshot()`, `SKBitmap.FromImage` and `.Copy()`. The
    // pixmap's bytes are the new bitmap's: every pixel here is opaque, so the
    // premultiplied store and the straight-alpha `Bitmap` hold the same bytes.
    let Some(result) = Bitmap::from_bytes(map.width(), map.height(), pixmap.data().to_vec()) else {
        return Err(TileFailure::Dimensions {
            width: map.width(),
            height: map.height(),
        });
    };
    Ok(result)
}

/// The map's pixels as a rasterizer store.
///
/// `IntSize::from_wh` refuses a zero side and `Pixmap::from_vec` refuses a
/// buffer whose length does not match the size. A `Bitmap`'s sides are
/// positive and at most `MAX_EDGE`, and its buffer holds exactly the
/// `width * height * 4` bytes, so neither refusal can fire; the branches
/// answer the same `Dimensions` the heightmap's own sizing answers, because a
/// size the rasterizer will not take is a size that cannot draw a tile. The
/// pin's `SKSurface.Create` answers null for an invalid `SKImageInfo` and the
/// null dereference reaches `CreateMapTile`'s catch, so a failed tile is the
/// pin's shape for it too.
fn raster_map(map: &Bitmap) -> Result<Pixmap, TileFailure> {
    let size = IntSize::from_wh(map.width() as u32, map.height() as u32).ok_or(
        TileFailure::Dimensions {
            width: map.width(),
            height: map.height(),
        },
    )?;
    Pixmap::from_vec(map.as_bytes().to_vec(), size).ok_or(TileFailure::Dimensions {
        width: map.width(),
        height: map.height(),
    })
}

/// True when this port refuses this `f32` for a cast site: NaN included —
/// every comparison against NaN is false, so the test is written as the
/// refusals directly — and either end of `int32` excluded, the bounds being
/// exact in `f32`. The pin casts at two sites: the dot colour's
/// `channel * 255` (335–354) and the four `mapdraw` bounds, `pos.X/Y ±
/// scale.X/Y` (406–409), where the pin's `scale` is `lscale * rot` made
/// absolute at 398–403 — the port's `extent`. The pin's casts throw nothing:
/// .NET 9 on x64 saturates them in both directions — `i32::MAX` above the
/// range, `i32::MIN` below it and 0 for a NaN — which is Rust's own `as
/// i32`, the measurement the crate README's `colour::Hsv` paragraph records.
/// Both sites refuse here instead of casting and drawing what the pin draws:
/// the refusal is Ferroan's own bound, reported through
/// `maptile.texture-channel` and `maptile.edge-bound`, in the style of
/// [`MAX_PRIMS`].
fn past_the_cast(value: f32) -> bool {
    value.is_nan() || value < -2147483648.0 || value >= 2147483648.0
}

/// The dot colour a texture's RGBA gives, as 335–352 computes it: each channel
/// is `255 - (int)(channel * 255)`, and when all three land on 255 — the
/// texture is black, whose inverse is white — the part keeps the default grey
/// instead. A white texture inverts to black and is drawn black, as the code
/// does beside its comment claiming the grey is for white.
///
/// The cast is the pin's own, and throws nothing: .NET 9 on x64 saturates it
/// in both directions — which is Rust's own `as i32`, the measurement the
/// crate README's `colour::Hsv` paragraph records — so the pin's channel is
/// `255` minus a saturated cast, its subtraction unchecked C# that wraps, and
/// its `(byte)` casts wrap too; a NaN channel's product saturates to 0 and
/// inverts to 255, and the pin draws the tile with that dot. This port
/// refuses a NaN channel or one whose `* 255` falls outside `int32` as
/// [`TileFailure::TextureChannel`] instead, reported through
/// `maptile.texture-channel`: Ferroan's own guard on caller-supplied texture
/// data, in the style of [`MAX_PRIMS`], and not a reproduction of a pin
/// throw. Where both sides cast, the arithmetic is the pin's: the inverse
/// uses `wrapping_sub` as C#'s unchecked subtraction does and the byte casts
/// below wrap as C#'s unchecked byte casts do, so a channel whose `* 255` is
/// inside `int32` is drawn, wrapped, exactly as the pin draws it.
fn dot_colour(texture: [f32; 4]) -> Result<Rgba, TileFailure> {
    let mut cast = [0i32; 3];
    for (index, channel) in texture.iter().take(3).enumerate() {
        let scaled = channel * 255.0;
        if past_the_cast(scaled) {
            ferroan_diag::refuse(
                ferroan_diag::MAPTILE_TEXTURE_CHANNEL,
                ferroan_diag::Kind::Hard,
                2147483648,
                scaled.to_bits() as u64,
                "maptile",
            );
            return Err(TileFailure::TextureChannel { value: *channel });
        }
        cast[index] = scaled as i32;
    }
    let colorr = 255i32.wrapping_sub(cast[0]);
    let colorg = 255i32.wrapping_sub(cast[1]);
    let colorb = 255i32.wrapping_sub(cast[2]);
    if colorr == 255 && colorg == 255 && colorb == 255 {
        Ok(DEFAULT_DOT)
    } else {
        // 345: `new SKColor((byte)colorr, (byte)colorg, (byte)colorb)`, the
        // three-argument constructor whose alpha is 255.
        Ok(Rgba {
            red: colorr as u8,
            green: colorg as u8,
            blue: colorb as u8,
            alpha: 255,
        })
    }
}

/// OpenMetaverse's `Vector3.operator *(Vector3, Quaternion)`, reproduced with
/// the operator's own intermediate products and association so the result is
/// the same bits. See the module doc for the measurement.
fn rotate(vector: [f32; 3], rotation: [f32; 4]) -> [f32; 3] {
    let (qx, qy, qz, qw) = (rotation[0], rotation[1], rotation[2], rotation[3]);
    // The operator's own products: `x2` is `2 * qx` and so on, and each
    // mixed product is one multiply of two of those.
    let two_x = qx + qx;
    let two_y = qy + qy;
    let two_z = qz + qz;
    let wx2 = qw * two_x;
    let wy2 = qw * two_y;
    let wz2 = qw * two_z;
    let xx2 = qx * two_x;
    let xy2 = qx * two_y;
    let xz2 = qx * two_z;
    let yy2 = qy * two_y;
    let yz2 = qy * two_z;
    let zz2 = qz * two_z;
    let (vx, vy, vz) = (vector[0], vector[1], vector[2]);
    [
        vx * (1.0 - yy2 - zz2) + vy * (xy2 - wz2) + vz * (xz2 + wy2),
        vx * (xy2 + wz2) + vy * (1.0 - xx2 - zz2) + vz * (yz2 - wx2),
        vx * (xz2 - wy2) + vy * (yz2 + wx2) + vz * (1.0 - xx2 - yy2),
    ]
}

/// The eight OBB vertices and the six faces' projected points, as 423–555
/// builds them.
///
/// The vertex table is the pin's: each vertex is `pos + (lscale with one or
/// more components negated) * rot`, the eight sign patterns in the pin's
/// order (431–516). The six faces are the pin's `FaceA` to `FaceD`
/// assignments read off those eight lines (438–524), and each drawn polygon
/// is `A, B, D, C` and back to `A` — `working[0]` to `working[4]` at 545–549
/// are FaceA, FaceB, FaceD, FaceC and FaceA again, which is what `AddPoly(...,
/// true)` closes.
fn project_faces(
    pos: [f32; 3],
    lscale: [f32; 3],
    rotation: [f32; 4],
    width: i32,
) -> [[[f32; 2]; 5]; 6] {
    /// The eight sign patterns, in the pin's vertex order: v0 is
    /// `(+x, -y, +z)` and v7 `(-x, -y, -z)`, the negations applied to
    /// `lscale` before the rotation, as 431–516 do.
    const SIGNS: [[f32; 3]; 8] = [
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, 1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [-1.0, -1.0, -1.0],
    ];
    /// The six faces as `(A, B, C, D)` vertex indexes, from the pin's
    /// `FaceA`/`FaceB`/`FaceC`/`FaceD` assignments at 438–524.
    const FACES: [[usize; 4]; 6] = [
        [0, 1, 2, 3],
        [1, 4, 3, 5],
        [4, 6, 5, 7],
        [6, 0, 7, 2],
        [0, 6, 1, 4],
        [3, 5, 2, 7],
    ];

    let mut vertexes = [[0.0f32; 3]; 8];
    for (index, sign) in SIGNS.iter().enumerate() {
        // `tScale` is `lscale` with the sign applied, then rotated, then
        // added to `pos`. Multiplying by `-1.0` flips the sign bit and nothing
        // else, so it is the pin's `-lscale.Y` to the bit.
        let t_scale = [
            lscale[0] * sign[0],
            lscale[1] * sign[1],
            lscale[2] * sign[2],
        ];
        let scale = rotate(t_scale, rotation);
        vertexes[index] = [pos[0] + scale[0], pos[1] + scale[1], pos[2] + scale[2]];
    }

    let mut faces = [[[0.0f32; 2]; 5]; 6];
    for (face, &[a, b, c, d]) in FACES.iter().enumerate() {
        faces[face] = [
            project(vertexes[a], width),
            project(vertexes[b], width),
            project(vertexes[d], width),
            project(vertexes[c], width),
            project(vertexes[a], width),
        ];
    }
    faces
}

/// `MapImageModule.project`, 633–646: X is the point's X and Y is
/// `(hm.Width - 1) - point.Y` — the width, not the height, for the flip, as
/// the pin reads it. For a square map the two are the same number; the pin
/// uses the width either way and so does this.
fn project(point: [f32; 3], width: i32) -> [f32; 2] {
    [point[0], (width - 1) as f32 - point[1]]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prim at the given position with a white texture, a 2 m cube and an
    /// identity rotation.
    fn prim(local_id: u32, position: [f32; 3]) -> Prim {
        Prim {
            local_id,
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [2.0, 2.0, 2.0],
            pcode: 3,
            texture_rgba: Some([1.0, 1.0, 1.0, 1.0]),
        }
    }

    fn terrain(cells: &[f32], width: i32, height: i32) -> Terrain<'_> {
        Terrain {
            cells: std::borrow::Cow::Borrowed(cells),
            width,
            height,
            water_height: 0.0,
            start_heights: [0.0; 4],
            height_ranges: [0.0; 4],
            terrain_textures: [uuid::Uuid::nil(); 4],
        }
    }

    /// The counter `ferroan_diag::metrics()` carries for one limit id, or 0 when
    /// no row carries it. `refuse` keys the counter by `(id, action)` and these
    /// ids have only the refuse action, so the first row is the one.
    ///
    /// `limit_hits` reads a counter `ferroan_diag` carries for the whole process,
    /// and cargo runs one binary's tests on parallel threads, so an exact delta
    /// is sound only where no other test raises the id between the two reads.
    /// Each of the two ids the refusal tests below raise is raised by exactly
    /// that one test, so each delta is exact without the serialising guard
    /// `textured.rs` carries for the id two of its tests raise.
    fn limit_hits(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\"");
        for line in ferroan_diag::metrics().lines() {
            if let Some(rest) = line.strip_prefix(&prefix) {
                let (_, count) = rest.split_once("} ").expect("a metrics row");
                return count.parse().expect("a metrics count");
            }
        }
        0
    }

    #[test]
    fn the_rotation_is_open_metavises_operator_to_the_bit() {
        // `fixtures/maptile/rotprobe.txt` records the shipped
        // UtopiaSkye.OpenMetaverse 1.2.9 operator's own answers: the sweep in
        // `tools/maptile-oracle` compares the operator with the transcription
        // this module reproduces over 200,000 fixed-seed draws, half of them
        // normalized quaternions, and fails the run on any bit mismatch; the
        // 64 samples below are what the operator answered for every 3125th
        // draw. `cargo xtask maptile generate` re-runs the sweep and rewrites
        // the file, so these are values read off the assembly, not ones
        // `rotate` computed for itself.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/maptile/rotprobe.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut samples = 0;
        let mut normalized = 0;
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("sample ") else {
                continue;
            };
            let fields: Vec<&str> = rest.split(' ').collect();
            assert_eq!(fields.len(), 12, "sample line: {line}");
            assert_eq!(fields[0], samples.to_string(), "sample numbering: {line}");
            let flag = fields[1];
            assert!(flag == "n" || flag == "r", "sample flag: {line}");
            if flag == "n" {
                normalized += 1;
            }
            let number = |index: usize| -> f32 {
                fields[index]
                    .parse()
                    .unwrap_or_else(|error| panic!("{}: {error}", fields[index]))
            };
            let vector = [number(2), number(3), number(4)];
            let rotation = [number(5), number(6), number(7), number(8)];
            let expected = [number(9), number(10), number(11)];
            let got = rotate(vector, rotation);
            for channel in 0..3 {
                assert_eq!(
                    got[channel].to_bits(),
                    expected[channel].to_bits(),
                    "channel {channel} of ({vector:?}) * ({rotation:?})"
                );
            }
            samples += 1;
        }
        assert_eq!(samples, 64, "the recording carries 64 samples");
        assert_eq!(
            normalized, 32,
            "half the samples are normalized quaternions"
        );
    }

    #[test]
    fn the_dot_colour_inverts_the_texture_and_keeps_the_grey_for_black() {
        // White inverts to black and is drawn black (335–352 beside its
        // comment), black inverts to white and keeps the default grey, and a
        // mid tone inverts channel by channel: 0.5 * 255 truncates to 127 and
        // 255 - 127 is 128, 0.25 * 255 to 63 and 255 - 63 is 192, 0.75 * 255
        // to 191 and 255 - 191 is 64.
        assert_eq!(
            dot_colour([1.0, 1.0, 1.0, 1.0]).unwrap(),
            Rgba::rgb(0, 0, 0)
        );
        assert_eq!(dot_colour([0.0, 0.0, 0.0, 1.0]).unwrap(), DEFAULT_DOT);
        assert_eq!(
            dot_colour([0.5, 0.25, 0.75, 1.0]).unwrap(),
            Rgba::rgb(128, 192, 64)
        );
        // The byte round trip the pin's texture entry performs quantises to
        // 1/255 steps; 0.49803925 is 127/255 and inverts to 128.
        assert_eq!(
            dot_colour([0.49803925, 0.24705884, 0.7490196, 1.0]).unwrap(),
            Rgba::rgb(128, 192, 64)
        );
    }

    #[test]
    fn a_channel_past_the_cast_range_fails_the_tile() {
        // The pin's `(int)` cast throws nothing: .NET 9 on x64 saturates a
        // NaN product to 0 and an out-of-range one to an `int32` end, as
        // Rust's own cast does, and the pin draws the tile with the wrapped
        // dot. This port refuses instead — Ferroan's own guard on
        // caller-supplied texture data — and each refusal leaves a readout,
        // which the delta at the end pins.
        let before = limit_hits(ferroan_diag::MAPTILE_TEXTURE_CHANNEL);
        for value in [f32::NEG_INFINITY, f32::INFINITY, -1e10, 1e10] {
            for position in 0..3 {
                let mut texture = [0.0f32, 0.0, 0.0, 1.0];
                texture[position] = value;
                assert_eq!(
                    dot_colour(texture).err(),
                    Some(TileFailure::TextureChannel { value }),
                    "channel {position} at {value}"
                );
            }
        }
        // NaN never equals itself, so the NaN case is matched, not compared.
        let mut texture = [0.0f32, 0.0, 0.0, 1.0];
        texture[1] = f32::NAN;
        match dot_colour(texture) {
            Err(TileFailure::TextureChannel { value }) => assert!(value.is_nan()),
            other => panic!("the NaN channel answered {other:?}"),
        }
        // The bounds are the `int32` range, which the pin's cast and this
        // port's share, but where they bite is set by the f32 product's
        // rounding, not by the decimal: 8421505 * 255 is 2147483775
        // exactly, and that rounds to +2^31, one past the castable range, so
        // the positive side refuses at 8421505. The same product negated
        // rounds to exactly -2^31, which C# casts, so the negative side is in
        // at -8421505 and refuses only at -8421506, whose product rounds to
        // -2147483904.
        assert!(dot_colour([-8421504.0, 0.0, 0.0, 1.0]).is_ok());
        assert!(dot_colour([8421504.0, 0.0, 0.0, 1.0]).is_ok());
        assert!(dot_colour([-8421505.0, 0.0, 0.0, 1.0]).is_ok());
        assert!(dot_colour([8421505.0, 0.0, 0.0, 1.0]).is_err());
        assert!(dot_colour([-8421506.0, 0.0, 0.0, 1.0]).is_err());
        // Fifteen refusals: twelve from the loop, the NaN match and the two
        // boundary ones.
        assert_eq!(
            limit_hits(ferroan_diag::MAPTILE_TEXTURE_CHANNEL) - before,
            15,
            "a limit hit has to leave a readout"
        );
    }

    #[test]
    fn an_edge_bound_past_the_cast_range_fails_the_tile() {
        // The pin casts the four mapdraw bounds, pos.X/Y ± scale.X/Y
        // (406–409) — its `scale` there is the rotated half-extent this port
        // calls `extent` — and C#'s (int) throws nothing: .NET 9 on x64
        // saturates a NaN bound to 0, which passes the pin's edge check and
        // draws the prim with a NaN extent, and an infinite or huge bound to
        // an `int32` end, where the edge check skips the prim. This port
        // refuses the tile at the cast's own site instead — Ferroan's own
        // bound — and each refusal leaves a readout, which the delta at the
        // end pins. The gate draws on any side over the metre (310–312),
        // which is how a NaN scale reaches the extent at all: one side over
        // it passes the gate, as it passes the pin's.
        let before = limit_hits(ferroan_diag::MAPTILE_EDGE_BOUND);
        let cells = vec![20.0f32; 256];
        let land = terrain(&cells, 16, 16);
        let map = Bitmap::new(16, 16).unwrap();
        // A NaN scale's extent is NaN in every component, and the first bound
        // is pos.X minus it. NaN never equals itself, so the value is matched,
        // not compared.
        let mut nan_scale = prim(1, [8.0, 8.0, 25.0]);
        nan_scale.scale = [f32::NAN, 2.0, 2.0];
        match draw_object_volume(&land, &map, &[nan_scale], [16, 16]) {
            Err(TileFailure::EdgeBound { value }) => assert!(value.is_nan()),
            other => panic!("the NaN scale answered {other:?}"),
        }
        // With the identity rotation the infinite scale's first bound is
        // pos.X minus the infinite extent, which is negative infinity.
        let mut inf_scale = prim(2, [8.0, 8.0, 25.0]);
        inf_scale.scale = [f32::INFINITY, 2.0, 2.0];
        assert_eq!(
            draw_object_volume(&land, &map, &[inf_scale], [16, 16]).err(),
            Some(TileFailure::EdgeBound {
                value: f32::NEG_INFINITY
            })
        );
        // A NaN rotation reaches the same casts through the extent: every
        // product of a NaN component is NaN.
        let mut nan_rotation = prim(3, [8.0, 8.0, 25.0]);
        nan_rotation.rotation = [f32::NAN, 0.0, 0.0, 1.0];
        match draw_object_volume(&land, &map, &[nan_rotation], [16, 16]) {
            Err(TileFailure::EdgeBound { value }) => assert!(value.is_nan()),
            other => panic!("the NaN rotation answered {other:?}"),
        }
        // A huge finite scale pushes the bounds past int32: the pin's cast
        // throws there too, and the bound's own value says which.
        let mut huge = prim(4, [8.0, 8.0, 25.0]);
        huge.scale = [1e30, 1e30, 1e30];
        match draw_object_volume(&land, &map, &[huge], [16, 16]) {
            Err(TileFailure::EdgeBound { value }) => assert!(value < -2147483648.0),
            other => panic!("the huge scale answered {other:?}"),
        }
        // The ordinary cube is under every bound and draws.
        assert!(draw_object_volume(&land, &map, &[prim(5, [8.0, 8.0, 25.0])], [16, 16]).is_ok());
        // Four refusals: the NaN scale, the infinite scale, the NaN rotation
        // and the huge finite scale.
        assert_eq!(
            limit_hits(ferroan_diag::MAPTILE_EDGE_BOUND) - before,
            4,
            "a limit hit has to leave a readout"
        );
    }

    #[test]
    fn the_filters_skip_what_the_pin_skips() {
        // A 16x16 map of 20 m cells, water nowhere in the way.
        let cells = vec![20.0f32; 256];
        let land = terrain(&cells, 16, 16);
        let map = Bitmap::new(16, 16).unwrap();
        let region = [16, 16];

        // The scale gate: a part whose every side is 1 or less is not drawn.
        let small = Prim {
            scale: [1.0, 1.0, 1.0],
            ..prim(1, [8.0, 8.0, 25.0])
        };
        let drawn = draw_object_volume(&land, &map, &[small], region).unwrap();
        assert!(drawn.as_bytes().iter().all(|byte| *byte == 0));

        // The pcode filter: Tree, NewTree and Grass.
        for pcode in [PCODE_TREE, PCODE_NEW_TREE, PCODE_GRASS] {
            let tree = Prim {
                pcode,
                ..prim(2, [8.0, 8.0, 25.0])
            };
            let drawn = draw_object_volume(&land, &map, &[tree], region).unwrap();
            assert!(drawn.as_bytes().iter().all(|byte| *byte == 0));
        }

        // The null texture skip.
        let bare = Prim {
            texture_rgba: None,
            ..prim(3, [8.0, 8.0, 25.0])
        };
        let drawn = draw_object_volume(&land, &map, &[bare], region).unwrap();
        assert!(drawn.as_bytes().iter().all(|byte| *byte == 0));

        // The position filters: outside the region, and non-finite.
        for position in [
            [-1.0, 8.0, 25.0],
            [16.0, 8.0, 25.0],
            [8.0, -1.0, 25.0],
            [8.0, 16.0, 25.0],
            [f32::NAN, 8.0, 25.0],
            [f32::INFINITY, 8.0, 25.0],
        ] {
            let outside = prim(4, position);
            let drawn = draw_object_volume(&land, &map, &[outside], region).unwrap();
            assert!(
                drawn.as_bytes().iter().all(|byte| *byte == 0),
                "position {position:?} drew"
            );
        }

        // The 256 m check: a part above terrain + 256 is not drawn. The cell
        // at (8, 8) is 20, so Z = 276 is past it and Z = 275 is not.
        let high = prim(5, [8.0, 8.0, 276.0]);
        let drawn = draw_object_volume(&land, &map, &[high], region).unwrap();
        assert!(drawn.as_bytes().iter().all(|byte| *byte == 0));
        let low = prim(6, [8.0, 8.0, 275.0]);
        let drawn = draw_object_volume(&land, &map, &[low], region).unwrap();
        assert!(!drawn.as_bytes().iter().all(|byte| *byte == 0));

        // The edge check: a part whose bounding box leaves the map. At X = 0
        // with a 1 m half-extent the bounding box starts at -1, which the
        // truncating cast keeps negative; at X = 0.5 the same box starts at
        // -0.5, which truncates to 0 and is drawn, as the pin's does.
        let edge = prim(7, [0.0, 8.0, 25.0]);
        let drawn = draw_object_volume(&land, &map, &[edge], region).unwrap();
        assert!(drawn.as_bytes().iter().all(|byte| *byte == 0));
        let near_edge = prim(8, [0.5, 8.0, 25.0]);
        let drawn = draw_object_volume(&land, &map, &[near_edge], region).unwrap();
        assert!(!drawn.as_bytes().iter().all(|byte| *byte == 0));
    }

    #[test]
    fn a_duplicate_local_id_fails_the_tile() {
        let cells = vec![20.0f32; 256];
        let land = terrain(&cells, 16, 16);
        let map = Bitmap::new(16, 16).unwrap();
        let first = prim(9, [8.0, 8.0, 25.0]);
        let second = prim(9, [4.0, 4.0, 25.0]);
        assert_eq!(
            draw_object_volume(&land, &map, &[first, second], [16, 16]).err(),
            Some(TileFailure::DuplicatePrim { local_id: 9 })
        );
    }

    #[test]
    fn a_short_cells_buffer_fails_the_tile() {
        // `cells`, `width` and `height` are three public fields and nothing
        // ties them together; a direct caller with a short buffer must get the
        // failure the drawing entry points answer, not the Z check's cell read
        // indexing past the end of `cells`.
        let short = vec![20.0f32; 100];
        let land = terrain(&short, 16, 16);
        let map = Bitmap::new(16, 16).unwrap();
        assert_eq!(
            draw_object_volume(&land, &map, &[prim(1, [8.0, 8.0, 25.0])], [16, 16]).err(),
            Some(TileFailure::Dimensions {
                width: 16,
                height: 16
            })
        );
    }

    #[test]
    fn a_map_of_another_grid_fails_the_tile() {
        // The pin builds its surface over the terrain bitmap itself, so the
        // two arguments cannot disagree there; a direct caller with a map of
        // another size must get the refusal, not a tile whose faces —
        // projected on the terrain grid — the map's pixmap clips silently.
        // Both arms of the guard answer: the wider map fails on width alone
        // and the taller one on height alone.
        let cells = vec![20.0f32; 256];
        let land = terrain(&cells, 16, 16);
        let wide = Bitmap::new(32, 16).unwrap();
        assert_eq!(
            draw_object_volume(&land, &wide, &[prim(1, [8.0, 8.0, 25.0])], [16, 16]).err(),
            Some(TileFailure::Dimensions {
                width: 32,
                height: 16
            })
        );
        let tall = Bitmap::new(16, 32).unwrap();
        assert_eq!(
            draw_object_volume(&land, &tall, &[prim(1, [8.0, 8.0, 25.0])], [16, 16]).err(),
            Some(TileFailure::Dimensions {
                width: 16,
                height: 32
            })
        );
    }

    #[test]
    fn a_prim_list_past_the_bound_fails_the_tile() {
        let cells = vec![20.0f32; 256];
        let land = terrain(&cells, 16, 16);
        let map = Bitmap::new(16, 16).unwrap();
        // The prims sit outside the region so the bound is what the refusal
        // answers, not the filters: at the bound the list is walked and every
        // part is filtered, and one past it the tile fails before the loop.
        let at_bound: Vec<Prim> = (0..MAX_PRIMS as u32)
            .map(|id| prim(id, [100.0, 100.0, 25.0]))
            .collect();
        assert!(draw_object_volume(&land, &map, &at_bound, [16, 16]).is_ok());
        let over_bound: Vec<Prim> = (0..=MAX_PRIMS as u32)
            .map(|id| prim(id, [100.0, 100.0, 25.0]))
            .collect();
        assert_eq!(
            draw_object_volume(&land, &map, &over_bound, [16, 16]).err(),
            Some(TileFailure::PrimCount {
                configured: MAX_PRIMS as u64,
                observed: (MAX_PRIMS + 1) as u64
            })
        );
    }

    #[test]
    fn a_prim_paints_its_silhouette_over_the_terrain() {
        // A 2 m cube at (8, 8, 25) over a 16x16 map of 20 m cells, identity
        // rotation, white texture: the dot is black, the box's silhouette is
        // the square its rotated half-extents give, and the Y flip puts it
        // above the centre line.
        let cells = vec![20.0f32; 256];
        let land = terrain(&cells, 16, 16);
        let mut map = Bitmap::new(16, 16).unwrap();
        for y in 0..16 {
            for x in 0..16 {
                map.set_pixel(x, y, Rgba::rgb(20, 100, 20));
            }
        }
        let drawn =
            draw_object_volume(&land, &map, &[prim(1, [8.0, 8.0, 25.0])], [16, 16]).unwrap();
        // The half-extent is 1 m, so the box spans X 7..9 and Y 7..9 in world
        // terms; the projection flips Y about width - 1 = 15, so the silhouette
        // lands at rows 6..8 and columns 7..9. The centre pixel is fully
        // covered and black; the edge pixels are antialiased blends.
        assert_eq!(drawn.get_pixel(8, 7), Some(Rgba::rgb(0, 0, 0)));
        // A pixel outside the silhouette keeps the terrain.
        assert_eq!(drawn.get_pixel(0, 0), Some(Rgba::rgb(20, 100, 20)));
        // Every pixel is opaque.
        assert!(drawn.as_bytes().chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn the_region_refuses_prims_the_map_holds() {
        // `PositionIsInCurrentRegion` (`Scene.cs` 3074–3085) compares against
        // the region's own sizes, and both entry points take the region as a
        // caller argument, so a direct caller can hand the pass a region that
        // is not the heightmap's. Every other test passes a region equal to
        // the map's size, and the fixtures' regions are the pin's 256 metres,
        // larger than every recorded map, so only a region smaller than the
        // map tells the argument from the heightmap's bounds. The four
        // refusals need different shapes: X 12 sits inside the 16x16 map but
        // at or past the [8, 8] region's bound; X 8 is the bound itself, which
        // the pin's `>=` refuses and a strict `>` would draw; and the
        // straddling boxes at X −0.1 and Y −0.1 truncate to column and row 0
        // with the box narrow enough on that axis that its bounds still cast
        // into the map, so only the lower bound refuses each — a scale-2 box
        // at −0.1 is refused by the edge check one filter later, and the
        // suite's own (8, −1) by the cell check, and either would prove
        // nothing about the bound it seems to cover. All four answer the
        // terrain-only bitmap, and the controls show the map-size reading
        // draws the prim at 12 and still refuses the straddling box.
        let cells = vec![20.0f32; 256];
        let land = terrain(&cells, 16, 16);
        let mut map = Bitmap::new(16, 16).unwrap();
        for y in 0..16 {
            for x in 0..16 {
                map.set_pixel(x, y, Rgba::rgb(20, 100, 20));
            }
        }
        // Inside the map, outside the region.
        let beyond =
            draw_object_volume(&land, &map, &[prim(1, [12.0, 12.0, 25.0])], [8, 8]).unwrap();
        assert_eq!(beyond.as_bytes(), map.as_bytes());
        // At the bound: the region's own size, refused as the pin refuses it.
        let at_bound =
            draw_object_volume(&land, &map, &[prim(2, [8.0, 8.0, 25.0])], [8, 8]).unwrap();
        assert_eq!(at_bound.as_bytes(), map.as_bytes());
        // Below the lower bounds, each box's bounds on its own axis still
        // casting into the map: −0.1 ± 0.75 is −0.85 to 0.65, which truncate
        // to column 0 on the X box and to row 0 on the Y box.
        let straddling_x = |id: u32| {
            let mut part = prim(id, [-0.1, 4.0, 25.0]);
            part.scale = [1.5, 2.0, 2.0];
            part
        };
        let straddling_y = |id: u32| {
            let mut part = prim(id, [4.0, -0.1, 25.0]);
            part.scale = [2.0, 1.5, 2.0];
            part
        };
        let negative = draw_object_volume(&land, &map, &[straddling_x(3)], [8, 8]).unwrap();
        assert_eq!(negative.as_bytes(), map.as_bytes());
        let negative_y = draw_object_volume(&land, &map, &[straddling_y(4)], [8, 8]).unwrap();
        assert_eq!(negative_y.as_bytes(), map.as_bytes());
        // The controls: the same prims under the map's own size. X 12 is
        // inside, and its dot's centre pixel is (12, 3) — the flip about
        // width − 1 = 15 puts the world centre row 12 at row 3 — while
        // X −0.1 is still below zero and still refused.
        let under =
            draw_object_volume(&land, &map, &[prim(5, [12.0, 12.0, 25.0])], [16, 16]).unwrap();
        assert_eq!(under.get_pixel(12, 3), Some(Rgba::rgb(0, 0, 0)));
        let negative_big = draw_object_volume(&land, &map, &[straddling_x(6)], [16, 16]).unwrap();
        assert_eq!(negative_big.as_bytes(), map.as_bytes());
    }
}
