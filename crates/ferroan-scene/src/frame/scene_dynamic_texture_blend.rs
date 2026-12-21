// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The blend arms `DataReceived`'s decision half calls (P5.60b, Q606): which
//! bytes the new asset carries (489-521) and which replaced asset the expiry
//! arm retires (538-545). The scene's own state moved out of `frame.rs` in
//! Q795b's split; this row's new scene methods land here the way a feature
//! that edits one of those areas lands — in its own file, as an `impl Scene`
//! block — and `frame.rs` carries the `mod` line and the two calls in
//! `data_received`.
//!
//! The pin's decision half runs before any store. With blending on it
//! resolves the face the write would take — `DefaultTexture` for `ALL_SIDES`
//! (492-493), `GetFace` for a face below `MAX_FACES` (498) — asks the asset
//! service for the texture that face already carries (507), and blends the
//! front over it (510); with blending off it blends against a null back when
//! the alpha is under 255 (513-514); and when no blend answered bytes it
//! copies the front raw (517-521). A refused decode throws out of
//! `BlendTextures` to the caller rather than answering the `null` the code
//! shape carries — TB390, and the recording's eight throw cases across four
//! refusal families — so the decision answers [`AssetDecision::Throw`] and
//! `data_received` answers the zero with the operator log line: nothing
//! stored, no face written, no expiry.
//!
//! Two divergences docs/found/Q606.md records. The pin's old-asset lookup
//! asks the scene's asset service, which a production region backs with the
//! database — a face pointing at a static DB asset finds it there — while
//! Ferroan's frame resolves only the region's dynamic store, where a local
//! dynamic asset (531) lives alone; the row's evidence, temporary and
//! permanent old assets both born from dynamic calls, is the store's whole
//! ground. And the pin's `GetFace` answers the face object for a face the
//! wire never carried, its `TextureID` reading through to the default — the
//! recording's two read-through cases measure it — which the stored entry's
//! own read-through answers here, the face's view over the default's id
//! beneath it.

use super::scene_state::Scene;
use super::*;

use ferroan_modules::dynamic_texture::blend::{BlendOutcome, ThrowWhere, blend_textures};
use ferroan_services::Asset;
use ferroan_types::MAX_FACES;

use crate::dynamic_texture::{ALL_SIDES, DISP_EXPIRE, DynamicTextureUpdater};

/// What `DataReceived`'s decision half (489-521) answered before any store
/// ran: the bytes the asset carries (527) and the old asset the blend arm
/// resolved (507), or the pin's throw (TB390).
#[derive(Debug, Clone)]
pub(super) enum AssetDecision {
    /// Store: the blend's bytes when a blend answered them (510, 514), the
    /// raw copy of the front otherwise (517-521), and the old asset the
    /// blend arm carried for the expiry arm's `??=` (540).
    Store {
        data: Vec<u8>,
        old_asset: Option<Asset>,
    },
    /// The pin's throw: `BlendTextures`' decode refused a body and the
    /// exception leaves `DataReceived` to the caller — nothing stored, no
    /// face written, no expiry. The side names which decode threw: the
    /// front at 554, or the back at 582 after the front decoded.
    Throw(ThrowWhere),
}

