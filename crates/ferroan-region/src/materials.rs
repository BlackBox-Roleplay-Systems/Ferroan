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
//   Source/OpenSim.Region.OptionalModules/Materials/MaterialsModule.cs
//     (the fields and the two response constants 55-68, Initialise 70-83,
//      AddRegion 91-102, RegionLoaded 116-127, OnRegisterCaps 230-243,
//      preprocess 245-263, RenderMaterialsPostCap 473-551,
//      RenderMaterialsGetCap 750-782 and ZCompressOSD/ZDecompressBytesToOsd
//      796-813)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The record codec and the collection behind these handlers live in
// crates/ferroan-scene/src/materials.rs and
// crates/ferroan-scene/src/materials_store.rs, ported from SOPMaterial.cs and
// from the same module's 129-210, 269-334, 339-471 and 735-744. This file is
// the capability's own surface: which name and which verb reaches which
// handler, the status each answers, and the bounds it reports.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's `RenderMaterials` capability: what a viewer's older-materials
//! read and write look like on the wire, and which half of it Ferroan answers.
//!
//! `MaterialsModule` registers two names from `OnRegisterCaps` (230-243), each
//! at its own random path per agent. `RenderMaterials` is the older-materials
//! pair — the `osmaterial` asset a face's normal and specular maps ride in —
//! and `ModifyMaterialParams` is the PBR pair, the `RenderMaterials.entries`
//! and `overrides` on a prim's shape. They are two different systems that share
//! a file name, and this module answers only the first.
//!
//! Of the first, `preprocess` (245-263) routes three verbs. **GET**
//! (`RenderMaterialsGetCap` 750-782) answers the whole store as one zipped
//! document, cached for thirty seconds. **POST**
//! (`RenderMaterialsPostCap` 473-551) answers the subset a request names, in
//! the request's own order. **PUT** (`RenderMaterialsPutCap` 553-733) is the
//! viewer writing a face's materials, and it is **not** answered here: it needs
//! a path from a capability handler to a stored prim's texture entry that
//! Ferroan does not have — the pin reaches `m_scene.GetSceneObjectPart` at 595
//! and `m_scene.Permissions.CanEditObject` at 602 — and it is named in
//! `docs/found/Q923.md` as the rest of the row. A PUT meets a 404 and a log
//! line, never a 200 that wrote nothing. That 404 is Ferroan's own and not the
//! pin's `default` arm (258-260), which covers a verb the cap does not list and
//! which Ferroan refuses the same way.
//!
//! The second name is not granted at all. Its scene side — the shape's
//! `RenderMaterials` entries and the `MatOvrd` overrides — is on main from Q505
//! (`crates/ferroan-scene/src/gltf.rs`) and its negotiated UDP send from Q65c3b,
//! but no viewer can drive it until this cap is answered, and a grant whose
//! handler is a refusal is a URL a viewer is given and cannot use. The seed flag
//! the name carries is unaffected: `CapsFlags.PBR` is set from the name a viewer
//! asks for in its seed, not from what the region registered
//! (`crates/ferroan-client/src/caps.rs` 1013-1014, `docs/found/Q65c3b.md`).
//!
//! The divergences this file carries are recorded in `docs/found/Q923.md`, and
//! the first two have files of their own under `docs/tranquillity-bugs/`. The
//! pin's `preprocess` writes `StatusCode = OK` at 262 after every arm but the
//! default, so the 400 a POST's own `catch` sets (482, 537) never reaches the
//! wire and a malformed request is answered 200 with no body, which Ferroan
//! answers as the 400 it means (TB467). One `Zipped` element type throws where
//! the rest answer bytes: `AsBinary` on a **map** throws at 491, which sits
//! outside the `try` at 493, so the throw unwinds past 262 and
//! `SimpleStreamHandler.Handle`'s catch (98-101) answers 500 and logs nothing at
//! all — Ferroan refuses the same body with a 400 (TB468). The whole-store reply
//! sorts by id where the pin enumerates a dictionary. One `Zipped` element is
//! refused past [`MAX_ZIPPED_BYTES`](ferroan_scene::materials_store::MAX_ZIPPED_BYTES)
//! where the pin inflates without a cap. And one request is refused past
//! [`MAX_REQUEST_IDS`](ferroan_scene::materials_store::MAX_REQUEST_IDS) ids where
//! the pin counts nothing.
//!
//! Three more belong to the fill and not to the wire, and each is a divergence
//! about *when* work happens rather than about what an answer says. The pin
//! fetches an admitted part's assets on the scene-load thread inside
//! `EventManager_OnObjectAddedToScene` (212-219), so a slow asset service slows
//! the rez; Ferroan admits on the frame thread and resolves on the region's tokio
//! side, so what it slows is the read that follows. The pin attempts each
//! reference once per add and never again — 396 leaves the face alone on a null
//! or a failed answer and the event fires once — while [`resolve_pending`] retries
//! an id the service did not hold, up to
//! [`MAX_TRACKED_MATERIAL_ATTEMPTS`] fetches counted per id and not per pass. And
//! an element whose `ID` names no uuid is skipped here, where the pin's
//! `AsUUID()` at 310 answers `UUID.Zero` and 311-323 adopt the element under it;
//! a nil row is a material no viewer can use and no asset service can answer.
//! What no fill on either side reaches is a material a viewer writes:
//! `RenderMaterialsPutCap` is the pin's second fill and this file refuses it.

use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use uuid::Uuid;

use ferroan_client::{CapAnswer, CapExchange, CapGrantSet, CapService, CapTarget};
use ferroan_config::Config;
use ferroan_llsd::Llsd;
use ferroan_scene::materials::parse_request;
use ferroan_scene::materials_store::{
    DecodedAsset, MaterialRef, MaterialsStore, request_ids_within_bound,
};

use crate::config::RegionConfigError;
use crate::service_door::{Now, region_clock};

/// `OnRegisterCaps` (232) registers this name on every agent's cap set at
/// `"/" + UUID.Random()`. A [`CapTarget::Local`] grant allocates that path the
/// same way (`crates/ferroan-client/src/caps.rs` 307-314).
///
/// The module's other name, `ModifyMaterialParams` (238), is not granted here;
/// the module doc says why.
pub const RENDER_MATERIALS_CAP: &str = "RenderMaterials";

/// `[Materials]` (74), the section `Initialise` reads.
const SECTION: &str = "Materials";
/// `enable_materials` (77), read with the field's own true as its default.
const ENABLED_KEY: &str = "enable_materials";
/// `MaxMaterialsPerTransaction` (78), read with the field's own 50 (58).
const MAX_KEY: &str = "MaxMaterialsPerTransaction";
/// `private int m_maxMaterialsPerTransaction = 50;` (58).
pub const DEFAULT_MAX_MATERIALS_PER_TRANSACTION: i32 = 50;

/// `HttpResponse`'s default content type
/// (`OSHttpServer/HttpResponse.cs` 10). Neither handler sets one: `GET` writes
/// `RawBuffer` at 778 and `POST` at 546, and the pin's HTTP layer writes the
/// default beside both, as it does for every caps answer that names none
/// (`crates/ferroan-region/src/world_map.rs` 266-272).
const DEFAULT_MIME: &str = "text/html;charset=UTF-8";

/// `m_enabled = true; // default is enabled` (72), over the section check at 74.
///
/// An absent section and a section that carries no key both leave the module on,
/// which is the reverse of the media module's default (`crate::object_media`'s
/// `enabled` starts false) and the reason this reader does not take the
/// section's presence as its own test: Nini answers the key against the default
/// the field already holds.
///
/// A value that is neither `true` nor `false` in any case throws
/// `ArgumentException` out of `Initialise`, and nothing catches that throw on the
/// way out (`RegionModulesControllerPlugin.cs` 401, `OpenSimBase.cs` 457,
/// `LoadRegionsPlugin.cs` 131), so at the pin the region does not start.
/// Ferroan refuses the same start with a structured config error instead of
/// reading the value as false, as `object_media::enabled` does for its own.
pub fn enabled(config: &Config) -> Result<bool, RegionConfigError> {
    crate::config::boolean_or(config, SECTION, ENABLED_KEY, true)
}

/// `[Materials] MaxMaterialsPerTransaction` (78): the pin's field initial 50
/// when the key is absent, and Nini's `GetInt` throw when it is not a signed
/// 32-bit integer.
///
/// The number is read and not used. Its only reader at the pin is `RegionLoaded`
/// 124, which advertises it and `RenderMaterialsCapability` 4 through
/// `ISimulatorFeaturesModule`, and no Ferroan viewer reads that module yet. What
/// the read buys here is the refusal: `2147483648` and `3.5` end the region's
/// startup at the pin, and reading the key is what makes Ferroan end it too
/// rather than start a region the pin would not have built.
pub fn max_materials_per_transaction(config: &Config) -> Result<i32, RegionConfigError> {
    let Some(text) = config.get(SECTION, MAX_KEY) else {
        return Ok(DEFAULT_MAX_MATERIALS_PER_TRANSACTION);
    };
    ferroan_services::parse_i32(text).ok_or_else(|| RegionConfigError::Value {
        section: SECTION.to_owned(),
        key: MAX_KEY,
        reason: "expected a signed 32-bit integer",
    })
}

/// Grant the one name `OnRegisterCaps` registers when the module is on.
///
/// `AddRegion` (91-102) returns before it subscribes to `OnRegisterCaps` when
/// `m_enabled` is false, so a disabled module registers nothing and a viewer's
/// seed is not given the path. Both keys are read before that test, because
/// `Initialise` reads both first (77-78) and a throw in either ends the startup
/// whether or not the module would have been on.
///
/// An `Err` is one of those throws, so the region does not start and there is no
/// seed to grant into.
pub fn grant(grants: &mut CapGrantSet, config: &Config) -> Result<(), RegionConfigError> {
    let on = enabled(config)?;
    max_materials_per_transaction(config)?;
    if !on {
        return Ok(());
    }
    grants.grant(RENDER_MATERIALS_CAP, CapTarget::Local);
    Ok(())
}

/// The region's `RenderMaterials` capability, for the caps chain.
///
/// The store is held by reference rather than built here, because the two paths
/// that fill it are not this module's: the pin fills `m_Materials` from a part's
/// texture entry when an object joins the scene (339-372, through the asset
/// service at 392-397) and from a viewer's PUT (553-733). The first has a
/// Ferroan counterpart, [`fill_stored_objects`], which the region start walks
/// over the terrain frame's stored snapshot; the second does not. So a region
/// whose loaded parts reference nothing holds an empty store and answers the
/// empty document, which is what the pin answers for a region with no legacy
/// materials. [`MaterialsCaps::store`] is the handle the rest of the row takes.
pub struct MaterialsCaps {
    store: Arc<Mutex<MaterialsStore>>,
    /// `Util.GetTimeStamp()` (755), the reading the thirty-second cache at 756
    /// counts against. The region supplies it as it supplies every reading a
    /// ported module takes (`crate::service_door::Now`), and the tests drive it
    /// with an explicit one.
    now: Now,
    /// The frame the parts are admitted on (Q923), read for the material ids the
    /// admissions left behind. `None` when the region has no frame to read. The
    /// frame records nothing until the start pushes `[Materials] enable_materials`
    /// onto it, so a region whose module is off has a queue that stays empty
    /// rather than one that fills and reports a drop nobody will drain.
    frame: Option<Arc<ferroan_scene::TerrainFrame>>,
    /// The asset service the outstanding ids are resolved through (Q923), the one
    /// the region start built for the fill. `None` is the degraded region the
    /// pin's null `AssetService` throws out of, and the frame's queue is then left
    /// alone rather than taken and failed: an id taken with no service to resolve
    /// it with is an id lost.
    assets: Option<crate::remote_asset::AssetClient>,
    /// The ids the start's pass left and the admissions have named since, each
    /// with the number of fetches it has had (Q923). Bounded by
    /// [`MAX_TRACKED_MATERIAL_IDS`] and worked through under
    /// [`MAX_CONTINUATION_FILL`]. Its own lock and never held across an await,
    /// the way the store's is not.
    outstanding: Mutex<Vec<(Uuid, u8)>>,
    /// One resolve pass at a time, held across the whole flight and not only
    /// across the take (Q923's fourth finding). [`MaterialsCaps::resolve_pending`]
    /// is the only holder, and it is an `async` lock because the pass awaits the
    /// asset service inside it.
    resolve: tokio::sync::Mutex<()>,
}

/// The work one resolve pass took out of the queue and has not written back
/// (Q923's fourth finding).
///
/// A pass takes [`MaterialsCaps::outstanding`] destructively and the frame's
/// queue destructively with it, because two passes over one id would resolve it
/// twice and `decode_asset` raises a refcount for an id the store already holds
/// rather than skipping it. Taking is also how a cancelled pass loses work: the
/// `await` inside the fetch loop can be dropped at any point, and a future that
/// is dropped never runs the code after the loop which writes the remainder back.
/// The guard holds the whole take for the flight and puts it back when the pass
/// ends without settling, so an interrupted read leaves the ids it took with a
/// path into the next one instead of losing them.
///
/// The put-back is bounded by [`MAX_TRACKED_MATERIAL_IDS`] like every other leg
/// of the queue, and a take can be longer than the bound: the debt fills it on
/// its own, and the admissions named since the last read are folded on top of it
/// in [`MaterialsCaps::resolve_pending`] rather than replacing any of it. The
/// ids past the bound are counted and reported under
/// [`ferroan_diag::MATERIALS_TRACKED_IDS`] and not dropped in silence, because a
/// readout is what tells the region the figure was reached rather than the ids
/// quietly failing to come back.
///
/// Putting a whole take back is lossless in the other direction as well. An id
/// the store came to hold while the pass was in flight is dropped by the next
/// pass's already-held filter, which reads the store and fetches nothing for it,
/// so restoring costs one `BTreeMap` lookup per id and no asset get.
///
/// A put-back that cannot place every id is a bound cutting ids, and a cut leaves
/// the mark, so the guard carries the frame as well as the queue (Q923's first
/// finding). Without it the ids past the bound would be reported and then gone for
/// good: the review's probe filled the carry list to its thousand and twenty four
/// dead ids and admitted one part whose asset the service held, and the read
/// answered nothing for it on any of ten further reads.
struct Carry<'a> {
    outstanding: &'a Mutex<Vec<(Uuid, u8)>>,
    /// The frame whose cut mark a cut here leaves, or `None` when the region has
    /// no frame to leave one on. Taken under the queue's lock and used after it is
    /// released, the same order [`MaterialsCaps::resolve_pending`] already uses
    /// when its walk reads the mark with the queue held.
    frame: Option<&'a Arc<ferroan_scene::TerrainFrame>>,
    held: Vec<(Uuid, u8)>,
    settled: bool,
}

impl Carry<'_> {
    /// Record that the pass wrote its remainder back, so the guard has nothing to
    /// put back. A separate step and not part of [`Drop`], because the caller
    /// writes the reconciled list into [`Carry::outstanding`] first and a guard
    /// that restored afterwards would undo it.
    fn settle(&mut self) {
        self.settled = true;
    }
}

impl Drop for Carry<'_> {
    fn drop(&mut self) {
        if self.settled || self.held.is_empty() {
            return;
        }
        let mut guard = self
            .outstanding
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut lost = 0usize;
        let mut placed: Option<Uuid> = None;
        for entry in self.held.drain(..) {
            if guard.len() >= MAX_TRACKED_MATERIAL_IDS {
                // Counted and not broken out of: every id past the bound is one
                // the region will not see again, and the figure belongs in the
                // same readout the write-back's own cut reports. The queue is
                // empty at this point whatever the pass took, because the take
                // drained it and one pass runs at a time, so the bound is what
                // cuts here and nothing else.
                lost += 1;
                continue;
            }
            if guard.iter().any(|(held, _)| *held == entry.0) {
                continue;
            }
            placed = Some(entry.0);
            guard.push(entry);
        }
        if lost > 0 {
            let readout = guard.len() + lost;
            let cursor = placed;
            drop(guard);
            ferroan_diag::drop_bound(
                ferroan_diag::MATERIALS_TRACKED_IDS,
                ferroan_diag::Kind::Hard,
                MAX_TRACKED_MATERIAL_IDS as u64,
                readout as u64,
                "RenderMaterials",
            );
            // Q923's first finding. The ids past the bound are reported and then,
            // without this, gone for good: nothing else in the region remembers
            // them, and the read path walks the scene only while a mark stands.
            // The cursor is the last id that *was* placed, the same rule the
            // start's collection bound and the queue's refusal use, so a walk
            // reads the scene from where this put-back stopped. It runs under the
            // queue's lock released first, which is the order the walk in
            // `resolve_pending` already takes the two in.
            if let (Some(frame), Some(cursor)) = (self.frame, cursor) {
                frame.note_material_cut(cursor);
            }
        }
    }
}

impl MaterialsCaps {
    /// A capability over `store`, reading the clock `region_clock` answers, with
    /// the frame and the asset service the admission continuation reads (Q923)
    /// and the ids the region start's pass left outstanding.
    pub fn new(
        store: Arc<Mutex<MaterialsStore>>,
        frame: Option<Arc<ferroan_scene::TerrainFrame>>,
        assets: Option<crate::remote_asset::AssetClient>,
        outstanding: Vec<Uuid>,
    ) -> Self {
        Self::build(store, frame, assets, outstanding, region_clock())
    }

    /// A capability over `store` with an explicit clock, for a test that has to
    /// cross the thirty-second window at 756. No frame and no asset service, so
    /// the continuation reads nothing and resolves nothing; a test that needs
    /// either takes [`Self::with_source`].
    pub fn with_clock(store: Arc<Mutex<MaterialsStore>>, now: Now) -> Self {
        Self::build(store, None, None, Vec::new(), now)
    }

    /// A capability over `store` with an explicit clock, a frame to read the
    /// admitted ids from and an asset service to resolve them with (Q923).
    pub fn with_source(
        store: Arc<Mutex<MaterialsStore>>,
        frame: Option<Arc<ferroan_scene::TerrainFrame>>,
        assets: Option<crate::remote_asset::AssetClient>,
        outstanding: Vec<Uuid>,
        now: Now,
    ) -> Self {
        Self::build(store, frame, assets, outstanding, now)
    }

    fn build(
        store: Arc<Mutex<MaterialsStore>>,
        frame: Option<Arc<ferroan_scene::TerrainFrame>>,
        assets: Option<crate::remote_asset::AssetClient>,
        outstanding: Vec<Uuid>,
        now: Now,
    ) -> Self {
        if outstanding.len() > MAX_TRACKED_MATERIAL_IDS {
            ferroan_diag::drop_bound(
                ferroan_diag::MATERIALS_TRACKED_IDS,
                ferroan_diag::Kind::Hard,
                MAX_TRACKED_MATERIAL_IDS as u64,
                outstanding.len() as u64,
                "RenderMaterials",
            );
        }
        Self {
            store,
            frame,
            assets,
            now,
            resolve: tokio::sync::Mutex::new(()),
            outstanding: Mutex::new(
                outstanding
                    .into_iter()
                    .take(MAX_TRACKED_MATERIAL_IDS)
                    .map(|id| (id, 0))
                    .collect(),
            ),
        }
    }

    /// The store this capability reads and the rest of the row fills.
    pub fn store(&self) -> &Arc<Mutex<MaterialsStore>> {
        &self.store
    }

