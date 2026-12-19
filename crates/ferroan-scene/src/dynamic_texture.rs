/*
 * Copyright (c) Contributors, http://opensimulator.org/
 * See CONTRIBUTORS.TXT for a full list of copyright holders.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *     * Redistributions of source code must retain the above copyright
 *       notice, this list of conditions and the following disclaimer.
 *     * Redistributions in binary form must reproduce the above copyright
 *       notice, this list of conditions and the following disclaimer in the
 *       documentation and/or other materials provided with the distribution.
 *     * Neither the name of the OpenSimulator Project nor the
 *       names of its contributors may be used to endorse or promote products
 *       derived from this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
 * EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
 * DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from
//   Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs
//     (`ALL_SIDES`, `DISP_EXPIRE` and `DISP_TEMP` at 44-47, the `Updaters`
//      dictionary at 70, `ReturnData` 106-142, `AddDynamicTextureURL`
//      178-208, `AddDynamicTextureData` 224-307, `DynamicTextureUpdater`
//      386-406, `UpdatePart` 414-459 and `DataReceived` 468-549)
//   Source/OpenSim.Region.CoreModules/Scripting/VectorRender/VectorRenderModule.cs
//     (`GetContentType` 109-112, `ConvertData` 132-135, `AsyncConvertUrl`
//      140-143 and `AsyncConvertData` 145-156, `Draw` 290-489)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (`UpdateTextureEntry` 5390-5413)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! What a dynamic texture request answers with (P5.60, Q604): the pin's
//! `DynamicTextureModule` request state, the bounded local asset store the
//! pin's `iac.Cache` fills, and the face write `DynamicTextureUpdater.
//! UpdatePart` makes to a stored part.
//!
//! The pin's module is an `ISharedRegionModule` holding three dictionaries:
//! the scenes it serves (`RegisteredScenes`, 65), the render plugins
//! registered by content type (`RenderPlugins`, 67-68 and 93-99) and the
//! in-flight requests (`Updaters`, 70). Ferroan's region is one scene per
//! frame and its render plugin answers one content type, so the first
//! dictionary is structural and the second is the content-type match in
//! [`crate::frame`]'s request handler; only the third is state this module
//! carries, bounded by [`MAX_DYNAMIC_UPDATERS`].
//!
//! The seams this row leaves, and the rows that fill them:
//!
//! * The blend arms and the front-alpha adjustment (489-514), and the
//!   `DISP_EXPIRE` expiry of the replaced temporary asset (538-546), are
//!   Q606's, whose row cites 489-545. [`DynamicTextureRequest::blend`] and
//!   [`DynamicTextureRequest::alpha`] are carried and stored as the pin
//!   stores them; with blend off and the alpha at 255 the front bytes are
//!   copied as they stand (517-521), which is every value a Q604 caller can
//!   pass.
//! * The reuse cache (243-244, 259-276 and 301-304, with the `ReturnData`
//!   store at 125-132) is Q607's, which also reads the `[Textures]` config
//!   flags. The shipped default is reuse off
//!   (`RegionServerDefaults.ini`), and with reuse off every call takes the
//!   279-294 path this module runs.
//! * The URL request's fetch is Q605's `LoadImageURLModule`
//!   (`crates/ferroan-modules/src/url_image.rs`): the pin answers the updater's
//!   `newTextureID` (205), still the zero the field started with, because the
//!   vector plugin's `AsyncConvertUrl` (VectorRenderModule.cs 140-143) does
//!   nothing and never assigns it. A vector URL request leaves its updater
//!   registered, as the pin's does; an image URL request's updater leaves the
//!   dictionary when its fetch answers, because `ReturnData` removes it at
//!   133-139 whatever the fetch produced.
//! * The draw list itself is a later row: `GDIDraw` (VectorRenderModule.cs
//!   558-933) consumes it, and Ferroan's draw API stops at the parameter
//!   walk, the cleared bitmap and the encode. The codestream a "vector"
//!   request answers with therefore carries the clear alone.
//!
//! `DataReceived`'s null-part arm (477-484) dereferences `part.ParentGroup`
//! and throws — TB228. The vector path resolves the part before the updater
//! registers, so nothing reaches that arm from it. The URL path does reach it:
//! Q605's `LoadImageURLModule` registers its fetch after the updater
//! (`DynamicTextureModule.cs` 204) and calls `ReturnData` on every arm
//! including the failures (298-301), so a prim deleted while the image is in
//! flight arrives with its part gone. Ferroan sends nothing there and logs an
//! operator diagnostic instead of throwing, as the 27 November 2026 decision
//! records; the pin's throw is unreachable from the vector path, so no viewer
//! depended on it before Q605 made the URL path live.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use ferroan_diag::{DYNAMIC_LOCAL_ASSETS, IMAGE_URL_BYTES, Kind, drop_bound, refuse};
use ferroan_modules::draw::{Bitmap, DrawParams, ParamError, URL_BYTES, encode};
use ferroan_services::Asset;
use ferroan_types::{MAX_FACES, TextureEntry, TextureFaceSet};
use uuid::Uuid;

/// `DynamicTextureModule.ALL_SIDES` (44): the face value that writes every
/// side.
pub const ALL_SIDES: i32 = -1;

/// `DynamicTextureModule.DISP_EXPIRE` (46): expire the replaced temporary
/// asset. The expiry itself is Q606's (538-546).
pub const DISP_EXPIRE: i32 = 1;

/// `DynamicTextureModule.DISP_TEMP` (47): mark the asset temporary.
pub const DISP_TEMP: i32 = 2;

/// The face value `UpdatePart` answers the zero for without touching the
/// part (418-419).
pub const NO_FACE: i32 = -9999;

/// `VectorRenderModule.GetContentType` (109-112): the content type the
/// "vector" render plugin answers.
pub const CONTENT_TYPE_VECTOR: &str = "vector";

/// The `Url` the data path's updater carries (256) — the literal the asset
/// description names.
pub(crate) const LOCAL_IMAGE: &str = "Local image";

/// `GetBytes(9)` (SceneObjectPart.cs 5409): the stored entry keeps the
/// faces below this index.
const STORED_MAX_FACES: usize = 9;

/// `GetDirtyFlags(32, true)` (SceneObjectPart.cs 5392): the dirty window
/// `UpdateTextureEntry` reads. `TextureEntry.MAX_FACES` is 45, so a face at
/// 32 or above can take the new id, is never read for dirty and is never
/// stored: the pin's face update silently does nothing there, and this port
/// reads the same window.
const DIRTY_WINDOW: usize = 32;

/// `Asset.Description`'s cut (529-530): 128 UTF-16 code units.
const DESCRIPTION_UNITS: usize = 128;

/// The bound of `Util.RandomClass.Next(1, 10000)` (525), the random suffix
/// of the asset name.
const NAME_RANDOM_LIMIT: i32 = 10000;

/// The local dynamic-texture assets one region keeps. `FlotsamAssetCache`
/// caps nothing — its file cache is the store — and Ferroan bounds its
/// in-memory store the way `bakes.local-assets` bounds the bake uploads,
/// evicting the oldest.
pub const MAX_DYNAMIC_ASSETS: usize = 64;

/// The in-flight updaters one region keeps registered. The pin's dictionary
/// grows without bound — a URL request leaves its updater behind when no
/// fetch completes — and Ferroan bounds it and evicts the oldest, which
/// nothing can observe: the only reader is `ReturnData`, keyed by the fresh
/// id.
pub const MAX_DYNAMIC_UPDATERS: usize = 64;

/// The route the readouts carry.
pub(crate) const ROUTE: &str = "region.dynamic-texture";

/// What one request carries: the draw list or the image URL, and the face,
/// flags and alpha the os* bodies of P4.S16 pass. The full forms the
/// manager overloads default to (171-176, 217-222) are blend false, disp
/// `DISP_TEMP | DISP_EXPIRE`, alpha 255 and face [`ALL_SIDES`].
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicTextureRequest {
    /// `primID` (165-180): the part the face belongs to.
    pub prim: Uuid,
    /// `contentType` (166): the render plugin's content type.
    pub content_type: String,
    /// `data` or `url` (166, 211).
    pub body: DynamicTextureBody,
    /// `extraParams` (166): the parameter string the walk reads.
    pub extra_params: String,
    /// `SetBlending` (172): stored as the pin stores it; the blend arm is
    /// Q606's.
    pub blend: bool,
    /// `AlphaValue` (172): stored; the front-alpha arm is Q606's.
    pub alpha: u8,
    /// `disp` (180): the display flags.
    pub disp: i32,
    /// `face` (180): [`ALL_SIDES`], [`NO_FACE`] or a face index.
    pub face: i32,
}

/// The request's body (166, 211).
#[derive(Debug, Clone, PartialEq)]
pub enum DynamicTextureBody {
    /// The draw list. `GDIDraw` is a later row, so nothing consumes or
    /// retains it here: the module answers from the cleared bitmap alone,
    /// and the draw-list bound (P5.60a) belongs to the row that consumes
    /// it. The pin retains it on the updater (250) for the reuse key, which
    /// is Q607's.
    Data,
    /// The image URL. The vector plugin never fetches it (140-143); the
    /// fetch is Q605's. The byte bound is `modules.image-url-bytes`, the
    /// one the other script-supplied URLs in this repository carry: a URL
    /// past it is refused under that id and answers the zero the pin
    /// answers, without registering.
    Url(String),
}

/// What one request answers (178-208, 224-307).
#[derive(Debug, Clone, PartialEq)]
pub enum DynamicTextureAnswer {
    /// The id the pin's call returned. [`Uuid::nil`] for every zero the pin
    /// answers: an unregistered content type (207, 227-228), a missing part
    /// (238-239), the empty-data chat arm (483), and the URL request whose
    /// fetch has not completed (204-205).
    Id {
        asset: Uuid,
        /// The `SimChat` (479-481) the empty-data arm writes beside the
        /// zero. Delivery is the region's seam (Q524); the frame cannot
        /// chat.
        chat: Option<DynamicTextureChat>,
    },
    /// The vector render refused before any asset existed: the parameter
    /// walk's refusal, or a canvas the clamped size will not allocate. The
    /// caller turns this into the script error the pin's throw produces —
    /// the `altdatadelim:` walk throws `IndexOutOfRangeException`, which
    /// leaves `Draw` and reaches the caller (VectorRenderModule.cs
    /// 394-400).
    Refused(RenderRefusal),
}

/// Why [`DynamicTextureAnswer::Refused`] answered.
#[derive(Debug, Clone, PartialEq)]
pub enum RenderRefusal {
    /// The parameter walk (VectorRenderModule.cs 294-429) refused the
    /// string: [`ParamError::TooLong`] past `modules.draw-params-bytes`, or
    /// [`ParamError::EmptyAltDataDelim`] where the pin throws.
    Params(ParamError),
    /// `new SKBitmap(width, height, ...)` (441) refused the size.
    /// Unreachable: the walk clamps both edges to 1..=2048 and the product
    /// cannot overflow. The arm exists so a refusal answers instead of
    /// faking an encode failure.
    NoCanvas,
}

/// The `SimChat` (479-481) the empty-data arm writes: the message naming
/// the updater's URL, the root's position, the part's name and the part's
/// id as the source.
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicTextureChat {
    pub text: String,
    pub position: [f32; 3],
    pub name: String,
    pub source: Uuid,
}

/// What the render produced (VectorRenderModule.cs 430-487): the encoded
/// codestream — empty when the encode failed, as the pin's caught failure
/// leaves `imageJ2000` (457, 469-476) — and the size the bitmap carries.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedTexture {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// `DynamicTextureUpdater` (386-406): one registered request. The pin's
/// `SimUUID` (396) is structural — the frame is one scene — and its
/// `BodyData` (391) feeds only the reuse key, which is Q607's; neither is
/// carried. `newTextureID` (401) is written by `ReturnData` just before the
/// updater leaves the dictionary (133-139) and nothing reads a removed
/// updater, so the id rides back from the call instead.
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicTextureUpdater {
    /// `PrimID` (395).
    pub prim: Uuid,
    /// `ContentType` (392).
    pub content_type: String,
    /// `Url` (400): the request's URL, or the literal 256 stores on the
    /// data path.
    pub url: String,
    /// `Params` (394): the parameter string, bounded by the walk's own
    /// limit before it is retained.
    pub params: String,
    /// `UpdaterID` (397): `UUID.Random()` (189, 251).
    pub updater_id: Uuid,
    /// `BlendWithOldTexture` (390).
    pub blend: bool,
    /// `FrontAlpha` (393).
    pub front_alpha: u8,
    /// `Face` (398).
    pub face: i32,
    /// `Disp` (399).
    pub disp: i32,
}

/// The local dynamic-texture assets one region keeps: the store behind the
/// pin's `iac.Cache(asset)` (534). `FlotsamAssetCache` is a file cache by
/// default, with memory caching off and weak references, and it never sends
/// a local asset to the service; Ferroan's region is one process, so the
/// store is in memory and bounded the way `bakes.local-assets` bounds the
/// bake uploads, evicting the oldest. The region binds it to the
/// `GetTexture` cap, so a viewer reads the asset from here ahead of the
/// remote client, as the pin's cache answers before the asset service.
#[derive(Debug, Default)]
pub struct DynamicTextureAssets {
    kept: Mutex<VecDeque<Asset>>,
}

impl DynamicTextureAssets {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// `iac.Cache(asset)` (534): keep the asset, evicting the oldest when
    /// the store is full.
    pub fn cache(&self, asset: Asset) {
        let mut kept = lock(&self.kept);
        if kept.len() >= MAX_DYNAMIC_ASSETS {
            kept.pop_front();
            drop_bound(
                DYNAMIC_LOCAL_ASSETS,
                Kind::Hard,
                MAX_DYNAMIC_ASSETS as u64,
                (MAX_DYNAMIC_ASSETS as u64).saturating_add(1),
                ROUTE,
            );
        }
        kept.push_back(asset);
    }

    /// `IAssetCache.Get`: the kept asset, or `None`. A clone — the viewer's
    /// fetch sends its own copy.
    pub fn get(&self, id: Uuid) -> Option<Asset> {
        lock(&self.kept)
            .iter()
            .find(|asset| asset.id == id)
            .cloned()
    }

    /// `iac.Expire(id)` (544): drop the asset, answering whether it was
    /// held. The pin's expiry path is Q606's; nothing in Q604 removes an
    /// asset.
    pub fn expire(&self, id: Uuid) -> bool {
        let mut kept = lock(&self.kept);
        let before = kept.len();
        kept.retain(|asset| asset.id != id);
        kept.len() != before
    }

    /// How many assets the store keeps.
    pub fn len(&self) -> usize {
        lock(&self.kept).len()
    }

    /// Whether the store keeps nothing.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn lock<T>(kept: &Mutex<T>) -> MutexGuard<'_, T> {
    kept.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The "vector" render (VectorRenderModule.cs `Draw` 430-487, reached from
/// `ConvertData` 132-135): the parameter walk's bitmap, cleared, and
/// encoded. The encode failure the pin catches (467-476) leaves the
/// codestream empty, which the manager's `DataReceived` answers with the
/// error chat and the zero; this returns the empty codestream, and the log
/// line stands in for the pin's `LogError`.
///
/// `GDIDraw` (558-933) is a later row, so the codestream carries the clear
/// alone.
pub fn render_vector(params: &DrawParams) -> Result<RenderedTexture, RenderRefusal> {
    // 441-452: the bitmap at the clamped size, cleared with the background
    // under the walk's alpha.
    let Some(mut bitmap) = Bitmap::new(params.width, params.height) else {
        return Err(RenderRefusal::NoCanvas);
    };
    bitmap.clear(params.clear_color());
    // 457 and 469-476: the JPEG 2000 encode (469) over the empty
    // codestream's default (457), its failure caught and logged
    // (471-476).
    match encode(bitmap.data(), params.width, params.height) {
        Ok(data) => Ok(RenderedTexture {
            data,
            width: params.width,
            height: params.height,
        }),
        Err(error) => {
            log::error!("[VECTORRENDERMODULE]: Image Encoding Failed. Exception {error}");
            Ok(RenderedTexture {
                data: Vec::new(),
                width: params.width,
                height: params.height,
            })
        }
    }
}

/// The asset `DataReceived` builds for the rendered data (524-532): a fresh
/// random id, the name `"DynamicImage"` under a random 1..9999 suffix, the
/// `Texture` type, the part's owner as creator, the description the URL
/// makes cut to 128 UTF-16 code units, local, and temporary when the
/// display flags say so.
pub fn build_asset(owner: Uuid, url: &str, data: Vec<u8>, disp: i32) -> Asset {
    Asset {
        // 525: `UUID.Random()`.
        id: Uuid::new_v4(),
        // 525: "DynamicImage" + `Util.RandomClass.Next(1, 10000)`.
        name: format!("DynamicImage{}", rand::random_range(1..NAME_RANDOM_LIMIT)),
        description: description(url),
        // 525: `(sbyte)AssetType.Texture`.
        type_code: 0,
        // 531: dynamic images are not saved in the assets server.
        local: true,
        // 532.
        temporary: disp & DISP_TEMP != 0,
        // 526: `part.OwnerID.ToString()`.
        creator_id: owner.to_string(),
        flags: 0,
        data,
        upload_attempts: 0,
    }
}

/// `string.Format("URL image : {0}", Url)` cut to 128 UTF-16 code units
/// (528-530). The pin's `Substring(0, 128)` splits a surrogate pair that
/// straddles the cut and carries the lone high surrogate; a Rust `String`
/// cannot hold one, so this cut stops at the character boundary below the
/// pair — 127 units where the pin would carry 128 with a split pair. The
/// divergence reaches a stored description only when an astral character
/// lands exactly on unit 127; docs/found/Q604.md records it.
fn description(url: &str) -> String {
    let text = format!("URL image : {url}");
    let mut units = 0usize;
    let mut end = text.len();
    for (index, ch) in text.char_indices() {
        let width = ch.len_utf16();
        if units + width > DESCRIPTION_UNITS {
            end = index;
            break;
        }
        units += width;
    }
    text[..end].to_owned()
}

/// What the face write left behind: the old texture id `UpdatePart`
/// returns (414-458) — the id Q606's expiry path reads — and whether the
/// pin's dirty gate let the stored entry change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartTextureUpdate {
    /// `oldID` (427, 432, 445): the default face's effective texture id
    /// before the write, or the written face's own. [`Uuid::nil`] for the
    /// [`NO_FACE`] arm, which answers before either is read.
    pub old_id: Uuid,
    /// Whether `UpdateTextureEntry` (SceneObjectPart.cs 5390-5413) found
    /// the dirty gate open: the stored entry changed, the group is marked
    /// changed and the `Textures` update is scheduled.
    pub changed: bool,
}

/// `DynamicTextureUpdater.UpdatePart` (414-459) against a stored part: the
/// face write, and the stored entry the pin's `UpdateTextureEntry` saves
/// when its dirty gate opened.
///
/// The pin mutates a throwaway `TextureEntry` over the stored bytes
/// (`PrimitiveBaseShape.Textures` decodes fresh on every read, and its
/// failure arm answers `new TextureEntry(UUID.Zero)`) and saves
/// `GetBytes(9)` back only when the dirty gate opened. The dirty window is
/// 32 faces (`GetDirtyFlags(32, true)`, 5392), though `MAX_FACES` is 45, so
/// a face at 32 or above takes the id in memory, is never stored and never
/// reads dirty — the pin's face update silently does nothing there, and
/// `changed` follows the same window.
pub fn update_part(
    part: &mut crate::objects::ObjectPart,
    texture_id: Uuid,
    face: i32,
) -> PartTextureUpdate {
    // 418-419: "no face" leaves the part alone.
    if face == NO_FACE {
        return PartTextureUpdate {
            old_id: Uuid::nil(),
            changed: false,
        };
    }
    // 424: the stored entry, decoded as `Shape.Textures` does.
    let mut tex = crate::prim_appearance::parsed_entry(&part.shape.texture);
    // 427: oldID starts at the default face's texture id.
    let default_id = tex
        .default_view()
        .map(|face| face.texture_id)
        .unwrap_or(Uuid::nil());
    let mut old_id = default_id;
    let before = effective_window(&tex);
    let set = TextureFaceSet {
        texture_id: Some(texture_id),
        ..TextureFaceSet::default()
    };
    if face == ALL_SIDES {
        // 430-438: the default face, then every face that exists.
        tex.apply_default(&set);
        for index in 0..MAX_FACES {
            if tex.has_face(index) {
                let _ = tex.apply_face(index, &set);
            }
        }
    } else if (0..MAX_FACES as i32).contains(&face) {
        // 444-447: CreateFace, the face's own effective id, the setter.
        let index = face as usize;
        old_id = tex
            .face_view(index)
            .map(|view| view.texture_id)
            .unwrap_or(default_id);
        let _ = tex.apply_face(index, &set);
    } else {
        // CreateFace's throw for an index past MAX_FACES (444) — and a
        // negative face, which the pin's `(uint)Face` cast turns into an
        // index past it — lands in the catch (449-452): the default face
        // takes the id.
        tex.apply_default(&set);
    }
    // 5392-5395: the dirty gate. The only setter the path runs is the
    // texture-id one, so the gate opens exactly when an effective id inside
    // the window changed.
    let changed = effective_window(&tex) != before;
    if changed {
        // 5409: the stored entry, faces below STORED_MAX_FACES.
        part.shape.texture = tex.to_bytes_max(STORED_MAX_FACES);
    }
    PartTextureUpdate { old_id, changed }
}

/// The default face and the [`DIRTY_WINDOW`] faces below it: each face's
/// effective texture id, the read-through values `GetDirtyFlags`'s window
/// collects the dirty bits of. A face outside the window cannot open the
/// gate.
fn effective_window(tex: &TextureEntry) -> Vec<Uuid> {
    let default_id = tex
        .default_view()
        .map(|face| face.texture_id)
        .unwrap_or(Uuid::nil());
    let mut window = vec![default_id];
    window.extend((0..DIRTY_WINDOW).map(|index| {
        tex.face_view(index)
            .map(|view| view.texture_id)
            .unwrap_or(default_id)
    }));
    window
}

/// Refuse a URL past [`URL_BYTES`], the bound the `Image` command's own
/// fetch carries under `modules.image-url-bytes`: the one id the
/// script-supplied URLs in this repository share. Returns whether the URL
/// is within the bound.
pub(crate) fn url_within_bound(url: &str) -> bool {
    if url.len() > URL_BYTES {
        refuse(
            IMAGE_URL_BYTES,
            Kind::Hard,
            URL_BYTES as u64,
            url.len() as u64,
            ROUTE,
        );
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_modules::draw::parse;

    fn hits(id: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    fn part_with(default: Uuid, faces: &[(usize, Uuid)]) -> crate::objects::ObjectPart {
        let mut part = crate::xml::blank_part();
        let mut tex = TextureEntry::new(default);
        for (index, id) in faces {
            let set = TextureFaceSet {
                texture_id: Some(*id),
                ..TextureFaceSet::default()
            };
            let _ = tex.apply_face(*index, &set);
        }
        part.shape.texture = tex.to_bytes();
        part
    }

    fn effective(part: &crate::objects::ObjectPart, index: usize) -> Option<Uuid> {
        let tex = crate::prim_appearance::parsed_entry(&part.shape.texture);
        tex.face_view(index).map(|view| view.texture_id)
    }

    fn default_effective(part: &crate::objects::ObjectPart) -> Uuid {
        let tex = crate::prim_appearance::parsed_entry(&part.shape.texture);
        tex.default_view()
            .map(|view| view.texture_id)
            .unwrap_or(Uuid::nil())
    }

    fn asset(id: Uuid) -> Asset {
        Asset {
            id,
            name: "DynamicImage1".to_owned(),
            description: String::new(),
            type_code: 0,
            local: true,
            temporary: true,
            creator_id: Uuid::nil().to_string(),
            flags: 0,
            data: vec![1, 2, 3],
            upload_attempts: 0,
        }
    }

    #[test]
    fn all_sides_writes_the_default_and_every_present_face() {
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let other = Uuid::from_u128(3);
        // Faces seeded with their own ids, so the wire carries them before
        // the write and the write has something to move.
        let mut part = part_with(old, &[(0, other), (3, other), (40, other)]);
        let update = update_part(&mut part, new, ALL_SIDES);
        assert_eq!(update.old_id, old);
        assert!(update.changed);
        assert_eq!(default_effective(&part), new);
        // Every present face took the new id in memory, and a face holding
        // the default's own id is indistinguishable on the wire: the
        // encoder skips a value equal to the default's, so the stored
        // entry carries the default alone and the decoded entry lists no
        // faces. The pin's recording of this case is exactly that — an
        // empty face list over the token default (430-438 writes the
        // faces; the entry encoding drops what the default already
        // carries). Face 40 is past `GetBytes(9)` as well.
        let tex = crate::prim_appearance::parsed_entry(&part.shape.texture);
        assert!(!tex.has_face(0), "face 0 rides the default on the wire");
        assert!(!tex.has_face(3), "face 3 rides the default on the wire");
        assert!(!tex.has_face(40), "face 40 is past the stored window");
    }

    #[test]
    fn a_single_face_writes_that_face_and_returns_its_own_old_id() {
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let other = Uuid::from_u128(3);
        let mut part = part_with(old, &[(1, other), (2, old)]);
        let update = update_part(&mut part, new, 2);
        assert_eq!(update.old_id, old, "face 2 read through to the default");
        assert!(update.changed);
        assert_eq!(effective(&part, 2), Some(new));
        assert_eq!(effective(&part, 1), Some(other), "face 1 untouched");
        assert_eq!(default_effective(&part), old, "the default untouched");
    }

    #[test]
    fn a_face_without_its_own_bit_returns_the_default_as_old_id() {
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let mut part = part_with(old, &[]);
        let update = update_part(&mut part, new, 5);
        assert_eq!(update.old_id, old);
        assert!(update.changed);
        assert_eq!(effective(&part, 5), Some(new));
    }

    #[test]
    fn no_face_leaves_the_part_alone_and_answers_nil_and_unchanged() {
        let old = Uuid::from_u128(1);
        let mut part = part_with(old, &[(0, old)]);
        let before = part.shape.texture.clone();
        let update = update_part(&mut part, Uuid::from_u128(2), NO_FACE);
        assert_eq!(
            update,
            PartTextureUpdate {
                old_id: Uuid::nil(),
                changed: false,
            }
        );
        assert_eq!(part.shape.texture, before);
    }

    #[test]
    fn a_face_past_max_faces_falls_to_the_default_face() {
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let mut part = part_with(old, &[]);
        let update = update_part(&mut part, new, MAX_FACES as i32);
        assert_eq!(update.old_id, old);
        assert!(update.changed);
        assert_eq!(default_effective(&part), new);
        assert_eq!(effective(&part, MAX_FACES), None);
    }

    #[test]
    fn a_negative_face_falls_to_the_default_face_like_the_cast_throws() {
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let mut part = part_with(old, &[]);
        let update = update_part(&mut part, new, -2);
        assert_eq!(update.old_id, old);
        assert!(update.changed);
        assert_eq!(default_effective(&part), new);
    }

    #[test]
    fn the_same_id_changes_nothing_and_saves_nothing() {
        let old = Uuid::from_u128(1);
        let mut part = part_with(old, &[(0, old)]);
        let before = part.shape.texture.clone();
        let update = update_part(&mut part, old, ALL_SIDES);
        assert!(!update.changed, "the dirty gate stays closed");
        assert_eq!(part.shape.texture, before, "the stored bytes stand");
    }

    #[test]
    fn a_face_outside_the_dirty_window_leaves_the_stored_entry_alone() {
        // The pin's quirk: face 40 takes the id in memory, but
        // `GetDirtyFlags(32, true)` never reads it, so the gate stays
        // closed and `GetBytes(9)` would not have stored it anyway.
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let mut part = part_with(old, &[(40, old)]);
        let before = part.shape.texture.clone();
        let update = update_part(&mut part, new, 40);
        assert!(!update.changed);
        assert_eq!(part.shape.texture, before);
        assert_eq!(update.old_id, old);
    }

    #[test]
    fn a_single_face_past_the_dirty_window_leaves_the_stored_entry_alone() {
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let mut part = part_with(old, &[]);
        let before = part.shape.texture.clone();
        let update = update_part(&mut part, new, 33);
        assert!(!update.changed, "face 33 is outside the 32-face window");
        assert_eq!(part.shape.texture, before);
    }

    #[test]
    fn a_face_between_nine_and_the_window_opens_the_gate_and_is_not_stored() {
        // `GetBytes(9)` stores faces 0..8 only while the dirty window
        // reaches 32 (SceneObjectPart.cs 5392, 5409): a write to face 10
        // opens the pin's gate — `changed` is true and the update is
        // offered — but the stored entry keeps the bytes it had, and the
        // face reads through to the default afterwards. This is the test
        // that pins the stored window at 9 on its own; the face-33 and
        // face-40 tests pin the dirty window at 32.
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let mut part = part_with(old, &[]);
        let before = part.shape.texture.clone();
        let update = update_part(&mut part, new, 10);
        assert!(update.changed, "face 10 is inside the 32-face window");
        assert_eq!(update.old_id, old, "the face read through to the default");
        assert_eq!(
            part.shape.texture, before,
            "GetBytes(9) never stores face 10"
        );
        assert_eq!(
            effective(&part, 10),
            None,
            "the face is gone from the stored entry"
        );
        assert_eq!(
            default_effective(&part),
            old,
            "a single-face write leaves the default"
        );
    }

    #[test]
    fn a_face_at_eight_survives_get_bytes_nine() {
        // Faces 0..8 survive `GetBytes(9)`; the write to face 8 stays.
        let old = Uuid::from_u128(1);
        let new = Uuid::from_u128(2);
        let mut part = part_with(old, &[(8, old)]);
        let update = update_part(&mut part, new, 8);
        assert!(update.changed);
        assert_eq!(effective(&part, 8), Some(new));
    }

    #[test]
    fn the_description_is_cut_to_128_utf16_units_at_a_character_boundary() {
        let short = description("Local image");
        assert_eq!(short, "URL image : Local image");
        let long = description(&"u".repeat(200));
        // The literal, not the constant: a bound test derived from its own
        // constant cannot kill the constant.
        assert_eq!(
            long.encode_utf16().count(),
            128,
            "the pin's cut is 128 units (529)"
        );
        assert!(long.is_char_boundary(long.len()));
        // The prefix is 12 units, so a pair at 115 characters straddles
        // the cut: the pin's `Substring(0, 128)` splits the pair and keeps
        // the high surrogate alone; this cut stops at the character
        // boundary below the pair, 127 units.
        let astral = description(&format!("{}😀", "a".repeat(115)));
        assert_eq!(astral.encode_utf16().count(), 127, "the pair straddles");
        assert!(astral.is_char_boundary(astral.len()));
        // A pair entirely past the cut leaves the ASCII cut at 128 units.
        let past = description(&format!("{}😀", "a".repeat(120)));
        assert_eq!(past.encode_utf16().count(), 128);
        // A pair inside the cut survives whole.
        let inside = description(&format!("{}😀", "a".repeat(100)));
        assert_eq!(inside.encode_utf16().count(), 114);
        assert!(inside.ends_with('😀'));
    }

    #[test]
    fn the_asset_carries_the_pin_s_fields() {
        let owner = Uuid::from_u128(7);
        let data = vec![9, 8, 7];
        let asset = build_asset(owner, "Local image", data.clone(), DISP_TEMP | DISP_EXPIRE);
        assert!(asset.name.starts_with("DynamicImage"));
        let suffix: i32 = asset.name["DynamicImage".len()..].parse().unwrap();
        // The literal, not the constant: a bound test derived from its own
        // constant cannot kill the constant. The pin's range is
        // `Util.RandomClass.Next(1, 10000)` (DynamicTextureModule.cs 525),
        // and `dynamic_texture_replay.rs` asserts the same literal.
        const PIN_NAME_LIMIT: i32 = 10000;
        assert_eq!(
            NAME_RANDOM_LIMIT, PIN_NAME_LIMIT,
            "the name bound is the pin's"
        );
        assert!((1..PIN_NAME_LIMIT).contains(&suffix));
        assert_eq!(asset.type_code, 0);
        assert!(asset.local);
        assert!(asset.temporary);
        assert_eq!(asset.creator_id, owner.to_string());
        assert_eq!(asset.description, "URL image : Local image");
        assert_eq!(asset.data, data);
        let plain = build_asset(owner, "Local image", Vec::new(), 0);
        assert!(!plain.temporary);
    }

    #[test]
    fn the_store_keeps_assets_and_evicts_the_oldest_at_the_bound() {
        // The bound as a literal, and the constant against it: the test
        // pins the documented number, so loosening the constant reddens
        // this test instead of scaling the loop and the assertions with
        // it. `region.dynamic-assets` in docs/LIMITS.md names the same 64.
        const BOUND: usize = 64;
        assert_eq!(
            MAX_DYNAMIC_ASSETS, BOUND,
            "the store's bound is the documented one"
        );
        let store = DynamicTextureAssets::new();
        assert!(store.is_empty());
        let first = Uuid::from_u128(100);
        store.cache(asset(first));
        assert_eq!(store.get(first).map(|held| held.id), Some(first));
        assert_eq!(store.len(), 1);
        let before = hits(DYNAMIC_LOCAL_ASSETS, "drop");
        for index in 0..BOUND {
            store.cache(asset(Uuid::from_u128(1000 + index as u128)));
        }
        assert_eq!(store.len(), BOUND);
        assert!(store.get(first).is_none(), "the oldest asset is evicted");
        assert_eq!(hits(DYNAMIC_LOCAL_ASSETS, "drop"), before + 1);
        assert!(!store.expire(first));
        let last = Uuid::from_u128(1000 + (BOUND - 1) as u128);
        assert!(store.expire(last));
        assert!(!store.expire(last));
        assert_eq!(store.len(), BOUND - 1);
    }

    #[test]
    fn the_vector_render_encodes_the_cleared_bitmap() {
        let params = parse("").unwrap();
        let rendered = render_vector(&params).unwrap();
        assert_eq!(rendered.width, params.width);
        assert_eq!(rendered.height, params.height);
        assert!(!rendered.data.is_empty(), "the codestream is not empty");
        // The pin's JPEG 2000 signature, the four bytes the recording
        // carries for every data case (`data_head_hex` ff 4f ff 51): the
        // start-of-codestream marker and the start-of-header marker every
        // raw codestream opens with. Ferroan's encoder writes the same
        // codestream family the oracle records; the replay compares these
        // against the recording, and this test pins the family here.
        assert_eq!(
            rendered.data.get(..4),
            Some([0xffu8, 0x4f, 0xff, 0x51].as_slice()),
            "the codestream does not start at the raw markers"
        );
    }

    #[test]
    fn a_canvas_the_size_will_not_allocate_is_a_refusal() {
        // Unreachable through the walk — both edges clamp to 1..=2048 — so
        // the test builds the size by hand to draw the arm out.
        let params = DrawParams {
            width: 0,
            ..parse("").unwrap()
        };
        assert_eq!(render_vector(&params), Err(RenderRefusal::NoCanvas));
    }

    #[test]
    fn a_url_past_the_bound_is_refused_under_its_own_id() {
        // The delta reads a process-global counter, and the other over-bound
        // URL raiser in this binary is the replay's refused walk
        // (`frame/tests/dynamic_texture_replay.rs`,
        // `a_refused_walk_registers_nothing_and_the_url_bound_answers_zero`),
        // which sends the same 9000-byte URL through the same bound. Both
        // take the crate's counter lock, so neither lands inside the other's
        // window; without it cargo's parallel threads let the delta read
        // `before + 2` under load. `ferroan-modules`'s own `from_url` raises
        // the same id but lives in another crate's test binary, so it cannot
        // reach this window.
        let _limits = crate::parcels::limits_lock();
        let before = hits(IMAGE_URL_BYTES, "refuse");
        assert!(url_within_bound("http://example.test/ok"));
        assert!(!url_within_bound(&"u".repeat(9000)));
        assert_eq!(hits(IMAGE_URL_BYTES, "refuse"), before + 1);
    }
}
