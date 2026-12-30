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
//! Five divergences are recorded in `docs/found/Q923.md`, and the first two have
//! files of their own under `docs/tranquillity-bugs/`. The pin's `preprocess`
//! writes `StatusCode = OK` at 262 after every arm but the default, so the 400 a
//! POST's own `catch` sets (482, 537) never reaches the wire and a malformed
//! request is answered 200 with no body, which Ferroan answers as the 400 it
//! means (TB467). One `Zipped` element type throws where the rest answer bytes:
//! `AsBinary` on a **map** throws at 491, which sits outside the `try` at 493, so
//! the throw unwinds past 262 and `SimpleStreamHandler.Handle`'s catch (98-101)
//! answers 500 and logs nothing at all — Ferroan refuses the same body with a 400
//! (TB468). The whole-store reply sorts by id where the pin enumerates a
//! dictionary. One `Zipped` element is refused past
//! [`MAX_ZIPPED_BYTES`](ferroan_scene::materials_store::MAX_ZIPPED_BYTES) where
//! the pin inflates without a cap. And one request is refused past
//! [`MAX_REQUEST_IDS`](ferroan_scene::materials_store::MAX_REQUEST_IDS) ids
//! where the pin counts nothing.

use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use uuid::Uuid;

use ferroan_client::{CapAnswer, CapExchange, CapGrantSet, CapService, CapTarget};
use ferroan_config::Config;
use ferroan_llsd::Llsd;
use ferroan_scene::materials::parse_request;
use ferroan_scene::materials_store::{DecodedAsset, MaterialsStore, request_ids_within_bound};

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
}

impl MaterialsCaps {
    /// A capability over `store`, reading the clock `region_clock` answers.
    pub fn new(store: Arc<Mutex<MaterialsStore>>) -> Self {
        Self {
            store,
            now: region_clock(),
        }
    }

    /// A capability over `store` with an explicit clock, for a test that has to
    /// cross the thirty-second window at 756.
    pub fn with_clock(store: Arc<Mutex<MaterialsStore>>, now: Now) -> Self {
        Self { store, now }
    }