    /// Resolve what the parts admitted since the last read named, and what the
    /// region start's pass left (Q923).
    ///
    /// The pin's fill runs when an object joins the scene and not when a viewer
    /// asks: `EventManager_OnObjectAddedToScene` (`Scene.cs` 2843 at Pin10
    /// `7dbaf74dd6`) is raised on the add, `MaterialsModule` subscribes at 99 and
    /// processes each part at 217, so a GET on a region that rezzed since the
    /// start answers a store the rezzes have already filled. Ferroan admits on
    /// the frame thread and reads the asset service on this side, so the ids wait
    /// on the frame's queue and a read is what collects them. `docs/found/Q923.md`
    /// records the divergence: the material is in the store before the first read
    /// on both sides, and what differs is the window between an add and the read
    /// that follows it.
    ///
    /// A read with nothing outstanding takes the queue, finds it empty and does
    /// no work. A region with no asset service returns before taking anything,
    /// because an id taken with no service to resolve it with is an id lost; a
    /// region with no frame still works through what it carries, because that
    /// debt is its own and not the frame's. The work itself is bounded by
    /// [`MAX_CONTINUATION_FILL`] and each id by [`MAX_TRACKED_MATERIAL_ATTEMPTS`],
    /// and the ids a pass does not reach are carried to the next one rather than
    /// dropped.
    ///
    /// One pass runs at a time, and a pass cancelled inside the fetch loop puts
    /// back every id it took. Those are the fourth finding's two halves: an
    /// overlapping read waits for the pass already resolving rather than
    /// answering from a store that pass has not written yet, and an interrupted
    /// read leaves its ids with a path into the next one instead of losing them.
    /// See [`Carry`].
    async fn resolve_pending(&self) {
        // One pass at a time, and the lock is held across the whole flight rather
        // than only across the take (Q923's fourth finding). The review suspended
        // a GET inside this pass and issued a POST naming the id it was fetching:
        // the POST found the outstanding list empty, because the GET had taken
        // the id and had not written the store yet, and answered zero. With the
        // lock the second read waits, and then finds the material in the store and
        // drops it through the already-held filter below, which is 386-389's own
        // answer to an id already held. The wait is bounded by what the pass is
        // bounded by — [`MAX_CONTINUATION_FILL`] between fetches and
        // [`MAX_TRACKED_MATERIAL_ATTEMPTS`] per id — with one fetch's latency on
        // top of the last id a pass starts.
        //
        // The lock is taken before the asset service is looked for, and not after
        // as it was in the first cut of this fix: the two legs below are one pass
        // or the other, and a guard that reads the queue outside the lock would let
        // an overlapping read take the same reference twice.
        let _pass = self.resolve.lock().await;
        // Q923's third finding, third dress: **the embedded leg does not need the
        // asset service**, and the pin's own order is the reason.
        // `GetStoredMaterialsInPart` opens at 348 with the attribute migration and
        // `GetLegacyStoredMaterialsInPart` stores what it finds at 322, twenty
        // lines before 392's `GetAsset` — which is the line that needs a service
        // and the line that throws on a null one. So a region with
        // `enable_materials = true` and no `asset_server_uri` adopts an embedded
        // material and fetches nothing, exactly as the start's fill does
        // (`fill_stored_objects` returns at its own `let Some(assets) = assets
        // else` for the same reason). Leaving this leg behind the client instead
        // made the same object appear after a restart and not after a load, which
        // is a difference no viewer can be told about and the pin does not have.
        //
        // The bare ids stay where they are. There is no service to resolve them
        // with, ever, in a region that built none, so taking them would only move
        // them: the queue is bounded by `materials.pending-admissions`, refuses at
        // the bound, reports and leaves the mark, which is the same shape the
        // region's start already discloses.
        let Some(assets) = self.assets.as_ref() else {
            self.adopt_carried();
            return;
        };
        let admitted: Vec<MaterialRef> = self
            .frame
            .as_ref()
            .map_or_else(Vec::new, |frame| frame.pending_material_ids());
        // Taken rather than read: two passes over one id would resolve it twice,
        // and `decode_asset` on an id the store already holds raises its refcount
        // rather than skipping it. The take is guarded, so a pass cancelled at
        // the fetch loop's await puts it back instead of losing it.
        //
        // `walked` is what the scene walk read back, kept beside the carry because
        // the carry is `(id, attempts)` and a reference's material has nowhere to
        // ride in it. The attempts of an id a part carried itself are zero either
        // way — 322 stores it without a fetch, so there is no miss to retry.
        let mut walked: Vec<MaterialRef> = Vec::new();
        let taken: Vec<(Uuid, u8)> = {
            let mut guard = self
                .outstanding
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let mut drained: Vec<(Uuid, u8)> = guard.drain(..).collect();
            if drained.is_empty() && admitted.is_empty() {
                // Q923's third finding. Nothing is outstanding and nothing was
                // admitted, so a pass with no cut mark would end here and the ids
                // a bound cut would stay cut: the review put the recorded face
                // behind one thousand and twenty four references whose assets were
                // absent and it never appeared in a reply again, because the start
                // collected one thousand and twenty four and dropped the rest with
                // no list of them. The mark is what the cut left, and the walk
                // reads the scene the ids came from — the groups and every runtime
                // part — so it names them again, from the cursor and up to the
                // same carrying bound.
                //
                // The walk runs under the outstanding lock. That is the one place
                // the two are held together and it is acyclic: the frame thread
                // takes the store's queue and the store's cut, never this one, so
                // no path holds both in the other order.
                let Some(next) = self
                    .frame
                    .as_ref()
                    .and_then(|frame| frame.next_material_ids(MAX_TRACKED_MATERIAL_IDS))
                else {
                    return;
                };
                if next.is_empty() {
                    return;
                }
                walked.extend(next);
                drained.extend(walked.iter().map(|reference| (reference.id, 0)));
            }
            drained.extend(admitted.iter().map(|reference| (reference.id, 0)));
            drained
        };
        // Q923's first finding. 348 reads the part's own `OpenSim`/`Materials`
        // attribute before 352 reads its faces, and 322's `m_Materials[id] = fmat`
        // puts the material in the collection there, so an id the attribute carried
        // is **adopted** and never fetched: by the time a face asks, 386 finds it
        // held. The adoption runs before the already-held filter below, which is
        // what makes that filter drop those ids without a request, and before the
        // fetch loop's time bound, which is what keeps a region carrying many
        // embedded materials from being cut by a bound meant for fetches.
        //
        // Both sources are folded into one list: the references the admissions left
        // and the ones the walk read back out of the scene. An id in both is stored
        // once, because 311-312 skips an id the collection already holds and the
        // two references for it are one material read twice.
        //
        // The count `adopt_embedded` answers is not kept, and the reason is the
        // review's second finding. It used to drive a drop of the store's
        // thirty-second GET cache, on the argument that a material adopted here is
        // in the store and not in the document the last read cached. The pin does
        // not do that. `RenderMaterialsGetCap` (750-782) rebuilds only when the
        // cache is null or older than thirty seconds (756), `CacheGet` is written
        // at 778 and at no other line in the module, and nothing in it invalidates
        // the document when `m_Materials` changes at 322 or 430 — so a material
        // stored after a read is answered from the older document for the rest of
        // that window at the pin, and the recording says so: the `cache` group of
        // `fixtures/materials-cap/cases.json` holds `inside_window_same` true
        // beside a row that joined the store between the two reads. A zero from
        // `adopt_embedded` was never a defect either — an id the collection
        // already holds is 311-312's own answer — so the figure had no other
        // reader left.
        let embedded: Vec<MaterialRef> = admitted
            .iter()
            .chain(walked.iter())
            .filter(|reference| reference.embedded.is_some())
            .cloned()
            .collect();
        if !embedded.is_empty() {
            let mut store = self
                .store
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            store.adopt_embedded(&embedded);
        }
        let mut carry = Carry {
            outstanding: &self.outstanding,
            frame: self.frame.as_ref(),
            held: taken,
            settled: false,
        };

        // The ids the store already holds are dropped without a fetch, as 386-389
        // drops them: the pin's already-held branch raises the count and returns
        // false before 392, and an id a part's attribute or an earlier read put
        // there needs no asset. The list is bounded here too, so a burst of
        // admissions cannot hand the pass more work than it may carry.
        let mut kept: Vec<(Uuid, u8)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut overflow = 0usize;
        for (id, attempts) in carry.held.iter().copied() {
            if !seen.insert(id) {
                continue;
            }
            if kept.len() >= MAX_TRACKED_MATERIAL_IDS {
                overflow += 1;
                continue;
            }
            let held = match self.store.lock() {
                Ok(store) => store.get(id).is_some(),
                Err(poison) => poison.into_inner().get(id).is_some(),
            };
            if held {
                continue;
            }
            kept.push((id, attempts));
        }
        let carried = kept.len();
        if overflow > 0 {
            ferroan_diag::drop_bound(
                ferroan_diag::MATERIALS_TRACKED_IDS,
                ferroan_diag::Kind::Hard,
                MAX_TRACKED_MATERIAL_IDS as u64,
                (carried + overflow) as u64,
                "RenderMaterials",
            );
            // Q923's first finding: the ids past the bound are a cut, and a cut
            // leaves the mark. Without this the report is the only thing they leave
            // and the review's probe is the shape it makes — a carry list of one
            // thousand and twenty four dead ids with one part admitted behind them,
            // the part's asset held by the service the whole time, and nothing in
            // any of ten further reads naming it, because the outstanding list ends
            // empty, the queue is empty and no read walks the scene. The cursor is
            // the last id that was placed, the rule the start's collection bound and
            // the queue's refusal use, so the next quiet read walks the scene from
            // there and names what this pass could not carry.
            //
            // `kept.last()` is `Some` whenever `overflow` is, because the bound is
            // counted at `MAX_TRACKED_MATERIAL_IDS` placements; the `if let` is for
            // the shape and not for a case the arithmetic reaches.
            if let (Some(frame), Some(cursor)) =
                (self.frame.as_ref(), kept.last().map(|(id, _)| *id))
            {
                frame.note_material_cut(cursor);
            }
        }

        let started = (self.now)();
        let mut rest: Vec<(Uuid, u8)> = Vec::new();
        let mut resolved = 0usize;
        let mut given_up = 0usize;
        let mut deferred = false;
        for (index, (id, attempts)) in kept.iter().copied().enumerate() {
            // One reading per id, as the start's fill takes one per fetch: a test
            // that drives the clock by hand counts the readings and a second one
            // here would make every such count wrong.
            let elapsed = (self.now)() - started;
            if elapsed >= MAX_CONTINUATION_FILL.as_secs_f64() {
                rest.extend(kept[index..].iter().copied());
                deferred = true;
                ferroan_diag::hit(&ferroan_diag::Hit {
                    id: ferroan_diag::MATERIALS_CONTINUATION_FILL,
                    kind: ferroan_diag::Kind::Soft,
                    configured: MAX_CONTINUATION_FILL.as_millis() as u64,
                    observed: (elapsed * 1000.0) as u64,
                    action: ferroan_diag::Action::Delay,
                    route: "RenderMaterials",
                    agent_id: None,
                });
                break;
            }
            if self.fetch_and_decode(assets, id).await {
                resolved += 1;
                continue;
            }
            // 396: a miss leaves the face alone. The id is carried for another
            // attempt and given up on at the figure, because the continuation is
            // a retry and AGENTS.md §6 bounds retries.
            let next = attempts + 1;
            if next >= MAX_TRACKED_MATERIAL_ATTEMPTS {
                given_up += 1;
                ferroan_diag::drop_bound(
                    ferroan_diag::MATERIALS_TRACK_ATTEMPTS,
                    ferroan_diag::Kind::Hard,
                    MAX_TRACKED_MATERIAL_ATTEMPTS as u64,
                    next as u64,
                    "RenderMaterials",
                );
                continue;
            }
            rest.push((id, next));
        }

        // What the pass did not reach is carried to the next read rather than
        // dropped, which is the whole of the second finding: the review put one
        // recorded face behind two hundred and fifty six dead references and it
        // never appeared in a reply again, because nothing went back for it.
        let mut carrying = self
            .outstanding
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut dropped = 0usize;
        for entry in rest {
            if carrying.len() >= MAX_TRACKED_MATERIAL_IDS {
                dropped += 1;
                continue;
            }
            if carrying.iter().any(|(held, _)| *held == entry.0) {
                continue;
            }
            carrying.push(entry);
        }
        let length = carrying.len();
        // The most recently carried id, read under the same hold the loop above
        // wrote under. `rest` runs in the order the pass took them and the write
        // pushes at the back, so the list runs oldest first and its last entry is
        // the newest id the bound left standing: a walk resuming from there
        // resumes where this list ends and not from an id the bound dropped.
        let cursor = carrying.iter().rev().map(|(held, _)| *held).next();
        drop(carrying);
        // The remainder is written, so the guard has nothing to put back. From
        // here to the end of the pass there is no await, which is what makes the
        // settle and the write above one atomic step as far as cancellation goes.
        carry.settle();
        if dropped > 0 {
            ferroan_diag::drop_bound(
                ferroan_diag::MATERIALS_TRACKED_IDS,
                ferroan_diag::Kind::Hard,
                MAX_TRACKED_MATERIAL_IDS as u64,
                (length + dropped) as u64,
                "RenderMaterials",
            );
            // Q923's first finding at the third list the carrying bound cuts, and
            // the one it did not name. **This branch does not reach today**, and
            // the reason is worth writing down because it is three statements
            // long and none of them is a bound: `carrying` starts drained empty by
            // the take above, `rest` is a subset of `kept`, and `kept` is capped at
            // `MAX_TRACKED_MATERIAL_IDS` by the filter above, so the loop can push
            // no more entries than there are slots and the guard never fires.
            //
            // The mark is left anyway. The cap that makes this unreachable is not
            // a property of this branch but of the filter, and a pass that ever
            // handed the write-back more ids than the bound holds would otherwise
            // count them, report them and lose them with no mark for a later read
            // to walk from — which is the defect Q923's first finding is about, in
            // the one place the review did not look.
            if let (Some(frame), Some(cursor)) = (self.frame.as_ref(), cursor) {
                frame.note_material_cut(cursor);
            }
        }
        // Nothing here drops the store's GET cache, and the absence is the pin's
        // and not an oversight. `RenderMaterialsGetCap` (750-782) rebuilds only
        // when the cache is null or older than thirty seconds (756) and writes
        // `CacheGet` at 778 and nowhere else, so a material a pass stored above —
        // by a fetch resolving an id at 430 or by an adoption at 322 — is in the
        // collection and not in the document a viewer inside the window is
        // answered. The recording holds that shape: `inside_window_same` is true
        // beside a row that joined the store between the two reads, and
        // `after_window_differs` is true past it. A viewer asking the same id by
        // POST is answered at once either way, because 473-551 reads the
        // collection and no cache, which is the half of the reply a rez changes.
        if resolved > 0 || given_up > 0 || deferred {
            tracing::debug!(
                resolved,
                given_up,
                deferred,
                carried = length,
                "the region resolved the material ids its admitted objects named"
            );
        }
    }

    /// The leg of a pass that needs no asset service (Q923's third finding): take
    /// the references whose admitted part carried the material with it and store
    /// them, leaving the bare ids queued for a service this region never had.
    ///
    /// 348 runs before 352 and 322 stores before 392 gets, so the embedded value
    /// is in the collection at the pin whether or not the asset service is there,
    /// and [`MaterialsStore::adopt_embedded`] is the same 311-312 skip and the same
    /// refcount 0 the start's fill uses. What this does **not** do is fetch: a bare
    /// reference names an asset only the service can answer, and a region that
    /// built no client has none for the life of the process. Those stay in the
    /// frame's queue, bounded by `materials.pending-admissions`, which refuses them
    /// at the bound, reports and leaves the cut mark — the same shape the start
    /// discloses at [`fill_stored_objects`]'s own no-service return.
    ///
    /// **The queue's bound is why this leg walks too** (Q923's fifth finding). A
    /// part admitted behind `materials.pending-admissions` — 256 distinct ids — is
    /// refused with its material attached, and in a region with no service that
    /// refusal is the only thing standing between an embedded material and the
    /// store. The pin stores the face at 322 and never reaches 392's get for it,
    /// so the material is in the collection whether or not a bound fired here, and
    /// the review's probe put 256 parts naming bare ids ahead of one carrying the
    /// recorded face and found the store still without it after ten reads: the
    /// refusal set the mark and this leg returned above the mark.
    ///
    /// So it walks. The mark is what says a bound cut, and
    /// [`ferroan_scene::TerrainFrame::next_material_ids`] answers `None` at once
    /// when the mark is clear, before the scene is decoded, so the walk costs one
    /// reading of the mark and
    /// no decode on every read but the one after a cut. Of what it hands back only
    /// the embedded references are taken: a bare one names an asset this region
    /// cannot reach, and re-queueing it would put back an id the bound had already
    /// refused and reported. The cost the mark cannot bound away is the one
    /// `next_material_ids`'s own doc states and this leg inherits — a scene naming
    /// [`MAX_TRACKED_MATERIAL_IDS`] or more distinct ids never clears it, and
    /// every read walks. The service leg gates that walk on a queue and an
    /// outstanding list both being empty; this leg cannot, because its queue holds
    /// bare ids for the life of the region, and what keeps it off the common path
    /// is the mark itself.
    ///
    /// Nothing here drops the store's GET cache. The pin's document goes stale by
    /// expiry alone (756, 778), and the review's second finding is that an
    /// adoption changing the bytes inside that window answers a viewer differently
    /// from the pin, which no figure in a recording can be told about.
    fn adopt_carried(&self) {
        let Some(frame) = self.frame.as_ref() else {
            return;
        };
        let mut carried = frame.take_carried_material_ids();
        if let Some(walked) = frame.next_material_ids(MAX_TRACKED_MATERIAL_IDS) {
            carried.extend(
                walked
                    .into_iter()
                    .filter(|reference| reference.embedded.is_some()),
            );
        }
        if carried.is_empty() {
            return;
        }
        let mut store = self
            .store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        store.adopt_embedded(&carried);
    }

    /// One fetch and one decode (Q923): `true` when the store's answer for the id
    /// is now final — an asset that decoded to a record, or to an ordinary diffuse
    /// face 413-420 stores nothing for — and `false` for a miss, a transport
    /// failure and an asset that would not decode, each of which 396 leaves the
    /// face alone.
    async fn fetch_and_decode(&self, assets: &crate::remote_asset::AssetClient, id: Uuid) -> bool {
        let Ok(Some(data)) = assets.get_asset(id).await else {
            return false;
        };
        let Ok(mut guard) = self.store.lock() else {
            // As in the start's fill: a thread that died inside the lock takes
            // the next caller with it, so the id is given up on and the read
            // goes on rather than failing the request.
            tracing::warn!(
                "the materials store lock was poisoned during the materials continuation"
            );
            return true;
        };
        matches!(
            guard.decode_asset(id, &data),
            DecodedAsset::Stored(_) | DecodedAsset::Cleared
        )
    }

