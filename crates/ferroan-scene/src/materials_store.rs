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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.OptionalModules/Materials/MaterialsModule.cs
//     (the ten state fields 55-66, `m_maxMaterialsPerTransaction` 58 read at
//       78, GetLegacyStoredMaterialsInPart 269-334, GetStoredMaterialsInPart
//       339-372, GetStoredMaterialInFace 377-435, RemoveMaterialsInPart
//       437-454, RemoveMaterialInFace 456-471, RenderMaterialsPostCap's
//       per-element loop 498-531, RenderMaterialsGetCap 750-782,
//       GetMaterial 815-820, GetMaterialCopy 822-827, AddNewMaterial 829-851,
//       RemoveMaterial 853-871 and EventManager_OnBackup 129-210)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q923's materials store: the region's set of legacy materials, their
//! refcounts, the pending-write set a backup drains and the thirty-second cache
//! the GET cap answers from.
//!
//! [`crate::materials`] is the record and its two encodings; this is the
//! collection the `RenderMaterials` capability reads. The pin keeps all of it
//! in `MaterialsModule` under one lock (`materialslock`, 59) and reaches it
//! from three directions — the caps, the scene's part-add and part-remove
//! events, and the LSL prim-params setters — so the collection is here and the
//! handlers are in `ferroan-region`'s `materials`, beside the cap dispatch.
//!
//! Four of the pin's rules are reproduced rather than improved, and
//! [docs/found/Q923.md](../../../docs/found/Q923.md) records each:
//!
//! * **A refcount that reaches exactly zero is the only deletion.**
//!   `RemoveMaterial` (853-871) and `RemoveMaterialInFace` (456-471) both
//!   decrement and enqueue only on `== 0`, so a decrement from zero gives `-1`
//!   and never enqueues, and a material two faces shared is only queued when
//!   the second face leaves. [`MaterialsStore::remove`] and
//!   [`MaterialsStore::remove_face`] keep that arithmetic, negative counts
//!   included.
//! * **A backup removes at most five.** `EventManager_OnBackup` (138-159) takes
//!   the idle branch when `m_changed` is empty, scans `delayedDelete` under
//!   `throttle < 5` (145-158) and returns at 159 before building a store list,
//!   so an idle region garbage-collects five materials per backup and no more.
//!   Five is the *removal* budget and not the number of ids looked at: `++throttle`
//!   at 155 sits inside both `if`s, so an id that was queued and then came back
//!   to life is dequeued and passed over for free, and the scan goes on.
//!   The store list is built only on the other branch (162-182), forced at
//!   162-166 and aged by thirty seconds at 170 on the periodic path.
//!   [`MaterialsStore::backup`] returns the ids to remove and the ids to write
//!   and touches no asset service; the caller writes them.
//! * **The GET reply is cached for thirty seconds.** `RenderMaterialsGetCap`
//!   (750-782) rebuilds only when the cache is null or `now - CacheGetTime >
//!   30` (756), and it stamps `CacheGetTime` *before* rebuilding (758), so a
//!   rebuild that produced nothing still resets the clock.
//!   [`MaterialsStore::get_cap_reply`] keeps both halves.
//! * **`MaxMaterialsPerTransaction` is advertised and never enforced.** The
//!   module reads it at 78 and publishes it as a feature at 124, and no other
//!   line in the pin compares a transaction against it. Ferroan does not
//!   enforce it either; what it bounds instead are the two sizes the cap reads
//!   from the wire and the pin leaves open, [`MAX_REQUEST_IDS`] and
//!   [`MAX_ZIPPED_BYTES`].
//!
//! One order is Ferroan's own and is not the pin's. `m_Materials` is a
//! `Dictionary`, so the GET reply enumerates it in an order no two runs need
//! agree on, and the pin's own comment at 519-522 shows a viewer keying on `ID`
//! rather than on position. [`MaterialsStore::reply_array`] sorts the
//! whole-store arm by id, which is the only order a fixture can compare against
//! and the only one a replay can reproduce; the POST arm keeps the request's own
//! order, because there the pin does too (498-531).

use std::collections::{BTreeMap, HashMap, VecDeque};

use ferroan_llsd::{Llsd, Map};
use ferroan_types::TextureEntry;
use uuid::Uuid;

use crate::materials::{
    EMPTY_MATERIALS_RESPONSE, FaceMaterial, ZippedError, encode_reply, parse_request,
    z_compress_osd, z_decompress_to_osd,
};
use crate::payloads::DynAttrs;

/// `[Materials] MaxMaterialsPerTransaction`, default 50 (58, read at 78).
///
/// Published as a simulator feature and never compared against anything: no
/// other line in `MaterialsModule.cs` reads the field. It is carried here
/// because a row that reports it needs the number, and because Ferroan's two
/// real bounds below are the ones the pin lacks.
pub const MAX_MATERIALS_PER_TRANSACTION: i32 = 50;

/// How many material ids one POST may name.
///
/// The pin loops over whatever the viewer sent (498-531) with no count in
/// sight, and every element is a dictionary lookup and an encode, so a request
/// of a million nil ids is a million lookups. AGENTS.md §6 bounds every size
/// that comes from outside; this is the count bound, and it is reported through
/// `materials.request-ids` rather than truncating, because a reply that answered
/// only the first N ids would tell the viewer its materials were absent.
pub const MAX_REQUEST_IDS: usize = 512;

/// How many bytes one `Zipped` element may inflate to.
///
/// The pin decompresses straight into a `MemoryStream` (805-813) with no cap at
/// all, and a few hundred compressed bytes carry a gigabyte of LLSD. This is the
/// inflated size, not the compressed one, and it is checked before a single LLSD
/// node exists; `materials.zipped-bytes` reports the hit.
pub const MAX_ZIPPED_BYTES: usize = 4 * 1024 * 1024;

/// `now - CacheGetTime > 30` (756), in `Util.GetTimeStamp()` seconds.
pub const GET_CACHE_SECONDS: f64 = 30.0;

/// `EventManager_OnBackup`'s delete throttle on its idle branch (144-158): the
/// loop runs while `throttle < 5`, and `++throttle` at 155 sits inside both
/// `if`s, so the counter rises only for a material the backup **removed**.
///
/// An id whose refcount rose again after it was queued, or that has already left
/// the store, costs the pin none of the five when it is dequeued, and the loop
/// goes on to the next. [`MaterialsStore::backup`] keeps that arithmetic, so one
/// backup can walk a queue of stale entries and still remove its five.
const BACKUP_DELETE_THROTTLE: usize = 5;

/// What [`MaterialsStore::decode_asset`] answered for one face.
///
/// `GetStoredMaterialInFace` (377-435) answers a `bool` — "the part changed" —
/// and performs three different outcomes behind it, so the three are named
/// here and the caller does the face write each one implies.
#[derive(Clone, Debug, PartialEq)]
pub enum DecodedAsset {
    /// No asset, no data, or data that is not a material: the pin's
    /// `return false` at 381, 389, 396 and 409, which leaves the face's
    /// `MaterialID` alone because "the grid may just be down" (395's comment).
    Missing,
    /// The asset decoded to a material that is an ordinary diffuse face
    /// (413-420). The caller sets the face's `MaterialID` to the nil UUID and
    /// the part is changed; nothing is stored.
    Cleared,
    /// The asset decoded to a material worth keeping (422-432). The caller
    /// leaves the face alone; the store holds it at refcount 1 and **not** in
    /// the pending-write set, because an asset already on the grid is already
    /// persisted (424-432 writes no `m_changed`, which is the pin's own).
    Stored(FaceMaterial),
}

/// One material reference a part leaves for the capability's read path
/// (Q923's first finding).
///
/// The id and, when the part carried it, the material itself. The pin holds no
/// queue between an admission and the collection: `GetStoredMaterialsInPart`
/// (339-372) reads the part's own `OpenSim`/`Materials` attribute at 348 and
/// stores what it finds with `m_Materials[id] = fmat` at 322, and only then
/// walks the faces at 352-364, where 386 finds an id the collection already holds
/// and 392 fetches one it does not. Ferroan admits on the frame thread and reads
/// the asset service on the region's tokio side, so the reference waits on the
/// store's queue, and this is what waits: an id alone would send the read path to
/// fetch an asset the part already brought with it, and a region with no asset
/// service would lose the material outright.
///
/// Fixed size, which is the reason the queue carries this and not the attribute.
/// The `Material` element is an LLSD map of no bounded length; [`FaceMaterial`]
/// is what it is parsed into — eighteen scalars and three uuids — so the queue's
/// depth bounds the bytes it holds as well as the ids it holds, and the unbounded
/// half stays on the frame thread that read the part.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialRef {
    /// The `osmaterial` asset id the part names, never nil: both readers drop a
    /// nil id, [`legacy_entry_id`] over 310's `AsUUID()` and the texture reader
    /// over 378's.
    pub id: Uuid,
    /// The material the part carried itself, or `None` when an asset get is the
    /// only path to it.
    pub embedded: Option<FaceMaterial>,
}

impl MaterialRef {
    /// One id and no material, the shape an asset get is the only path to.
    pub fn named(id: Uuid) -> Self {
        Self { id, embedded: None }
    }

    /// One id and the material the part carried itself.
    pub fn carried(id: Uuid, material: FaceMaterial) -> Self {
        Self {
            id,
            embedded: Some(material),
        }
    }