impl Scene {
    /// `DataReceived`'s decision half (486-521): the bytes the asset at 527
    /// will carry, and the old asset the expiry's `??=` (540) starts from.
    ///
    /// `part` is the part `data_received` resolved at 475, and `data` the
    /// front the manager's render answered — past the empty-data guard (477),
    /// which `data_received` answers before this runs. The face the blend
    /// reads is the face the write will take, resolved from the stored entry
    /// exactly as `update_part` reads it, so the two halves of the pin agree
    /// on one face: `ALL_SIDES` the default, a face below `MAX_FACES` that
    /// face's own id reading through to the default when the face carries no
    /// bit of its own, and a face past it the cast's throw the pin's catch
    /// (500-503) answers null for.
    pub(super) fn dynamic_texture_asset_data(
        &self,
        part: &ObjectPart,
        updater: &DynamicTextureUpdater,
        data: &[u8],
    ) -> AssetDecision {
        // 486-487: the arm's two locals.
        let mut old_asset: Option<Asset> = None;
        let mut asset_data: Option<Vec<u8>> = None;
        if updater.blend {
            // 491-504: curFace. The ALL_SIDES arm reads DefaultTexture
            // (492-493), which is never null; the face arm's GetFace (498)
            // answers the face object for any index below MAX_FACES, its
            // TextureID reading through to the default when the face
            // carries no bit of its own, and the (uint) cast's throw past
            // it lands in the catch (500-503) with curFace null.
            let entry = crate::prim_appearance::parsed_entry(&part.shape.texture);
            let cur_id = if updater.face == ALL_SIDES {
                entry.default_view().map(|view| view.texture_id)
            } else if (0..MAX_FACES as i32).contains(&updater.face) {
                let default_id = entry
                    .default_view()
                    .map(|view| view.texture_id)
                    .unwrap_or(Uuid::nil());
                Some(
                    entry
                        .face_view(updater.face as usize)
                        .map(|view| view.texture_id)
                        .unwrap_or(default_id),
                )
            } else {
                None
            };
            if let Some(cur_id) = cur_id {
                // 505-510: the old asset, and the blend when one answers.
                // The pin asks the scene's asset service; a dynamic asset is
                // local (531) and lives in this store alone, so the store is
                // the whole of what the lookup finds on this side, and the
                // database-only static asset the pin's service would answer
                // is the divergence docs/found/Q606.md records.
                old_asset = self.dynamic_assets.get(cur_id);
                if let Some(old) = old_asset.as_ref() {
                    asset_data = Some(
                        match blend_textures(data, Some(&old.data), updater.front_alpha) {
                            BlendOutcome::Bytes(bytes) => bytes,
                            BlendOutcome::Throw(where_) => return AssetDecision::Throw(where_),
                        },
                    );
                }
            }
        } else if updater.front_alpha < 255 {
            // 513-514: the null-back arm, which runs the same front decode —
            // the recording's undecodable-front-blend-off case measures the
            // throw a refused body answers here.
            asset_data = Some(match blend_textures(data, None, updater.front_alpha) {
                BlendOutcome::Bytes(bytes) => bytes,
                BlendOutcome::Throw(where_) => return AssetDecision::Throw(where_),
            });
        }
        // 517-521: the raw copy when no blend answered bytes.
        AssetDecision::Store {
            data: asset_data.unwrap_or_else(|| data.to_vec()),
            old_asset,
        }
    }

    /// `DataReceived`'s expiry arm (538-545): the replaced asset leaves the
    /// store when the flags say expire, the old id is not zero and the asset
    /// is temporary.
    ///
    /// `carried` is the old asset the blend arm resolved at 507, which the
    /// pin's `??=` (540) prefers over a fresh lookup; `old_id` is what
    /// `UpdatePart` (536) answered — the default face's effective id, or the
    /// written face's own — and a nil old id fails the arm's `IsNotZero`
    /// test (538), as the recording's no-face case measures. A permanent
    /// asset stands retrievable beside the expired temporary one, the row's
    /// evidence carrying both halves.
    pub(super) fn dynamic_texture_expire_replaced(
        &self,
        carried: Option<Asset>,
        old_id: Uuid,
        disp: i32,
    ) {
        // 538: the gate — DISP_EXPIRE set and the old id not zero.
        if disp & DISP_EXPIRE == 0 || old_id.is_nil() {
            return;
        }
        // 540: `??=` — the blend arm's asset when it resolved one, the
        // store's answer otherwise. The store is the whole of what the
        // pin's service lookup finds here, for the reason the decision
        // half's comment carries.
        let old_asset = carried.or_else(|| self.dynamic_assets.get(old_id));
        // 541-544: only a temporary asset is expired.
        if old_asset.is_some_and(|asset| asset.temporary) {
            self.dynamic_assets.expire(old_id);
        }
    }
}