    /// The capability handler for the region's caps chain.
    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// 245-263: which handler each name's verb reaches.
    ///
    /// A name this module does not own misses the chain rather than answering,
    /// so the services composed beside it keep their paths. Every other verb on
    /// the materials name takes the pin's own `default` arm (258-260): a 404
    /// with no body, which is a handled answer and not a miss, because the pin's
    /// HTTP layer has already committed to this path by the time it dispatches.
    /// The status 262 writes after the switch is not reproduced — it is what
    /// makes the pin's own 400 unreachable, and `docs/tranquillity-bugs/`
    /// carries the record.
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != RENDER_MATERIALS_CAP {
            return CapAnswer::miss();
        }
        // Q923: the pin's fill runs on the add and not on the read, so a viewer
        // asking after a rez gets a store the rez already filled. Ferroan's
        // admission is on the frame thread and the asset service on this side, so
        // the read is where the two meet: the ids the admissions left are
        // resolved before the answer is computed, and a GET in the same request
        // therefore names the material the object that arrived since the last read
        // references. See `resolve_pending`.
        self.resolve_pending().await;
        match exchange.method.as_str() {
            "GET" => self.get(),
            "POST" => self.post(&exchange.body),
            // 553-733, the viewer's write. Not answered: see the module doc and
            // `docs/found/Q923.md`. This 404 is Ferroan's own and not the pin's
            // `default` arm, which 252-254 does not reach — a PUT goes to
            // `RenderMaterialsPutCap`, and the status that handler sets is
            // overwritten at 262. Ferroan refuses the write because it cannot
            // do it, loudly rather than with a 200 that wrote nothing.
            "PUT" => {
                tracing::warn!(
                    agent = %exchange.agent_id,
                    body_bytes = exchange.body.len(),
                    "the RenderMaterials PUT is not ported; the write is dropped"
                );
                status(StatusCode::NOT_FOUND, Vec::new())
            }
            _ => status(StatusCode::NOT_FOUND, Vec::new()),
        }
    }

    /// `RenderMaterialsGetCap` (750-782): the whole store, cached thirty
    /// seconds, under the module's own lock.
    ///
    /// The pin sets no status and no content type, so the answer is a 200 with
    /// the default MIME beside the cached document. `CacheGet` is never null on
    /// this path — 756-779 always assigns it, at 778 — so the
    /// `?? GetPutEmptyResponseBytes` at 780 is unreachable and the constant at
    /// 68 is the PUT's own answer (732) rather than the GET's; whether the
    /// document a first GET on an empty store computes is nevertheless the same
    /// bytes is measured, not assumed, by `empty-get` in
    /// `fixtures/materials-cap/cases.json`.
    fn get(&self) -> CapAnswer {
        let now = (self.now)();
        let Ok(mut store) = self.store.lock() else {
            return poisoned();
        };
        status(StatusCode::OK, store.get_cap_reply(now))
    }

    /// `RenderMaterialsPostCap` (473-551): the subset a request names.
    ///
    /// Three failures answer a 400 with no body, and each is the pin's own: a
    /// body that is not LLSD XML (476-484), and a `Zipped` element that will not
    /// inflate (the `catch` at 534-539, which also covers the bound this file
    /// adds). A request with no `Zipped` key at all is not a failure — 488's
    /// `TryGetValue` falls through to 542 and answers the empty array's
    /// encoding — and neither is an element that is not a binary, which 515-523
    /// skips with a log line and carries on.
    fn post(&self, body: &[u8]) -> CapAnswer {
        let request = match parse_request(body) {
            Ok(request) => request,
            Err(_) => return status(StatusCode::BAD_REQUEST, Vec::new()),
        };
        // 478 casts to `OSDMap`, so a document that parses and is not a map
        // throws inside the `try` at 476 and the `catch` at 480-484 answers a
        // 400 — which 262 then overwrites (TB467).
        let Some(map) = request.as_map() else {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        };
        // 488: `TryGetValue` falls through when the key is absent and the reply
        // is the empty array's, which is the constant at 68 and not a 400. A key
        // that is *present* is the other case, and what its type decides is
        // measured rather than assumed (`zipped_element` in
        // `fixtures/materials-cap/cases.json`): `AsBinary` at 491 answers four
        // bytes for an integer, five for a string, zero for an array and three
        // for a binary, so each of those reaches 495 **inside** the `try` at 493
        // and the `catch` at 534 sets the 400. A **map** is the one kind that
        // throws — `InvalidCastException`, measured — and 491 sits outside the
        // `try`, so the throw leaves the handler, skips 262 with it and reaches
        // `SimpleStreamHandler.Handle`'s `catch` at 98-101, which answers 500 and
        // logs nothing (TB468). `Llsd::get` answers Undef for an absent key
        // and a present one with no value, so the key's presence is the test and
        // not its value; [`Llsd::as_binary`] answers an empty slice for a map,
        // which the inflate below refuses the same way.
        let Some(zipped) = map.get("Zipped") else {
            return self.reply_empty();
        };
        // One hold over the read and the reply the read decides. The pin holds
        // `materialslock` per element inside its loop (504-525) and not over the
        // compress at 544; a store that changed between the two would answer a
        // document no single moment held, and Ferroan reads the store once.
        let Ok(store) = self.store.lock() else {
            return poisoned();
        };
        let inner = match store.inflate(zipped.as_binary()) {
            Ok(inner) => inner,
            // 534-539, and the bound's refusal reports `materials.zipped-bytes`
            // inside `inflate` before it gets here.
            Err(_) => return status(StatusCode::BAD_REQUEST, Vec::new()),
        };
        // 496: an element that is not an array is skipped whole, and the reply
        // is the empty array's.
        if !inner.is_array() {
            return self.zipped_locked(&store, &Llsd::Array(vec![]));
        }
        let wanted = to_osd_row_ids(inner.as_array());
        // Ferroan's bound. The pin counts nothing at 495-531, so a request may
        // name as many ids as its body carries; the refusal is reported as
        // `materials.request-ids` inside the check and answers the same 400 the
        // pin's own decode failure does.
        if !request_ids_within_bound(wanted.len()) {
            return status(StatusCode::BAD_REQUEST, Vec::new());
        }
        let array = store.reply_array(Some(&wanted));
        self.zipped_locked(&store, &array)
    }

    /// The reply an empty request gets: `ZCompressOSD(new OSDArray(), false)`
    /// (542-545) over no rows, which is the twelve bytes the constant at 68
    /// carries inside its own `<binary>`.
    fn reply_empty(&self) -> CapAnswer {
        let Ok(store) = self.store.lock() else {
            return poisoned();
        };
        self.zipped_locked(&store, &Llsd::Array(vec![]))
    }

    /// 542-545: compress the array and write it as the cap's own document, with
    /// the store already held. `ZCompressOSD` cannot fail on an array the store
    /// just built, so the error arm is the encoder's own and not the pin's; the
    /// pin has no status for it because it has no failure there.
    fn zipped_locked(&self, store: &MaterialsStore, array: &Llsd) -> CapAnswer {
        match store.zipped_reply(array) {
            Ok(bytes) => status(StatusCode::OK, bytes),
            Err(error) => {
                tracing::warn!(error = %error, "the materials cap could not compress its reply");
                status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
            }
        }
    }
}

/// `new(elem.AsBinary(), 0)` (502), for one element of the request's array.
///
/// `AsBinary` does **not** throw on an element that is not a binary, and it does
/// **not** answer only for one. The `zipped_element` probe in
/// `fixtures/materials-cap/cases.json` measures it on the pin: four bytes for an
/// integer, five for a string, zero for an empty array, three for a short binary,
/// sixteen for a uuid, twenty for a twenty-character string, a null for an absent
/// key, and a **map** the one kind that throws, with an `InvalidCastException`.
///
/// The same rows record what 502's own construction makes of those bytes,
/// and it **throws on none of them**: it reads the array in order and zero-fills
/// to sixteen, so the integer names `00000007-0000-0000-0000-000000000000`, the
/// five-byte string `73657665-6e00-0000-0000-000000000000`, the empty array the
/// nil id and the three-byte binary `01020300-0000-0000-0000-000000000000`.
/// Every element but a map and the absent key therefore names an id, and
/// 515-523 skips the ones the store does not hold.
///
/// [`Llsd::as_binary`] models that call for the three spellings a viewer writes
/// an id in and answers nothing for the fixed-width kinds, so this reads those
/// three and skips the rest. A **binary** of sixteen or more is read from its
/// first sixteen, as the offset argument says; Ferroan's `Uuid::from_slice` would
/// refuse a longer slice, so the slice is taken here instead. A **`<uuid>`**
/// element answers its own sixteen bytes — the `uuid` row — and so names the id
/// it carries, which is what the `post-uuid-id` verb row posts and what this arm
/// exists for: reading the element as a binary alone dropped it, and a viewer
/// that spells an id as a uuid was answered with an empty array and a 200. A
/// **string** of sixteen or more reaches the same read and answers the id of its
/// first sixteen bytes, which the `long-string` row measures on the pin as
/// `30313233-3435-3637-3839-616263646566`.
///
/// The kinds this skips are not a divergence in any reply. What the pin makes of
/// a fixed-width kind's few bytes, and of a short binary or a short string, is an
/// id whose bytes are those and zeros — and no `osmaterial` a grid handed out
/// carries one, so 515-523 skips it there too and the two sides answer the same
/// array. The probe's `id_from_bytes` and `id_threw` columns are that
/// measurement, and
/// `the_element_conversion_agrees_where_it_claims_and_differs_where_it_does_not`
/// in `crates/ferroan-region/tests/materials_cap.rs` compares the two on every
/// row it can: agreement on the two whose bytes reach sixteen and the recorded
/// divergence on the rest. Past the integer the fixed-width kinds are not
/// measured, and nothing here claims them.
///
/// This is called once per element and its results are handed to
/// [`MaterialsStore::reply_array`], which appends one row per id the store
/// holds — so an element naming an id the region does not have contributes
/// nothing, which is 517's `LogWarning` and its commented-out asset-service
/// fallback.
pub fn to_osd_row_ids(array: &[Llsd]) -> Vec<Uuid> {
    array.iter().filter_map(row_id).collect()
}

/// One element of the request's array, as `new(elem.AsBinary(), 0)` (502) reads
/// it: the uuid's own sixteen bytes, or the binary form's first sixteen and
/// nothing at all where there are not sixteen to read.
fn row_id(element: &Llsd) -> Option<Uuid> {
    if let Llsd::Uuid(id) = element {
        return Some(*id);
    }
    Uuid::from_slice(element.as_binary().get(..16)?).ok()
}

fn status(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: DEFAULT_MIME.to_owned(),
        body,
        content_range: None,
    }
}

/// A poisoned store lock. The pin has no equivalent: `materialslock` (59) is a
/// `lock` object and a thread that died inside it takes the next caller with it.
/// Ferroan answers the 500 the pin's own uncaught throw reaches
/// `SimpleStreamHandler.Handle` 98-101 for, and logs it, rather than unwinding
/// the request.
fn poisoned() -> CapAnswer {
    tracing::warn!("the materials store lock was poisoned");
    status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
}

/// The most distinct `osmaterial` assets one region start reads into the store
/// (Q923).
///
/// A Ferroan bound and not a port. The pin counts nothing: `EventManager_OnObjectAddedToScene`
/// (212-219 at Pin10 `7dbaf74dd6`) walks every part of every group the scene
/// admits and [`GetStoredMaterialInFace`](377-435) fetches the asset each face's
/// `MaterialID` names, on the scene-load thread and one after another, so a region
/// whose stored objects reference a thousand materials reads a thousand assets
/// before it answers its first request. This is the count AGENTS.md §6 asks for
/// instead, and it bounds one **pass**: the walk collects to
/// [`MAX_TRACKED_MATERIAL_IDS`] and the pass then fetches no more than this many,
/// leaving the rest on [`MaterialsFill::outstanding`] for the capability's read
/// path to work through. An earlier reading bounded the collection with it as
/// well, which is what made the review's second finding permanent — the ids past
/// the bound were dropped and nothing ever went back for them.
pub const MAX_STARTUP_MATERIAL_ASSETS: usize = 256;

/// The wall time one start's fill may take, [`MAX_STARTUP_MATERIAL_ASSETS`]'s
/// second bound.
///
/// Every fetch carries its own thirty-second timeout (`remote_asset.rs` 104), so
/// a count bound alone still leaves the start waiting on an asset service that
/// accepts and never answers: two and a half hours at the bound above. The
/// ceiling is checked between fetches and not inside one, so the worst case is
/// the ceiling plus that one in-flight timeout.
pub const MAX_STARTUP_FILL: std::time::Duration = std::time::Duration::from_secs(60);

/// The most distinct material ids the capability carries between reads (Q923).
///
/// The figure the start's walk collects to, and the length of the outstanding
/// list [`MaterialsCaps`] works through on each later read. It is larger than
/// [`MAX_STARTUP_MATERIAL_ASSETS`] on purpose: that bound ends one *pass* and
/// this one ends the *carrying*, so a region whose stored objects reference more
/// materials than one pass can fetch still has every id it named on the list for
/// the next read to work through, and only a region referencing more than this
/// many has ids the start's walk does not reach at all — which is the review's
/// second finding, the face behind two hundred and fifty six dead references that
/// no reply ever named again, and its third, the face behind one thousand and
/// twenty four that the *collection* bound cut.
///
/// A cut at this figure leaves one id and one flag rather than a remainder list:
/// [`MaterialsFill::cut_at`] is the last id the bound took, the scene's mark holds
/// it, and [`MaterialsCaps::resolve_pending`] walks the scene from it on the next
/// read that has nothing else to resolve. A region naming this many or more
/// distinct ids is always cut, so its mark is never cleared and every quiet read
/// walks once more; one walk costs at most this many ids and at most this many
/// fetches, bounded as the read's own fetch leg is by [`MAX_CONTINUATION_FILL`].
///
/// The pin counts nothing here either: 212-219 walks every part of every group
/// the scene admits and 392 attempts the lookup for each id it meets.
pub const MAX_TRACKED_MATERIAL_IDS: usize = 1024;

/// How many times the capability fetches one outstanding material id before it
/// gives up on it (Q923).
///
/// AGENTS.md §6 names retries among the sizes to bound and the continuation is a
/// retry: an asset the service refused once is refused again on the next read,
/// and without a figure a region holding a thousand dead references would spend a
/// thousand fetches on every request for the life of the region. The pin has no
/// such figure because it has no such loop — 392 attempts the lookup once on the
/// scene-load thread and 396 returns from that face on a miss — so a material
/// whose asset is absent is absent for the life of the region there rather than
/// re-asked about. Giving up here is not a refusal: the id leaves the list, the
/// store answers the empty document for it as it did before, and a later restart
/// reads it again from the parts.
pub const MAX_TRACKED_MATERIAL_ATTEMPTS: u8 = 3;

/// The wall time one capability read may spend resolving outstanding material
/// ids (Q923).
///
/// [`MAX_TRACKED_MATERIAL_IDS`] is not enough on its own: every fetch carries its
/// own thirty-second timeout (`remote_asset.rs` 104), so a thousand outstanding
/// ids against an asset service that accepts and never answers is a request that
/// hangs for hours. The ceiling is checked between fetches and not inside one, so
/// the worst case is the ceiling plus that one in-flight timeout, and the ids it
/// leaves are carried to the next read rather than dropped — which is the
/// difference between this and [`MAX_STARTUP_FILL`], whose ceiling ends the
/// start's fill for good.
pub const MAX_CONTINUATION_FILL: std::time::Duration = std::time::Duration::from_secs(2);

/// Why one start's fill stopped before it ran out of groups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FillStop {
    /// The walk named [`MAX_TRACKED_MATERIAL_IDS`] distinct ids, so the ids of
    /// the parts it went on to read are not carried.
    Collected,
    /// The pass fetched [`MAX_STARTUP_MATERIAL_ASSETS`] distinct ids. The ids it
    /// left are on [`MaterialsFill::outstanding`], not lost.
    Count,
    /// [`MAX_STARTUP_FILL`] elapsed before the fetches were done. The ids it left
    /// are on [`MaterialsFill::outstanding`], not lost.
    Time,
}

/// What one start's fill of the store found and did with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialsFill {
    /// Distinct non-nil material ids the walk named and the store did not already
    /// hold, in the order it met them. An id a part's own attribute adopted at 348
    /// and a face of the same or a later part then names is 386-389's already-held
    /// case, and it is not counted here because it is not fetched.
    pub named: usize,
    /// How many of those the asset service answered with an asset
    /// (`GetStoredMaterialInFace` 392-397).
    pub answered: usize,
    /// How many of those decoded to a record the store now holds (422-432).
    pub stored: usize,
    /// How many decoded to an ordinary diffuse face, which 413-420 clears the
    /// face's id for and stores nothing.
    pub cleared: usize,
    /// How many `{ID, Material}` elements the parts' own `OpenSim`/`Materials`
    /// attributes contributed, before any asset was fetched (348).
    pub adopted: usize,
    /// The distinct ids the walk named and this pass did not fetch, in the order
    /// it met them (Q923). [`MaterialsCaps`] carries them and works through them
    /// on the next read, which is what makes [`FillStop::Count`] and
    /// [`FillStop::Time`] the end of a pass rather than the end of the region's
    /// chance. Empty when the walk ran to the end of the groups, and also when
    /// [`FillStop::Collected`] cut them: an id the collection bound dropped is
    /// dropped and not carried, because the bound is on what is carried. What that
    /// cut leaves instead is [`MaterialsFill::cut_at`], Q923's third finding.
    pub outstanding: Vec<Uuid>,
    /// [`None`] when the walk ran to the end of the groups.
    pub stopped: Option<FillStop>,
    /// The last distinct id [`MAX_TRACKED_MATERIAL_IDS`] took, when it cut
    /// ([`FillStop::Collected`] and Q923's third finding).
    ///
    /// The ids past the cut are not on [`MaterialsFill::outstanding`] and no list
    /// holds them, so what the bound leaves behind is this one id: the start hands
    /// it to `TerrainFrame::note_material_cut`, and the capability's read path
    /// walks the scene from it on the next read that has nothing else to resolve.
    /// `None` whenever the walk ran to the end, and also under
    /// [`FillStop::Count`] and [`FillStop::Time`], whose remainders are already
    /// carried and need no mark.
    pub cut_at: Option<Uuid>,
}

/// The region start's fill of the store, and the half of the pin's first fill
/// Ferroan has a path for.
///
/// `AddRegion` (99) hangs `EventManager_OnObjectAddedToScene` on the scene and
/// 212-219 walks every part of every group it admits, so a region that restores
/// its stored objects fills `m_Materials` before the first viewer arrives and
/// both handlers serve what the parts reference. This is that walk:
/// `GetStoredMaterialsInPart` (339-372) over the faces it reads, the default
/// texture at 355-358 and then each non-null `FaceTextures` entry at 361-364,
/// each face's id fetched at 392 and added to the collection at 430.
///
/// Five divergences are recorded rather than reproduced.
///
/// **The `DynAttrs` migration is half-ported.** `GetStoredMaterialsInPart` runs
/// `GetLegacyStoredMaterialsInPart` (269-334) first, at 348 and before the first
/// face, which reads a part's `OpenSim`/`Materials` dictionary, removes the
/// attribute and marks the part changed. Ferroan reads and adopts — the pairs
/// come from [`legacy_entries`](ferroan_scene::materials_store::legacy_entries)
/// and [`MaterialsStore::adopt_legacy`] decodes them exactly as 306-329 does —
/// but it cannot write the part back: a group this path sees is a snapshot, so
/// the `RemoveStore` at 287 and the change flag at 288 have nowhere to go and
/// the attribute stays in the row for the next start to read again. Adoption is
/// idempotent for that reason rather than despite it, 311-312 skipping an id the
/// store already holds, so re-reading costs a decode and stores nothing twice.
///
/// **A cleared face keeps its id.** 413-420 sets `face.MaterialID` to the nil
/// UUID, re-encodes the part's texture entry and raises `HasGroupChanged`, so the
/// face stops referencing the ordinary diffuse asset. Ferroan's loaded part is
/// already in the frame and this path cannot write to it, so the face keeps the
/// id. The store answers the same way either way — 413-420 stores nothing — so a
/// GET and a POST for that id return no row on both sides; what differs is the
/// part's own texture entry, which still names an asset the region does not
/// serve.
///
/// **The lock is not held across the fetch.** The pin takes `materialslock` at
/// 384 and holds it through 392's fetch to 430's insert, so no reader sees the
/// collection mid-fill. A Rust caller cannot hold a `std::sync::Mutex` across an
/// `await`, and the store's own documentation names that as the reason the holder
/// guards it. Nothing observes the difference: the fill runs inside `stage_caps`,
/// before the cap listener is built, so no request can reach the store while it
/// is being filled.
///
/// **A null asset service stores nothing.** 392 calls `m_scene.AssetService.Get`
/// and a null service throws there, out of the event and into the scene's
/// object-add path. Ferroan answers `None` from [`AssetClient::new`] for an unset
/// `asset_server_uri` and fills nothing, which is the degraded region the pin's
/// throw does not produce and the one AGENTS.md §6 asks for instead.
///
/// **The refcount counts ids and the pin's counts faces.** 386-389 is the
/// already-held branch — `if (m_Materials.ContainsKey(id)) { m_MaterialsRefCount[id]++; return false; }` — so a second face naming a material the collection
/// already holds raises its count and fetches nothing, and 421-431 inserts at a
/// count of 1 or raises it. `m_MaterialsRefCount[id]` is therefore the number of
/// referencing faces. This walk dedups on `seen`, and drops an id the collection
/// already holds before it collects one, so the *fetch* behaviour is the pin's on
/// both of its counts: 386-389 fetches nothing a second time, and nothing an
/// attribute carried at 348. Two shares of the count are the walk's own. A
/// material the fill stores through 392 keeps a count of 1 however many faces name
/// it. And an id an attribute adopted and a face then names is dropped here
/// without a fetch, so it keeps the 0 323 gave it where 388 would have raised it —
/// the same share [`MaterialsCaps::resolve_pending`] takes when it drops an
/// already-held id. Neither is read by a ported path: the count is read only by
/// [`MaterialsStore::remove`], whose callers `RemoveMaterial` (853-871) and
/// `RemoveMaterialsInFace` (456-471) belong to Q960, and `RemoveMaterial` deletes
/// only at exactly zero, so a part removal would delete a material other faces
/// still reference. Raising it for the dropped id needs the walk to remember which
/// ids 348 adopted, which is a `ferroan-scene` decision for whoever ports the
/// removal. [`MaterialsStore::decode_asset`] does raise for an id it already holds
/// (417-421) — that is 388's increment and not a refusal, and the walk no longer
/// reaches it for an id the collection holds.
///
/// Every size on this path is bounded from outside: the groups and the parts by
/// the object loader's own `MAX_REGION_OBJECTS` and `MAX_LINKSET_PRIMS`, the
/// faces by `MAX_FACES`, each texture blob by `MAX_TEXTURE_BYTES` (`from_bytes`
/// refuses a longer one and the walk skips it), each asset body by
/// `MAX_ASSET_BODY`, the `{ID, Material}` pairs one part's attribute may
/// contribute by
/// [`MAX_LEGACY_ENTRIES_PER_PART`](ferroan_scene::materials_store::MAX_LEGACY_ENTRIES_PER_PART),
/// the distinct ids one pass collects by [`MAX_TRACKED_MATERIAL_IDS`], this pass's
/// own fetches and wall time by [`MAX_STARTUP_MATERIAL_ASSETS`] and
/// [`MAX_STARTUP_FILL`], and the read that resolves what this pass left by
/// [`MAX_CONTINUATION_FILL`] and [`MAX_TRACKED_MATERIAL_ATTEMPTS`]. The walk is
/// sequential and on the start's own task; it starts no thread and no task of its
/// own. No bound on it ends the region's chance either: what a pass does not
/// reach is on [`MaterialsFill::outstanding`], which is what makes the two figures
/// above cut a pass and not the fill, and what the collection bound cuts is on
/// [`MaterialsFill::cut_at`] — one id standing in for the remainder list Q923's
/// third finding refused to keep, and the cursor the read path's walk starts after.
pub async fn fill_stored_objects(
    store: &Mutex<MaterialsStore>,
    groups: &[ferroan_scene::ObjectGroup],
    assets: Option<&crate::remote_asset::AssetClient>,
) -> MaterialsFill {
    fill_stored_objects_with_clock(store, groups, assets, region_clock()).await
}