    /// Fold one reference into a list that already holds references, keeping the
    /// order, and attaching a material to a held reference that carries none
    /// (Q923's first finding).
    ///
    /// Two rules, and they are not the same rule. **The first reference to an id
    /// owns its slot**: the list is keyed by id, as the store's queue is, so the
    /// order the references arrived in is the order the pin would have read them
    /// and a later reference does not move an earlier one. **A material attaches
    /// only to a slot that is still bare**: 348 runs before 352, so a part's own
    /// `OpenSim`/`Materials` attribute is the first thing that can store an id and
    /// a face naming the same id after it finds the id held at 386 and raises a
    /// refcount instead of fetching; a bare slot is one the pin would have tried
    /// to fill from an asset, and the material the part brought is a better answer
    /// than a get that 393-397 may not answer.
    ///
    /// What this does **not** do is replace a material a held reference already
    /// carries. Every assignment into `m_Materials` in the pin is guarded by a
    /// `ContainsKey` test that skips — 311-312 over the attribute, 386-390 over a
    /// face, 685-692 over the PUT and 841-848 over `AddNewMaterial` — so 322 is
    /// reached only when the collection does not hold the id, and the collection
    /// ends with the **first** material stored for it and not the last. A part
    /// rezzed over an id the region already holds therefore keeps what the faces
    /// render; a replacement would change it under a live refcount and without
    /// stamping `m_changed`, so the new value would never be written back either.
    /// [`MaterialsStore::adopt_embedded`] applies the same skip to the store.
    pub fn fold(
        refs: &mut Vec<MaterialRef>,
        seen: &mut HashMap<Uuid, usize>,
        reference: MaterialRef,
    ) {
        let MaterialRef { id, embedded } = reference;
        match seen.get(&id) {
            None => {
                seen.insert(id, refs.len());
                refs.push(MaterialRef { id, embedded });
            }
            Some(at) => {
                // 311's skip on the material side: a slot that already carries a
                // material keeps it, and a bare one takes this reference's.
                if refs[*at].embedded.is_none() {
                    refs[*at].embedded = embedded;
                }
            }
        }
    }
}

/// The region's legacy materials: `m_Materials`, `m_MaterialsRefCount`,
/// `m_changed`, `delayedDelete` (55-66) and the GET cache (746-748).
///
/// No interior mutability and no lock of its own. The pin guards all five
/// fields with one `object` (59) and takes it in eight places (133, 308, 384,
/// 462, 504, 681, 839, 858); here the holder
/// guards the store, because a Rust caller cannot hold a reference into a
/// `Mutex` across an `await` and the cap's handlers do not need to.
#[derive(Default)]
pub struct MaterialsStore {
    /// `m_Materials` (61), public on the pin and read by nothing outside it.
    materials: HashMap<Uuid, FaceMaterial>,
    /// `m_MaterialsRefCount` (62), also public on the pin.
    refcounts: HashMap<Uuid, i32>,
    /// `m_changed` (64), `Dictionary<FaceMaterial, double>`.
    ///
    /// Keyed by material id instead of by the record. The pin's key is
    /// `FaceMaterial.GetHashCode` (202-223), a bit-pattern walk, and its
    /// `Equals` (225-252) ignores `ID`, the dead alpha and the two hash
    /// fields — but a record's id *is* the MD5 of its asset bytes, and the
    /// asset bytes carry neither `ID` nor the alpha, so two records the pin
    /// calls equal always carry the same id and two records with different ids
    /// are never equal. The two keys select the same set, and the id key needs
    /// no unsafe hash.
    changed: BTreeMap<Uuid, f64>,
    /// `delayedDelete` (65), which a backup walks and removes at most five from.
    delayed_delete: VecDeque<Uuid>,
    /// `CacheGet`, `CacheGetLock` and `CacheGetTime` (746-748): the encoded GET
    /// reply and the
    /// second it was built at.
    cache_get: Option<(f64, Vec<u8>)>,
}

impl MaterialsStore {
    /// An empty store, as a region with no legacy materials starts.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many materials the store holds: `m_Materials.Count`.
    pub fn len(&self) -> usize {
        self.materials.len()
    }