    /// The store this capability reads and the rest of the row fills.
    pub fn store(&self) -> &Arc<Mutex<MaterialsStore>> {
        &self.store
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
/// instead, and it bounds the walk and the fetches together: the walk stops
/// collecting at it and the fetch loop then has no more than that many to do.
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

/// Why one start's fill stopped before it ran out of groups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FillStop {
    /// The walk named [`MAX_STARTUP_MATERIAL_ASSETS`] distinct ids.
    Count,
    /// [`MAX_STARTUP_FILL`] elapsed before the fetches were done.
    Time,
}

/// What one start's fill of the store found and did with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialsFill {
    /// Distinct non-nil material ids the walk named, in the order it met them.
    pub named: usize,
    /// How many of those the asset service answered with an asset
    /// (`GetStoredMaterialInFace` 392-397).
    pub answered: usize,
    /// How many of those decoded to a record the store now holds (422-432).
    pub stored: usize,
    /// How many decoded to an ordinary diffuse face, which 413-420 clears the
    /// face's id for and stores nothing.
    pub cleared: usize,
    /// [`None`] when the walk ran to the end of the groups.
    pub stopped: Option<FillStop>,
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
/// **The `DynAttrs` migration is not ported.** `GetStoredMaterialsInPart` runs
/// `GetLegacyStoredMaterialsInPart` (299-332) first, which reads a part's
/// `OpenSim`/`Materials` dictionary, removes the attribute and marks the part
/// changed. [`MaterialsStore::adopt_legacy`] decodes those elements and exists,
/// but nothing here calls it: a part the frame loaded is not writable from
/// this path, and migrating without the removal and the change flag would leave
/// the attribute in the row for the next start to migrate again.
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
/// referencing faces. This walk dedups on `seen` and so names each distinct id
/// once: the *fetch* behaviour is the pin's, because 386-389 does not fetch a
/// second time either, but every material the fill stores keeps a count of 1.
/// Nothing reads that count today, the removal path being unported, and it is
/// recorded here because it is a trap for whoever ports it: `RemoveMaterial`
/// (853-871) deletes only at exactly zero, so a part removal would delete a
/// material other faces still reference. The fix is not in this function. It
/// needs the store to raise a count for an id it already holds, and
/// [`MaterialsStore::decode_asset`] refuses an already-held id rather than
/// raising one.
///
/// Every size on this path is bounded from outside: the groups and the parts by
/// the object loader's own `MAX_REGION_OBJECTS` and `MAX_LINKSET_PRIMS`, the
/// faces by `MAX_FACES`, each texture blob by `MAX_TEXTURE_BYTES` (`from_bytes`
/// refuses a longer one and the walk skips it), each asset body by
/// `MAX_ASSET_BODY`, and the ids named and the time spent by the two constants
/// above. The walk is sequential and on the start's own task; it starts no thread
/// and no task of its own.
pub async fn fill_stored_objects(
    store: &Mutex<MaterialsStore>,
    groups: &[ferroan_scene::ObjectGroup],
    assets: &crate::remote_asset::AssetClient,
) -> MaterialsFill {
    fill_stored_objects_with_clock(store, groups, assets, region_clock()).await
}

/// [`fill_stored_objects`] over an explicit clock, for a test that has to cross
/// [`MAX_STARTUP_FILL`]. The reading is the region's own — `region_clock`,
/// monotonic seconds since this process's first reading — and the bound is a
/// difference between two of its readings, the shape the module's other clock is
/// and the one `Util.GetTimeStamp` has (`Util.cs` 3678-3682).
pub async fn fill_stored_objects_with_clock(
    store: &Mutex<MaterialsStore>,
    groups: &[ferroan_scene::ObjectGroup],
    assets: &crate::remote_asset::AssetClient,
    now: Now,
) -> MaterialsFill {
    let mut fill = MaterialsFill::default();
    let started = now();
    let mut seen = std::collections::HashSet::new();
    let mut ids: Vec<Uuid> = Vec::new();

    // 339-372 over every part of every group.
    'walk: for group in groups {
        for part in &group.parts {
            // `new Primitive.TextureEntry(part.Shape.TextureEntry)` (344). A blob
            // that will not decode contributes no id, as 381's null shape does.
            let Ok(entry) = ferroan_types::TextureEntry::from_bytes(&part.shape.texture) else {
                continue;
            };
            // 355-358 reads the default texture first and 361-364 each present
            // face after it. A face the wire left out is null at the pin and
            // `None` here, and contributes nothing on either side; the default
            // face's own id is inherited by the faces that do not carry the
            // attribute, which is what `TextureFaceView` answers.
            let mut named = Vec::with_capacity(ferroan_types::MAX_FACES + 1);
            if let Some(view) = entry.default_view() {
                named.push(view.material_id);
            }
            for index in 0..ferroan_types::MAX_FACES {
                if let Some(view) = entry.face_view(index) {
                    named.push(view.material_id);
                }
            }
            for id in named {
                // 378: `if (id.IsZero()) return false;`
                if id.is_nil() || !seen.insert(id) {
                    continue;
                }
                if ids.len() >= MAX_STARTUP_MATERIAL_ASSETS {
                    fill.stopped = Some(FillStop::Count);
                    ferroan_diag::drop_bound(
                        ferroan_diag::MATERIALS_STARTUP_ASSETS,
                        ferroan_diag::Kind::Hard,
                        MAX_STARTUP_MATERIAL_ASSETS as u64,
                        (ids.len() + 1) as u64,
                        "RenderMaterials",
                    );
                    break 'walk;
                }
                ids.push(id);
            }
        }
    }