/// [`fill_stored_objects`] over an explicit clock, for a test that has to cross
/// [`MAX_STARTUP_FILL`]. The reading is the region's own — `region_clock`,
/// monotonic seconds since this process's first reading — and the bound is a
/// difference between two of its readings, the shape the module's other clock is
/// and the one `Util.GetTimeStamp` has (`Util.cs` 3678-3682).
///
/// `assets` is [`None`] for a region with no `asset_server_uri`, and the walk
/// runs anyway: the pin's own order is [`GetLegacyStoredMaterialsInPart`]'s store
/// at 322 before [`GetStoredMaterialInFace`]'s fetch at 392, so an embedded
/// material is in the collection whether or not the asset service is there
/// (`AvatarFactoryModule`'s sibling case, Q923's second finding). What the fetch
/// loop needs the client for is skipped, and nothing is carried on
/// [`MaterialsFill::outstanding`], because a region with no client has no path
/// that could resolve a carried id either.
pub async fn fill_stored_objects_with_clock(
    store: &Mutex<MaterialsStore>,
    groups: &[ferroan_scene::ObjectGroup],
    assets: Option<&crate::remote_asset::AssetClient>,
    now: Now,
) -> MaterialsFill {
    let mut fill = MaterialsFill::default();
    let started = now();
    let mut seen = std::collections::HashSet::new();
    let mut ids: Vec<Uuid> = Vec::new();

    // 339-372 over every part of every group.
    'walk: for group in groups {
        for part in &group.parts {
            // `new Primitive.TextureEntry(part.Shape.TextureEntry)` (344), and
            // the two bails above it at 341-346: a null shape, and the null the
            // constructor is tested for. Neither can happen to a part Ferroan
            // holds — the shape is a field of it and a constructor cannot return
            // null — so what is left is a blob that will not parse, which
            // `Shape.Textures` turns into `new TextureEntry(UUID.Zero)` and which
            // names no material id here. 348 runs for that part too, so the
            // attribute is read whether or not the texture decoded.
            let entry = ferroan_types::TextureEntry::from_bytes(&part.shape.texture).ok();
            // 348: `bool partchanged = GetLegacyStoredMaterialsInPart(part);`, and
            // it runs before the faces at 352, so an id the part's own
            // `OpenSim`/`Materials` attribute carries is in the collection by the
            // time 386 asks about it and 392 never fetches that asset.
            let legacy = ferroan_scene::materials_store::legacy_entries(part.dyn_attrs.as_ref());
            if !legacy.is_empty() {
                let mut legacy = legacy;
                let Ok(mut guard) = store.lock() else {
                    // As in the fetch loop below: a thread that died inside the
                    // lock takes the next caller with it, so the fill stops and
                    // logs rather than failing the start.
                    tracing::warn!("the materials store lock was poisoned during the startup fill");
                    break 'walk;
                };
                let before = guard.len();
                guard.adopt_legacy(&mut legacy);
                fill.adopted += guard.len() - before;
            }
            // 355-358 reads the default texture first and 361-364 each present
            // face after it. A face the wire left out is null at the pin and
            // `None` here, and contributes nothing on either side; the default
            // face's own id is inherited by the faces that do not carry the
            // attribute, which is what `TextureFaceView` answers. The nil id is
            // dropped by the reader, as 378 drops it.
            let named: Vec<Uuid> = entry
                .as_ref()
                .map(ferroan_scene::materials_store::texture_material_ids)
                .unwrap_or_default();
            for id in named {
                if !seen.insert(id) {
                    continue;
                }
                // 386-389, and the reason `ids` is a list of the ids this pass means
                // to fetch and not of every id it meets. 348 ran for this part
                // above, so a material the part's own `OpenSim`/`Materials` attribute
                // carried is in the collection already, and the pin's face asks 386
                // before 392 and returns without a request. Collecting it anyway
                // would ask the asset service for an asset the pin never asks for and
                // spend one of [`MAX_STARTUP_MATERIAL_ASSETS`]' 256 on it, which is
                // the fetch bound's whole budget; dropping it here instead keeps that
                // figure a count of fetches, because nothing between the bound below
                // and the fetch is skipped. [`MaterialsCaps::resolve_pending`] drops
                // an already-held id the same way and for the same reason, so the
                // start's leg and the read's leg agree.
                let held = match store.lock() {
                    Ok(store) => store.get(id).is_some(),
                    Err(poison) => poison.into_inner().get(id).is_some(),
                };
                if held {
                    continue;
                }
                if ids.len() >= MAX_TRACKED_MATERIAL_IDS {
                    // The walk goes on rather than ending: a part later in the
                    // groups still contributes the entries its own attribute
                    // carries at 348, and only the ids are cut. Reported once,
                    // for the first id the bound cut and not once per id, because
                    // a region a hundred thousand prims deep would otherwise log
                    // a hundred thousand lines for one figure.
                    if fill.stopped.is_none() {
                        fill.stopped = Some(FillStop::Collected);
                        // Q923's third finding: the cut leaves one id and one flag
                        // rather than a remainder list. `ids` has stopped growing
                        // here, so its last element is the last id the bound took
                        // and the cursor the read path's walk starts after.
                        fill.cut_at = ids.last().copied();
                        ferroan_diag::drop_bound(
                            ferroan_diag::MATERIALS_TRACKED_IDS,
                            ferroan_diag::Kind::Hard,
                            MAX_TRACKED_MATERIAL_IDS as u64,
                            (ids.len() + 1) as u64,
                            "RenderMaterials",
                        );
                    }
                    continue;
                }
                ids.push(id);
            }
        }
    }

    fill.named = ids.len();
    // 392 needs an asset service and a region with no `asset_server_uri` has
    // none, so the fetch loop is the whole of what is skipped and the walk above
    // — the legacy adoption at 348 and the collection at 355-364 — is all of it.
    // Nothing goes on `outstanding` either, and the reason is not that the
    // capability declines the work — it does not. Its no-client leg takes what
    // it can reach: the embedded references the admission queue holds, and, since
    // Q923's fifth finding, the scene's own references past the cut mark, of
    // which again only the embedded. A **bare** id is what a carried list would
    // hold and what nothing can resolve, because 392 is the only thing that
    // resolves one and there is no service to answer it, so carrying one would
    // move it rather than serve it. The pin's null `AssetService` throwing at 392
    // after it stored the embedded value at 322 is the same store and no debt.
    let Some(assets) = assets else {
        return fill;
    };
    for (index, id) in ids.iter().copied().enumerate() {
        // One pass, bounded twice over: the count and the clock. What the pass
        // leaves is carried on [`MaterialsFill::outstanding`] and not dropped,
        // which is the difference between this loop ending and the region losing
        // every reference past it (Q923's second finding).
        //
        // The count is the index and not a second figure: nothing between here and
        // the fetch is skipped, so the id at `index` is the `index`th the pass has
        // started fetching and a counter beside it would only be a name for the
        // same number.
        let counted = index >= MAX_STARTUP_MATERIAL_ASSETS;
        let timed = now() - started >= MAX_STARTUP_FILL.as_secs_f64();
        if counted || timed {
            if fill.stopped.is_none() {
                fill.stopped = Some(if counted {
                    FillStop::Count
                } else {
                    FillStop::Time
                });
            }
            fill.outstanding = ids[index..].to_vec();
            ferroan_diag::drop_bound(
                ferroan_diag::MATERIALS_STARTUP_ASSETS,
                ferroan_diag::Kind::Hard,
                MAX_STARTUP_MATERIAL_ASSETS as u64,
                fill.outstanding.len() as u64,
                "RenderMaterials",
            );
            break;
        }
        // 392-397: a null answer, an asset whose data is null or empty and a
        // transport or decode failure all leave the face's id alone and store
        // nothing. `get_asset` collapses the last two into `Err` and answers
        // `Ok(None)` for a service that does not hold the asset.
        let Ok(Some(data)) = assets.get_asset(id).await else {
            continue;
        };
        fill.answered += 1;
        let Ok(mut guard) = store.lock() else {
            // The pin's `materialslock` is a thread that died inside it and takes
            // the next caller with it; here the fill stops and logs, because a
            // start that cannot read its own store is not worth failing.
            tracing::warn!("the materials store lock was poisoned during the startup fill");
            break;
        };
        match guard.decode_asset(id, &data) {
            DecodedAsset::Stored(_) => fill.stored += 1,
            DecodedAsset::Cleared => fill.cleared += 1,
            DecodedAsset::Missing => {}
        }
    }
    fill
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::http::StatusCode;
    use uuid::Uuid;

    use ferroan_client::{CapExchange, CapGrantSet};
    use ferroan_config::Config;
    use ferroan_diag::{MATERIALS_REQUEST_IDS, MATERIALS_ZIPPED_BYTES};
    use ferroan_llsd::{Llsd, Map, from_xml, to_binary, to_xml};
    use ferroan_scene::materials::{
        EMPTY_MATERIALS_RESPONSE, FaceMaterial, z_compress_osd, z_decompress_to_osd,
    };
    use ferroan_scene::materials_store::{
        DecodedAsset, GET_CACHE_SECONDS, MAX_REQUEST_IDS, MAX_ZIPPED_BYTES, MaterialsStore,
    };

    use super::*;

    /// A cap over an empty store, reading a clock the test moves by hand.
    fn wired() -> (
        Arc<MaterialsCaps>,
        Arc<Mutex<f64>>,
        Arc<Mutex<MaterialsStore>>,
    ) {
        let now = Arc::new(Mutex::new(0.0f64));
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let ticker = Arc::clone(&now);
        let caps = Arc::new(MaterialsCaps::with_clock(
            Arc::clone(&store),
            Arc::new(move || *ticker.lock().unwrap()),
        ));
        (caps, now, store)
    }

    /// One material and the bytes its asset carries (Q923).
    ///
    /// The id is the face's own `gen_id` over a `normal_map_id` the caller picks,
    /// so one byte distinguishes one material from another without a fixture, and
    /// the bytes are `to_asset_bytes`'s — the same encoding the store decodes and
    /// the pin's asset service hands over at 392. The continuation tests need the
    /// pair separately: one material goes to the mock service and the other goes
    /// into the store already held.
    fn material_asset(byte: u8) -> (Uuid, Vec<u8>) {
        let mut face = FaceMaterial {
            normal_map_id: Uuid::from_bytes([byte; 16]),
            ..FaceMaterial::default()
        };
        face.gen_id();
        (face.id, face.to_asset_bytes())
    }

    /// One legacy material, stored the way the asset service would hand it over:
    /// the face names an `osmaterial` asset by its content hash and the store
    /// decodes those bytes (`GetStoredMaterialInFace` 377-435).
    fn store_material(store: &mut MaterialsStore, byte: u8) -> Uuid {
        let (id, data) = material_asset(byte);
        match store.decode_asset(id, &data) {
            DecodedAsset::Stored(stored) => {
                assert_eq!(stored.id, id);
                id
            }
            other => panic!("{other:?} for a material asset"),
        }
    }

    /// One material, stored through the region's own store handle.
    fn store_material_at(caps: &MaterialsCaps, byte: u8) -> Uuid {
        let store = caps.store();
        let mut guard = store.lock().unwrap();
        store_material(&mut guard, byte)
    }

    fn exchange(name: &str, method: &str, body: Vec<u8>) -> CapExchange {
        CapExchange {
            name: name.to_owned(),
            path: "/materials".to_owned(),
            method: method.to_owned(),
            query: String::new(),
            range: None,
            body,
            agent_id: Uuid::nil(),
            peer: None,
        }
    }

    /// The viewer's request: one LLSD map whose `Zipped` element carries the
    /// array, compressed the way 796-803 compresses it.
    fn request(array: &[Llsd]) -> Vec<u8> {
        let mut map = Map::new();
        map.insert(
            "Zipped".to_owned(),
            Llsd::Binary(z_compress_osd(&Llsd::Array(array.to_vec())).unwrap()),
        );
        to_xml(&Llsd::Map(map))
    }

    /// The answer's rows, inflated the way 508-513 reads them.
    fn rows_of(body: &[u8]) -> Vec<Llsd> {
        let document = from_xml(body).unwrap();
        let zipped = document.get("Zipped").as_binary().to_vec();
        let inner = z_decompress_to_osd(&zipped, MAX_ZIPPED_BYTES).unwrap();
        inner.as_array().to_vec()
    }

    fn id_of(row: &Llsd) -> Uuid {
        Uuid::from_slice(row.get("ID").as_binary()).unwrap()
    }

    /// One bound's readout count for one action, read out of a `ferroan-diag`
    /// snapshot.
    ///
    /// The three actions a bound in this module takes report under three labels
    /// — `refuse` for a request the capability turns down, `drop` for work the
    /// bound refuses to carry and `delay` for a pass the time bound ends — and
    /// each is a separate series on the same metric, so a test that counts one has
    /// to name it. A bound that was never crossed has no series at all, which
    /// reads as `0` here and is the figure a "not reported" assertion wants.
    fn hit_count(snapshot: &str, limit: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The crate's test gate, held by both startup-bound tests.
    ///
    /// `ferroan_diag`'s counters are process-global and each of the two tests reads
    /// one across a `drop_bound`, so neither may run while the other does: one's
    /// crossing would land inside the other's two snapshots and be counted as its
    /// own. The gate is [`crate::region_restart::test_gate`]'s and not a new one,
    /// because it is the gate this crate's tests already hold for exactly that
    /// reason and its own doc gives the shape — a `tokio` mutex and not `std`'s,
    /// since a `std` guard held across an await parks the runtime worker the test's
    /// own fill is about to need. `clippy::await_holding_lock` refuses the same
    /// shape, which is how the first cut of this helper was caught.
    async fn startup_bound_turn() -> tokio::sync::MutexGuard<'static, ()> {
        crate::region_restart::test_gate().await
    }

    /// One stored part whose default face names one material, the shape
    /// `load_stored_objects` leaves behind and [`fill_stored_objects`] walks.
    fn part_naming(material: Uuid) -> ferroan_scene::ObjectPart {
        let mut entry = ferroan_types::TextureEntry::new(ferroan_types::WHITE_TEXTURE);
        entry.apply_default(&ferroan_types::TextureFaceSet {
            material_id: Some(material),
            ..Default::default()
        });
        let mut part = ferroan_scene::blank_part();
        part.shape.texture = entry.to_bytes();
        part
    }

    /// An asset client whose every fetch fails. The startup walk's fetch loop and
    /// the continuation's both answer `Err` from every id and store nothing, which
    /// is what lets the two bound tests below assert about the walking and the
    /// carrying alone and not about a service that answered.
    ///
    /// A port nothing listens on answers the same `Err`, and it cost the two bound
    /// tests their verdict on Windows: there a refused connection to a closed
    /// loopback port takes about two seconds, so the thirty fetches that fit
    /// inside [`MAX_STARTUP_FILL`]'s sixty-second ceiling ended the pass at
    /// [`FillStop::Time`] where both tests read a count or a collection bound, and
    /// 994 ids stood where 768 were wanted (PR #1252's `checks (windows-latest)`
    /// leg). A listener that takes every connection and closes it fails the same
    /// fetches in microseconds, so what those tests measure is the bound and not
    /// the host.
    ///
    /// One task for the whole test and not one per connection: the fetch loop is
    /// sequential, so the listener takes a connection, closes it and takes the
    /// next, and the task ends with the test's own runtime.
    async fn dead_asset_client() -> crate::remote_asset::AssetClient {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let base = format!("http://{}", listener.local_addr().expect("the bound port"));
        tokio::spawn(async move {
            loop {
                let Ok((socket, _peer)) = listener.accept().await else {
                    break;
                };
                // Closed unread, which reaches the client as a reset or as the end
                // of the stream either way: the fetch loop's `Err` leg, which is
                // what a refused connection gives it too.
                drop(socket);
            }
        });
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        crate::remote_asset::AssetClient::new(&base, http)
            .expect("a non-empty service uri builds a client")
    }

    /// An asset client over a mock service holding `documents` at
    /// `/assets/{id}`, read the way `remote_asset.rs` asks (Q923).
    ///
    /// The continuation's own copy: `startup.rs`'s `mock_asset_service` is private
    /// to that module's tests, and the two watch different halves of one path —
    /// that one the start's pass over loaded groups, this one the read that
    /// resolves what the pass and the admissions left behind.
    async fn live_asset_client(
        documents: Vec<(Uuid, Vec<u8>)>,
    ) -> crate::remote_asset::AssetClient {
        let (client, _release, _arrived, _requests) = gated_asset_client(documents, false).await;
        client
    }

    /// [`live_asset_client`] over a service that holds every answer until the test
    /// lets it through, with `gate` off for the ordinary case.
    ///
    /// The gate is what turns the overlapping-read case from a race a test hopes
    /// to win into a claim it makes: a request announces itself on the returned
    /// receiver and then waits for the sender before it answers, so the test knows
    /// the pass is parked inside the fetch rather than merely slow. Without it the
    /// two channels are unused and dropped, and the service answers at once.
    ///
    /// The fourth element counts every request the service answered, including the
    /// ones it answered `404` for (Q923's third finding). A walk of the scene is
    /// indistinguishable from any other pass by what it writes — a miss writes
    /// nothing — so the count is what witnesses that a read walked and that a
    /// later read did not.
    async fn gated_asset_client(
        documents: Vec<(Uuid, Vec<u8>)>,
        gate: bool,
    ) -> (
        crate::remote_asset::AssetClient,
        tokio::sync::broadcast::Sender<()>,
        tokio::sync::mpsc::Receiver<()>,
        Arc<std::sync::atomic::AtomicUsize>,
    ) {
        use axum::response::IntoResponse as _;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let base = format!("http://{}", listener.local_addr().expect("the bound port"));
        let served = Arc::new(documents);
        let requests = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        // A clone for the router, because the closure is a `move` one and the test
        // reads the count the service answered through the original.
        let counted = Arc::clone(&requests);
        let (arrived_tx, arrived_rx) = tokio::sync::mpsc::channel(1);
        // A broadcast and not an `mpsc`: every request subscribes its own
        // receiver, and an `mpsc::Receiver` is not `Clone` for the router to hand
        // one to each. The sender the test holds is a clone, so the router keeps
        // one of its own and the test can still send the release.
        let (release_tx, _release_rx) = tokio::sync::broadcast::channel::<()>(1);
        let release_sender = release_tx.clone();
        let app = axum::Router::new().route(
            "/assets/{id}",
            axum::routing::get(
                move |axum::extract::Path(id): axum::extract::Path<String>| {
                    let served = Arc::clone(&served);
                    let arrived_tx = arrived_tx.clone();
                    let release_tx = release_tx.clone();
                    let requests = Arc::clone(&counted);
                    let mut release_rx = release_tx.subscribe();
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        if gate {
                            arrived_tx.send(()).await.expect("the test is watching");
                            let _ = release_rx.recv().await;
                        }
                        let Ok(asset) = Uuid::parse_str(&id) else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        let Some((_, data)) = served.iter().find(|(held, _)| *held == asset) else {
                            return axum::http::StatusCode::NOT_FOUND.into_response();
                        };
                        let asset = ferroan_services::Asset {
                            id: asset,
                            name: "osmaterial".to_owned(),
                            description: String::new(),
                            type_code: 0,
                            local: false,
                            temporary: false,
                            creator_id: Uuid::nil().to_string(),
                            flags: 0,
                            data: data.clone(),
                            upload_attempts: 0,
                        };
                        (
                            axum::http::StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "text/xml")],
                            ferroan_services::encode_asset(&asset),
                        )
                            .into_response()
                    }
                },
            ),
        );
        tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("the asset service serves");
        });
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        (
            crate::remote_asset::AssetClient::new(&base, http)
                .expect("the service uri builds a client"),
            release_sender,
            arrived_rx,
            requests,
        )
    }

    /// A capability over `store` with an explicit clock, an asset service and the
    /// ids a pass left outstanding (Q923) — the shape the continuation's tests
    /// take, and one that needs no frame because the ids arrive already named.
    fn wired_to(
        store: Arc<Mutex<MaterialsStore>>,
        assets: Option<crate::remote_asset::AssetClient>,
        outstanding: Vec<Uuid>,
        now: Now,
    ) -> Arc<MaterialsCaps> {
        Arc::new(MaterialsCaps::with_source(
            store,
            None,
            assets,
            outstanding,
            now,
        ))
    }

    /// A clock that never moves. [`MaterialsCaps::with_source`] takes one for the
    /// same reason [`MaterialsCaps::with_clock`] does — the thirty-second window
    /// at 756 and [`MAX_CONTINUATION_FILL`] are both measured against it — and a
    /// test that crosses neither needs one that stays put rather than one it can
    /// push.
    fn still_clock() -> Now {
        Arc::new(|| 0.0)
    }

    /// A clock that reads one more second on every reading (Q923).
    ///
    /// The shape [`the_startup_fill_stops_at_the_time_bound_and_reports_it`] uses,
    /// taken here because [`resolve_pending`] reads the clock once for the start of
    /// the pass and once per id, so the reading that trips the bound is the
    /// figure's own number plus one.
    fn ticking_clock() -> (Arc<std::sync::atomic::AtomicU64>, Now) {
        let reads = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counted = Arc::clone(&reads);
        (
            reads,
            Arc::new(move || counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as f64),
        )
    }

    #[tokio::test]
    async fn a_get_over_an_empty_store_answers_the_pins_constant() {
        let (caps, _now, _store) = wired();
        let answer = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "GET", Vec::new()))
            .await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.content_type, DEFAULT_MIME);
        // 778's `CacheGet` over an empty `m_Materials`, which is the constant at
        // 68 and not a document this file builds.
        assert_eq!(answer.body, EMPTY_MATERIALS_RESPONSE);
    }

    #[tokio::test]
    async fn a_get_answers_what_the_store_holds_and_caches_it_for_thirty_seconds() {
        let (caps, now, _store) = wired();
        let empty = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "GET", Vec::new()))
            .await
            .body;
        let low = store_material_at(&caps, 9);
        *now.lock().unwrap() = 29.0;
        assert_eq!(
            caps.handle(exchange(RENDER_MATERIALS_CAP, "GET", Vec::new()))
                .await
                .body,
            empty,
            "756: inside the window the cached document answers again"
        );
        *now.lock().unwrap() = 31.0;
        let fresh = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "GET", Vec::new()))
            .await
            .body;
        assert_ne!(fresh, empty);
        // The answer and what is stored: one row, keyed by the asset's own id,
        // carrying the seventeen keys `toOSD` (254-285) writes.
        let rows = rows_of(&fresh);
        assert_eq!(rows.len(), 1);
        assert_eq!(id_of(&rows[0]), low);
        assert_eq!(rows[0].get("Material").as_map().unwrap().len(), 17);
    }

    #[tokio::test]
    async fn a_post_answers_the_ids_it_named_in_the_order_it_named_them() {
        let (caps, _now, _store) = wired();
        let low = store_material_at(&caps, 1);
        let high = store_material_at(&caps, 2);
        // The request names the second id first. 506-513 appends one row per
        // element, so the answer follows the viewer's order and not the store's.
        let body = request(&[
            Llsd::Binary(high.as_bytes().to_vec()),
            Llsd::Binary(low.as_bytes().to_vec()),
        ]);
        let answer = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "POST", body))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let rows = rows_of(&answer.body);
        assert_eq!(rows.len(), 2);
        assert_eq!(id_of(&rows[0]), high);
        assert_eq!(id_of(&rows[1]), low);
        // And the document is the cap's encoder, so a zero is `<integer>0</integer>`.
        assert!(
            answer
                .body
                .starts_with(b"<llsd><map><key>Zipped</key><binary>")
        );
    }

    #[tokio::test]
    async fn a_post_skips_what_it_cannot_decode_and_what_the_store_does_not_hold() {
        let (caps, _now, _store) = wired();
        let held = store_material_at(&caps, 3);
        let unknown = Uuid::from_u128(77);
        let body = request(&[
            // 515-523: an id the region does not hold is skipped with a log line
            // and the asset-service fallback stays commented out.
            Llsd::Binary(unknown.as_bytes().to_vec()),
            // 500-530: the string's bytes reach the read and name an id the store
            // does not hold, and the integer's four are zero-filled into one on the
            // pin and skipped here; 515-523 skips both. Only a map throws out of
            // `AsBinary` itself.
            Llsd::String("not a uuid at all".to_owned()),
            Llsd::Integer(4),
            // 502 zero-fills these eight to sixteen, names an id the store does not
            // hold, and 515-523 skips it as it skips the two above.
            Llsd::Binary(vec![8u8; 8]),
            Llsd::Binary(held.as_bytes().to_vec()),
        ]);
        let answer = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "POST", body))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let rows = rows_of(&answer.body);
        assert_eq!(rows.len(), 1, "only the id the store holds answers");
        assert_eq!(id_of(&rows[0]), held);
    }

    #[tokio::test]
    async fn a_request_with_no_zipped_key_answers_the_empty_array() {
        let (caps, _now, _store) = wired();
        store_material_at(&caps, 4);
        // 488's `TryGetValue` falls through to 542, so the answer is the empty
        // array's encoding — the same bytes the GET constant carries — and not a
        // 400 and not the store's rows.
        let body = to_xml(&Llsd::Map(Map::new()));
        let answer = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "POST", body))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.body, EMPTY_MATERIALS_RESPONSE);
    }

    #[tokio::test]
    async fn a_body_that_is_not_the_request_map_is_a_bad_request() {
        let (caps, _now, _store) = wired();
        // 476-484: not LLSD XML at all, and LLSD XML that is not a map, which
        // the `(OSDMap)` cast throws on. Both answer a 400 with no body.
        for body in [b"not xml at all".to_vec(), to_xml(&Llsd::Integer(1))] {
            let answer = caps
                .handle(exchange(RENDER_MATERIALS_CAP, "POST", body))
                .await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST);
            assert!(answer.body.is_empty());
            assert!(answer.handled);
        }
    }

    #[tokio::test]
    async fn a_zipped_element_past_the_cap_is_a_bad_request_and_reports_the_limit() {
        let (caps, _now, _store) = wired();
        // A million integers are five bytes each in the headerless binary form,
        // so the plain document is past `MAX_ZIPPED_BYTES` and the stream that
        // carries it is a few kilobytes. The pin inflates without a cap (805-813);
        // Ferroan refuses at the cap and reports the id.
        let plain = to_binary(&Llsd::Array(vec![Llsd::Integer(0); 1_000_000]));
        assert!(plain.len() > MAX_ZIPPED_BYTES);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut encoder, &plain).unwrap();
        let mut map = Map::new();
        map.insert("Zipped".to_owned(), Llsd::Binary(encoder.finish().unwrap()));
        let before = ferroan_diag::metrics();
        let answer = caps
            .handle(exchange(
                RENDER_MATERIALS_CAP,
                "POST",
                to_xml(&Llsd::Map(map)),
            ))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(answer.body.is_empty());
        let after = ferroan_diag::metrics();
        assert_eq!(
            hit_count(&after, MATERIALS_ZIPPED_BYTES, "refuse"),
            hit_count(&before, MATERIALS_ZIPPED_BYTES, "refuse") + 1,
            "the refusal crossed the bound and was not reported"
        );
    }

    #[tokio::test]
    async fn a_post_naming_too_many_ids_is_refused_whole() {
        let (caps, _now, _store) = wired();
        // The pin counts nothing at 495-531, so this is Ferroan's bound and the
        // answer is the same 400 the pin's own decode failure gives rather than a
        // reply trimmed to the first ids.
        let ids: Vec<Llsd> = (0..=MAX_REQUEST_IDS as u128)
            .map(|index| Llsd::Binary(Uuid::from_u128(index).as_bytes().to_vec()))
            .collect();
        assert_eq!(ids.len(), MAX_REQUEST_IDS + 1);
        let before = ferroan_diag::metrics();
        let answer = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "POST", request(&ids)))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        let after = ferroan_diag::metrics();
        assert_eq!(
            hit_count(&after, MATERIALS_REQUEST_IDS, "refuse"),
            hit_count(&before, MATERIALS_REQUEST_IDS, "refuse") + 1
        );
        // One under the bound answers, and answers empty because the store
        // holds none of them.
        let asked: Vec<Llsd> = ids.iter().take(MAX_REQUEST_IDS).cloned().collect();
        let answer = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "POST", request(&asked)))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.body, EMPTY_MATERIALS_RESPONSE);
    }

    #[tokio::test]
    async fn a_put_is_refused_loudly_and_stores_nothing() {
        let (caps, _now, _store) = wired();
        // 553-733 is not ported. The 404 is Ferroan's own and not the pin's
        // `default` arm, which 252-254 does not reach: a PUT goes to the handler,
        // whose 400 at 562 the OK at 262 overwrites, so the pin's observable
        // answer is a 200 that wrote nothing. What Ferroan's must not be is that,
        // so the log line is the record and the store is checked afterwards.
        let answer = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "PUT", request(&[])))
            .await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
        assert!(answer.body.is_empty());
        assert!(answer.handled, "the path is this cap's, so the chain stops");
        assert_eq!(
            caps.handle(exchange(RENDER_MATERIALS_CAP, "GET", Vec::new()))
                .await
                .body,
            EMPTY_MATERIALS_RESPONSE
        );
    }

    #[tokio::test]
    async fn another_name_misses_and_another_verb_answers_the_pins_default() {
        let (caps, _now, _store) = wired();
        // 238's name is not granted and not answered here, so it misses the chain
        // and the services composed beside this one keep their paths.
        let answer = caps
            .handle(exchange("ModifyMaterialParams", "POST", request(&[])))
            .await;
        assert!(!answer.handled);
        // 258-260: `preprocess`'s own default arm, a 404 with no body, and the
        // one status 262 does not overwrite because its arm returns at 260.
        for method in ["DELETE", "OPTIONS", "HEAD", ""] {
            let answer = caps
                .handle(exchange(RENDER_MATERIALS_CAP, method, Vec::new()))
                .await;
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method}");
            assert!(answer.body.is_empty(), "{method}");
            assert!(answer.handled, "{method}");
        }
    }

    #[test]
    fn the_grant_follows_the_modules_own_switch() {
        // 71: `m_enabled = true; // default is enabled`, so an empty
        // configuration grants the name.
        let mut grants = CapGrantSet::default();
        grant(&mut grants, &Config::parse("").unwrap()).unwrap();
        assert!(grants.contains(RENDER_MATERIALS_CAP));
        assert_eq!(
            grants
                .iter()
                .find(|(name, _)| *name == RENDER_MATERIALS_CAP)
                .map(|(_, target)| format!("{target:?}")),
            Some("Local".to_owned())
        );
        // 238's name is not granted: see the module doc.
        assert!(!grants.contains("ModifyMaterialParams"));

        // `AddRegion` (91-102) returns before it subscribes, so a disabled
        // module registers nothing.
        let mut off = CapGrantSet::default();
        let config = Config::parse("[Materials]\nenable_materials = false\n").unwrap();
        grant(&mut off, &config).unwrap();
        assert!(!off.contains(RENDER_MATERIALS_CAP));

        // Nini answers only the two words and throws on anything else, and
        // nothing catches that throw out of `Initialise`.
        // `TRUE` is not in this list: Nini trims a value's whitespace edges at
        // load and the config parser trims them at parse, so `TRUE ` reaches the
        // reader as `TRUE` and `boolean_or` reads it case-insensitively
        // (`crate::config::boolean_or`, 4333).
        for text in ["1", "yes", ""] {
            let config =
                Config::parse(&format!("[Materials]\nenable_materials = {text}\n")).unwrap();
            assert!(
                grant(&mut CapGrantSet::default(), &config).is_err(),
                "enable_materials = {text:?}"
            );
        }
        // `Initialise` reads both keys before `AddRegion` tests the first, so a
        // bad count ends the startup of a region whose materials are off too.
        let config = Config::parse(
            "[Materials]\nenable_materials = false\nMaxMaterialsPerTransaction = 3.5\n",
        )
        .unwrap();
        assert!(grant(&mut CapGrantSet::default(), &config).is_err());
    }

    #[test]
    fn the_count_key_is_read_for_its_throw_and_not_for_its_number() {
        let empty = Config::parse("").unwrap();
        assert_eq!(
            max_materials_per_transaction(&empty).unwrap(),
            DEFAULT_MAX_MATERIALS_PER_TRANSACTION
        );
        let config = Config::parse("[Materials]\nMaxMaterialsPerTransaction = 12\n").unwrap();
        assert_eq!(max_materials_per_transaction(&config).unwrap(), 12);
        for text in ["3.5", "2147483648", "-1x", ""] {
            let config = Config::parse(&format!(
                "[Materials]\nMaxMaterialsPerTransaction = {text}\n"
            ))
            .unwrap();
            assert!(
                max_materials_per_transaction(&config).is_err(),
                "MaxMaterialsPerTransaction = {text:?}"
            );
        }
    }

    /// What Ferroan's element conversion answers, on the spellings it models.
    ///
    /// This is **not** what the pin answers. 502's read zero-fills a short array
    /// rather than throwing on it, so the pin names an id for every element but a
    /// map and the absent key; the recording's `zipped_element` rows measure those
    /// in `id_from_bytes`. The comparison against them is
    /// `the_element_conversion_agrees_where_it_claims_and_differs_where_it_does_not`
    /// in `crates/ferroan-region/tests/materials_cap.rs`, which reads the ids out of
    /// the recording. What is asserted here is Ferroan's own half, on inputs whose
    /// id is the input and not something derived from it.
    #[test]
    fn an_element_names_an_id_when_its_bytes_reach_sixteen() {
        let held = Uuid::from_bytes([5; 16]);
        let mut long = held.as_bytes().to_vec();
        long.extend_from_slice(&[9u8; 4]);
        assert_eq!(
            to_osd_row_ids(&[
                Llsd::Binary(held.as_bytes().to_vec()),
                Llsd::Binary(long),
                Llsd::Binary(vec![5u8; 15]),
                Llsd::Uuid(held),
                Llsd::Undef,
            ]),
            vec![held, held, held],
            "a binary or a uuid of sixteen or more names the id it carries, read \
             from its first sixteen; a shorter binary and an undef name none"
        );
    }

    /// 257 distinct ids over 257 stored parts: the pass fetches the first
    /// [`MAX_STARTUP_MATERIAL_ASSETS`] of them, ends, reports the bound and
    /// **carries the last one** (Q923's second finding).
    ///
    /// The asset service answers nothing here, so this witnesses the collection
    /// and the deferral of [`fill_stored_objects`] and not the resolve; the
    /// resolve over a service that does answer is witnessed by
    /// `the_continuation_resolves_what_the_start_left` below, and the whole path
    /// against the recording's own `osmaterial` bytes by `startup.rs`'s
    /// `the_cap_stage_serves_the_materials_the_loaded_objects_reference`.
    ///
    /// The review is what this test answers: it put the recorded face's asset in
    /// place behind two hundred and fifty six references the service did not hold
    /// and the face appeared in neither reply, because the bound ended the
    /// collection with it and nothing ever went back for the two hundred and
    /// fifty seventh.
    #[tokio::test]
    async fn the_startup_fill_carries_what_the_count_bound_leaves() {
        let _turn = startup_bound_turn().await;
        let last = {
            let mut bytes = [0u8; 16];
            bytes[0] = 0x92;
            bytes[1] = 0x39;
            bytes[14] = 1;
            bytes[15] = 0;
            Uuid::from_bytes(bytes)
        };
        let groups: Vec<ferroan_scene::ObjectGroup> = (0..=256u16)
            .map(|index| {
                let mut bytes = [0u8; 16];
                bytes[0] = 0x92;
                bytes[1] = 0x39;
                bytes[14] = (index >> 8) as u8;
                bytes[15] = index as u8;
                ferroan_scene::ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part_naming(Uuid::from_bytes(bytes))],
                }
            })
            .collect();
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let before = ferroan_diag::metrics();
        let fill = fill_stored_objects_with_clock(
            &store,
            &groups,
            Some(&dead_asset_client().await),
            still_clock(),
        )
        .await;
        let after = ferroan_diag::metrics();
        assert_eq!(
            fill.stopped,
            Some(FillStop::Count),
            "the pass ran past the bound: {fill:?}"
        );
        assert_eq!(
            fill.named, 257,
            "the walk collected {} ids and every one of them is under the \
             {MAX_TRACKED_MATERIAL_IDS} the carrying bound allows, so the bound \
             that ended the pass is the fetch count and not the collection",
            fill.named
        );
        assert_eq!(
            fill.outstanding,
            vec![last],
            "the pass ended at {} fetches and the id it did not reach is not \
             carried, which is the finding the review recorded",
            MAX_STARTUP_MATERIAL_ASSETS
        );
        assert_eq!(fill.answered, 0, "a dead service answered an id");
        assert_eq!(fill.stored, 0, "a dead service stored a material");
        assert!(
            store.lock().unwrap().is_empty(),
            "the bound still stored a material"
        );
        assert_eq!(
            hit_count(&after, ferroan_diag::MATERIALS_STARTUP_ASSETS, "drop"),
            hit_count(&before, ferroan_diag::MATERIALS_STARTUP_ASSETS, "drop") + 1,
            "the bound was crossed and not reported"
        );
        assert_eq!(
            hit_count(&after, ferroan_diag::MATERIALS_TRACKED_IDS, "drop"),
            hit_count(&before, ferroan_diag::MATERIALS_TRACKED_IDS, "drop"),
            "257 ids are under the carrying bound, and crossing it would hide \
             the figure the review read"
        );
    }

    /// More distinct ids than [`MAX_TRACKED_MATERIAL_IDS`] the capability carries:
    /// the bound is reported once, the ids past it are not carried, and the walk
    /// still goes on to the end of the groups rather than ending with the bound.
    #[tokio::test]
    async fn the_startup_fill_bounds_what_it_carries_and_reads_every_part() {
        let _turn = startup_bound_turn().await;
        let groups: Vec<ferroan_scene::ObjectGroup> = (0..(MAX_TRACKED_MATERIAL_IDS as u32 + 8))
            .map(|index| {
                let mut bytes = [0u8; 16];
                bytes[0] = 0x92;
                bytes[1] = 0x39;
                bytes[14] = (index >> 8) as u8;
                bytes[15] = index as u8;
                ferroan_scene::ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part_naming(Uuid::from_bytes(bytes))],
                }
            })
            .collect();
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let before = ferroan_diag::metrics();
        let fill = fill_stored_objects_with_clock(
            &store,
            &groups,
            Some(&dead_asset_client().await),
            still_clock(),
        )
        .await;
        let after = ferroan_diag::metrics();
        assert_eq!(
            fill.stopped,
            Some(FillStop::Collected),
            "the walk ran past the carrying bound: {fill:?}"
        );
        assert_eq!(
            fill.named, MAX_TRACKED_MATERIAL_IDS,
            "the walk carried {} ids and the bound is {MAX_TRACKED_MATERIAL_IDS}",
            fill.named
        );
        assert_eq!(
            fill.outstanding.len(),
            MAX_TRACKED_MATERIAL_IDS - MAX_STARTUP_MATERIAL_ASSETS,
            "the pass fetched its own bound and carried the rest of what it \
             collected rather than dropping it with the walk"
        );
        assert_eq!(
            hit_count(&after, ferroan_diag::MATERIALS_TRACKED_IDS, "drop"),
            hit_count(&before, ferroan_diag::MATERIALS_TRACKED_IDS, "drop") + 1,
            "the carrying bound was crossed and not reported exactly once"
        );
    }

    /// The 60-second ceiling, driven past it: the walk stops, reports the bound and
    /// leaves the ids it had not reached unread.
    ///
    /// [`MAX_STARTUP_FILL`] had no witness while the fill read `Instant::now()`
    /// directly, which no test can move. [`fill_stored_objects_with_clock`] takes
    /// the clock the way [`MaterialsCaps::with_clock`] does so one can, and this
    /// one advances a second per reading: the reading that returns 60.0 is the
    /// sixty-first, so 1 reading is the start and 60 are comparisons, 59 of them
    /// under the ceiling and each followed by a fetch the dead service refuses.
    ///
    /// The 100 ids are deliberately fewer than [`MAX_STARTUP_MATERIAL_ASSETS`], so
    /// the count bound cannot fire and what stops the walk can only be the ceiling.
    /// The control is [`the_startup_fill_carries_what_the_count_bound_leaves`]: over
    /// 257 ids on a clock that stands still it stops at the count bound instead,
    /// and a fill with no ceiling would run all 100.
    #[tokio::test]
    async fn the_startup_fill_stops_at_the_time_bound_and_reports_it() {
        let _turn = startup_bound_turn().await;
        let groups: Vec<ferroan_scene::ObjectGroup> = (0..100u16)
            .map(|index| {
                let mut bytes = [0u8; 16];
                bytes[0] = 0x92;
                bytes[1] = 0x39;
                bytes[14] = (index >> 8) as u8;
                bytes[15] = index as u8;
                ferroan_scene::ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![part_naming(Uuid::from_bytes(bytes))],
                }
            })
            .collect();
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let reads = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counted = Arc::clone(&reads);
        let now: Now =
            Arc::new(move || counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as f64);
        let before = ferroan_diag::metrics();
        let fill =
            fill_stored_objects_with_clock(&store, &groups, Some(&dead_asset_client().await), now)
                .await;
        let after = ferroan_diag::metrics();
        let read = reads.load(std::sync::atomic::Ordering::SeqCst);
        assert!(
            fill.named < MAX_STARTUP_MATERIAL_ASSETS,
            "the walk named {} ids, which reaches the count bound of \
             {MAX_STARTUP_MATERIAL_ASSETS}, so this test witnesses the count and \
             not the ceiling",
            fill.named
        );
        assert_eq!(
            fill.stopped,
            Some(FillStop::Time),
            "the walk ran past the ceiling: {fill:?}"
        );
        assert_eq!(
            read,
            MAX_STARTUP_FILL.as_secs_f64() as u64 + 1,
            "the clock was read {read} times: the ceiling is {} seconds, the \
             first reading is the start and each id reads once, so the reading \
             that trips it is the {}th",
            MAX_STARTUP_FILL.as_secs_f64(),
            MAX_STARTUP_FILL.as_secs_f64() as u64 + 1
        );
        assert_eq!(fill.answered, 0, "a dead service answered an id");
        assert_eq!(fill.stored, 0, "a dead service stored a material");
        assert!(
            store.lock().unwrap().is_empty(),
            "the ceiling still stored a material"
        );
        assert_eq!(
            hit_count(&after, ferroan_diag::MATERIALS_STARTUP_ASSETS, "drop"),
            hit_count(&before, ferroan_diag::MATERIALS_STARTUP_ASSETS, "drop") + 1,
            "the ceiling was crossed and not reported"
        );
    }

    /// A part whose texture blob will not decode and a part whose face names the
    /// nil UUID both contribute nothing, and the fill runs to its end without
    /// stopping: those are the pin's own nulls (344's shape and 378's
    /// `id.IsZero()`), not bounds.
    #[tokio::test]
    async fn the_startup_fill_skips_what_it_cannot_read_and_what_is_nil() {
        let mut unreadable = ferroan_scene::blank_part();
        unreadable.shape.texture = vec![0xff, 0xfe, 0xfd];
        let groups = vec![
            ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![unreadable, part_naming(Uuid::nil())],
            },
            // The same material twice, which 378's zero test and the walk's own
            // set both leave as one id and not two fetches.
            ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part_naming(Uuid::from_bytes([7; 16]))],
            },
            ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part_naming(Uuid::from_bytes([7; 16]))],
            },
        ];
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let fill = fill_stored_objects_with_clock(
            &store,
            &groups,
            Some(&dead_asset_client().await),
            still_clock(),
        )
        .await;
        assert_eq!(
            fill,
            MaterialsFill {
                named: 1,
                answered: 0,
                stored: 0,
                cleared: 0,
                adopted: 0,
                outstanding: Vec::new(),
                stopped: None,
                cut_at: None,
            },
            "an unreadable blob, a nil id and a repeated id are not two ids and \
             not a stop"
        );
    }

    /// The recording's `one-plain-element` row: the id a restored part's attribute
    /// names and the face document the pin stored for it, both read from
    /// `fixtures/materials-cap/cases.json` and not retyped.
    fn recorded_legacy_element() -> Option<(Uuid, Map)> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/materials-cap/cases.json");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let document: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let rows = document.get("legacy")?.as_array()?;
        let row = rows.iter().find(|row| {
            row.get("name").and_then(serde_json::Value::as_str) == Some("one-plain-element")
        })?;
        let id = row.get("ids")?.as_array()?.first()?.as_str()?;
        let id = Uuid::parse_str(id).ok()?;
        let face = row.get("materials")?.as_array()?.first()?.as_str()?;
        let parsed = from_xml(face.as_bytes()).ok()?;
        Some((id, parsed.as_map()?.clone()))
    }

    /// One stored part whose `OpenSim`/`Materials` attribute carries a material
    /// and whose texture names a different one — the shape a backup written
    /// before the material store existed leaves behind, and the two legs 348 and
    /// 352-364 read.
    ///
    /// **Four levels**, and the array is the fourth: the namespace map, then the
    /// store map `SetStore` writes (`DAMap.cs` 228-247), then that store's
    /// `"Materials"`, then the array. `dyn_attrs_from_llsd` is `pub(crate)` to
    /// `ferroan-scene` and this crate cannot reach the parser through it, so the
    /// shape is spelled out here; `ferroan-scene`'s own two helpers route through
    /// the parser, and `oar/save_assets.rs` 939-994's `record_materials_uuids` is
    /// the production statement of the same four levels. A three-level form was here
    /// until Q923's fix round, and it agreed with a reader that was one level
    /// short of the pin, so neither side could see the other's mistake.
    fn part_with_legacy_attribute(
        legacy: Uuid,
        texture: Uuid,
        face: Map,
    ) -> ferroan_scene::ObjectPart {
        let mut part = part_naming(texture);
        let mut element = Map::new();
        element.insert("ID".to_owned(), Llsd::Uuid(legacy));
        element.insert("Material".to_owned(), Llsd::Map(face));
        let mut inner = Map::new();
        inner.insert(
            "Materials".to_owned(),
            Llsd::Array(vec![Llsd::Map(element)]),
        );
        let mut stores = Map::new();
        stores.insert("Materials".to_owned(), Llsd::Map(inner));
        let mut namespaces = Map::new();
        namespaces.insert("OpenSim".to_owned(), Llsd::Map(stores));
        part.dyn_attrs = Some(ferroan_scene::DynAttrs { namespaces });
        part
    }

    /// Q923 FIX 3's witness on the side that calls 348: a restored part's own
    /// attribute fills the store with no asset service at all.
    ///
    /// The finding is that a material a part carries in its own
    /// `OpenSim`/`Materials` attribute never reaches the store, so the viewer is
    /// told it is absent while the part holds it. The service here is the one
    /// whose every fetch fails, so the attribute is the only route to the store:
    /// if 348 were not called, or its pairs not adopted, `adopted` would be zero
    /// and the store empty. The texture names a second id, whose fetch the dead
    /// service answers with nothing, which is what keeps the two legs apart — a
    /// material in the store cannot have come from the asset leg.
    #[tokio::test]
    async fn the_startup_fill_adopts_what_a_part_attribute_carries() {
        let Some((legacy, face)) = recorded_legacy_element() else {
            unreachable!("the recording holds no `one-plain-element` legacy row to read");
        };
        let texture = Uuid::from_bytes([0x9a; 16]);
        let groups = vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part_with_legacy_attribute(legacy, texture, face)],
        }];
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let fill = fill_stored_objects_with_clock(
            &store,
            &groups,
            Some(&dead_asset_client().await),
            still_clock(),
        )
        .await;
        assert_eq!(
            fill,
            MaterialsFill {
                named: 1,
                answered: 0,
                stored: 0,
                cleared: 0,
                adopted: 1,
                outstanding: Vec::new(),
                stopped: None,
                cut_at: None,
            },
            "348 adopted nothing and the texture's own id was still fetched: \
             {fill:?}"
        );
        let held = store.lock().unwrap();
        assert!(
            held.get(legacy).is_some(),
            "the material the part's attribute names is not in the store"
        );
        assert_eq!(
            held.refcount(legacy),
            0,
            "323 starts a migrated material's count at zero and 321-323 leaves it \
             out of the next backup's write queue"
        );
        assert!(
            held.get(texture).is_none(),
            "the asset leg stored a material no service held"
        );
    }

    /// Q923's self-review finding: the walk does not fetch a material the part's own
    /// attribute already put in the collection.
    ///
    /// The two legs are one part and one id here, which is the case 348's position
    /// creates. `GetLegacyStoredMaterialsInPart` runs at 348 and before the first
    /// face, so the attribute's material is in `m_Materials` by the time 352 and 361
    /// read the faces, and a face naming it meets 386's `ContainsKey` and returns at
    /// 389 — twenty lines before 392's get. A walk that collected the id anyway asks
    /// the asset service for an asset the pin never asks for, and charges it against
    /// [`MAX_STARTUP_MATERIAL_ASSETS`]' 256, which is the whole of one pass's fetch
    /// budget: a region whose parts each carry the material their faces name would
    /// spend the pass on requests the pin makes none of, and push the ids that do
    /// need fetching onto the next read.
    ///
    /// The service holds nothing, so the witness is the request count and not the
    /// store: a 404 leaves `decode_asset` un-called either way, and what the two
    /// shapes differ in is only whether a request went out. `named` is the second
    /// witness, and the one that says the id was dropped at 386 rather than cut by
    /// [`MAX_TRACKED_MATERIAL_IDS`] or missed by the fetch bound.
    #[tokio::test]
    async fn the_startup_fill_does_not_fetch_what_a_part_attribute_carried() {
        let Some((legacy, face)) = recorded_legacy_element() else {
            unreachable!("the recording holds no `one-plain-element` legacy row to read");
        };
        let groups = vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            // One id for both legs: the attribute carries it and the texture names it.
            parts: vec![part_with_legacy_attribute(legacy, legacy, face)],
        }];
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let (assets, _release, _arrived, requests) = gated_asset_client(Vec::new(), false).await;
        let fill =
            fill_stored_objects_with_clock(&store, &groups, Some(&assets), still_clock()).await;
        let asked = requests.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            asked, 0,
            "the walk fetched {asked} asset(s) for an id 348 had already put in the \
             collection, where 386-389 returns before 392",
        );
        assert_eq!(
            fill,
            MaterialsFill {
                named: 0,
                answered: 0,
                stored: 0,
                cleared: 0,
                adopted: 1,
                outstanding: Vec::new(),
                stopped: None,
                cut_at: None,
            },
            "348 adopted nothing, or the walk collected an id it should have dropped: \
             {fill:?}"
        );
        let held = store.lock().unwrap();
        assert!(
            held.get(legacy).is_some(),
            "dropping the id at 386 dropped the material with it"
        );
        assert_eq!(
            held.refcount(legacy),
            0,
            "323 starts a migrated material's count at zero, and 388's increment is the \
             share this walk does not make"
        );
    }

    /// Q923's second finding: the same part, and no asset client at all.
    ///
    /// The review repeated the passing embedded-startup case with only
    /// `asset_server_uri` cleared and both verbs answered HTTP 200 with zero
    /// rows, because `stage_caps` would not enter the walk without a client. The
    /// pin's order is the answer: `GetStoredMaterialsInPart` runs
    /// `GetLegacyStoredMaterialsInPart` at 348 and that stores the embedded value
    /// at 322, while the fetch is 392 — twenty lines and one `if` later. A region
    /// with no URI therefore adopts exactly what the region with a refusing
    /// service does, and the difference between the two runs is only in `named`: the
    /// walk still counts the id the texture names, and carries nothing, because
    /// the capability does not decline the work with no client: its no-client leg
    /// adopts the embedded references and leaves the bare ones, 392 being the only
    /// thing that resolves one and no service being there to resolve it, so a
    /// carried id would have no path back to a fetch.
    #[tokio::test]
    async fn the_startup_fill_adopts_with_no_asset_service_at_all() {
        let Some((legacy, face)) = recorded_legacy_element() else {
            unreachable!("the recording holds no `one-plain-element` legacy row to read");
        };
        let texture = Uuid::from_bytes([0x9a; 16]);
        let groups = vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part_with_legacy_attribute(legacy, texture, face)],
        }];
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let fill = fill_stored_objects(&store, &groups, None).await;
        assert_eq!(
            fill,
            MaterialsFill {
                named: 1,
                answered: 0,
                stored: 0,
                cleared: 0,
                adopted: 1,
                outstanding: Vec::new(),
                stopped: None,
                cut_at: None,
            },
            "348 did not run, or ran and adopted nothing, with no asset service: \
             {fill:?}"
        );
        let held = store.lock().unwrap();
        assert!(
            held.get(legacy).is_some(),
            "the material the part's attribute names is not in the store, which is \
             the review's reproduction: a cleared `asset_server_uri` emptying the \
             reply of a material the part carries"
        );
        assert_eq!(
            held.refcount(legacy),
            0,
            "323 starts a migrated material's count at zero on this path too"
        );
        assert!(
            held.get(texture).is_none(),
            "the walk fetched with no client to fetch through"
        );
    }

    /// Q923's second finding, witnessed on the side that resolves it: the id a
    /// pass could not reach is fetched by the next read, and the one the service
    /// does not hold is carried with its attempt counted rather than dropped.
    ///
    /// The review's repro is the shape of this test. It put the recorded face
    /// behind two hundred and fifty six references whose assets were absent, left
    /// the face's own asset available and read the region: the face appeared in
    /// no reply again, because the start's count bound ended the collection with
    /// it and nothing ever went back. Here the pass leaves the second id behind
    /// and the read resolves the first and carries the second.
    #[tokio::test]
    async fn the_continuation_resolves_what_the_start_left() {
        let _turn = startup_bound_turn().await;
        let (resolved_id, resolved_bytes) = material_asset(3);
        let (carried_id, _) = material_asset(4);
        let assets = live_asset_client(vec![(resolved_id, resolved_bytes)]).await;
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let caps = wired_to(
            Arc::clone(&store),
            Some(assets),
            vec![resolved_id, carried_id],
            still_clock(),
        );
        let before = ferroan_diag::metrics();
        caps.resolve_pending().await;
        let after = ferroan_diag::metrics();
        assert!(
            store.lock().unwrap().get(resolved_id).is_some(),
            "the id the service holds was not resolved by the read"
        );
        assert_eq!(
            caps.outstanding.lock().unwrap().as_slice(),
            [(carried_id, 1u8)].as_slice(),
            "the id the service does not hold was dropped rather than carried \
             with the attempt it had"
        );
        assert_eq!(
            hit_count(&after, ferroan_diag::MATERIALS_TRACKED_IDS, "drop"),
            hit_count(&before, ferroan_diag::MATERIALS_TRACKED_IDS, "drop"),
            "two ids are well under the carrying bound, and a report here would \
             hide the figure the finding is about"
        );
    }

    /// A reference the asset service never holds is given up on at
    /// [`MAX_TRACKED_MATERIAL_ATTEMPTS`] fetches and reported once, because the
    /// continuation is a retry and AGENTS.md §6 bounds retries.
    ///
    /// 396 leaves the face alone on a miss and the pin has no retry at all — it
    /// fetches once, on the add — so the figure is Ferroan's own and the giving up
    /// is reported rather than silent: an id dropped without a readout is the
    /// second finding wearing a different name.
    #[tokio::test]
    async fn the_continuation_gives_up_at_the_attempt_figure() {
        let _turn = startup_bound_turn().await;
        let (missing_id, _) = material_asset(5);
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let caps = wired_to(
            Arc::clone(&store),
            Some(dead_asset_client().await),
            vec![missing_id],
            still_clock(),
        );
        let before = ferroan_diag::metrics();
        for _ in 0..MAX_TRACKED_MATERIAL_ATTEMPTS {
            caps.resolve_pending().await;
        }
        let after = ferroan_diag::metrics();
        assert!(
            caps.outstanding.lock().unwrap().is_empty(),
            "the id is still carried after {} attempts: {:?}",
            MAX_TRACKED_MATERIAL_ATTEMPTS,
            caps.outstanding.lock().unwrap()
        );
        assert_eq!(
            hit_count(&after, ferroan_diag::MATERIALS_TRACK_ATTEMPTS, "drop"),
            hit_count(&before, ferroan_diag::MATERIALS_TRACK_ATTEMPTS, "drop") + 1,
            "the figure was reached and not reported exactly once"
        );
        assert!(
            store.lock().unwrap().is_empty(),
            "a service that answers nothing stored a material"
        );
    }

    /// One material whose normal map is `n`, for the tests that need more distinct
    /// materials than a `u8` names (Q923's third finding).
    ///
    /// [`material_asset`] is the same construction over one byte and stays where
    /// the tests above read as one byte per material; a scene of one thousand and
    /// twenty five ids cannot.
    fn material_at(n: u128) -> (Uuid, Vec<u8>) {
        let mut face = FaceMaterial {
            normal_map_id: Uuid::from_u128(0x9230_0000_0000_0000_0000_0000_0000_0000 + n),
            ..FaceMaterial::default()
        };
        face.gen_id();
        (face.id, face.to_asset_bytes())
    }

    /// One frame holding one stored part per id, each naming its own material
    /// (Q923's third finding).
    ///
    /// The parts are given distinct local ids and uuids because `with_objects`
    /// admits them into the scene rather than only keeping the row, and the groups
    /// it keeps are what both halves of the finding read: the start's fill walks
    /// them and cuts, and the walk reads the same scene back from the cursor. Two
    /// different orders would make the cursor a coincidence.
    fn frame_over(ids: &[Uuid]) -> Arc<ferroan_scene::TerrainFrame> {
        let parts = ids
            .iter()
            .enumerate()
            .map(|(index, material)| {
                let mut part = part_naming(*material);
                let local_id = u32::try_from(index + 1).expect("a test scene stays below u32::MAX");
                part.uuid = Uuid::from_u128(u128::from(local_id) + 0x5730_0000_0000_0000);
                part.local_id = local_id;
                part
            })
            .collect();
        let groups = vec![ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }];
        let frame = ferroan_scene::TerrainFrame::with_objects(None, Arc::new(groups), None)
            .expect("the frame admits the stored groups");
        assert_eq!(
            frame
                .stored_groups()
                .iter()
                .map(|group| group.parts.len())
                .sum::<usize>(),
            ids.len(),
            "the frame did not keep every part, so the walk reads a shorter scene \
             than the fill walked and the cursor means nothing"
        );
        Arc::new(frame)
    }

    /// Q923's third finding in the review's own shape: one thousand and twenty four
    /// references whose assets are absent in front of one whose asset is there.
    ///
    /// The review put the recorded face behind two hundred and fifty six dead
    /// references and it never appeared in a reply again, because the start's fetch
    /// bound ended the collection with it and nothing went back for it; the second
    /// finding carried that remainder. Behind one thousand and twenty four dead
    /// references the face never appeared either, and for a different reason: the
    /// *collection* bound cut it, the cut ids go on no list at all, and the only
    /// thing the bound leaves is one id. This is the witness that one id is enough.
    ///
    /// Four reads is the figure the design gives and the figure this measures. The
    /// start's fetch bound leaves seven hundred and sixty eight ids carried, each
    /// fetched and missed at [`MAX_TRACKED_MATERIAL_ATTEMPTS`] readings before it
    /// is given up, and the fourth finds nothing outstanding, reads the mark, walks
    /// the scene from the cursor and reaches the good id first — the cursor is the
    /// id immediately in front of it in the order the walk reads.
    #[tokio::test]
    async fn the_walk_finds_the_material_the_start_cut() {
        let _turn = startup_bound_turn().await;
        let mut ids = Vec::with_capacity(MAX_TRACKED_MATERIAL_IDS + 1);
        let mut documents = Vec::new();
        for n in 0..=u128::try_from(MAX_TRACKED_MATERIAL_IDS).expect("a bound fits a u128") {
            let (id, bytes) = material_at(n);
            if n == u128::try_from(MAX_TRACKED_MATERIAL_IDS).expect("a bound fits a u128") {
                documents.push((id, bytes));
            }
            ids.push(id);
        }
        let good = ids[MAX_TRACKED_MATERIAL_IDS];
        let frame = frame_over(&ids);
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let (assets, _release, _arrived, requests) = gated_asset_client(documents, false).await;
        let groups = frame.stored_groups();
        let mut fill =
            fill_stored_objects_with_clock(&store, &groups, Some(&assets), still_clock()).await;
        assert_eq!(
            fill.stopped,
            Some(FillStop::Collected),
            "the walk ran out of groups rather than cutting at the bound: {fill:?}"
        );
        assert_eq!(
            fill.cut_at,
            Some(ids[MAX_TRACKED_MATERIAL_IDS - 1]),
            "the bound cut and left no cursor, or one that is not the last id it \
             took, so the walk starts somewhere else"
        );
        assert!(
            !fill.outstanding.contains(&good),
            "the cut id was carried rather than cut, so this would witness the \
             second finding and not the third"
        );
        // The mark is what a cut leaves and `stage_caps` is what leaves it: the
        // lines after `deferred = fill.outstanding` there hand `fill.cut_at` to
        // this same door. This test drives the read path and not the stage, so it
        // puts the mark there itself; that the stage puts it there is witnessed
        // separately, by `the_cap_stage_leaves_the_cursor_the_start_cut` in
        // `startup.rs`, which runs the stage over a frame past the bound and reads
        // the cursor back off the frame.
        frame.note_material_cut(
            fill.cut_at
                .expect("the assertion above holds the cursor the bound cut at"),
        );

        let caps = MaterialsCaps::with_source(
            Arc::clone(&store),
            Some(Arc::clone(&frame)),
            Some(assets),
            std::mem::take(&mut fill.outstanding),
            still_clock(),
        );
        let mut reads = 0usize;
        while reads < 8 && store.lock().unwrap().get(good).is_none() {
            caps.resolve_pending().await;
            reads += 1;
        }
        let asked = requests.load(std::sync::atomic::Ordering::SeqCst);
        assert!(
            store.lock().unwrap().get(good).is_some(),
            "the material the start cut is still not in the store after {reads} \
             reads and {asked} requests, so the walk did not reach past the cursor"
        );
        assert_eq!(
            reads, 4,
            "the good id took {reads} reads rather than the four the fetch bound \
             and the attempt figure give, so something else resolved it"
        );
    }

    /// Q923's third finding, the other half: a region whose references are all
    /// missing does not walk on every read for the life of the region.
    ///
    /// The mark is what makes the walk finite, and this is the witness for it. A
    /// scene naming fewer ids than the walk's limit cannot be cut by a walk, so the
    /// walk that answers it ends without reaching the limit and clears the mark;
    /// every read after it finds nothing outstanding and no mark, and answers
    /// without touching the scene at all.
    ///
    /// What is counted is the requests the service answers and not the store,
    /// because a miss writes nothing: a region of dead references is invisible from
    /// inside the store, and the only witness that a read stopped walking is that
    /// it stopped asking.
    ///
    /// The mark is set through [`ferroan_scene::TerrainFrame::note_material_cut`],
    /// the door the region start calls. The other door that sets it — an admission
    /// the queue refuses — is witnessed in `ferroan_scene`, whose
    /// `the_id_the_queue_refused_is_the_first_one_the_walk_hands_back` admits past
    /// the queue's bound and reads the refused id back out of the walk; the region
    /// cannot reach that door, the admissions being `pub(crate)` to the scene.
    #[tokio::test]
    async fn a_region_of_missing_references_walks_once_and_then_stops() {
        let _turn = startup_bound_turn().await;
        let ids: Vec<Uuid> = (0..300).map(|n| material_at(n).0).collect();
        let frame = frame_over(&ids);
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let (assets, _release, _arrived, requests) = gated_asset_client(Vec::new(), false).await;
        // The cursor a refusal at the admission bound would have left: the last id
        // the queue took rather than the one it turned away.
        frame.note_material_cut(ids[255]);
        let caps = MaterialsCaps::with_source(
            Arc::clone(&store),
            Some(Arc::clone(&frame)),
            Some(assets),
            Vec::new(),
            still_clock(),
        );

        caps.resolve_pending().await;
        let after_walk = requests.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            after_walk,
            ids.len(),
            "the read walked and asked for {after_walk} ids where the scene names {}",
            ids.len()
        );
        assert_eq!(
            frame.materials_cut(),
            None,
            "the walk went all the way round a scene of {} ids without reaching its \
             limit and left the mark set, so the next read walks the same scene",
            ids.len()
        );
        assert!(
            store.lock().unwrap().is_empty(),
            "a service that holds nothing stored a material"
        );

        // The ids the walk carried are fetched and missed at the attempt figure,
        // and the walk's own ids are the only work the region has.
        for _ in 1..MAX_TRACKED_MATERIAL_ATTEMPTS {
            caps.resolve_pending().await;
        }
        assert!(
            caps.outstanding.lock().unwrap().is_empty(),
            "dead references are still carried after the attempt figure, so the \
             reads below are not the quiet ones they claim to be"
        );
        let before_the_quiet_reads = requests.load(std::sync::atomic::Ordering::SeqCst);
        for _ in 0..3 {
            caps.resolve_pending().await;
        }
        let after = requests.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            after,
            before_the_quiet_reads,
            "three reads after the mark cleared asked the asset service {} more \
             times, so a region whose references are all missing walks on every \
             read for the life of the region",
            after - before_the_quiet_reads
        );
    }

    /// Q923's first finding through the walk a cut leaves: a read adopts the
    /// material a part's own attribute carries, with no request made for it, while
    /// the bare id beside it is fetched and missed.
    ///
    /// `the_startup_fill_adopts_what_a_part_attribute_carries` witnesses the same
    /// attribute on the start's side. This is the other door. The collection bound
    /// cut the scene at one reference, the mark is what the cut left, and the read
    /// walks the scene back from it — so the walk is the only route these two ids
    /// have to the store on this pass. 348 runs before 352, which is why the walk
    /// reads the attribute first and hands the reference back **with** the material:
    /// the part's texture names the same id, and a face naming an id the collection
    /// already holds finds it held at 386 and raises a refcount instead of
    /// fetching. `resolve_pending` adopts what the walk carried before the
    /// already-held filter, which is what makes that filter drop the id without
    /// asking for an asset the part brought with it.
    ///
    /// The service holds nothing, so a material in the store cannot have come from
    /// the asset leg, and the request count is what separates the two references:
    /// one, for the bare id, and not two.
    #[tokio::test]
    async fn the_walk_adopts_what_a_part_attribute_carries() {
        let _turn = startup_bound_turn().await;
        let Some((legacy, face)) = recorded_legacy_element() else {
            unreachable!("the recording holds no `one-plain-element` legacy row to read");
        };
        let bare = Uuid::from_bytes([0x9a; 16]);
        // Two parts in one group, the first naming a material its attribute does
        // not carry and the second carrying the one its texture names. Local ids in
        // the order the group holds them, because the walk sorts the runtime layer
        // by local id and the cursor is a position in that order.
        let mut first = part_naming(bare);
        first.uuid = Uuid::from_u128(u128::from(1u32) + 0x5730_0000_0000_0000);
        first.local_id = 1;
        let mut second = part_with_legacy_attribute(legacy, legacy, face);
        second.uuid = Uuid::from_u128(u128::from(2u32) + 0x5730_0000_0000_0000);
        second.local_id = 2;
        let frame = Arc::new(
            ferroan_scene::TerrainFrame::with_objects(
                None,
                Arc::new(vec![ferroan_scene::ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![first, second],
                }]),
                None,
            )
            .expect("the frame admits the stored groups"),
        );
        // The cursor the collection bound would have left had it stopped after the
        // first reference: the last id it took, and the walk starts after it.
        frame.note_material_cut(bare);
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let (assets, _release, _arrived, requests) = gated_asset_client(Vec::new(), false).await;
        let caps = MaterialsCaps::with_source(
            Arc::clone(&store),
            Some(Arc::clone(&frame)),
            Some(assets),
            Vec::new(),
            still_clock(),
        );

        caps.resolve_pending().await;

        let asked = requests.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            asked, 1,
            "the read asked the asset service {asked} times, where the part brought \
             its own material and only the bare id beside it needed a get"
        );
        assert!(
            store.lock().unwrap().get(legacy).is_some(),
            "the material the part's own attribute carried is not in the store after \
             a read that walked from the cursor, so the walk read the attribute on \
             one side and dropped its material on the other"
        );
        assert!(
            store.lock().unwrap().get(bare).is_none(),
            "a service that holds nothing stored the bare id"
        );
        assert_eq!(
            frame.materials_cut(),
            None,
            "the walk went all the way round a scene of two references without \
             reaching its limit and left the mark set, so the next read walks again"
        );
    }

    /// [`MAX_CONTINUATION_FILL`] bounds one read's work, reports it as a delay and
    /// carries the ids past it to the next read.
    ///
    /// The clock reads one more second on every reading and the pass takes one for
    /// its start and one per id, so on five ids the first is fetched and the bound
    /// trips at the second. What the bound cuts is the *pass* and not the debt: the
    /// fetched id carries the attempt it had and the four behind it carry the
    /// attempts they never spent, which is the difference between a read that is
    /// slow and a reference that is lost.
    #[tokio::test]
    async fn the_continuation_stops_at_the_time_bound_and_carries_the_rest() {
        let _turn = startup_bound_turn().await;
        let ids: Vec<Uuid> = (0..5u8).map(|byte| material_asset(byte).0).collect();
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let (reads, now) = ticking_clock();
        let caps = wired_to(
            Arc::clone(&store),
            Some(dead_asset_client().await),
            ids.clone(),
            now,
        );
        let before = ferroan_diag::metrics();
        caps.resolve_pending().await;
        let after = ferroan_diag::metrics();
        assert_eq!(
            reads.load(std::sync::atomic::Ordering::SeqCst),
            3,
            "the clock was read {} times: one for the start of the pass and one \
             per id, and the bound is {} seconds, so the second id's reading is \
             the one that trips it",
            reads.load(std::sync::atomic::Ordering::SeqCst),
            MAX_CONTINUATION_FILL.as_secs_f64()
        );
        assert_eq!(
            hit_count(&after, ferroan_diag::MATERIALS_CONTINUATION_FILL, "delay"),
            hit_count(&before, ferroan_diag::MATERIALS_CONTINUATION_FILL, "delay") + 1,
            "the bound was crossed and not reported"
        );
        let carried = caps.outstanding.lock().unwrap().clone();
        assert_eq!(
            carried.len(),
            ids.len(),
            "the bound ended the pass and {} of the {} ids are gone: {carried:?}",
            ids.len() - carried.len(),
            ids.len()
        );
        assert_eq!(
            carried[0],
            (ids[0], 1),
            "the id the pass did fetch carries the attempt it had"
        );
        let untouched: Vec<(Uuid, u8)> = ids[1..].iter().map(|id| (*id, 0)).collect();
        assert_eq!(
            &carried[1..],
            untouched.as_slice(),
            "the ids past the bound are carried with the attempts they never \
             spent, and not counted as fetches that failed"
        );
    }

    /// An id the store already holds is not fetched again, because 386-389 drops
    /// it before 392 and a second `decode_asset` on it raises the refcount of a
    /// material that is already there.
    ///
    /// The service holds *both* ids, so the witness is the refcount and not a
    /// miss: were the held one fetched, `decode_asset` would take it to 2 and
    /// answer `Missing`, and the material the viewer is shown would be one the
    /// region had already migrated out of a `DynAttrs` attribute at 348.
    #[tokio::test]
    async fn the_continuation_leaves_an_id_the_store_holds_alone() {
        let _turn = startup_bound_turn().await;
        let (held_id, held_bytes) = material_asset(6);
        let (other_id, other_bytes) = material_asset(7);
        let assets = live_asset_client(vec![(held_id, held_bytes), (other_id, other_bytes)]).await;
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let held = {
            let mut guard = store.lock().unwrap();
            store_material(&mut guard, 6)
        };
        assert_eq!(
            held, held_id,
            "the byte picks the material's id, so the store's copy and the \
             service's are the same material"
        );
        let caps = wired_to(
            Arc::clone(&store),
            Some(assets),
            vec![held_id, other_id],
            still_clock(),
        );
        caps.resolve_pending().await;
        assert_eq!(
            store.lock().unwrap().refcount(held_id),
            1,
            "the id the store already holds was fetched and its count raised"
        );
        assert!(
            store.lock().unwrap().get(other_id).is_some(),
            "the id the store did not hold was not resolved"
        );
        assert!(
            caps.outstanding.lock().unwrap().is_empty(),
            "both ids settled and one is still carried"
        );
    }

    /// The wiring: a viewer's GET resolves the debt before it answers, because the
    /// pin's fill runs on the add and not on the request (`Scene.cs` 2843,
    /// `MaterialsModule.cs` 99 and 217) and a region that rezzed since the start
    /// answers a store those rezzes have already filled.
    #[tokio::test]
    async fn a_read_resolves_the_debt_before_it_answers() {
        let (resolved_id, resolved_bytes) = material_asset(8);
        let assets = live_asset_client(vec![(resolved_id, resolved_bytes)]).await;
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let caps = wired_to(
            Arc::clone(&store),
            Some(assets),
            vec![resolved_id],
            still_clock(),
        );
        let answer = caps
            .handle(exchange(RENDER_MATERIALS_CAP, "GET", Vec::new()))
            .await;
        assert!(answer.handled);
        assert_eq!(answer.status, StatusCode::OK);
        let rows = rows_of(&answer.body);
        assert_eq!(
            rows.len(),
            1,
            "the read answered {} rows and the debt named one",
            rows.len()
        );
        assert_eq!(id_of(&rows[0]), resolved_id);
    }

    /// A region with no asset service takes nothing off the frame's queue, because
    /// an id taken with no service to resolve it with is an id lost.
    ///
    /// The pin's `AssetService` is null in the degraded region the module throws
    /// out of at 93-94; here the equivalent is a region that started without a
    /// service uri, and the ids it admitted stay where they are for a read that
    /// has one.
    #[tokio::test]
    async fn a_read_with_no_asset_service_takes_nothing() {
        let (resolved_id, _) = material_asset(9);
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let caps = wired_to(Arc::clone(&store), None, vec![resolved_id], still_clock());
        caps.resolve_pending().await;
        assert_eq!(
            caps.outstanding.lock().unwrap().as_slice(),
            [(resolved_id, 0u8)].as_slice(),
            "the debt was taken and could not be worked"
        );
        assert!(
            store.lock().unwrap().is_empty(),
            "no service and no material"
        );
    }

    /// A pass dropped inside the fetch puts its id back (Q923's fourth finding).
    ///
    /// The review's second case: the in-flight GET was dropped before the fetch
    /// completed, the next POST returned zero, and the id had no path back into
    /// the queue. The take at the head of the pass is destructive and the
    /// write-back sits after the await that never ran, so without the guard the
    /// id is gone for the life of the region. [`Carry`] is what closes it.
    ///
    /// The cancellation is a gated asset service and `JoinHandle::abort` rather
    /// than a hand-polled future: the gate is what makes it know the pass is
    /// parked *inside the fetch* and not merely slow, and `abort` drops the
    /// handler's future at that await, which is what a caps chain drops when the
    /// viewer's connection goes. A waker that never wakes would have served the
    /// same purpose and `clippy::manual_noop_waker` refuses it.
    #[tokio::test]
    async fn a_pass_dropped_mid_flight_puts_its_id_back() {
        let (id, bytes) = material_asset(10);
        let (assets, _release, mut arrived, _requests) =
            gated_asset_client(vec![(id, bytes)], true).await;
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let caps = wired_to(Arc::clone(&store), Some(assets), vec![id], still_clock());
        let pass = {
            let caps = Arc::clone(&caps);
            tokio::spawn(async move { caps.resolve_pending().await })
        };
        arrived
            .recv()
            .await
            .expect("the fetch reached the service and the test is holding it");
        pass.abort();
        let error = pass
            .await
            .expect_err("the aborted pass completed instead of being cancelled");
        assert!(
            error.is_cancelled(),
            "the pass ended with {error} and not with a cancellation"
        );
        assert_eq!(
            caps.outstanding.lock().unwrap().as_slice(),
            [(id, 0u8)].as_slice(),
            "the dropped pass took the id and left no path back to it"
        );
        assert!(
            store.lock().unwrap().is_empty(),
            "the dropped pass resolved nothing, so the store holds nothing"
        );
    }

    /// A put-back that cannot place every id reports the ones it could not place
    /// and leaves the mark (Q923's fourth finding, the self-review's fourth point,
    /// and the first finding's second place).
    ///
    /// [`Carry`] restores the whole take, and a take can be longer than the bound
    /// it restores into: the debt fills [`MAX_TRACKED_MATERIAL_IDS`] on its own and
    /// the admissions named since the last read are folded on top of it rather than
    /// replacing any of it. An interrupted pass is the one path that reaches the
    /// restore with the queue still empty, because the take drained it and one pass
    /// runs at a time, so the bound is what cuts — and the ids past it were dropped
    /// without a readout, which is the defect the guard answers one level down.
    /// They are counted now and reported under the same limit id the write-back's
    /// own cut reports.
    ///
    /// The guard is built here and not driven through
    /// [`MaterialsCaps::resolve_pending`] because arranging a take that is cancelled
    /// mid-flight needs a pass suspended at the fetch loop's `await`, and the shape
    /// below is the one such a pass would hold. Its reachability is witnessed
    /// separately: `a_full_carry_list_leaves_the_mark_for_the_id_it_dropped` drives
    /// the same bound through `resolve_pending` with a part admitted through
    /// `TerrainFrame::admin_load_xml`, which is the door an admission uses and is
    /// public — an earlier note here said it was `pub(crate)` to `ferroan-scene` and
    /// that was wrong, and the test below was the only witness for this cut.
    #[tokio::test]
    async fn a_put_back_past_the_bound_reports_what_it_could_not_place() {
        let _turn = startup_bound_turn().await;
        // The admission queue's own bound. `MAX_PENDING_MATERIAL_IDS` is
        // `pub(crate)` to `ferroan-scene`, so the figure is written here with its
        // source named rather than imported, and the two legs together are the
        // longest a take can be.
        const ADMITTED: usize = 256;
        let held: Vec<(Uuid, u8)> = (0..MAX_TRACKED_MATERIAL_IDS + ADMITTED)
            .map(|index| (Uuid::from_u128(index as u128 + 1), 0))
            .collect();
        let outstanding: Mutex<Vec<(Uuid, u8)>> = Mutex::new(Vec::new());
        let frame = Arc::new(
            ferroan_scene::TerrainFrame::with_objects(None, Arc::new(Vec::new()), None)
                .expect("an empty frame starts"),
        );
        frame.set_materials_tracking(true);
        let before = ferroan_diag::metrics();
        let carry = Carry {
            outstanding: &outstanding,
            frame: Some(&frame),
            held,
            settled: false,
        };
        drop(carry);
        let after = ferroan_diag::metrics();
        let placed = outstanding.lock().unwrap().len();
        assert_eq!(
            placed, MAX_TRACKED_MATERIAL_IDS,
            "the put-back placed {placed} ids and the carrying bound is \
             {MAX_TRACKED_MATERIAL_IDS}"
        );
        assert_eq!(
            hit_count(&after, ferroan_diag::MATERIALS_TRACKED_IDS, "drop"),
            hit_count(&before, ferroan_diag::MATERIALS_TRACKED_IDS, "drop") + 1,
            "a put-back that could not place the {ADMITTED} ids past the bound \
             reported nothing"
        );
        // The first finding's second place. The cursor is the last id that *was*
        // placed, which is the {MAX_TRACKED_MATERIAL_IDS}th of the take, and the
        // ids past it are the ones no list remembers.
        assert_eq!(
            frame.materials_cut(),
            Some(Uuid::from_u128(MAX_TRACKED_MATERIAL_IDS as u128)),
            "a put-back that cut {} ids left no mark for a later read to walk from",
            ADMITTED
        );
    }

    /// An overlapping read waits for the pass already resolving the id (Q923's
    /// fourth finding).
    ///
    /// The review's first case: a GET suspended inside its fetch and a POST naming
    /// the same id, which answered zero because the first pass had taken the id
    /// out of the outstanding list and had not written the store yet. The second
    /// read now waits on [`MaterialsCaps::resolve`], so it answers from a store
    /// the first pass has finished writing, and the material is answered once and
    /// not twice.
    #[tokio::test]
    async fn an_overlapping_read_waits_for_the_pass_resolving_the_id() {
        let (id, bytes) = material_asset(11);
        let (assets, release, mut arrived, _requests) =
            gated_asset_client(vec![(id, bytes)], true).await;
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let caps = wired_to(Arc::clone(&store), Some(assets), vec![id], still_clock());

        let first = {
            let caps = Arc::clone(&caps);
            tokio::spawn(async move { caps.resolve_pending().await })
        };
        arrived
            .recv()
            .await
            .expect("the fetch reached the service and the test is holding it");
        assert!(
            caps.outstanding.lock().unwrap().is_empty(),
            "the first pass took the id, so the second read has nothing to take"
        );
        assert!(
            store.lock().unwrap().is_empty(),
            "and has not written the material yet"
        );

        let mut second = {
            let caps = Arc::clone(&caps);
            tokio::spawn(async move {
                caps.handle(exchange(RENDER_MATERIALS_CAP, "GET", Vec::new()))
                    .await
                    .body
            })
        };
        let parked = tokio::time::timeout(std::time::Duration::from_millis(200), &mut second).await;
        assert!(
            parked.is_err(),
            "the second read answered while the first pass was still inside its fetch"
        );

        release.send(()).expect("the test lets the fetch answer");
        first.await.expect("the first pass resolved");
        let body = second.await.expect("the second read answered");
        let rows = rows_of(&body);
        assert_eq!(
            rows.len(),
            1,
            "the overlapping read answered {} rows and the debt named one",
            rows.len()
        );
        assert_eq!(id_of(&rows[0]), id);
        assert_eq!(
            store.lock().unwrap().refcount(id),
            1,
            "the two passes resolved the same id twice"
        );
    }

    /// A frame holding `parts`, each admitted **after the start** through the one
    /// door this crate can reach, in the order the vector names them.
    ///
    /// `insert_runtime` and `commit_solo` are `pub(crate)` to `ferroan-scene`, so
    /// the admission has to come in as a document: `admin_load_xml` reads a `<scene>`
    /// root, takes each of its children as a group and hands it to
    /// `commit_new_group`, which reaches `commit_solo` for a single part and so
    /// records the material ids the part names. `to_original_xml` on its own answers
    /// a `<SceneObjectGroup>`, whose children the v1 reader cannot read as a group,
    /// and the load refuses that with `NullNode`; the wrapper below is the form
    /// `admin_save_xml` writes for the same format.
    ///
    /// One load per part and not one load over a group of them, because the group
    /// door is a different one — `commit_link` rather than `commit_solo` — and the
    /// test below fills a queue whose bound is counted in admissions. The caller
    /// gives the parts distinct local ids and uuids the way `frame_over` gives
    /// them, because the parts land in the runtime layer, which is keyed by local
    /// id and read back sorted by it.
    async fn frame_admitting(
        parts: Vec<ferroan_scene::ObjectPart>,
    ) -> Arc<ferroan_scene::TerrainFrame> {
        let frame = Arc::new(
            ferroan_scene::TerrainFrame::with_objects(None, Arc::new(Vec::new()), None)
                .expect("an empty frame starts"),
        );
        frame.set_materials_tracking(true);
        for part in parts {
            let group = ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            };
            let document = format!(
                "<scene>\n\n{}\n</scene>\n\n",
                ferroan_scene::to_original_xml(&group)
            )
            .into_bytes();
            frame
                .admin_load_xml(document, ferroan_scene::SceneXmlFormat::Original)
                .expect("the frame answers the load")
                .wait()
                .await
                .expect("the load settles")
                .expect("the document loads");
        }
        frame
    }

    /// Q923's first finding, driven through `resolve_pending` as the finding asks
    /// rather than through the guard the put-back builds.
    ///
    /// A region whose carry list is already at [`MAX_TRACKED_MATERIAL_IDS`] and one
    /// part admitted behind it: the take is one id longer than the bound, so the
    /// filter drops the admitted one. Before the fix that was the end of it — the
    /// list ends empty, the queue is empty and no later read walks the scene, so the
    /// face stays hidden for the life of the region. A region gets there with a slow
    /// asset service at startup, whose time bound carries up to the bound's worth of
    /// ids, or with several loads between slow reads.
    ///
    /// The four reads below are what leaving the mark costs and buys. Read 1
    /// overflows and leaves it. Reads 2 and 3 carry the dead ids to
    /// [`MAX_TRACKED_MATERIAL_ATTEMPTS`] and give up on them, emptying the list.
    /// Read 4 finds the mark, walks the scene and names the part's material — the
    /// same four reads `the_walk_finds_the_material_the_start_cut` measures for the
    /// start's own cut.
    ///
    /// The dead ids name materials no part in the scene carries, so the cursor — the
    /// last id the filter kept — is not a position in the scene and
    /// `next_material_ids` starts its circle at the top. That is the conservative
    /// end of it: nothing is skipped, and the walk costs one decode of the scene.
    #[tokio::test]
    async fn a_full_carry_list_leaves_the_mark_for_the_id_it_dropped() {
        let _turn = startup_bound_turn().await;
        let mut dead = Vec::with_capacity(MAX_TRACKED_MATERIAL_IDS);
        for n in 0..u128::try_from(MAX_TRACKED_MATERIAL_IDS).expect("a bound fits a u128") {
            dead.push(material_at(n).0);
        }
        let (good, bytes) = material_at(0xdead);
        assert!(
            !dead.contains(&good),
            "the material the admitted part names is also one of the carried ids, \
             so the bound has nothing to drop and this test witnesses nothing"
        );
        let mut part = part_naming(good);
        part.uuid = Uuid::from_u128(0x5730_0000_0000_0000_0000_0000_0000_0923);
        let frame = frame_admitting(vec![part]).await;
        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let (assets, _release, _arrived, requests) =
            gated_asset_client(vec![(good, bytes)], false).await;
        let caps = MaterialsCaps::with_source(
            Arc::clone(&store),
            Some(Arc::clone(&frame)),
            Some(assets),
            dead,
            still_clock(),
        );

        // Read 1: the carry list is at the bound and the admission names one id
        // more, so the bound fires and the admitted id is the one past it.
        caps.resolve_pending().await;
        assert!(
            store.lock().unwrap().get(good).is_none(),
            "the first read resolved the id the bound was meant to drop, so the \
             bound did not fire and there is no cut for a mark to leave"
        );
        assert!(
            frame.materials_cut().is_some(),
            "the full carry list dropped the admitted id and left no mark, so no \
             later read walks the scene and the face stays hidden for the life of \
             the region"
        );

        let mut reads = 1usize;
        while reads < 10 && store.lock().unwrap().get(good).is_none() {
            caps.resolve_pending().await;
            reads += 1;
        }
        let asked = requests.load(std::sync::atomic::Ordering::SeqCst);
        assert!(
            store.lock().unwrap().get(good).is_some(),
            "the material the full carry list dropped is still not in the store \
             after {reads} reads and {asked} requests; the mark reads {:?}",
            frame.materials_cut()
        );
        assert_eq!(
            reads, 4,
            "the material came back after {reads} reads: read 1 overflows and \
             leaves the mark, reads 2 and 3 carry the dead ids to the attempt bound \
             and give up on them, and read 4 walks from the mark"
        );
        assert_eq!(
            asked,
            3 * MAX_TRACKED_MATERIAL_IDS + 1,
            "the region asked the service for {asked} ids: three reads over the \
             {MAX_TRACKED_MATERIAL_IDS} carried ids at one request each, and the \
             walk's single one"
        );
    }

    /// Q923's third finding, in the dress the review names: a part admitted **after
    /// the start** carries its material in its own `OpenSim`/`Materials` attribute,
    /// and the attribute is adopted with no asset service at all.
    ///
    /// The expectation is the pin's own line order and not a decoding of this input:
    /// `GetLegacyStoredMaterialsInPart` stores what it found at 322, twenty lines
    /// before 392's `GetAsset`, which is the line that needs a service. A region
    /// with `enable_materials = true` and no `asset_server_uri` therefore adopts the
    /// embedded material and fetches nothing, exactly as the start's fill does — and
    /// leaving this leg behind the client made the same object appear after a
    /// restart and not after a load, which is a difference no viewer can be told
    /// about and the pin does not have.
    ///
    /// The face document is the **recorded** one: the `one-plain-element` row of
    /// `fixtures/materials-cap/cases.json`, read through
    /// [`recorded_legacy_element`], which is the row the oracle drove the pin's own
    /// `GetLegacyStoredMaterialsInPart` with. The bare id beside it is the texture's,
    /// and the second assertion is the review's "and keep the bare ids": a bare id
    /// has no material to adopt, so with no service nothing can resolve it and it
    /// stays in the queue. `a_read_with_no_asset_service_takes_nothing` covers that
    /// half and no frame is wired into it, which is why this test needs its own.
    ///
    /// Both configurations are measured, because the finding is the difference
    /// between them: a service that holds nothing adopted the material before the
    /// fix and no service did not.
    #[tokio::test]
    async fn a_read_with_no_asset_service_adopts_what_a_part_carries() {
        let _turn = startup_bound_turn().await;
        let Some((legacy, face)) = recorded_legacy_element() else {
            unreachable!("the recording holds no `one-plain-element` legacy row to read");
        };
        let texture = Uuid::from_bytes([0x9a; 16]);
        for (label, assets) in [
            (
                "a service that holds nothing",
                Some(dead_asset_client().await),
            ),
            ("no service at all", None),
        ] {
            let mut part = part_with_legacy_attribute(legacy, texture, face.clone());
            part.uuid = Uuid::from_u128(0x5730_0000_0000_0000_0000_0000_0000_0931);
            // No peek at the queue here: `TerrainFrame::pending_material_ids`
            // takes rather than reads, so a witness that asked what the admission
            // recorded would have drained the only source `resolve_pending` has
            // and the assertion below would fail on an empty queue whatever the
            // attribute held.
            let frame = frame_admitting(vec![part]).await;
            let store = Arc::new(Mutex::new(MaterialsStore::new()));
            let caps = MaterialsCaps::with_source(
                Arc::clone(&store),
                Some(Arc::clone(&frame)),
                assets,
                Vec::new(),
                still_clock(),
            );
            caps.resolve_pending().await;
            assert!(
                store.lock().unwrap().get(legacy).is_some(),
                "{label}: a part admitted after the start lost the material its own \
                 attribute carried, on the first read and not after a retry"
            );
            assert_eq!(
                store.lock().unwrap().refcount(legacy),
                0,
                "{label}: 322 stores an embedded material without a fetch, so a \
                 refcount above zero means this pass asked the service for something \
                 it was given"
            );
            assert!(
                store.lock().unwrap().get(texture).is_none(),
                "{label}: the bare id the part's texture names was stored, and a \
                 bare id has no material to store"
            );
            // Two more reads, which is the review's three: the embedded leg is
            // taken once and the bare id stays where it is, so neither read has
            // anything to adopt and the figures above do not move.
            for _ in 0..2 {
                caps.resolve_pending().await;
            }
            let store = store.lock().unwrap();
            assert_eq!(
                store.refcount(legacy),
                0,
                "{label}: a later read re-adopted the material a part carried"
            );
            assert!(
                store.get(texture).is_none(),
                "{label}: a later read resolved the bare id with no service"
            );
        }
    }

    /// Q923's fifth finding: the admission queue's bound cut a material this region
    /// could have stored with no service at all, and the leg that goes back for cut
    /// ids was the other one's.
    ///
    /// The review's probe put 256 parts naming bare ids ahead of one carrying the
    /// recorded face and read the store ten times, and the face never arrived. The
    /// queue holds `materials.pending-admissions` — 256 distinct ids, the figure
    /// `ferroan-scene`'s `MAX_PENDING_MATERIAL_IDS`, which is `pub(crate)` to that
    /// crate and so cannot be named from here — so the 257th part's references were
    /// refused, and a refusal is a bound cutting an id, leaving the mark with the
    /// last id the queue took as its cursor. `adopt_carried` then took the embedded
    /// references out of that queue, found none — the queue holds bare ids, which
    /// 392 alone can resolve — and returned above the mark. The material the pin
    /// stores at 322, twenty lines before 392's get, was in neither the store nor
    /// any read after it.
    ///
    /// So the no-service leg walks too, and takes back only what comes embedded: a
    /// bare one names an asset this region cannot reach, and putting it back would
    /// re-queue an id the bound had already refused and reported. One read is the
    /// figure the design gives and the figure this measures — the mark is set, the
    /// walk's limit is [`MAX_TRACKED_MATERIAL_IDS`] against a scene naming 258
    /// references, so the circle ends without reaching it and the mark clears.
    ///
    /// The service leg is not measured here and reaches the same id by its own
    /// walk, later: it empties the queue whole rather than only of the embedded
    /// references, so the 256 bare ids are fetched and missed first, carried to
    /// [`MAX_TRACKED_MATERIAL_ATTEMPTS`] and given up on, and the walk runs once
    /// both the queue and the outstanding list are empty.
    /// `the_walk_finds_the_material_the_start_cut` witnesses that path against a
    /// service, and `ferroan-scene`'s
    /// `the_id_the_queue_refused_is_the_first_one_the_walk_hands_back` witnesses
    /// the refusal and the cursor it leaves.
    #[tokio::test]
    async fn a_full_admission_queue_still_recovers_an_embedded_material_with_no_service() {
        let _turn = startup_bound_turn().await;
        let Some((legacy, face)) = recorded_legacy_element() else {
            unreachable!("the recording holds no `one-plain-element` legacy row to read");
        };
        let texture = Uuid::from_bytes([0x9b; 16]);
        // 256 parts naming bare ids and no more: one fewer and the recorded face is
        // admitted rather than refused, and the test would then witness the leg the
        // tests above already witness.
        let mut parts: Vec<ferroan_scene::ObjectPart> = (0..256u32)
            .map(|n| {
                let (id, _) = material_at(u128::from(n));
                let mut part = part_naming(id);
                part.uuid = Uuid::from_u128(u128::from(n + 1) + 0x5730_0000_0000_0000);
                part.local_id = n + 1;
                part
            })
            .collect();
        let mut carried = part_with_legacy_attribute(legacy, texture, face.clone());
        carried.uuid = Uuid::from_u128(0x5730_0000_0000_0000_0000_0000_0000_0925);
        carried.local_id = 257;
        parts.push(carried);
        let frame = frame_admitting(parts).await;

        // The refusal's own mark, and its cursor is the last id the queue took
        // rather than the one it turned away: this is the assertion that the queue
        // reached its bound at all, because a scene that collapsed onto shared local
        // ids would admit fewer and leave no mark.
        assert_eq!(
            frame.materials_cut(),
            Some(material_at(255).0),
            "the 257th part's admission left no mark, or a mark that is not the last \
             id the queue took, so the queue never reached its bound"
        );

        let store = Arc::new(Mutex::new(MaterialsStore::new()));
        let caps = MaterialsCaps::with_source(
            Arc::clone(&store),
            Some(Arc::clone(&frame)),
            None,
            Vec::new(),
            still_clock(),
        );
        let mut reads = 0usize;
        while reads < 10 && store.lock().unwrap().get(legacy).is_none() {
            caps.resolve_pending().await;
            reads += 1;
        }
        assert!(
            store.lock().unwrap().get(legacy).is_some(),
            "the material a part's own attribute carries is still not in the store \
             after {reads} reads with no service at all, so the queue's bound cost it \
             and no later read went back for it"
        );
        assert_eq!(
            reads, 1,
            "the material took {reads} reads rather than the one the mark gives, so \
             something other than the cut's own walk resolved it"
        );
    }

    /// Q923's second finding: the pin's GET document goes stale by expiry alone,
    /// and an adoption does not drop it.
    ///
    /// An earlier cut of this row dropped that document whenever a pass stored a
    /// material, on a reading of the pin that turned out to be false — that it "has
    /// no GET cache to stale" because it fills the collection before the first
    /// request reaches it. The pin does hold one: `CacheGet`, `CacheGetTime` and a
    /// thirty-second window (746-748), rebuilt only when it is null or older (756),
    /// written at 778 and set back to null nowhere in the module. So a material
    /// stored at 322 after a read is answered from the older document there for the
    /// rest of that window, and the recording holds the shape — `inside_window_same`
    /// true beside a row that joined the store between the two reads,
    /// `after_window_differs` true past it. Ferroan's drop answered a viewer
    /// differently from the pin at every read inside a window, so the drop is gone
    /// and what stands in its place is the two halves of the pin's own reply: the
    /// POST cap reads the collection and no cache (473-551), so the material a rez
    /// changes is there at once, and the GET document is the cached one until the
    /// window ends.
    ///
    /// **No figure in a recording witnesses the drop, and that is the finding.** The
    /// pin's behaviour is a nothing — no line invalidates — and a nothing leaves no
    /// row to compare against. What this test does take from the recording is the
    /// material, the `one-plain-element` row of `fixtures/materials-cap/cases.json`
    /// read through [`recorded_legacy_element`], and the window, the pin's own
    /// `GET_CACHE_SECONDS`, which the integration test
    /// `a_get_over_the_door_carries_a_material_and_honours_the_cache_window` in
    /// `crates/ferroan-region/tests/materials_cap.rs` already pins against a
    /// recorded row's digests.
    ///
    /// Both legs are measured, because they reach the store by two doors — the
    /// service leg's adoption of what the admissions carried, and `adopt_carried`,
    /// the leg a region with no asset service URI takes — and a drop keyed on either
    /// would have been invisible from the other.
    #[tokio::test]
    async fn an_adoption_keeps_the_get_window_and_the_rebuild_past_it_carries_the_material() {
        let _turn = startup_bound_turn().await;
        let Some((legacy, face)) = recorded_legacy_element() else {
            unreachable!("the recording holds no `one-plain-element` legacy row to read");
        };
        let texture = Uuid::from_bytes([0x9a; 16]);
        for (label, assets) in [
            (
                "a service that holds nothing",
                Some(dead_asset_client().await),
            ),
            ("no service at all", None),
        ] {
            let mut part = part_with_legacy_attribute(legacy, texture, face.clone());
            part.uuid = Uuid::from_u128(0x5730_0000_0000_0000_0000_0000_0000_0924);
            let frame = frame_admitting(vec![part]).await;
            let store = Arc::new(Mutex::new(MaterialsStore::new()));

            // The document the last read computed, over an empty store: the cached
            // absence a viewer is answered for the rest of the window.
            let before = {
                let mut held = store.lock().unwrap();
                held.get_cap_reply(0.0)
            };
            assert!(
                store.lock().unwrap().is_empty(),
                "{label}: the store already held a material when the first document \
                 was built, so there is no cached absence for this test to hold and \
                 it witnesses nothing"
            );

            let caps = MaterialsCaps::with_source(
                Arc::clone(&store),
                Some(Arc::clone(&frame)),
                assets,
                Vec::new(),
                still_clock(),
            );
            caps.resolve_pending().await;

            // The half the pin answers at once. 473-551 reads the collection and no
            // cache, so a viewer asking this id by POST is given the material the
            // moment the part is admitted, in either leg.
            let asked = store.lock().unwrap().reply_array(Some(&[legacy]));
            let rows = asked.as_array().to_vec();
            assert_eq!(
                rows.len(),
                1,
                "{label}: a POST for the id answered {} rows, so the material the \
                 part's own attribute carries never reached the store",
                rows.len()
            );
            assert_eq!(
                id_of(&rows[0]),
                legacy,
                "{label}: the POST answered another id"
            );

            // The half the pin answers from the document. Inside the window the
            // cached absence stands, which is the divergence the review measured and
            // the answer Ferroan now gives.
            let inside = {
                let mut held = store.lock().unwrap();
                held.get_cap_reply(GET_CACHE_SECONDS / 2.0)
            };
            assert_eq!(
                inside, before,
                "{label}: a read inside the pin's own window was answered a document \
                 rebuilt after the adoption, which the pin does not do — 756 rebuilds \
                 only past the window and nothing in the module nulls the cache"
            );

            // Past the window the document is rebuilt over a store that now holds
            // the material, so the absence ends on the pin's clock and not on a
            // Ferroan one.
            let past = {
                let mut held = store.lock().unwrap();
                held.get_cap_reply(GET_CACHE_SECONDS + 1.0)
            };
            assert_ne!(
                past, before,
                "{label}: the document past the window is the one built before the \
                 part was rezzed, so the material the store holds is not in it"
            );
            let rows = rows_of(&past);
            assert_eq!(
                rows.len(),
                1,
                "{label}: the document past the window holds {} rows and the store \
                 holds one material",
                rows.len()
            );
            assert_eq!(
                id_of(&rows[0]),
                legacy,
                "{label}: the document past the window carries another id"
            );
        }
    }
}