    /// Whether the store holds nothing, which is what a fresh region answers
    /// both caps with and what [`EMPTY_MATERIALS_RESPONSE`] encodes.
    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }

    /// `GetMaterial(UUID)` (815-820): the **live** record, or nothing.
    ///
    /// The pin hands back the reference it holds and takes no lock, and its
    /// callers treat it as borrowed. [`MaterialsStore::get_copy`] is the one
    /// that copies, because the LSL setters mutate what they are given.
    pub fn get(&self, id: Uuid) -> Option<&FaceMaterial> {
        self.materials.get(&id)
    }

    /// `GetMaterialCopy(UUID)` (822-827): `new FaceMaterial(fm)`, or nothing.
    ///
    /// The copy drops the id and the dead alpha, exactly as the pin's copy
    /// constructor (139-163) does, so a caller that means to keep the identity
    /// re-assigns it — which is what `GetStoredMaterialInFace` (422) and
    /// `AddNewMaterial` (837) both do after generating one.
    pub fn get_copy(&self, id: Uuid) -> Option<FaceMaterial> {
        self.materials.get(&id).map(FaceMaterial::from_copy)
    }

    /// `AddNewMaterial(FaceMaterial)` (829-851), and the answer to "what does
    /// the store hold now" for a material a caller has just built.
    ///
    /// Three rules of the pin, in its own order:
    ///
    /// 1. An ordinary diffuse face is not stored at all. The no-op test (831)
    ///    sets the record's id to the nil UUID and returns it, so a caller that
    ///    keeps the record sees the nil and knows no asset exists.
    /// 2. Otherwise the id is generated **before** the lock is taken (837, the
    ///    lock at 839), and it mutates the caller's record.
    /// 3. On a content-hash collision the incoming record is discarded and only
    ///    the refcount rises (841-842): the stored record keeps its identity and
    ///    `m_changed` is not re-stamped. A first sighting stores the record at
    ///    refcount 1 and stamps `changed` with `now`.
    pub fn add_new(&mut self, incoming: &mut FaceMaterial, now: f64) -> Uuid {
        if incoming.is_noop() {
            incoming.id = Uuid::nil();
            return Uuid::nil();
        }
        incoming.gen_id();
        let id = incoming.id;
        match self.refcounts.get_mut(&id) {
            Some(count) => {
                *count += 1;
            }
            None => {
                self.materials.insert(id, incoming.clone());
                self.refcounts.insert(id, 1);
                self.changed.insert(id, now);
            }
        }
        id
    }

    /// `RemoveMaterial(UUID)` (853-871): the refcount half of a removal.
    ///
    /// A nil id returns at once (855). Otherwise the count drops and **only at
    /// exactly zero** does the record leave the pending-write set and enter
    /// `delayedDelete` (862-868). The record itself stays in `m_Materials` and
    /// the asset cache is not expired here; a backup does both later (152-154).
    /// A decrement from zero gives `-1` and enqueues nothing, which is the
    /// pin's own arithmetic and not a mistake this file corrects.
    pub fn remove(&mut self, id: Uuid) {
        if id.is_nil() {
            return;
        }
        let Some(count) = self.refcounts.get_mut(&id) else {
            return;
        };
        *count -= 1;
        if *count == 0 {
            self.changed.remove(&id);
            self.delayed_delete.push_back(id);
        }
    }

    /// `RemoveMaterialInFace(face)` (456-471), without the face.
    ///
    /// The pin's method decrements the refcount of the material one face names
    /// and queues it at zero; the face itself is the caller's. It answers
    /// whether a decrement happened, which is the only thing a caller outside
    /// the module can act on.
    pub fn remove_face(&mut self, material_id: Uuid) -> bool {
        if material_id.is_nil() {
            return false;
        }
        if !self.refcounts.contains_key(&material_id) {
            return false;
        }
        self.remove(material_id);
        true
    }

    /// `GetStoredMaterialInFace`'s (377-435) decode half: what one `osmaterial`
    /// asset's bytes say, and what the store does about it.
    ///
    /// The asset lookup itself is not here. The pin calls
    /// `m_scene.AssetService.Get(id.ToString())` (392) and takes four separate
    /// nulls to `return false` (393-397), which on Ferroan's side is
    /// `ferroan_region`'s asset client and not the scene's; what comes here is
    /// the part after the bytes arrive — the XML parse whose failure the pin
    /// logs as "cannot decode material asset" (402-410), the no-op test that
    /// clears the face (413-420), and the store at refcount 1 (422-432).
    ///
    /// A record already in the store answers [`DecodedAsset::Missing`] with its
    /// refcount raised, which is the pin's 386-389 and is *not* the same as an
    /// asset that failed to decode: the face keeps its id either way, but only
    /// this branch means another face is now sharing the material.
    pub fn decode_asset(&mut self, id: Uuid, data: &[u8]) -> DecodedAsset {
        if id.is_nil() {
            return DecodedAsset::Missing;
        }
        if self.refcounts.contains_key(&id) {
            if let Some(count) = self.refcounts.get_mut(&id) {
                *count += 1;
            }
            return DecodedAsset::Missing;
        }
        if data.is_empty() {
            return DecodedAsset::Missing;
        }
        // `(OSDMap)OSDParser.DeserializeLLSDXml(data)` (404), whose throw the
        // pin catches and logs.
        let Ok(document) = parse_request(data) else {
            return DecodedAsset::Missing;
        };
        let Some(map) = document.as_map() else {
            return DecodedAsset::Missing;
        };
        let mut face = FaceMaterial::from_osd_map(map);
        if face.is_noop() {
            // 413-420: the face is cleaned and the part is changed, and
            // nothing is stored, so the decoded record goes no further.
            return DecodedAsset::Cleared;
        }
        face.id = id;
        self.materials.insert(id, face.clone());
        self.refcounts.insert(id, 1);
        DecodedAsset::Stored(face)
    }

    /// The pin's legacy `DynAttrs` migration, `GetLegacyStoredMaterialsInPart`'s
    /// per-element half (299-332).
    ///
    /// An OAR or a backup written before the material store existed carries the
    /// materials in the part's `OpenSim`/`Materials` dictionary attribute as an
    /// array of `{ID, Material}` maps. Each element is decoded the same way an
    /// asset is, with two differences the pin keeps: the store's refcount starts
    /// at **0** and not 1 (323), and `m_changed` is not stamped (321-323), so a
    /// migrated material is not written back and is eligible for the next
    /// backup's delete queue. An id the store already holds is skipped (311-312),
    /// as is a no-op material (315-319), and as is a nil id — which
    /// [`legacy_entries`] never hands over, and which the pin would have adopted
    /// under when 310's `AsUUID()` answered `UUID.Zero` for it.
    ///
    /// `documents` is one decoded element's `Material` map per entry, in the
    /// order the array held them; the parse of the array itself and the
    /// destructive `RemoveStore` are the caller's, because they need the part's
    /// own attribute store.
    pub fn adopt_legacy(&mut self, entries: &mut Vec<(Uuid, Map)>) {
        for (id, map) in std::mem::take(entries) {
            if id.is_nil() || self.refcounts.contains_key(&id) {
                continue;
            }
            let mut face = FaceMaterial::from_osd_map(&map);
            if face.is_noop() {
                continue;
            }
            face.id = id;
            self.materials.insert(id, face);
            self.refcounts.insert(id, 0);
        }
    }

    /// `m_Materials[id] = fmat` (322) over the entries an **admitted** part
    /// carried itself (Q923's first finding).
    ///
    /// The same assignment and the same skip [`Self::adopt_legacy`] ports, and
    /// there is no difference between them. 311-312's `ContainsKey` test guards
    /// 322, and so does every other assignment into the collection in the module
    /// (386-390 over a face, 685-692 over the PUT, 841-848 over `AddNewMaterial`),
    /// so the collection ends with the **first** material stored for an id and not
    /// the last. The two callers differ in where their entries come from — a
    /// decoded `DynAttrs` element for the migration, a folded [`MaterialRef`] for
    /// a part rezzed after the start — and not in what the collection ends with.
    ///
    /// The skip is what makes an admission safe over an id the region is already
    /// using. A part rezzed whose own attribute names an id an earlier part's face
    /// fetched leaves the fetched material in place: 386-390 raised its refcount
    /// and 311-312 lets this one skip, so the faces keep rendering what they were
    /// pointed at. Replacing it instead would change what they render under a live
    /// count, and 322's path stamps no `m_changed`, so the replacement would never
    /// be written back either and the store would diverge from the asset table for
    /// the life of the region.
    ///
    /// The refcount follows 323 and not 392's: an embedded material starts at
    /// **0** and is not stamped into `m_changed`, so it is not written back, as in
    /// the migration.
    ///
    /// Answers how many entries the store now holds an embedded material for,
    /// which is less than `entries.len()` when an id is nil, the face is the pin's
    /// no-op (315-319), or the store already held the id (311-312).
    pub fn adopt_embedded(&mut self, entries: &[MaterialRef]) -> usize {
        let mut stored = 0usize;
        for entry in entries {
            let Some(face) = entry.embedded.as_ref() else {
                continue;
            };
            if entry.id.is_nil() || face.is_noop() {
                continue;
            }
            // 311-312, tested on `m_Materials` and not on the refcount dict,
            // which is the dict the pin tests. The two are written and removed
            // together — 322-323, 426-427, 845-846 and 152-153 — so the test
            // cannot disagree with one over the other.
            if self.materials.contains_key(&entry.id) {
                continue;
            }
            let mut face = face.clone();
            face.id = entry.id;
            self.materials.insert(entry.id, face);
            self.refcounts.insert(entry.id, 0);
            stored += 1;
        }
        stored
    }

    /// `RenderMaterialsGetCap`'s inner loop (762-770) and `RenderMaterialsPostCap`'s
    /// (498-531), as one array of `{ID, Material}` maps.
    ///
    /// Sorted by id, which is Ferroan's own order and not the pin's: `m_Materials`
    /// is a `Dictionary` and enumerates in an order no two runs need agree on.
    /// A viewer keys on `ID`, and the pin's own comment at 519-522 shows it
    /// doing so, so no reader depends on the position.
    ///
    /// `IDs` selects: `None` is the GET cap's whole store, `Some` is the POST
    /// cap's list, whose unknown ids the pin skips with a log line (517-523) and
    /// deliberately does **not** fall back to the asset service.
    pub fn reply_array(&self, ids: Option<&[Uuid]>) -> Llsd {
        let rows: Vec<(Uuid, &FaceMaterial)> = match ids {
            // 762-770 enumerates `m_Materials`, a `Dictionary` whose order the
            // pin does not fix and a viewer does not read: it keys on `ID`. So
            // the whole-store arm sorts, which is Ferroan's order and not a
            // claim about the pin's.
            None => {
                let mut all: Vec<(Uuid, &FaceMaterial)> = self
                    .materials
                    .iter()
                    .map(|(id, face)| (*id, face))
                    .collect();
                all.sort_by_key(|(id, _)| *id);
                all
            }
            // 498-531 appends one row per element of the request, **in the
            // request's own order**, and appends a repeat of one id twice. That
            // order is the viewer's, so Ferroan keeps it rather than sorting it
            // away: the recording's `post-ordered` and `post-repeat` rows are
            // compared row for row and by inflated document, not by stream.
            Some(wanted) => wanted
                .iter()
                .filter_map(|id| self.materials.get(id).map(|face| (*id, face)))
                .collect(),
        };
        let mut array = Vec::with_capacity(rows.len());
        for (id, face) in rows {
            let mut row = Map::new();
            // `["ID"] = OSD.FromBinary(kvp.Key.GetBytes())` (766, 510): the raw
            // sixteen bytes, which the XML writer renders base64 inside a
            // `<binary>` element.
            row.insert("ID".to_owned(), Llsd::Binary(id.as_bytes().to_vec()));
            row.insert("Material".to_owned(), face.to_osd());
            array.push(Llsd::Map(row));
        }
        Llsd::Array(array)
    }

    /// The whole store's reply, `RenderMaterialsGetCap`'s cached document
    /// (750-782): rebuilt only when the cache is null or older than
    /// [`GET_CACHE_SECONDS`], and stamped **before** the rebuild so a rebuild
    /// that answers nothing still resets the clock (758).
    ///
    /// The pin answers `CacheGet ?? GetPutEmptyResponseBytes` (780), and the
    /// `??` is unreachable once the branch above has run — the cache is always
    /// Some by then — so the constant is the empty store's own encoding and
    /// [`MaterialsStore::zipped_reply`] produces the same bytes for it.
    pub fn get_cap_reply(&mut self, now: f64) -> Vec<u8> {
        let stale = match &self.cache_get {
            Some((built_at, _)) => now - built_at > GET_CACHE_SECONDS,
            None => true,
        };
        if !stale {
            return self.cache_get.as_ref().map_or_else(
                || EMPTY_MATERIALS_RESPONSE.to_vec(),
                |(_, bytes)| bytes.clone(),
            );
        }
        self.cache_get = Some((now, Vec::new()));
        let value = Llsd::Map({
            let mut map = Map::new();
            map.insert(
                "Zipped".to_owned(),
                Llsd::Binary(
                    z_compress_osd(&self.reply_array(None))
                        .unwrap_or_else(|_| EMPTY_MATERIALS_RESPONSE.to_vec()),
                ),
            );
            map
        });
        let encoded = encode_reply(&value);
        if let Some((_, slot)) = self.cache_get.as_mut() {
            *slot = encoded.clone();
        }
        encoded
    }

    /// One cap reply's `Zipped` element: `ZCompressOSD(value, false)` (796-803)
    /// over an array, wrapped in the XML document both caps answer with.
    ///
    /// `useHeader` is false at both live call sites (544, 775), so the
    /// LLSD binary carries no `<?llsd/binary?>` magic.
    pub fn zipped_reply(&self, value: &Llsd) -> Result<Vec<u8>, std::io::Error> {
        let mut map = Map::new();
        map.insert("Zipped".to_owned(), Llsd::Binary(z_compress_osd(value)?));
        Ok(encode_reply(&Llsd::Map(map)))
    }

    /// One `Zipped` element's contents, bounded by [`MAX_ZIPPED_BYTES`].
    ///
    /// The pin decompresses into a `MemoryStream` with no cap (805-813). A hit
    /// reports `materials.zipped-bytes` and answers
    /// [`ZippedError::TooLarge`], which both cap handlers turn into HTTP 400 —
    /// the status the pin's own decompress `catch` answers (534-539, 718-723).
    pub fn inflate(&self, bytes: &[u8]) -> Result<Llsd, ZippedError> {
        match z_decompress_to_osd(bytes, MAX_ZIPPED_BYTES) {
            Ok(value) => Ok(value),
            Err(error @ ZippedError::TooLarge(cap)) => {
                ferroan_diag::refuse(
                    ferroan_diag::MATERIALS_ZIPPED_BYTES,
                    ferroan_diag::Kind::Hard,
                    cap as u64,
                    bytes.len() as u64,
                    "RenderMaterials",
                );
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    /// `EventManager_OnBackup` (129-210), which decides what a
    /// backup writes and what it deletes and touches neither the asset service
    /// nor the cache.
    ///
    /// * `forced` writes **every** pending record and clears the set (162-166).
    /// * The periodic path writes only the records whose stamp is older than
    ///   thirty seconds (167-182, the stamp at 170), the settle window that keeps
    ///   a material from
    ///   being written while a viewer is still editing it.
    /// * With nothing pending and not forced, the path deletes: it removes at
    ///   most five ids, and only an id still in the store whose refcount has
    ///   reached zero or below (145-158). The walk is not capped at five ids —
    ///   `++throttle` (155) is inside both `if`s, so an id whose refcount rose
    ///   again after it was queued is dequeued and passed over without costing
    ///   any of the five, and one backup can walk the whole queue to find its
    ///   removals. The queue only ever shrinks, so the walk ends.
    ///
    /// The pin's `m_storeBusy` guard (135) is not ported. It is a plain `bool`
    /// written without the lock at 187, cleared by an async callback at 206 and
    /// read with it at 135, so
    /// a forced backup can set it while a periodic one is in flight and it is
    /// then cleared twice; Ferroan's caller writes the assets synchronously and
    /// has no in-flight state to guard.
    pub fn backup(&mut self, forced: bool, now: f64) -> Backup {
        if !forced && self.changed.is_empty() {
            let mut removed = Vec::new();
            let mut throttle = 0;
            while throttle < BACKUP_DELETE_THROTTLE {
                let Some(id) = self.delayed_delete.pop_front() else {
                    break;
                };
                let alive = self.refcounts.get(&id).is_some_and(|count| *count <= 0)
                    && self.materials.contains_key(&id);
                if alive {
                    self.materials.remove(&id);
                    self.refcounts.remove(&id);
                    removed.push(id);
                    // 155, inside both `if`s: only a removal spends the budget,
                    // so an id dequeued after its refcount rose again is free.
                    throttle += 1;
                }
            }
            return Backup {
                to_write: Vec::new(),
                removed,
            };
        }

        let to_write: Vec<Uuid> = if forced {
            self.changed.keys().copied().collect()
        } else {
            self.changed
                .iter()
                .filter(|(_, stamp)| **stamp < now - GET_CACHE_SECONDS)
                .map(|(id, _)| *id)
                .collect()
        };
        if forced {
            self.changed.clear();
        } else {
            for id in &to_write {
                self.changed.remove(id);
            }
        }
        Backup {
            to_write,
            removed: Vec::new(),
        }
    }

    /// The refcount of one material, for a test and for the pin's own
    /// `m_MaterialsRefCount` read.
    pub fn refcount(&self, id: Uuid) -> i32 {
        self.refcounts.get(&id).copied().unwrap_or(0)
    }

    // There is no `invalidate_get_cache` here, and its absence is the pin's. An
    // earlier cut of this row dropped the document whenever a pass stored a
    // material, on the argument that the pin "has no cache to stale" because it
    // fills the collection before the first request reaches it. The pin does hold
    // one: `CacheGet`, `CacheGetTime` and a thirty-second window at 746-748,
    // rebuilt only at 756 and written only at 778, with no line in the module
    // setting `CacheGet` back to null. So a material stored at 322 after a read is
    // answered from the older document for the rest of that window there too, and
    // the recording holds the shape — `inside_window_same` true beside a row that
    // joined the store between the two reads. The only other `Expire` in the
    // module is `m_cache.Expire` at 154, which is the asset service's cache and
    // not this document's. A store that could drop its own document would answer
    // a viewer differently from the pin at every read inside a window.
}

/// Whether one POST's id list is within [`MAX_REQUEST_IDS`], reporting
/// `materials.request-ids` when it is not.
///
/// The pin counts nothing (498-531) and `[Materials]
/// MaxMaterialsPerTransaction` is never compared against a transaction, so this
/// is a Ferroan bound and not a port. It refuses the whole request rather than
/// trimming the list: a reply that answered only the first N ids would tell the
/// viewer the rest were absent, and the viewer caches that.
pub fn request_ids_within_bound(count: usize) -> bool {
    if count <= MAX_REQUEST_IDS {
        return true;
    }
    ferroan_diag::refuse(
        ferroan_diag::MATERIALS_REQUEST_IDS,
        ferroan_diag::Kind::Hard,
        MAX_REQUEST_IDS as u64,
        count as u64,
        "RenderMaterials",
    );
    false
}

/// The material ids one part's texture entry names, in the order
/// `GetStoredMaterialsInPart` reads them: the default face at 355-358 and then
/// every face the entry holds at 361-364 (Pin10 `7dbaf74dd6`).
///
/// A face the wire left out is null at the pin and `None` here, and contributes
/// nothing. A face that holds one *does* inherit the default's id on the wire —
/// [`TextureEntry::face_view`] answers through the same `source` the pin's
/// property getters do — so an entry naming one material on its default names it
/// once per face it holds and not once, and the caller's dedup is what makes that
/// one id.
///
/// The nil id is dropped here rather than left to the caller: 378 refuses it
/// (`if (id.IsZero()) return false;`) and neither reader of this has a use for
/// it. Duplicates are kept, because the two readers bound them differently — the
/// startup fill dedups across the whole walk with its own `seen` set and an
/// admission note dedups against the queue it is adding to — and a helper that
/// guessed for both would have to know which it was serving.
pub fn texture_material_ids(entry: &TextureEntry) -> Vec<Uuid> {
    let mut ids = Vec::with_capacity(ferroan_types::MAX_FACES + 1);
    if let Some(view) = entry.default_view()
        && !view.material_id.is_nil()
    {
        ids.push(view.material_id);
    }
    for index in 0..ferroan_types::MAX_FACES {
        if let Some(view) = entry.face_view(index)
            && !view.material_id.is_nil()
        {
            ids.push(view.material_id);
        }
    }
    ids
}

/// How many elements of one part's `OpenSim`/`Materials` array Ferroan reads
/// (Q923).
///
/// A Ferroan bound and not a port. The pin's `foreach (OSD elemOsd in matsArr)`
/// (299 at Pin10 `7dbaf74dd6`) walks whatever the attribute holds, and the
/// attribute is a `DynAttrs` document that came out of a database column or an
/// OAR member, so its length is outside input and nothing in the pin bounds it.
/// Every element is a dictionary lookup and a decode under the `materialslock`,
/// and a part carrying a thousand of them would hold that lock a thousand times
/// before the face walk at 352 begins. The count stops the read, not the walk:
/// the elements past it are not adopted and not written anywhere, so the next
/// start reads the same attribute and reaches the same cut.
pub const MAX_LEGACY_ENTRIES_PER_PART: usize = 64;

/// The `{ID, Material}` pairs one part's `DynAttrs` carries in its
/// `OpenSim`/`Materials` store — the read half of `GetLegacyStoredMaterialsInPart`
/// (269-334 at Pin10 `7dbaf74dd6`), which [`MaterialsStore::adopt_legacy`] then
/// decodes.
///
/// **Four** gets, and the fourth is the one easy to miss. `ContainsStore` (280)
/// and `GetStore` (282) take `m_map["OpenSim"]` as the namespace map and its
/// `"Materials"` key as the *store*, which `SetStore` (`DAMap.cs` 228-247)
/// writes as an `OSDMap`; 287 then reads the array out of **that** map. So the
/// part is `namespaces["OpenSim"]` → the namespace map → its `"Materials"` → the
/// store map → its `"Materials"` → the array, and reading the store map as the
/// array instead finds nothing on every part a grid ever writes. That was this
/// function's shape until Q923's fix round measured it against the recording:
/// `dyn_attrs_from_llsd` (`crates/ferroan-scene/src/payloads.rs` 315-326) keeps a
/// namespace that is a map and, inside it, a store that is a map, so the array is
/// one level deeper than a reader that stops at the store can see, and every row
/// of `fixtures/materials-cap/cases.json`'s `legacy` section — the oracle builds
/// them with `AttributeStore` (`tools/materials-cap-oracle/Program.cs` 1054-1068)
/// — is four levels. `RecordMaterialsUuids`
/// (`crates/ferroan-scene/src/oar/save_assets.rs` 945-1000) already reads all
/// four and says why in its own doc, which is the in-repo statement of the shape.
///
/// A value of the wrong shape at any level is a missing key here rather than the
/// pin's throw, so the part contributes nothing.
///
/// Each element is the pin's 301-304 pair of tests and nothing else: a map that
/// holds an `ID` and a `Material` whose value is itself a map. Whether the `ID`
/// names a uuid, and whether the material is worth keeping, are decided further
/// on — 310-319 is [`MaterialsStore::adopt_legacy`]'s — so this answers the
/// pairs and leaves both to it.
///
/// A part carrying no `OpenSim`/`Materials` store answers an empty vector, as
/// does one whose array holds nothing worth reading, so a caller needs no test
/// of its own before adopting.
///
/// **The destructive half is not here.** 287-288 remove the store and mark the
/// part changed, and a Ferroan part reached from the region's fill is a snapshot
/// this crate cannot write back, so the attribute stays in the row. What that
/// costs is recorded in `docs/found/Q923.md`: the pin's next start finds no
/// attribute to migrate, and a save written after the load no longer carries it.
pub fn legacy_entries(dyn_attrs: Option<&DynAttrs>) -> Vec<(Uuid, Map)> {
    let mut entries = Vec::new();
    let Some(dyn_attrs) = dyn_attrs else {
        return entries;
    };
    let Some(Llsd::Map(namespace)) = dyn_attrs.namespaces.get("OpenSim") else {
        return entries;
    };
    let Some(Llsd::Map(store)) = namespace.get("Materials") else {
        return entries;
    };
    let Some(Llsd::Array(materials)) = store.get("Materials") else {
        return entries;
    };
    let named = materials.len();
    if named > MAX_LEGACY_ENTRIES_PER_PART {
        ferroan_diag::drop_bound(
            ferroan_diag::MATERIALS_LEGACY_ENTRIES,
            ferroan_diag::Kind::Hard,
            MAX_LEGACY_ENTRIES_PER_PART as u64,
            named as u64,
            "RenderMaterials",
        );
    }
    for element in materials.iter().take(MAX_LEGACY_ENTRIES_PER_PART) {
        let Llsd::Map(entry) = element else {
            continue;
        };
        // 303-304's two tests and 310's id, in the pin's order. An id that names
        // no uuid is skipped here and not adopted under the nil `AsUUID()`
        // answers for it; [`legacy_entry_id`] carries the measurement and the
        // decision.
        let Some(id) = legacy_entry_id(entry.get("ID")) else {
            continue;
        };
        let Some(Llsd::Map(material)) = entry.get("Material") else {
            continue;
        };
        entries.push((id, material.clone()));
    }
    entries
}

/// `OSDID.AsUUID()` (310) over the element's `ID`.
///
/// [`Llsd::as_uuid`] is this crate's one answer to that call — [`FaceMaterial::from_osd_map`]
/// gives it the same two uuid fields of a face document — so the spelling set is
/// not restated here and the two cannot drift apart.
///
/// **What the measurement says and the port does not follow is the nil.** 310
/// lives in `UtopiaSkye.OpenMetaverse.StructuredData`, a package and not source
/// in the pinned tree, so the recording measures it rather than reads it: over an
/// integer, over a map and over a 16-byte binary `AsUUID()` answers `UUID.Zero`
/// and **does not throw**, so 311-323 adopt the element under that nil and the
/// store holds a material whose id is the nil uuid — which the whole-store reply
/// then carries as a row, and which a second bad element silently replaces. The
/// `try`/`catch` at 306-329 is therefore not what keeps that walk going; it is
/// what runs when the face map itself fails to copy.
///
/// Ferroan skips such an element instead, and `docs/found/Q923.md` records the
/// decision: a nil row is a material no viewer can use and no asset service can
/// answer, the pin's own `RemoveMaterial` would later ask the service to delete
/// the nil asset, and two bad elements colliding on one key is not a behaviour
/// anyone depends on. AGENTS.md §1 reproduces a reference bug only where viewers
/// or other servers depend on it.
fn legacy_entry_id(value: Option<&Llsd>) -> Option<Uuid> {
    let id = value?.as_uuid();
    (!id.is_nil()).then_some(id)
}

/// What one backup decided to write and to delete.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backup {
    /// The material ids whose `osmaterial` asset the caller must store.
    pub to_write: Vec<Uuid>,
    /// The material ids the backup removed from the store, whose assets a
    /// backup expires through `m_cache.Expire` (172) — Ferroan's asset cache is
    /// the caller's to expire.
    pub removed: Vec<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material(normal: [u8; 16]) -> FaceMaterial {
        FaceMaterial {
            normal_map_id: Uuid::from_bytes(normal),
            ..FaceMaterial::default()
        }
    }

    #[test]
    fn a_fresh_store_answers_the_pins_empty_reply() {
        let mut store = MaterialsStore::new();
        assert!(store.is_empty());
        // `RenderMaterialsGetCap` over an empty `m_Materials` (762-770) builds
        // an empty array, and `GetPutEmptyResponseBytes` (68) is that array's
        // encoding. The two agree, which is what makes the constant quotable.
        assert_eq!(store.get_cap_reply(0.0), EMPTY_MATERIALS_RESPONSE);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn add_new_stores_at_refcount_one_and_a_second_caller_only_counts() {
        let mut store = MaterialsStore::new();
        let mut first = material([1; 16]);
        let id = store.add_new(&mut first, 100.0);
        assert_eq!(id, first.id, "the record carries the id out");
        assert_eq!(store.refcount(id), 1);
        assert_eq!(store.len(), 1);

        let mut second = material([1; 16]);
        let again = store.add_new(&mut second, 200.0);
        assert_eq!(again, id, "the same content hashes to the same id");
        assert_eq!(store.refcount(id), 2, "839-842 counts, it does not store");
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn a_no_op_material_is_never_stored() {
        let mut store = MaterialsStore::new();
        let mut plain = FaceMaterial::default();
        assert_eq!(store.add_new(&mut plain, 0.0), Uuid::nil());
        assert!(plain.id.is_nil(), "831-834 nils the caller's own record");
        assert_eq!(store.len(), 0);
        assert_eq!(store.refcount(Uuid::nil()), 0);
    }

    #[test]
    fn a_refcount_reaches_zero_only_at_exactly_zero() {
        let mut store = MaterialsStore::new();
        let mut face = material([2; 16]);
        let id = store.add_new(&mut face, 0.0);
        // Two faces share it, so the first removal counts and queues nothing.
        store.add_new(&mut face.clone(), 0.0);
        store.remove(id);
        assert_eq!(store.refcount(id), 1);
        // 861-868 queues at zero and only at zero, and a pending write blocks
        // the delete path entirely (155-157), so nothing is removed yet.
        assert!(store.backup(false, 1000.0).removed.is_empty());
        store.remove(id);
        assert_eq!(store.refcount(id), 0);
        assert_eq!(store.backup(false, 1000.0).removed, vec![id]);
        assert_eq!(store.len(), 0);
        // The backup took the count with the record (171-172), so a further
        // decrement finds no key and does nothing — 857's `ContainsKey`.
        store.remove(id);
        assert_eq!(store.refcount(id), 0);
        assert!(store.backup(false, 2000.0).removed.is_empty());

        // A decrement that never reaches zero goes negative and queues nothing:
        // the pin's arithmetic at 859-866, not a bug this file corrects.
        let mut other = material([21; 16]);
        let shared = store.add_new(&mut other, 0.0);
        store.add_new(&mut other.clone(), 0.0);
        store.add_new(&mut other.clone(), 0.0);
        store.remove(shared);
        store.remove(shared);
        assert_eq!(store.refcount(shared), 1);
        assert!(store.backup(false, 3000.0).removed.is_empty());
    }

    #[test]
    fn a_nil_id_is_never_removed() {
        let mut store = MaterialsStore::new();
        store.remove(Uuid::nil());
        assert!(!store.remove_face(Uuid::nil()));
        assert_eq!(store.backup(false, 0.0).removed, Vec::<Uuid>::new());
    }

    #[test]
    fn a_backup_deletes_at_most_five_and_writes_only_what_settled() {
        let mut store = MaterialsStore::new();
        let mut ids = Vec::new();
        // Byte zero would be `Uuid::from_bytes([0; 16])`, which is nil, so
        // `is_noop` refuses it and `add_new` never stores it (831-834). The
        // queue starts at one and holds eight.
        for byte in 1..=8u8 {
            let mut face = material([byte; 16]);
            ids.push(store.add_new(&mut face, 0.0));
        }
        assert_eq!(ids.len(), 8);
        // All eight leave, which empties the pending set: 155-157 runs the
        // delete path only when `m_changed` is empty, and `remove` takes an id
        // out of that set when its count reaches zero (863). The queue then
        // holds eight and one backup drains five of them (161, 174).
        for id in &ids {
            store.remove(*id);
        }
        assert!(store.changed.is_empty());
        let first = store.backup(false, 1000.0);
        assert_eq!(first.removed.len(), 5, "BACKUP_DELETE_THROTTLE");
        assert_eq!(store.backup(false, 1000.0).removed.len(), 3, "the rest");
        assert!(store.backup(false, 1000.0).removed.is_empty());
        assert_eq!(store.len(), 0);

        // Three that stayed are pending writes, and the periodic path writes
        // only those stamped more than thirty seconds ago (188-196).
        let mut pending = Vec::new();
        for byte in [100u8, 101, 102] {
            let mut face = material([byte; 16]);
            pending.push(store.add_new(&mut face, 10.0));
        }
        let settled = store.backup(false, 39.0);
        assert!(settled.to_write.is_empty(), "inside the settle window");
        let later = store.backup(false, 41.0);
        assert_eq!(later.to_write.len(), 3);
        assert!(store.backup(false, 41.0).to_write.is_empty(), "cleared");
        // A forced backup writes everything still pending, whatever its stamp.
        let mut face = material([200; 16]);
        let fresh = store.add_new(&mut face, 9999.0);
        let forced = store.backup(true, 9999.0);
        assert_eq!(forced.to_write, vec![fresh]);
        assert!(!pending.is_empty());
    }

    // `++throttle` (155) sits inside both `if`s (148-156), so an id dequeued
    // after its refcount rose again costs the budget nothing and the walk goes
    // on. Charging the dequeue instead would spend one of the five on the stale
    // id and leave the sixth live material in the queue.
    #[test]
    fn a_queued_id_that_came_back_to_life_costs_no_throttle() {
        let mut store = MaterialsStore::new();
        let mut ids = Vec::new();
        for byte in 1..=7u8 {
            let mut face = material([byte; 16]);
            ids.push(store.add_new(&mut face, 0.0));
        }
        // All seven reach zero, which empties the pending set and queues all
        // seven: 862-868 enqueues only at zero, and the delete path needs an
        // empty `m_changed` (138).
        for id in &ids {
            store.remove(*id);
        }
        assert!(store.changed.is_empty());

        // The first id is now queued and stale: its refcount rises again through
        // the content-hash collision path (841-842), which counts and does not
        // re-stamp `m_changed`, so the delete path still runs.
        let stale = ids[0];
        let mut returned = material([1; 16]);
        assert_eq!(store.add_new(&mut returned, 500.0), stale);
        assert_eq!(store.refcount(stale), 1);

        let first = store.backup(false, 1000.0);
        assert_eq!(first.removed, ids[1..6].to_vec(), "the stale id is free");
        assert_eq!(store.len(), 2, "the stale record and the one left queued");
        assert_eq!(store.refcount(stale), 1, "passed over, not removed");
        assert!(store.get(stale).is_some());

        // The queue held the stale id and the seventh. The stale one is gone and
        // the seventh goes next, so the walk really did pass over it.
        assert_eq!(store.backup(false, 1000.0).removed, vec![ids[6]]);
        assert_eq!(store.len(), 1);
        assert!(
            store.backup(false, 1000.0).removed.is_empty(),
            "queue drained"
        );
        assert_eq!(store.refcount(stale), 1);
    }

    #[test]
    fn a_decoded_asset_is_stored_at_refcount_one_and_not_pending() {
        let mut store = MaterialsStore::new();
        let mut face = material([3; 16]);
        face.gen_id();
        // The asset's UUID *is* its content hash (195-200), so the id the face
        // names and the id the asset carries are the same uuid, and 422's
        // `fmat.ID = id` restates it rather than replacing it.
        let id = face.id;
        let data = face.to_asset_bytes();

        assert_eq!(
            store.decode_asset(id, &data),
            DecodedAsset::Stored(face.clone()),
            "430-431 stores at refcount 1"
        );
        assert_eq!(store.refcount(id), 1);
        // 424-432 stamps no `m_changed`, so an asset already on the grid is not
        // written back.
        assert!(store.backup(false, 0.0).to_write.is_empty());
        // A second face naming the same asset counts and changes nothing.
        assert_eq!(store.decode_asset(id, &data), DecodedAsset::Missing);
        assert_eq!(store.refcount(id), 2);
    }

    #[test]
    fn an_asset_that_is_not_a_material_leaves_the_face_alone() {
        let mut store = MaterialsStore::new();
        let id = Uuid::from_bytes([4; 16]);
        // 392-397: no asset, no data, an asset with no bytes.
        assert_eq!(store.decode_asset(id, &[]), DecodedAsset::Missing);
        // 404-410: data that is not LLSD XML, and data that is XML but not a map.
        assert_eq!(
            store.decode_asset(id, b"<llsd><integer>1</integer></llsd>"),
            DecodedAsset::Missing
        );
        assert_eq!(
            store.decode_asset(id, b"not xml at all"),
            DecodedAsset::Missing
        );
        assert_eq!(store.refcount(id), 0, "nothing was stored");
        // 413-420: an asset that decodes to an ordinary diffuse face clears the
        // face and stores nothing.
        let plain = FaceMaterial::default();
        assert_eq!(
            store.decode_asset(id, &plain.to_asset_bytes()),
            DecodedAsset::Cleared
        );
        assert_eq!(store.len(), 0);
        // A nil id is never looked up (379).
        assert_eq!(
            store.decode_asset(Uuid::nil(), &plain.to_asset_bytes()),
            DecodedAsset::Missing
        );
    }

    #[test]
    fn a_legacy_entry_starts_at_refcount_zero_and_is_not_pending() {
        let mut store = MaterialsStore::new();
        let id = Uuid::from_bytes([5; 16]);
        let mut face = material([5; 16]);
        face.gen_id();
        let mut entries = vec![(id, face.to_osd().as_map().unwrap().clone())];
        // 311-312: an id the store already holds is skipped.
        store.adopt_legacy(&mut entries);
        assert_eq!(store.len(), 1);
        assert_eq!(store.refcount(id), 0, "323 starts the count at zero");
        assert!(store.backup(false, 0.0).to_write.is_empty(), "321-323");
        // A no-op element is skipped too (315-319), and an empty input is a
        // no-op. `FaceMaterial::default()` is itself that shape — alpha mode 1
        // with neither map — so the element to skip needs no field set.
        let plain = FaceMaterial::default();
        let mut skipped = vec![(
            Uuid::from_bytes([6; 16]),
            plain.to_osd().as_map().unwrap().clone(),
        )];
        store.adopt_legacy(&mut skipped);
        assert_eq!(skipped.len(), 0, "the caller's list is drained");
        assert_eq!(store.len(), 1);
    }

    /// Q923's first finding on the store's side: an admitted part's own material
    /// goes in at 322 and an id the collection already holds is skipped at
    /// 311-312, so the material a fetched asset put there is the one that stays.
    ///
    /// The two callers of the adoption meet in the case where a face named an id
    /// whose asset the region fetched and a later part carries that same id in its
    /// own `OpenSim`/`Materials` attribute. 386-390 raised the fetched material's
    /// refcount when the face named it, 311 lets the attribute skip, and the faces
    /// keep rendering what they were pointed at. A replacement would change what
    /// they render under a live count, and 322's path stamps no `m_changed`, so the
    /// replacement would never be written back either and the store would diverge
    /// from the asset table for the life of the region.
    #[test]
    fn an_embedded_material_never_replaces_one_the_store_holds() {
        let mut store = MaterialsStore::new();
        // A fetched asset, at 426-427's refcount one.
        let mut fetched = material([7; 16]);
        let id = store.add_new(&mut fetched, 0.0);
        assert_eq!(store.refcount(id), 1);

        let carried = MaterialRef::carried(id, material([8; 16]));
        assert_eq!(
            store.adopt_embedded(&[carried]),
            0,
            "311-312 skips an id the collection already holds"
        );
        assert_eq!(store.len(), 1);
        assert_eq!(
            store.refcount(id),
            1,
            "the count 386-390 raised was touched, so the next backup would put a \
             material the faces are using in the delete queue"
        );
        assert_eq!(
            store.get(id).map(|face| face.normal_map_id),
            Some(Uuid::from_bytes([7; 16])),
            "the material the faces were pointed at was replaced by an admitted \
             part's own attribute"
        );

        // Two references for one id in one call: the first stores and the second
        // skips, which is 311-312 inside the loop and not a property of the queue
        // that folds references before they arrive. And 321-323 stamps no
        // `m_changed`, so a backup writes neither.
        let mut fresh = MaterialsStore::new();
        let other = Uuid::from_bytes([9; 16]);
        let first = MaterialRef::carried(other, material([1; 16]));
        let second = MaterialRef::carried(other, material([2; 16]));
        assert_eq!(fresh.adopt_embedded(&[first, second]), 1);
        assert_eq!(fresh.refcount(other), 0, "323 starts the count at zero");
        assert_eq!(
            fresh.get(other).map(|face| face.normal_map_id),
            Some(Uuid::from_bytes([1; 16])),
            "the second reference replaced the first"
        );
        assert!(
            fresh.backup(false, 0.0).to_write.is_empty(),
            "321-323 stamps no `m_changed`, so nothing is pending a write"
        );

        // 315-319 and the nil id: a no-op material and a reference carrying none
        // are both skipped, and the answer counts what the store took.
        let plain = MaterialRef::carried(Uuid::from_bytes([10; 16]), FaceMaterial::default());
        assert_eq!(fresh.adopt_embedded(&[plain, MaterialRef::named(other)]), 0);
        assert_eq!(fresh.len(), 1);
    }

    // ------------------------------------------------ the recording's legacy group

    /// The recording's `legacy` group, read from `fixtures/materials-cap/cases.json`
    /// and not retyped. Every id, refcount and face document the tests below
    /// compare against is the pin's own, measured at Pin10 `7dbaf74dd6` by
    /// `tools/materials-cap-oracle`'s `LegacyRows` and written by
    /// `cargo xtask materials-cap generate`.
    fn legacy_row(name: &str) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/materials-cap/cases.json");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let document: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let rows = document
            .get("legacy")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let row = rows
            .into_iter()
            .find(|row| row.get("name").and_then(serde_json::Value::as_str) == Some(name));
        assert!(
            row.is_some(),
            "the recording holds no `legacy` row named {name}"
        );
        row.unwrap_or_default()
    }

    /// The ids the pin's own dictionaries held after one row, in the order the
    /// recording sorted them.
    fn legacy_ids(name: &str) -> Vec<Uuid> {
        let row = legacy_row(name);
        row.get("ids")
            .and_then(serde_json::Value::as_array)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| id.as_str().and_then(|text| Uuid::parse_str(text).ok()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The refcounts beside them, in the same order.
    fn legacy_refcounts(name: &str) -> Vec<i32> {
        let row = legacy_row(name);
        row.get("refcounts")
            .and_then(serde_json::Value::as_array)
            .map(|counts| {
                counts
                    .iter()
                    .filter_map(|count| count.as_i64())
                    .map(|count| count as i32)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The face document the pin stored for one row, parsed out of the LLSD XML
    /// the recording wrote into its `materials` array.
    fn legacy_face(name: &str) -> Map {
        let row = legacy_row(name);
        let text = row
            .get("materials")
            .and_then(|materials| materials.as_array()?.first())
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let parsed = ferroan_llsd::from_xml(text.as_bytes());
        assert!(
            parsed.is_ok(),
            "the recorded face did not parse as the LLSD XML the recording wrote"
        );
        let face = parsed.unwrap_or_default();
        let map = face.as_map().cloned().unwrap_or_default();
        assert!(!map.is_empty(), "the recorded face is not a map");
        map
    }

    /// One `{ID, Material}` element as 301-304 tests it. `None` leaves the key
    /// out, which is what the recording's `id-absent` and `material-absent` rows
    /// carry.
    fn legacy_element(id: Option<Llsd>, material: Option<Llsd>) -> Llsd {
        let mut map = Map::new();
        if let Some(id) = id {
            map.insert("ID".to_owned(), id);
        }
        if let Some(material) = material {
            map.insert("Material".to_owned(), material);
        }
        Llsd::Map(map)
    }

    /// A part's `OpenSim`/`Materials` attribute holding one array, the shape
    /// 280-291 walks: the namespace map, then the store map `SetStore` writes,
    /// then the array inside it. Built **through** `dyn_attrs_from_llsd`, the
    /// parser every load route uses, so this helper cannot hold a shape a
    /// production part cannot have — which is exactly the mistake the three-level
    /// form of it made, and [`legacy_entries`] documents.
    fn legacy_attribute(materials: Llsd) -> DynAttrs {
        let mut inner = Map::new();
        inner.insert("Materials".to_owned(), materials);
        let mut stores = Map::new();
        stores.insert("Materials".to_owned(), Llsd::Map(inner));
        let mut namespaces = Map::new();
        namespaces.insert("OpenSim".to_owned(), Llsd::Map(stores));
        crate::payloads::dyn_attrs_from_llsd(Llsd::Map(namespaces))
            .expect("the namespace, the store and the array the parser keeps")
    }

    /// The namespace holds the store and the store holds no `Materials` key at
    /// all: 287's `TryGetValue` answers false, 291 answers the empty walk, and
    /// the row the recording measures as `store-without-materials`.
    /// [`legacy_attribute`] cannot build it, because it always writes the key.
    fn legacy_store_without_materials() -> DynAttrs {
        let stores = Map::new();
        let mut namespaces = Map::new();
        namespaces.insert("OpenSim".to_owned(), Llsd::Map(stores));
        crate::payloads::dyn_attrs_from_llsd(Llsd::Map(namespaces))
            .expect("the parser keeps an empty namespace map")
    }

    /// The ids a store holds, read back through the whole-store reply 762-770
    /// builds. That reply sorts, which is Ferroan's order and not the pin's, and
    /// the recording sorts by the same ids written the same way, so the two
    /// orders are the one order.
    fn held(store: &MaterialsStore) -> Vec<Uuid> {
        let reply = store.reply_array(None);
        reply
            .as_array()
            .iter()
            .map(|row| row.get("ID").as_uuid())
            .collect()
    }

    /// One recording row's attribute, built to the shape `LegacyRows` built it.
    ///
    /// The face is the recording's own — the LLSD XML its `materials` array holds
    /// — and the ids are the ones its `ids` array holds, so a row whose spelling
    /// of `ID` changed in the oracle changes what this builds too.
    fn legacy_document(name: &str) -> Option<DynAttrs> {
        let plain = *legacy_ids("one-plain-element")
            .first()
            .unwrap_or(&Uuid::nil());
        let face = legacy_face("one-plain-element");
        let face = || Llsd::Map(face.clone());
        let one = |id: Llsd| Llsd::Array(vec![legacy_element(Some(id), Some(face()))]);
        match name {
            "no-dyn-attrs" => None,
            "no-store" => Some(DynAttrs {
                namespaces: Map::new(),
            }),
            // The two rows differ in what the store holds and agree in what they
            // answer: 287's `TryGetValue` finds no `Materials` key in the first
            // and finds one that is a map rather than an array in the second, and
            // 291's test sends both down the empty walk. The destructive
            // 287-288 is the part this crate cannot do.
            "store-without-materials" => Some(legacy_store_without_materials()),
            "materials-is-a-map" => Some(legacy_attribute(Llsd::Map(Map::new()))),
            // 280 casts the namespace to an `OSDMap` and throws outside the
            // `try` at 306. `dyn_attrs_from_llsd` retains maps only, so the
            // namespace is gone before the walk and the part contributes nothing
            // here as the throw makes it contribute nothing there.
            "namespace-is-not-a-map" => crate::payloads::dyn_attrs_from_llsd(Llsd::Map({
                let mut namespaces = Map::new();
                namespaces.insert("OpenSim".to_owned(), Llsd::Integer(7));
                namespaces
            }))
            .ok(),
            "one-plain-element" => Some(legacy_attribute(one(Llsd::Uuid(plain)))),
            "id-is-a-string" => Some(legacy_attribute(one(Llsd::String(plain.to_string())))),
            "id-is-bytes" => Some(legacy_attribute(one(Llsd::Binary(
                plain.as_bytes().to_vec(),
            )))),
            "id-is-an-integer" => Some(legacy_attribute(Llsd::Array(vec![legacy_element(
                Some(Llsd::Integer(7)),
                Some(face()),
            )]))),
            "id-is-a-map" => Some(legacy_attribute(Llsd::Array(vec![legacy_element(
                Some(Llsd::Map(Map::new())),
                Some(face()),
            )]))),
            "id-absent" => Some(legacy_attribute(Llsd::Array(vec![legacy_element(
                None,
                Some(face()),
            )]))),
            "material-absent" => Some(legacy_attribute(Llsd::Array(vec![legacy_element(
                Some(Llsd::Uuid(plain)),
                None,
            )]))),
            "material-is-a-string" => Some(legacy_attribute(Llsd::Array(vec![legacy_element(
                Some(Llsd::Uuid(plain)),
                Some(Llsd::String("seven".to_owned())),
            )]))),
            "element-is-not-a-map" => Some(legacy_attribute(Llsd::Array(vec![Llsd::Integer(7)]))),
            "noop-material" => Some(legacy_attribute(Llsd::Array(vec![legacy_element(
                Some(Llsd::Uuid(plain)),
                Some(Llsd::Map({
                    let mut map = Map::new();
                    map.insert("DiffuseAlphaMode".to_owned(), Llsd::Integer(1));
                    map
                })),
            )]))),
            "empty-material-map" => Some(legacy_attribute(Llsd::Array(vec![legacy_element(
                Some(Llsd::Uuid(plain)),
                Some(Llsd::Map(Map::new())),
            )]))),
            "repeated-id" => Some(legacy_attribute(Llsd::Array(vec![
                legacy_element(Some(Llsd::Uuid(plain)), Some(face())),
                legacy_element(Some(Llsd::Uuid(plain)), Some(face())),
            ]))),
            "already-held" => Some(legacy_attribute(one(Llsd::Uuid(plain)))),
            "bad-element-first" => Some(legacy_attribute(Llsd::Array(vec![
                legacy_element(Some(Llsd::Integer(7)), Some(face())),
                legacy_element(Some(Llsd::Uuid(plain)), Some(face())),
            ]))),
            "seventy-elements" => {
                let recorded = legacy_ids("seventy-elements");
                Some(legacy_attribute(Llsd::Array(
                    recorded
                        .iter()
                        .map(|id| legacy_element(Some(Llsd::Uuid(*id)), Some(face())))
                        .collect(),
                )))
            }
            other => unreachable!(
                "the recording gained a `legacy` row named {other} and this \
                 file builds no document for it"
            ),
        }
    }

    /// Q923 FIX 3's witness on the store: a restored part's own attribute is read
    /// and the material it names reaches the store at the figures the recording
    /// measured.
    ///
    /// The document is the recording's `one-plain-element` row and the face is
    /// the LLSD XML the pin wrote into that row's `materials` array, so neither
    /// the id nor the face is retyped here. `GetStoredMaterialsInPart` runs 348
    /// before the first face at 352, which is what puts the attribute's material
    /// in the collection before 386 asks about it and keeps 392 from fetching an
    /// asset the store already holds.
    #[test]
    fn a_restored_part_attribute_reaches_the_store_at_the_recorded_figures() {
        let want = legacy_ids("one-plain-element");
        assert_eq!(
            want.len(),
            1,
            "the recording's row is not the one element this test reads"
        );
        let face = legacy_face("one-plain-element");
        let attribute = legacy_attribute(Llsd::Array(vec![legacy_element(
            Some(Llsd::Uuid(want[0])),
            Some(Llsd::Map(face.clone())),
        )]));

        let mut entries = legacy_entries(Some(&attribute));
        assert_eq!(
            entries.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            want,
            "301-310 read a different id out of the element the recording built"
        );

        let mut store = MaterialsStore::new();
        store.adopt_legacy(&mut entries);
        assert_eq!(held(&store), want, "320-323 stored a different material");
        assert_eq!(
            legacy_refcounts("one-plain-element"),
            vec![0],
            "the recording's own refcount is not the zero this test compares against"
        );
        assert_eq!(
            store.refcount(want[0]),
            0,
            "323 starts a migrated material's count at zero, and 321-323 leaves \
             it out of the next backup's write queue"
        );
        let recorded_normal = face.get("NormMap").map_or(Uuid::nil(), Llsd::as_uuid);
        assert_eq!(
            store.get(want[0]).map(|face| face.normal_map_id),
            Some(recorded_normal),
            "the adopted face is not the document the recording holds"
        );

        // 287-288 take the store out of the part and mark it changed, which is
        // why the pin's next start finds nothing to migrate. A Ferroan part
        // reached from the region's fill is a snapshot this crate cannot write
        // back, so the attribute stays and the next start reads it again;
        // adoption is idempotent for that reason, 311-312 skipping an id the
        // collection already holds.
        let retained = attribute
            .namespaces
            .get("OpenSim")
            .and_then(Llsd::as_map)
            .is_some_and(|stores| stores.contains_key("Materials"));
        assert!(
            retained,
            "the walk removed the attribute, and a part this crate holds is a \
             snapshot it cannot write back"
        );
    }

    /// Every row of the recording's `legacy` group whose answer the two sides
    /// give alike, driven end to end and compared with the recording.
    ///
    /// The documents are built to the shapes `LegacyRows` built and the figures
    /// are read from `fixtures/materials-cap/cases.json` — the ids, the
    /// refcounts and the face document. Nothing here is retyped from the reading
    /// of 269-334, which is what the figures would otherwise have to be.
    #[test]
    fn the_legacy_rows_the_two_sides_answer_alike() {
        for name in [
            "no-dyn-attrs",
            "no-store",
            "namespace-is-not-a-map",
            "store-without-materials",
            "materials-is-a-map",
            "id-is-a-string",
            "id-absent",
            "material-absent",
            "material-is-a-string",
            "element-is-not-a-map",
            "noop-material",
            "empty-material-map",
            "repeated-id",
        ] {
            let recorded = legacy_ids(name);
            let mut entries = legacy_entries(legacy_document(name).as_ref());
            let mut store = MaterialsStore::new();
            store.adopt_legacy(&mut entries);
            let ferroan = held(&store);
            assert_eq!(
                ferroan,
                recorded,
                "the row {name}: the pin held {} and Ferroan holds {}",
                recorded.len(),
                ferroan.len()
            );
            let counts: Vec<i32> = ferroan.iter().map(|id| store.refcount(*id)).collect();
            assert_eq!(
                counts,
                legacy_refcounts(name),
                "the row {name}: 323's refcount is not the figure the recording \
                 measured, and 388 raises the count where 323 does not"
            );
        }
    }

    /// The rows where 310's `AsUUID()` answers the nil uuid and the pin adopts
    /// the element under it, and the one row where Ferroan's own [`Llsd::as_uuid`]
    /// reads a binary the pin refuses.
    ///
    /// Both figures are measured: the pin's by the recording's dictionaries and
    /// Ferroan's by its store. The assertion is that the two are *not* alike in
    /// the way [`legacy_entry_id`] documents, so a row that starts to agree fails
    /// here and says the recorded divergence can be dropped.
    #[test]
    fn the_legacy_rows_where_an_id_names_no_uuid() {
        for name in ["id-is-an-integer", "id-is-a-map", "bad-element-first"] {
            let recorded = legacy_ids(name);
            let mut entries = legacy_entries(legacy_document(name).as_ref());
            let mut store = MaterialsStore::new();
            store.adopt_legacy(&mut entries);
            let ferroan = held(&store);
            assert!(
                recorded.contains(&Uuid::nil()),
                "{name}: the recording no longer measures an element adopted \
                 under the nil uuid, so the divergence `legacy_entry_id` records \
                 is gone and this row belongs in the test above"
            );
            assert!(
                !ferroan.contains(&Uuid::nil()),
                "{name}: Ferroan adopted the nil uuid, which is the pin's \
                 behaviour and not the recorded decision"
            );
            assert!(
                ferroan.len() < recorded.len(),
                "{name}: Ferroan held {} ids and the pin {}, so the two sides \
                 stopped differing in the direction this test describes",
                ferroan.len(),
                recorded.len()
            );
        }

        // `id-is-bytes` is the divergence in the other direction. The pin answers
        // the nil uuid for a binary — `id-is-bytes` records it — and Ferroan's
        // `as_uuid` reads the sixteen bytes, so Ferroan holds the material under
        // its own id and the pin holds it under none. `ferroan-llsd` records that
        // difference against `as_uuid` itself, and
        // [`FaceMaterial::from_osd_map`] gives the same call the same two uuid
        // fields of a face document, so the spelling set is one and not two.
        let recorded = legacy_ids("id-is-bytes");
        let plain = legacy_ids("one-plain-element");
        let mut entries = legacy_entries(legacy_document("id-is-bytes").as_ref());
        let mut store = MaterialsStore::new();
        store.adopt_legacy(&mut entries);
        assert_eq!(
            recorded,
            vec![Uuid::nil()],
            "the recording's `id-is-bytes` row no longer measures what this test \
             says it measures"
        );
        assert_eq!(
            held(&store),
            plain,
            "Ferroan no longer reads a binary id, so this row's divergence is \
             gone and it belongs in the test above"
        );
    }

    /// `seventy-elements`: 299's `foreach` walks all seventy and 320-323 stores
    /// all seventy, and Ferroan's [`MAX_LEGACY_ENTRIES_PER_PART`] cuts the read at
    /// 64 and says so once.
    ///
    /// The cut takes the array's first 64 elements and the recording sorts by id,
    /// so the sixty-four Ferroan holds are the sixty-four the pin stored first —
    /// which is also what makes the figure comparable at all: the pin's own
    /// enumeration order is a dictionary's and no two runs agree on it.
    #[test]
    fn the_legacy_walk_cuts_the_seventy_the_pin_walks() {
        let recorded = legacy_ids("seventy-elements");
        assert_eq!(
            recorded.len(),
            70,
            "the recording's row is not the seventy elements it was built to be"
        );
        let before = ferroan_diag::metrics();
        let mut entries = legacy_entries(legacy_document("seventy-elements").as_ref());
        let after = ferroan_diag::metrics();
        assert_eq!(
            entries.len(),
            MAX_LEGACY_ENTRIES_PER_PART,
            "the walk took {} elements and the bound is {}",
            entries.len(),
            MAX_LEGACY_ENTRIES_PER_PART
        );
        assert!(
            !before.contains(ferroan_diag::MATERIALS_LEGACY_ENTRIES)
                && after.contains(ferroan_diag::MATERIALS_LEGACY_ENTRIES),
            "the cut was taken and not reported, so a region carrying a thousand \
             of them reads the same sixty-four forever and nobody hears it"
        );

        let mut store = MaterialsStore::new();
        store.adopt_legacy(&mut entries);
        assert_eq!(store.len(), MAX_LEGACY_ENTRIES_PER_PART);
        assert_eq!(
            held(&store),
            recorded[..MAX_LEGACY_ENTRIES_PER_PART].to_vec(),
            "the sixty-four adopted are not the sixty-four the pin stored first"
        );
        assert!(
            !held(&store).contains(&recorded[MAX_LEGACY_ENTRIES_PER_PART]),
            "element {} was adopted past the bound",
            MAX_LEGACY_ENTRIES_PER_PART
        );
    }

    #[test]
    fn only_the_whole_store_reply_sorts_and_a_post_skips_what_is_not_held() {
        let mut store = MaterialsStore::new();
        let mut high = material([9; 16]);
        let high_id = store.add_new(&mut high, 0.0);
        let mut low = material([1; 16]);
        let low_id = store.add_new(&mut low, 0.0);

        let all = store.reply_array(None);
        let rows = all.as_array();
        assert_eq!(rows.len(), 2);
        // Sorted by id, which is Ferroan's order and not the pin's dictionary
        // order; a viewer keys on `ID`.
        let first = rows[0].get("ID").as_binary().to_vec();
        assert_eq!(Uuid::from_slice(&first).unwrap(), low_id.min(high_id));
        assert_eq!(rows[1].get("Material").as_map().unwrap().len(), 17);

        // The POST cap's list, with an id the store does not hold between them:
        // 515-523 skips it with a log line and does not fall back to the asset
        // service.
        let asked = [low_id, Uuid::from_bytes([7; 16]), high_id];
        let post = store.reply_array(Some(&asked));
        assert_eq!(post.as_array().len(), 2);
        // The request order decides the reply order on this arm, so a repeat
        // asks twice and answers twice (508-513 appends per element).
        let twice = store.reply_array(Some(&[high_id, low_id, high_id]));
        assert_eq!(twice.as_array().len(), 3);
        assert_eq!(
            twice.as_array()[0].get("ID").as_binary(),
            high_id.as_bytes(),
            "the first element answered first"
        );
        assert_eq!(twice.as_array()[2], twice.as_array()[0]);
    }

    #[test]
    fn the_get_reply_is_cached_for_thirty_seconds() {
        let mut store = MaterialsStore::new();
        let first = store.get_cap_reply(0.0);
        // 766: within thirty seconds the cached document answers again, and a
        // material added after it was built does not appear until it expires.
        let mut face = material([8; 16]);
        store.add_new(&mut face, 0.0);
        assert_eq!(store.get_cap_reply(29.0), first);
        let fresh = store.get_cap_reply(31.0);
        assert_ne!(fresh, first);
        // 768 stamps the clock before the rebuild, so a rebuild that answers
        // nothing still resets it: 60 is inside the window that opened at 31.
        assert_eq!(store.get_cap_reply(60.0), fresh);
        // 62 is outside it. A rebuild over an unchanged store answers the same
        // bytes, so a second material goes in first and the difference is the
        // store's, not the clock's.
        let mut second = material([9; 16]);
        store.add_new(&mut second, 61.0);
        let later = store.get_cap_reply(62.0);
        assert_ne!(later, fresh);
        assert!(later.len() > fresh.len());
        // And nothing else in the module drops the document: the window that
        // expires is the only way past it, which is what the review's second
        // finding measured and what the region's two adoption paths used to
        // contradict.
        assert_eq!(store.get_cap_reply(70.0), later);
    }

    #[test]
    fn a_zipped_element_past_the_cap_is_refused_and_bounded() {
        let store = MaterialsStore::new();
        // A stream that inflates past `MAX_ZIPPED_BYTES` is refused before it
        // parses; the pin has no bound at all (805-813).
        // A million integers are five bytes each in the headerless binary form,
        // so the plain document is past the cap and the stream that carries it
        // is a few kilobytes.
        let plain = ferroan_llsd::to_binary(&Llsd::Array(vec![Llsd::Integer(0); 1_000_000]));
        assert!(plain.len() > MAX_ZIPPED_BYTES, "{}", plain.len());
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut encoder, &plain).unwrap();
        let zipped = encoder.finish().unwrap();
        assert!(matches!(
            store.inflate(&zipped),
            Err(ZippedError::TooLarge(MAX_ZIPPED_BYTES))
        ));
        // A small one round-trips through the cap's own document: the reply
        // carries the stream under `Zipped`, and 488 reads exactly that key.
        let reply = store
            .zipped_reply(&Llsd::Array(vec![Llsd::Integer(7)]))
            .unwrap();
        let document = ferroan_llsd::from_xml(&reply).unwrap();
        let small = store.inflate(document.get("Zipped").as_binary()).unwrap();
        assert_eq!(small, Llsd::Array(vec![Llsd::Integer(7)]));
    }

    #[test]
    fn a_post_naming_too_many_ids_is_refused_whole() {
        // The pin counts nothing (498-531), so this is Ferroan's bound and the
        // reply is refused rather than trimmed to the first N ids.
        assert!(request_ids_within_bound(MAX_REQUEST_IDS));
        assert!(request_ids_within_bound(0));
        assert!(!request_ids_within_bound(MAX_REQUEST_IDS + 1));
    }

    #[test]
    fn a_zipped_reply_carries_the_materials_the_pin_would_send() {
        let mut store = MaterialsStore::new();
        let mut face = material([10; 16]);
        let id = store.add_new(&mut face, 0.0);
        let reply = store.zipped_reply(&store.reply_array(None)).unwrap();
        let document = ferroan_llsd::from_xml(&reply).unwrap();
        let zipped = document.get("Zipped").as_binary().to_vec();
        let inner = store.inflate(&zipped).unwrap();
        let rows = inner.as_array();
        assert_eq!(rows.len(), 1);
        assert_eq!(Uuid::from_slice(rows[0].get("ID").as_binary()).unwrap(), id);
        // The reply document is the cap's encoder, so a zero is `<integer>0</integer>`
        // and not the asset encoder's `<integer />`.
        assert!(reply.starts_with(b"<llsd><map><key>Zipped</key><binary>"));
        assert!(!reply.ends_with(b"\n"), "no trailing newline");
    }
}