    fill.named = ids.len();
    for id in ids {
        if now() - started >= MAX_STARTUP_FILL.as_secs_f64() {
            fill.stopped = Some(FillStop::Time);
            ferroan_diag::drop_bound(
                ferroan_diag::MATERIALS_STARTUP_ASSETS,
                ferroan_diag::Kind::Hard,
                MAX_STARTUP_MATERIAL_ASSETS as u64,
                fill.named as u64,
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
        DecodedAsset, MAX_REQUEST_IDS, MAX_ZIPPED_BYTES, MaterialsStore,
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

    /// One legacy material, stored the way the asset service would hand it over:
    /// the face names an `osmaterial` asset by its content hash and the store
    /// decodes those bytes (`GetStoredMaterialInFace` 377-435).
    fn store_material(store: &mut MaterialsStore, byte: u8) -> Uuid {
        let mut face = FaceMaterial {
            normal_map_id: Uuid::from_bytes([byte; 16]),
            ..FaceMaterial::default()
        };
        face.gen_id();
        let id = face.id;
        let data = face.to_asset_bytes();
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

    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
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

    /// The same readout for a bound that drops work rather than refusing a
    /// request, which [`ferroan_diag::drop_bound`] counts under `action="drop"`.
    fn drop_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"drop\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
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

    /// An asset client pointed at a port nothing listens on. The startup walk's
    /// fetch loop answers `Err` from every id and stores nothing, which is what
    /// lets the count-bound test below assert about the walk alone.
    fn dead_asset_client() -> crate::remote_asset::AssetClient {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        crate::remote_asset::AssetClient::new("http://127.0.0.1:1", http)
            .expect("a non-empty service uri builds a client")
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
            refuse_count(&after, MATERIALS_ZIPPED_BYTES),
            refuse_count(&before, MATERIALS_ZIPPED_BYTES) + 1,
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
            refuse_count(&after, MATERIALS_REQUEST_IDS),
            refuse_count(&before, MATERIALS_REQUEST_IDS) + 1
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

    /// 257 distinct ids over 257 stored parts: the walk names the first
    /// [`MAX_STARTUP_MATERIAL_ASSETS`] of them, stops, and reports the bound with
    /// the count it stopped at.
    ///
    /// The asset service answers nothing here, so this witnesses the collection
    /// half of [`fill_stored_objects`] alone — which is the half the bound is on.
    /// The fetch half over a service that does answer is witnessed end to end by
    /// `startup.rs`'s `the_cap_stage_serves_the_materials_the_loaded_objects_
    /// reference`, against the recording's own `osmaterial` bytes.
    #[tokio::test]
    async fn the_startup_fill_stops_at_the_count_bound_and_reports_it() {
        let _turn = startup_bound_turn().await;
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
        let fill = fill_stored_objects(&store, &groups, &dead_asset_client()).await;
        let after = ferroan_diag::metrics();
        assert_eq!(
            fill.stopped,
            Some(FillStop::Count),
            "the walk ran past the bound: {fill:?}"
        );
        assert_eq!(
            fill.named, MAX_STARTUP_MATERIAL_ASSETS,
            "the walk named {} ids and the bound is {MAX_STARTUP_MATERIAL_ASSETS}",
            fill.named
        );
        assert_eq!(fill.answered, 0, "a dead service answered an id");
        assert_eq!(fill.stored, 0, "a dead service stored a material");
        assert!(
            store.lock().unwrap().is_empty(),
            "the bound still stored a material"
        );
        assert_eq!(
            drop_count(&after, ferroan_diag::MATERIALS_STARTUP_ASSETS),
            drop_count(&before, ferroan_diag::MATERIALS_STARTUP_ASSETS) + 1,
            "the bound was crossed and not reported"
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
    /// The control is the test above: over 257 ids on the real clock it stops at
    /// the count bound instead, and a fill with no ceiling would run all 100.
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
        let fill = fill_stored_objects_with_clock(&store, &groups, &dead_asset_client(), now).await;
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
            drop_count(&after, ferroan_diag::MATERIALS_STARTUP_ASSETS),
            drop_count(&before, ferroan_diag::MATERIALS_STARTUP_ASSETS) + 1,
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
        let fill = fill_stored_objects(&store, &groups, &dead_asset_client()).await;
        assert_eq!(
            fill,
            MaterialsFill {
                named: 1,
                answered: 0,
                stored: 0,
                cleared: 0,
                stopped: None,
            },
            "an unreadable blob, a nil id and a repeated id are not two ids and \
             not a stop"
        );
    }
}
