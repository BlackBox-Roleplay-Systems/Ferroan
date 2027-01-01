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
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//   (RegisterRegionServiceHandlers 188-238, GetObjectPhysicsData 1467-1510,
//   GetObjectCost 1512-1573, ResourceCostSelected 1864-1930)
//   Source/OpenSim.Framework.Servers.HttpServer/SimpleOSDMapHandler.cs
//   (Handle 88-133)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   (GetResourcesCosts 2699-2755, GetSelectedCosts 2757-2774)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   (HasMesh 1847-1854, UsesComplexCost 1869-1879, PhysicsCost 1881-1904,
//   StreamingCost 1906-1914, SimulationCost 1916-1927, PhysicsShapeType 1929)
//   OpenMetaverse.StructuredData.LLSDxmlEncode2, OpenMetaverse.osUTF8Const,
//   OpenMetaverse.OSDMap's string indexer and OpenMetaverse.OSD.AsUUID, from
//   the compiled package UtopiaSkye.OpenMetaverse.StructuredData 1.2.9: no
//   source at the pin, so their shapes are read from the assembly and recorded
//   by `tools/viewer-bakes-oracle` rather than quoted from a file
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The build window's three capabilities: what a selected part weighs, what it
//! costs, and what the whole selection costs (`Q919`).
//!
//! `GetObjectPhysicsData` answers the five stored physics fields of every part
//! the request names, `GetObjectCost` the four cost numbers of every named
//! part's linkset with the named part's own two beside them, and
//! `ResourceCostSelected` one sum of three numbers over a selection. All three
//! are `SimpleOSDMapHandler`s on a random path per agent
//! (`BunchOfCaps.cs` 192-199), so the transport's own rules are the pin's: a
//! verb other than `POST` is the 404 at `SimpleOSDMapHandler.cs` 91-95, a body
//! that will not deserialize or that is not a map is the 400 at 97-110, and a
//! throw inside the handler is the 500 at 120-130 with an untouched, empty
//! buffer. None of the three sets a content type, so every answer carries the
//! layer's default (`CONTENT_TYPE`, the same value
//! [`crate::estate_access`] and the media cap already record).
//!
//! # The bytes are written by hand
//!
//! The reply is `LLSDxmlEncode2` output and not an `Llsd` document, for two
//! reasons the recording settles. The encoder writes a `float` as `<real>`
//! holding `Single.ToString(CultureInfo.InvariantCulture)` — the shortest
//! round-trippable form, so `0.1f` is `0.1` and not the widened double — while
//! [`ferroan_llsd`]'s writers take a `double` and render `format_real`'s `"g"`;
//! and `GetObjectPhysicsData` emits a `</map>` no `Llsd` value can represent
//! (below). [`crate::estate_access`] is the other hand-written mirror of this
//! encoder and the parcel-id recording pins it; the element names, the
//! self-closing forms and the absence of a byte order mark are the same in
//! both, and the `llsdxml_encode2` rows of
//! [fixtures/viewer-bakes/cases.json](../../../fixtures/viewer-bakes/cases.json)
//! record each one directly from the assembly.
//!
//! Three rules of the encoder decide bytes a reader would expect otherwise. A
//! key is written with `AppendASCII` and is never escaped, which is safe here
//! because the only keys are fixed element names and a `UUID.ToString()`; a
//! string *value* is escaped, and the one both call sites pass is the literal
//! `"legacy"`, which carries nothing escaping touches. A zero is written
//! specially rather than as `0`: `0` as an `int` or a `byte` is the
//! self-closing `<integer />`, and `0f` as a `float` — of either sign — is
//! `<real>0</real>`, so `GetObjectCost`'s no-group block (1558-1567) carries
//! four `<integer />` and not four `<integer>0</integer>`. And `EndToNBBytes`
//! appends `</llsd>` and writes UTF-8 with no byte order mark.
//!
//! # The stray `AddEndMap`
//!
//! `GetObjectPhysicsData` closes a map inside its own loop
//! (`BunchOfCaps.cs` 1504, indented one level short of the `if (obj != null)`
//! above it), so the close runs for **every** requested id whether or not the
//! part was found. One id that resolves gives a balanced document; two or more
//! give one `</map>` too many and the reply is not well-formed XML; an id that
//! does not resolve gives `<llsd><map></map></llsd>`. The bug is recorded in
//! [docs/tranquillity-bugs/tb99-a-stray-end-map.md](../../../docs/tranquillity-bugs/tb99-a-stray-end-map.md)
//! and [`encode_physics_data`](fn.encode_physics_data) reproduces it byte for
//! byte: a viewer's parser is what sees the difference, and AGENTS.md section 1
//! asks for the reference's observable behavior rather than a correction nobody
//! downstream depends on.
//!
//! # What a request body may be
//!
//! Four encodings, decided by the sniff at `SimpleOSDMapHandler.cs` 99 and not
//! by a content type: LLSD XML (`<llsd>`, `<?xml` or the spaced `<? llsd/xml`),
//! headered notation (`<? llsd/notatio`), headered binary (`<? llsd/binary`,
//! **spaced** — the unspaced `<?llsd/binary?>` the pin's own serializer writes
//! names no arm and falls through to the fourth), and everything else as LLSD
//! JSON through LitJson. Q919's third finding measured all nine combinations of
//! three handlers and three of those encodings against Pin10 and found the pin
//! answering 200 where this listener answered 400, because it read XML alone;
//! the dispatch is now the pin's and
//! [`fixtures/viewer-bakes/cases.json`](../../../fixtures/viewer-bakes/cases.json)
//! carries a representative request of each. [`deserialize_body`] is the
//! dispatch, and the JSON arm's two bounds are Ferroan's own (below).
//!
//! # Divergences
//!
//! * `region.build-cost-ids` bounds the ids one request names. The pin caps
//!   nothing and walks the whole list, so a well-formed request past the bound is
//!   answered there with every entry under a 200; Ferroan refuses it before the
//!   scene is asked, with the 400 its own handler mirror already answers for a
//!   request it will not take, and reports a readout.
//! * The JSON arm of the sniff carries two bounds the pin does not:
//!   [`region.cap-json-bytes`](../../../docs/limits/region.cap-json-bytes.md),
//!   1 MiB, and [`region.cap-json-depth`](../../../docs/limits/region.cap-json-depth.md),
//!   128 levels. Both come from the port of `OSDParser.DeserializeJson` rather
//!   than from a decision here, and both answer the same 400 the pin answers for
//!   a body it cannot read; a legal request is 624 KiB and one level deep at the
//!   widest the count bound allows, so neither is reachable by a viewer.
//! * A region whose frame has not come up answers the 500 the handler's throw
//!   path gives. The pin's `m_Scene` is set by its constructor and is never
//!   null, so it has no state for this one; Ferroan's frame is optional before
//!   startup and the closest shape the pin offers is the exception path.
//! * An id whose text is not a UUID is the nil UUID and resolves to no part.
//!   `OSD.AsUUID` switches on the element's type and answers `UUID.Zero` for
//!   every type but string and UUID, and `UUID.TryParse` answers false on text
//!   that is not one; nothing in the three handlers throws on an id, so the 500
//!   a reader might expect from a malformed element is not what either side
//!   gives and the nil id simply names nothing. The switch is on the element's
//!   **type**, so a binary of exactly 16 bytes that spells an id the scene holds
//!   is the nil id too and not that id: the pin treated the review's 16-byte
//!   element as nil in all three handlers (Q919's fourth finding), which is why
//!   the three reads go through [`crate::experience_caps::osd_as_uuid`] and not
//!   through [`Llsd::as_uuid`], whose binary arm is the old crate's rule.

use std::sync::Arc;

use axum::http::StatusCode;
use ferroan_client::{CapAnswer, CapExchange, CapService};
use ferroan_diag::{self, BUILD_COST_IDS, CAP_JSON_BYTES, CAP_JSON_DEPTH, Kind};
use ferroan_llsd::Llsd;
use ferroan_scene::{
    BuildGroupCosts, BuildPartPhysicsRows, BuildSelectedCosts, SelectedList, TerrainFrame,
};
use ferroan_services::profiles::wire::{
    JsonError, MAX_RPC_BODY_BYTES, MAX_RPC_DEPTH, Osd, deserialize_json,
};
use uuid::Uuid;

use crate::region_info_write::{parse_body, sniffs_framed};

// `OSD.AsUUID()` on one requested id (`BunchOfCaps.cs` 1489, 1535 and 1903),
// the conversion `crate::experience_caps::osd_as_uuid` already carries from the
// pin's capture and this module's divergence note records: a uuid element is
// its own id, a string element is `UUID.TryParse`'s acceptance and answers the
// nil id on text that is not one, and every other element type — the binary of
// exactly 16 bytes included — is the nil id, which names no part.
// `Llsd::as_uuid` is not that conversion: it reads a 16-byte binary as the id
// its bytes spell, which is the old crate's rule and the one Q919's fourth
// finding measured against the pin.
use crate::experience_caps::osd_as_uuid;

/// The three names `RegisterRegionServiceHandlers` registers
/// (`BunchOfCaps.cs` 192, 195, 198), each at a random path per agent.
pub const PHYSICS_DATA_CAP: &str = "GetObjectPhysicsData";
pub const OBJECT_COST_CAP: &str = "GetObjectCost";
pub const RESOURCE_COST_SELECTED_CAP: &str = "ResourceCostSelected";
/// The request keys the three read, and the two `ResourceCostSelected` reads in
/// its else-if order (1472, 1517, 1870, 1894).
const OBJECT_IDS: &str = "object_ids";
const SELECTED_ROOTS: &str = "selected_roots";
const SELECTED_PRIMS: &str = "selected_prims";
/// The content type the pin's HTTP layer writes when the handler sets none
/// (`OSHttpServer/HttpResponse.cs` 10), the same default
/// [`crate::estate_access`] and the media cap record.
const CONTENT_TYPE: &str = "text/html;charset=UTF-8";
/// The verb `SimpleOSDMapHandler` was built with, uppercased at construction
/// (47-86) and compared ordinally at 91.
const POST: &str = "POST";
/// The ids one request may name. `MAX_LINKSET_PRIMS` (`ferroan-scene`) is
/// 10 000, so a selection of one whole linkset — the largest a region stores,
/// and the case `GetObjectCost` exists for, since the build window asks per
/// selected part — is inside the bound with room for a second; past it the
/// refusal reports the id rather than walking a list no viewer's selection
/// makes. The reply is proportional to the count and the recording measures
/// both ends of it: `GetObjectCost`'s entries are 286 bytes each, so the bound
/// holds a reply to 4.5 MiB (`docs/limits/region.build-cost-ids.md`).
const MAX_IDS: usize = 16_384;
/// `<integer />`, `osUTF8Const.XMLintegerEmpty`: what a zero `int` or `byte`
/// writes instead of a zero.
const INTEGER_EMPTY: &str = "<integer />";
/// `<real>0</real>`, `osUTF8Const.XMLrealZero`. Separate from
/// [`format_single`]'s own `"0"` because the encoder's branch also catches
/// `-0f`, which that spelling would write `-0`.
const REAL_ZERO: &str = "<real>0</real>";
/// `UUID.Zero.ToString()` (1560), the key the no-group block writes.
const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// The build window's three capabilities for one region.
pub struct ObjectCosts {
    /// The region frame, for the three reads. `None` before the frame is up;
    /// the handler then answers the pin's exception path (the module note).
    frame: Option<Arc<TerrainFrame>>,
}

impl ObjectCosts {
    pub fn new(frame: Option<Arc<TerrainFrame>>) -> Self {
        Self { frame }
    }

    /// The capability handler for the region's caps chain.
    pub fn service(self: &Arc<Self>) -> CapService {
        let this = Arc::clone(self);
        Arc::new(move |exchange| {
            let this = Arc::clone(&this);
            Box::pin(async move { this.handle(exchange).await })
        })
    }

    /// The transport's rules and then the named handler, in the pin's order.
    async fn handle(&self, exchange: CapExchange) -> CapAnswer {
        if exchange.name != PHYSICS_DATA_CAP
            && exchange.name != OBJECT_COST_CAP
            && exchange.name != RESOURCE_COST_SELECTED_CAP
        {
            return CapAnswer::miss();
        }
        // 91-95: a verb other than the handler's own is the 404, and the buffer
        // is untouched, so the body is empty.
        if exchange.method != POST {
            return status(StatusCode::NOT_FOUND, Vec::new());
        }
        let Some(frame) = &self.frame else {
            return internal();
        };
        // 97-110: a body that will not deserialize, or that deserializes to
        // something the cast to `OSDMap` cannot take, is the 400. Ferroan's
        // reader answers those same two cases with an error and a non-map.
        let Some(value) = deserialize_body(&exchange.name, &exchange.body) else {
            ferroan_diag::log_malformed(&exchange.name, &exchange.body, "body is not llsd");
            return bad_request();
        };
        if !value.is_map() {
            return bad_request();
        }
        if exchange.name == PHYSICS_DATA_CAP {
            return self.physics_data(frame, &exchange.name, &value).await;
        }
        if exchange.name == OBJECT_COST_CAP {
            return self.object_cost(frame, &exchange.name, &value).await;
        }
        self.cost_selected(frame, &value).await
    }

    /// `GetObjectPhysicsData` (1467-1510).
    async fn physics_data(
        &self,
        frame: &Arc<TerrainFrame>,
        route: &str,
        value: &Llsd,
    ) -> CapAnswer {
        let Some(ids) = id_list(value, route) else {
            return bad_request();
        };
        let read = frame.object_physics_data(ids.iter().map(osd_as_uuid).collect());
        let rows = match read {
            Ok(pending) => match pending.wait().await {
                Ok(rows) => rows,
                Err(error) => return scene_failure(route, "physics data", error),
            },
            Err(error) => return scene_failure(route, "physics data", error),
        };
        status(StatusCode::OK, encode_physics_data(&rows))
    }

    /// `GetObjectCost` (1512-1573).
    async fn object_cost(&self, frame: &Arc<TerrainFrame>, route: &str, value: &Llsd) -> CapAnswer {
        let Some(ids) = id_list(value, route) else {
            return bad_request();
        };
        let requested = ids.len();
        let read = frame.object_costs(ids.iter().map(osd_as_uuid).collect());
        // The frame answers a read the engine's thread declined with
        // `TerrainError::Physics` of its own (Q919), and that is the same failure
        // as a frame that stopped first: the pin's exception path, and the 500
        // all three of these handlers already take for it. Pricing the part at
        // the null actor's 0.1 instead would answer a Ferroan failure with a
        // world number, which is what Q530's mass read was changed to stop doing.
        let costs = match read {
            Ok(pending) => match pending.wait().await {
                Ok(Ok(costs)) => costs,
                Ok(Err(error)) | Err(error) => {
                    return scene_failure(route, "object costs", error);
                }
            },
            Err(error) => return scene_failure(route, "object costs", error),
        };
        status(StatusCode::OK, encode_object_cost(requested, &costs))
    }

    /// `ResourceCostSelected` (1864-1930). This handler has no `try` of its
    /// own, so a cast that fails here — a list present under either key but not
    /// an array — leaves the throw to the transport and answers the 500, where
    /// the other two catch the same cast and answer the 400.
    async fn cost_selected(&self, frame: &Arc<TerrainFrame>, value: &Llsd) -> CapAnswer {
        // 1870 and 1894: `ContainsKey`, so a key present with any value takes
        // its branch and the other is never read, and neither key present
        // leaves the three sums at zero and still answers the 200 below.
        let (list, key) = if value.has(SELECTED_ROOTS) {
            (SelectedList::Roots, SELECTED_ROOTS)
        } else if value.has(SELECTED_PRIMS) {
            (SelectedList::Prims, SELECTED_PRIMS)
        } else {
            return status(
                StatusCode::OK,
                encode_selected(&BuildSelectedCosts::default()),
            );
        };
        let entry = value.get(key);
        if !entry.is_array() {
            return internal();
        }
        let ids = entry.as_array();
        if ids.len() > MAX_IDS {
            return refuse_bound(RESOURCE_COST_SELECTED_CAP, ids.len());
        }
        let read = frame.selected_costs(list, ids.iter().map(osd_as_uuid).collect());
        // The engine's thread declining a read arrives here as
        // `TerrainError::Physics`, for the reason `TerrainFrame::object_costs`'s
        // note carries, and not as three sums built from the null actor's cost.
        // This is the handler the review measured it on: a placed box read `1`,
        // the worker stopped, and the same request answered `0.103999` under a
        // 200 because `GetSelectedCosts` reads an actor for every part it names
        // and has no complex-cost branch above its loop.
        let sums = match read {
            Ok(pending) => match pending.wait().await {
                Ok(Ok(sums)) => sums,
                Ok(Err(error)) | Err(error) => {
                    return scene_failure(RESOURCE_COST_SELECTED_CAP, "selected costs", error);
                }
            },
            Err(error) => {
                return scene_failure(RESOURCE_COST_SELECTED_CAP, "selected costs", error);
            }
        };
        status(StatusCode::OK, encode_selected(&sums))
    }
}

/// `OSDParser.Deserialize(httpRequest.InputStream)` at `SimpleOSDMapHandler.cs`
/// 99, the four arms of which Q919's third finding measured against the pin.
///
/// The review posted an empty id list to each of the three handlers in JSON,
/// headered LLSD notation and binary LLSD with the spaced header, and Pin10
/// answered 200 in all nine cases where this listener answered 400 in all nine:
/// it read XML alone. The dispatch is now the pin's, and the three framed arms
/// are [`crate::region_info_write::parse_body`]'s, which carry the same sniff
/// and the same prefix table for `DispatchRegionInfo`, `UpdateExperience` and
/// the estate and environment caps.
///
/// The fourth arm is the one those caps refuse and these three do not. It is
/// reached only for a body the sniff frames no reader — [`sniffs_framed`] is
/// that test — so a body that sniffs to XML and then fails to parse is the 400
/// here and never reaches the JSON arm, which is the pin's own order: its XML
/// reader's catch answers an undef rather than throwing, and an undef cast to
/// `OSDMap` throws into `Handle`'s catch at 101-105. `parse_body` keeps that
/// refusal for its own callers because Q616 and Q669 recorded it and their
/// fixtures pin it (docs/found/Q616.md, docs/found/Q669.md); the two decisions
/// are per cap and not per sniff, and [`sniffs_framed`] is what lets one sniff
/// carry both.
///
/// The unspaced `<?llsd/binary?>` the pin's own serializer writes names no arm
/// on either side and is the 400 on both, which the review measured; the sniff
/// table is `fixtures/region-write/cases/sniff.txt`, the rows this function
/// reproduces without changing any of them.
///
/// The saved-item offer reads the same dispatch (Q880). `SimpleOSDMapHandler.Handle`
/// 99 is the one call site behind the block's seven saver handlers — the six
/// granted names at `caps_policy.rs` 93-98, and the seventh instance at
/// `BunchOfCaps.cs` 279, whose two names at 280-281, `UpdateScriptTask` and
/// `UpdateScriptTaskInventory`, no granted name carries — so the offer in
/// `fetch_caps.rs`'s `save_request` is the fourth caller and takes the route
/// with it: the JSON arm's two bounds report under the cap's own name, and an
/// offer body is a handful of fields against [`MAX_RPC_BODY_BYTES`]'s 1 MiB, so
/// the bound is headroom and not a limit any viewer reaches.
pub(crate) fn deserialize_body(route: &str, body: &[u8]) -> Option<Llsd> {
    if sniffs_framed(body) {
        return parse_body(body);
    }
    json_body(route, body)
}

/// The sniff's fourth arm: LitJson, which the port is
/// [`ferroan_services::profiles::wire::deserialize_json`] — the reader
/// `OSDParser.DeserializeJson` runs at libopenmetaverse `a3596616`, measured
/// against `fixtures/profiles/scalars.json`.
///
/// Its two bounds are Ferroan's and not the pin's, and both report: a body past
/// [`MAX_RPC_BODY_BYTES`] is refused under [`CAP_JSON_BYTES`] and nesting past
/// [`MAX_RPC_DEPTH`] under [`CAP_JSON_DEPTH`], each with the cap's own name as
/// the route, and each answering the 400 the pin's `catch` at 101-105 answers
/// for a body `Deserialize` will not read. Every other failure is a body the pin
/// also fails to read — a LitJson `JsonException`, an empty body, a number only
/// `ulong` holds — and reports nothing, because it crosses no bound;
/// `log_malformed` at the call site already names the route and the bytes.
///
/// A legal request stays inside both: an id is 39 bytes in JSON and the three
/// handlers read one flat list of ids and no nesting of their own, so 16 384 of
/// them under [`BUILD_COST_IDS`] are 624 KiB against the bound's 1 MiB and
/// none of the nesting is reached ([`docs/limits/region.cap-json-bytes`]).
///
/// Neither is the transport's. `read_cap_body` has already stopped every
/// granted path at 8 MiB under `region.cap-body-bytes`
/// (`crates/ferroan-client/src/caps.rs` 73, read at 1065-1072, the pin
/// reading to 250 MiB) before a handler sees a byte, so this arm's 1 MiB
/// is the tighter of the two and the one that can fire on a body a
/// request could carry, and a body past both never reaches a handler at
/// all. The three framed arms carry no bound of their own here and carry
/// none at `DispatchRegionInfo` or the estate caps either: the
/// transport's 8 MiB is what bounds them, and the third finding brought
/// two more formats to these three routes and no new unbounded path with
/// them.
fn json_body(route: &str, body: &[u8]) -> Option<Llsd> {
    match deserialize_json(body, MAX_RPC_DEPTH) {
        Ok(value) => Some(osd_to_llsd(&value)),
        Err(JsonError::TooLarge) => {
            ferroan_diag::refuse(
                CAP_JSON_BYTES,
                Kind::Hard,
                MAX_RPC_BODY_BYTES as u64,
                body.len() as u64,
                route,
            );
            None
        }
        // `JsonError::Depth` carries no depth, so as at `profiles.rpc-depth`
        // the observed count is the ceiling plus one for every over-deep body
        // rather than the depth that body reached.
        Err(JsonError::Depth) => {
            ferroan_diag::refuse(
                CAP_JSON_DEPTH,
                Kind::Hard,
                MAX_RPC_DEPTH as u64,
                (MAX_RPC_DEPTH + 1) as u64,
                route,
            );
            None
        }
        Err(JsonError::Invalid(_) | JsonError::NoValue | JsonError::Overflow) => None,
    }
}

/// An `Osd` the JSON arm read, as the `Llsd` the three handlers already read.
///
/// The conversion is total and loses nothing the handlers can observe.
/// `Osd::Integer` is a `long` because OpenMetaverse boxes a JSON integer that
/// way, and `Llsd::Integer` is an `i32`, so the narrowing is the pin's own
/// unchecked `(int)` cast at `StructuredData.cs` 1224 rather than a Ferroan
/// choice; it is unobservable on these three routes in any case, since every id
/// goes through [`crate::experience_caps::osd_as_uuid`], which answers the nil
/// id for anything that is not a string or a uuid element. `Osd` has no date,
/// uri or binary form and `Llsd`'s three have no JSON spelling, so neither side
/// meets a variant the other cannot carry.
fn osd_to_llsd(value: &Osd) -> Llsd {
    match value {
        Osd::Undef => Llsd::Undef,
        Osd::Boolean(flag) => Llsd::Boolean(*flag),
        Osd::Integer(number) => Llsd::Integer(*number as i32),
        Osd::Real(number) => Llsd::Real(*number),
        Osd::String(text) => Llsd::String(text.clone()),
        Osd::Uuid(id) => Llsd::Uuid(*id),
        Osd::Array(items) => Llsd::Array(items.iter().map(osd_to_llsd).collect()),
        Osd::Map(map) => Llsd::Map(
            map.iter()
                .map(|(name, item)| (name.clone(), osd_to_llsd(item)))
                .collect(),
        ),
    }
}

/// `req["object_ids"]` (1472, 1517): the cast sits inside the handler's own
/// `try`, and `OSDMap`'s indexer answers `new OSD()` for a key it does not
/// hold, so an absent key and a present value of another type alike throw
/// `InvalidCastException` there and answer the 400 at 1476 and 1521. An explicit
/// `<undef />` throws the same way, for the same reason: undef is not an array.
/// `None` is that throw, and also a count past [`MAX_IDS`].
fn id_list<'a>(value: &'a Llsd, route: &str) -> Option<&'a [Llsd]> {
    let ids = value.get(OBJECT_IDS);
    if !ids.is_array() {
        return None;
    }
    if ids.len() > MAX_IDS {
        refuse_bound(route, ids.len());
        return None;
    }
    Some(ids.as_array())
}

/// `Start` (1480), the empty-list branch (1482-1483), otherwise `AddMap`
/// (1486), one `AddMap(uuid)` + five `AddElem` + `AddEndMap` per id found
/// (1494-1502), the stray `AddEndMap` (1504) **once per requested id**, and
/// `EndToNBBytes` (1508).
///
/// The stray is the reason [`BuildPartPhysicsRows`] carries one row per
/// requested id rather than one entry per found one: 1504 sits inside the loop
/// at 1487 and one indent level short of the `if (obj != null)` at 1492, so an
/// id the scene holds no part for still closes a map. An empty list is
/// `<llsd><map /></llsd>`, a list none of whose ids resolved is
/// `<llsd><map></map></llsd>`, one id that resolved is balanced, and two or more
/// resolved carry one `</map>` too many ([TB99](../../../docs/tranquillity-bugs/tb99-a-stray-end-map.md)).
fn encode_physics_data(rows: &BuildPartPhysicsRows) -> Vec<u8> {
    let mut out = String::with_capacity(512);
    out.push_str("<llsd>");
    if rows.is_empty() {
        out.push_str("<map />");
    } else {
        out.push_str("<map>");
        for (uuid, part) in rows {
            if let Some(part) = part {
                map_key(&mut out, &uuid.to_string());
                integer(&mut out, "PhysicsShapeType", part.shape);
                real(&mut out, "Density", part.density);
                real(&mut out, "Friction", part.friction);
                real(&mut out, "Restitution", part.restitution);
                real(&mut out, "GravityMultiplier", part.gravity);
                out.push_str("</map>");
            }
            // 1504: the stray close, inside the loop at 1487 and outside the
            // `if` at 1492, so it runs for every requested id.
            out.push_str("</map>");
        }
    }
    out.push_str("</llsd>");
    out.into_bytes()
}

/// `Start(512)` (1525) — the size argument only preallocates the buffer, so
/// the bytes are `Start()`'s — the empty-list branch (1527-1528), otherwise
/// `AddMap` (1532), one `AddMap(uuid)` + four float `AddElem` + one string per
/// id whose part has a group (1547-1555), the nil-UUID block when no id had one
/// (1558-1567), and the single `AddEndMap` (1568) outside the loop.
///
/// Unlike [`encode_physics_data`] this loop is balanced, so the three shapes
/// are decided by `requested` and by whether any id resolved: an empty list is
/// `<map />`, a list none of whose ids resolved is the nil-UUID block, and a
/// list some of which resolved carries one entry per resolved id, in the
/// request's order and twice over for an id named twice.
fn encode_object_cost(requested: usize, costs: &[(Uuid, BuildGroupCosts)]) -> Vec<u8> {
    let mut out = String::with_capacity(512);
    out.push_str("<llsd>");
    if requested == 0 {
        out.push_str("<map />");
        out.push_str("</llsd>");
        return out.into_bytes();
    }
    out.push_str("<map>");
    if costs.is_empty() {
        map_key(&mut out, NIL_UUID);
        integer(&mut out, "linked_set_resource_cost", 0);
        integer(&mut out, "resource_cost", 0);
        integer(&mut out, "physics_cost", 0);
        integer(&mut out, "linked_set_physics_cost", 0);
        string(&mut out, "resource_limiting_type", "legacy");
        out.push_str("</map>");
    } else {
        for (uuid, cost) in costs {
            map_key(&mut out, &uuid.to_string());
            real(
                &mut out,
                "linked_set_resource_cost",
                cost.linked_set_resource,
            );
            real(&mut out, "resource_cost", cost.resource);
            real(&mut out, "physics_cost", cost.physics);
            real(&mut out, "linked_set_physics_cost", cost.linked_set_physics);
            string(&mut out, "resource_limiting_type", "legacy");
            out.push_str("</map>");
        }
    }
    out.push_str("</map>");
    out.push_str("</llsd>");
    out.into_bytes()
}

/// `AddMap("selected")` + three floats + two `AddEndMap` (1915-1925). There is
/// no empty-list branch here: `ResourceCostSelected` writes the whole document
/// whatever the sums are, so a request with neither key answers the same bytes
/// as one with an empty list.
fn encode_selected(sums: &BuildSelectedCosts) -> Vec<u8> {
    let mut out = String::with_capacity(256);
    out.push_str("<llsd><map>");
    map_key(&mut out, "selected");
    real(&mut out, "physics", sums.physics);
    real(&mut out, "streaming", sums.streaming);
    real(&mut out, "simulation", sums.simulation);
    out.push_str("</map></map></llsd>");
    out.into_bytes()
}

/// `AddMap(name)` (392-397 of the assembly): the key, written with
/// `AppendASCII` and so never escaped, **and the map it opens**. One C# call
/// writes both halves, so a caller here writes no `<map>` of its own; the entry
/// is closed by the `</map>` the caller pushes, and the count of opens and
/// closes is what [`encode_physics_data`]'s stray turns on.
fn map_key(out: &mut String, name: &str) {
    out.push_str("<key>");
    out.push_str(name);
    out.push_str("</key><map>");
}

/// `AddElem(name, byte)` and `AddElem(name, int)` (449-462, 498-511): a zero
/// writes `<integer />`, anything else the open element and the number.
/// `PhysicsShapeType` is a `byte` at the pin (1929) and takes the first
/// overload; the no-group block's four literals are `int`s and the second.
fn integer(out: &mut String, name: &str, value: u8) {
    out.push_str("<key>");
    out.push_str(name);
    out.push_str("</key>");
    if value == 0 {
        out.push_str(INTEGER_EMPTY);
        return;
    }
    out.push_str("<integer>");
    out.push_str(&value.to_string());
    out.push_str("</integer>");
}

/// `AddElem(name, float)` (523-536): a zero writes `<real>0</real>`, anything
/// else the open element and `Single.ToString(CultureInfo.InvariantCulture)`.
/// [`crate::instant_message::format_single`] is that spelling already ported,
/// and the invariant culture differs from the en-US one it was ported from only
/// in the group separator, which neither writes here. The zero branch is the
/// encoder's own (`e == 0f`), and it catches `-0f`, whose `Single.ToString()`
/// keeps the sign and whose encoder's bytes do not — the one row of the
/// section's `floats` where the two differ, and `format_single` follows the
/// encoder there. A NaN is not zero to either, and both write `NaN`.
fn real(out: &mut String, name: &str, value: f32) {
    out.push_str("<key>");
    out.push_str(name);
    out.push_str("</key>");
    if value == 0.0 {
        out.push_str(REAL_ZERO);
        return;
    }
    out.push_str("<real>");
    out.push_str(&crate::instant_message::format_single(value));
    out.push_str("</real>");
}

/// `AddElem(name, string)` (670-683). The pin escapes the text with
/// `OSDParser.EscapeToXML`; both call sites (1553, 1565) pass the literal
/// `"legacy"`, which carries no character that escaping touches, so the text is
/// written as it stands and the omission is recorded here rather than left to
/// look like an oversight. An empty string would write `<string />` and is not
/// reachable from either call site.
fn string(out: &mut String, name: &str, value: &str) {
    out.push_str("<key>");
    out.push_str(name);
    out.push_str("</key><string>");
    out.push_str(value);
    out.push_str("</string>");
}

fn status(status: StatusCode, body: Vec<u8>) -> CapAnswer {
    CapAnswer {
        handled: true,
        status,
        content_type: CONTENT_TYPE.to_owned(),
        body,
        content_range: None,
    }
}

/// 127-130: a throw inside the handler, with the buffer untouched.
fn internal() -> CapAnswer {
    status(StatusCode::INTERNAL_SERVER_ERROR, Vec::new())
}

/// 103-109 and 1476, 1521: the transport's bad request and the handler's own.
fn bad_request() -> CapAnswer {
    status(StatusCode::BAD_REQUEST, Vec::new())
}

/// A frame read that was not sent or not answered. The pin's `m_Scene` cannot
/// fail here, so the 500 is Ferroan's own state wearing the closest shape the
/// pin offers (the module note).
fn scene_failure(route: &str, what: &str, error: ferroan_scene::TerrainError) -> CapAnswer {
    tracing::warn!("ferroan-region: the {route} {what} read failed: {error}");
    internal()
}

/// `region.build-cost-ids`: the refusal reports the id, the bound and the
/// observed count under the cap's own name, and answers the 400 the handler
/// mirror uses for a request it will not take. The pin holds no bound and would
/// answer such a list in full under a 200 (the module note).
fn refuse_bound(route: &str, observed: usize) -> CapAnswer {
    ferroan_diag::refuse(
        BUILD_COST_IDS,
        Kind::Hard,
        MAX_IDS as u64,
        observed as u64,
        route,
    );
    bad_request()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_llsd::{to_binary, to_binary_framed, to_notation_full, to_xml_string};
    use ferroan_scene::{ObjectGroup, ObjectPart, blank_part};

    /// A held box, with the five stored physics fields the pin's handler reads
    /// left at `blank_part`'s (`xml_read.rs` 1096-1099: shape 0, density 1000,
    /// gravity modifier 1, friction 0.6, restitution 0.5).
    ///
    /// [`TerrainFrame::with_objects`] starts the engine and places the part, so
    /// its actor answers **one** convex hull for the box and `PhysicsCost` takes
    /// that count as it is (`SceneObjectPart.cs` 1893-1895): a placed part costs its
    /// hull count and not the 0.1 default, which is the no-actor branch and is
    /// covered branch by branch in the scene crate. The three numbers a
    /// selection sums for this part are therefore 1, 1 and 0.5.
    fn held(uuid: Uuid, local_id: u32) -> ObjectGroup {
        held_with(uuid, local_id, 0)
    }

    /// [`held`] with a shape of the caller's. `none` is the shape whose costs
    /// do not depend on the engine at all: it answers 0 for physics ahead of the
    /// actor read (1886-1887) and makes its group complex (1874-1876).
    fn held_with(uuid: Uuid, local_id: u32, shape: u8) -> ObjectGroup {
        group(&[part_of(uuid, local_id, shape)])
    }

    /// A box at a shape of the caller's, which is what every cost branch reads.
    fn part_of(uuid: Uuid, local_id: u32, shape: u8) -> ObjectPart {
        let mut part = blank_part();
        part.uuid = uuid;
        part.local_id = local_id;
        part.physics_shape_type = shape;
        part
    }

    /// One group of several parts, the shape a linkset has. This is the shape
    /// that tells the two selection lists apart: `selected_roots` prices the
    /// group once per requested id — the group's parts are fetched and walked
    /// once per **distinct** root and its three sums added per id — and
    /// `selected_prims` reads each part once, so a list naming both parts of a
    /// two-part group sums them twice under the first and once under the second.
    fn group(parts: &[ObjectPart]) -> ObjectGroup {
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: parts.to_vec(),
        }
    }

    fn frame(groups: Vec<ObjectGroup>) -> Arc<TerrainFrame> {
        Arc::new(TerrainFrame::with_objects(None, Arc::new(groups), None).expect("frame opens"))
    }

    fn costs(frame: Arc<TerrainFrame>) -> ObjectCosts {
        ObjectCosts::new(Some(frame))
    }

    fn exchange(name: &str, method: &str, body: &str) -> CapExchange {
        exchange_bytes(name, method, body.as_bytes())
    }

    /// The same exchange over bytes and not over text. [`to_binary`] answers a
    /// `Vec<u8>` and the sniff's binary arm reads one, so a `&str` parameter
    /// here would put a UTF-8 round trip between the two that neither promises
    /// (Q919's third finding).
    fn exchange_bytes(name: &str, method: &str, body: &[u8]) -> CapExchange {
        CapExchange {
            name: name.to_owned(),
            path: format!("/CAPS/{name}"),
            method: method.to_owned(),
            query: String::new(),
            range: None,
            body: body.to_vec(),
            agent_id: Uuid::nil(),
            peer: None,
        }
    }

    async fn ask(costs: &ObjectCosts, name: &str, method: &str, body: &str) -> CapAnswer {
        costs.handle(exchange(name, method, body)).await
    }

    async fn ask_bytes(costs: &ObjectCosts, name: &str, method: &str, body: &[u8]) -> CapAnswer {
        costs.handle(exchange_bytes(name, method, body)).await
    }

    fn body(answer: &CapAnswer) -> String {
        String::from_utf8(answer.body.clone()).expect("utf-8 body")
    }

    /// An `object_ids` list naming one id, written the way a viewer writes one.
    fn list(key: &str, ids: &[Uuid]) -> String {
        let mut out = format!("<llsd><map><key>{key}</key><array>");
        for id in ids {
            out.push_str("<uuid>");
            out.push_str(&id.to_string());
            out.push_str("</uuid>");
        }
        out.push_str("</array></map></llsd>");
        out
    }

    fn id(byte: u8) -> Uuid {
        Uuid::from_bytes([byte; 16])
    }

    // The five stored fields, and the document they sit in.

    /// `GetObjectPhysicsData` over an empty list (1482-1483): `AddEmptyMap`
    /// writes `<map />`, and the loop never runs, so no stray close follows.
    #[tokio::test]
    async fn an_empty_id_list_answers_the_empty_map() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let answer = ask(&costs, PHYSICS_DATA_CAP, "POST", &list(OBJECT_IDS, &[])).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(body(&answer), "<llsd><map /></llsd>");
    }

    /// One id the scene holds a part for (1486-1505): `AddMap` opens, the
    /// `if (obj != null)` writes `<key>` + five `AddElem` + `AddEndMap`, and
    /// the stray at 1504 closes the map the opening left open, so the document
    /// balances. `PhysicsShapeType` is a `byte` and 0 writes `<integer />`
    /// (`osUTF8Const.XMLintegerEmpty`); the four floats write
    /// `Single.ToString(InvariantCulture)`, so 1000f is `1000` and 1f is `1`
    /// and not the widened double.
    #[tokio::test]
    async fn one_part_answers_a_balanced_document_with_the_five_fields() {
        let wanted = id(1);
        let costs = costs(frame(vec![held(wanted, 1)]));
        let answer = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            &list(OBJECT_IDS, &[wanted]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            format!(
                "<llsd><map><key>{wanted}</key><map>\
                 <key>PhysicsShapeType</key><integer />\
                 <key>Density</key><real>1000</real>\
                 <key>Friction</key><real>0.6</real>\
                 <key>Restitution</key><real>0.5</real>\
                 <key>GravityMultiplier</key><real>1</real>\
                 </map></map></llsd>"
            )
        );
    }

    /// Two ids the scene holds (TB99): the stray runs once per requested id, so
    /// the document carries three `<map>` openings — the outer one and the two
    /// entries — and four closes, the two entries' own plus one stray per
    /// requested id. The extra close lands after the outer map has already been
    /// shut by the first stray, so the second entry sits outside it. This is the
    /// pin's own answer and not a Ferroan one: `ParseLLSDXmlMap` leaves its loop
    /// at the first `</map>` it meets at map depth, so a viewer reads the first
    /// part and never the second, and the 200 carries no warning.
    #[tokio::test]
    async fn two_parts_carry_one_end_map_too_many() {
        let (first, second) = (id(1), id(2));
        let costs = costs(frame(vec![held(first, 1), held(second, 2)]));
        let answer = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            &list(OBJECT_IDS, &[first, second]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        let text = body(&answer);
        assert_eq!(
            text.matches("<map>").count(),
            3,
            "the outer map and the two entries: {text}"
        );
        assert_eq!(
            text.matches("</map>").count(),
            4,
            "two entry closes and one stray per requested id: {text}"
        );
        assert!(
            text.starts_with("<llsd><map>") && text.ends_with("</llsd>"),
            "{text}"
        );
        // The first part's entry is whole and in place, and the second's follows
        // the close that shut the outer map.
        assert!(
            text.contains(&format!(
                "<key>{first}</key><map><key>PhysicsShapeType</key>"
            )),
            "{text}"
        );
        assert!(
            text.contains(&format!("{second}</key><map><key>PhysicsShapeType</key>")),
            "{text}"
        );
        assert!(
            text.find(&first.to_string()).expect("first")
                < text.find(&second.to_string()).expect("second"),
            "the entries are not in the request's order: {text}"
        );
    }

    /// An id the scene holds no part for (1492's false branch): no entry is
    /// written, but the stray at 1504 still runs, so the document is
    /// `<llsd><map></map></llsd>` and not the empty map an empty list answers.
    /// The two differ by one byte and by what a reader makes of them.
    #[tokio::test]
    async fn an_id_the_scene_holds_no_part_for_still_closes_its_map() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let answer = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            &list(OBJECT_IDS, &[id(9)]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(body(&answer), "<llsd><map></map></llsd>");
    }

    /// A list of two, one of which resolves: one entry and two closes. The
    /// resolved part keeps the request's order and the unresolved one still
    /// spends a stray.
    #[tokio::test]
    async fn a_list_of_two_of_which_one_resolves_writes_one_entry_and_two_closes() {
        let (held_one, missing) = (id(1), id(9));
        let costs = costs(frame(vec![held(held_one, 1)]));
        let answer = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            &list(OBJECT_IDS, &[missing, held_one]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        let text = body(&answer);
        assert_eq!(text.matches("</map>").count(), 3, "{text}");
        assert!(
            text.starts_with(&format!("<llsd><map></map><key>{held_one}</key>")),
            "the unresolved id spent its stray before the resolved one: {text}"
        );
    }

    /// `GetObjectCost` over a list none of whose ids resolves (1558-1567): the
    /// nil-uuid block, whose four literals are `int`s and so write
    /// `<integer />` and not `<integer>0</integer>`, beside the one string.
    #[tokio::test]
    async fn an_object_cost_list_none_of_whose_ids_resolve_answers_the_nil_uuid_block() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let answer = ask(&costs, OBJECT_COST_CAP, "POST", &list(OBJECT_IDS, &[id(9)])).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            "<llsd><map><key>00000000-0000-0000-0000-000000000000</key><map>\
             <key>linked_set_resource_cost</key><integer />\
             <key>resource_cost</key><integer />\
             <key>physics_cost</key><integer />\
             <key>linked_set_physics_cost</key><integer />\
             <key>resource_limiting_type</key><string>legacy</string>\
             </map></map></llsd>"
        );
    }

    /// `GetObjectCost` over one held part (1547-1555). The part's shape is
    /// neither `none` nor a mesh, so `UsesComplexCost` is false and
    /// `GetResourcesCosts` answers its simple branch (2748-2754): the part
    /// count for both of the group's numbers and 1 for both of the part's, all
    /// four therefore `<real>1</real>`.
    #[tokio::test]
    async fn an_object_cost_list_of_a_simple_part_answers_the_simple_branch() {
        let wanted = id(1);
        let costs = costs(frame(vec![held(wanted, 1)]));
        let answer = ask(
            &costs,
            OBJECT_COST_CAP,
            "POST",
            &list(OBJECT_IDS, &[wanted]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            format!(
                "<llsd><map><key>{wanted}</key><map>\
                 <key>linked_set_resource_cost</key><real>1</real>\
                 <key>resource_cost</key><real>1</real>\
                 <key>physics_cost</key><real>1</real>\
                 <key>linked_set_physics_cost</key><real>1</real>\
                 <key>resource_limiting_type</key><string>legacy</string>\
                 </map></map></llsd>"
            )
        );
    }

    /// A `none` shape — `PhysShapeType.none`, 1 (`ExtraPhysicsData.cs` 33) —
    /// takes the complex branch and answers 0 for physics **ahead of** the actor
    /// read (1886-1887), so these are the bytes that do not depend on what the
    /// engine holds. `GetResourcesCosts`' complex branch (2720-2746) gives the
    /// part the largest of its three getters — `StreamingCost`'s 1, so at least 1
    /// whatever the other two are — and its own `PhysicsCost`, 0, as the group's
    /// physics sum; `ResourceCostSelected` sums the same three getters.
    #[tokio::test]
    async fn a_none_shape_part_costs_no_physics_whatever_the_engine_holds() {
        let wanted = id(3);
        let costs = costs(frame(vec![held_with(wanted, 3, 1)]));
        let answer = ask(
            &costs,
            OBJECT_COST_CAP,
            "POST",
            &list(OBJECT_IDS, &[wanted]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            format!(
                "<llsd><map><key>{wanted}</key><map>\
                 <key>linked_set_resource_cost</key><real>1</real>\
                 <key>resource_cost</key><real>1</real>\
                 <key>physics_cost</key><real>0</real>\
                 <key>linked_set_physics_cost</key><real>0</real>\
                 <key>resource_limiting_type</key><string>legacy</string>\
                 </map></map></llsd>"
            )
        );
        let selected = ask(
            &costs,
            RESOURCE_COST_SELECTED_CAP,
            "POST",
            &list(SELECTED_PRIMS, &[wanted]),
        )
        .await;
        assert_eq!(selected.status, StatusCode::OK);
        assert_eq!(
            body(&selected),
            "<llsd><map><key>selected</key><map>\
             <key>physics</key><real>0</real>\
             <key>streaming</key><real>1</real>\
             <key>simulation</key><real>0.5</real>\
             </map></map></llsd>"
        );
    }

    /// Two ids of **one** linkset under `GetObjectCost` (1541-1556): the group's
    /// two numbers are the same in both entries, because they depend on the
    /// group's parts and not on which of them the request named, and each entry
    /// carries its own part's two beside them. The request names the `none` part
    /// first, so the order is the request's and not the group's.
    ///
    /// This is the shape that witnesses the hoist in `build_costs`, which walks
    /// each root once: every recorded case names one id, so nothing else here
    /// reddens if a second part's numbers reach the first's entry or the reverse,
    /// and the two parts of a group are what the root key exists for. The `prim`
    /// part's 1 is the engine's own hull count taken as it is
    /// (`SceneObjectPart.cs` 1893-1895) inside the complex branch, and the `none`
    /// part's 0 is the zero at 1886-1887 that comes ahead of the actor read.
    #[tokio::test]
    async fn two_ids_of_one_linkset_carry_their_own_part_and_one_group_sum() {
        let (root, child) = (id(1), id(2));
        let costs = costs(frame(vec![group(&[
            part_of(root, 1, 0),
            part_of(child, 2, 1),
        ])]));
        let answer = ask(
            &costs,
            OBJECT_COST_CAP,
            "POST",
            &list(OBJECT_IDS, &[child, root]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            format!(
                "<llsd><map><key>{child}</key><map>\
                 <key>linked_set_resource_cost</key><real>2</real>\
                 <key>resource_cost</key><real>1</real>\
                 <key>physics_cost</key><real>0</real>\
                 <key>linked_set_physics_cost</key><real>1</real>\
                 <key>resource_limiting_type</key><string>legacy</string>\
                 </map><key>{root}</key><map>\
                 <key>linked_set_resource_cost</key><real>2</real>\
                 <key>resource_cost</key><real>1</real>\
                 <key>physics_cost</key><real>1</real>\
                 <key>linked_set_physics_cost</key><real>1</real>\
                 <key>resource_limiting_type</key><string>legacy</string>\
                 </map></map></llsd>"
            )
        );
    }

    /// `GetObjectCost` over an empty list answers the empty map and not the
    /// nil-uuid block: `haveone` is false for a list that never ran, and the
    /// `Count == 0` branch at 1527-1528 returns before it is reached.
    #[tokio::test]
    async fn an_empty_object_cost_list_answers_the_empty_map() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let answer = ask(&costs, OBJECT_COST_CAP, "POST", &list(OBJECT_IDS, &[])).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(body(&answer), "<llsd><map /></llsd>");
    }

    /// `ResourceCostSelected` over one held part through `selected_roots`
    /// (1870-1893): the group's `GetSelectedCosts` (2757-2774) sums the three
    /// getters over the group's parts. The placed box answers **1** for physics —
    /// its actor's one hull taken as it is, `SceneObjectPart.cs` 1893-1895 — the
    /// constant 1 for
    /// streaming and 0.5 for simulation, the part carrying no Physics flag.
    #[tokio::test]
    async fn resource_cost_selected_sums_the_three_getters() {
        let wanted = id(1);
        let costs = costs(frame(vec![held(wanted, 1)]));
        let answer = ask(
            &costs,
            RESOURCE_COST_SELECTED_CAP,
            "POST",
            &list(SELECTED_ROOTS, &[wanted]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            "<llsd><map><key>selected</key><map>\
             <key>physics</key><real>1</real>\
             <key>streaming</key><real>1</real>\
             <key>simulation</key><real>0.5</real>\
             </map></map></llsd>"
        );
    }

    /// A request naming neither list (1870 and 1894's two `ContainsKey`): the
    /// three sums stay at their initialisers and the document is written whole,
    /// because there is no empty-list branch here. An empty `selected_roots`
    /// answers the same bytes, and the two are not told apart by the answer.
    #[tokio::test]
    async fn resource_cost_selected_answers_the_zeroes_when_no_list_is_named() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let zeroes = "<llsd><map><key>selected</key><map><key>physics</key><real>0</real>\
             <key>streaming</key><real>0</real><key>simulation</key><real>0</real>\
             </map></map></llsd>";
        for request in [
            "<llsd><map /></llsd>",
            "<llsd><map><key>something_else</key><string>x</string></map></llsd>",
            list(SELECTED_ROOTS, &[]).as_str(),
        ] {
            let answer = ask(&costs, RESOURCE_COST_SELECTED_CAP, "POST", request).await;
            assert_eq!(answer.status, StatusCode::OK, "{request}");
            assert_eq!(body(&answer), zeroes, "{request}");
        }
    }

    /// `selected_prims` (1894-1913) reads the part and not its group, so a
    /// selection naming both parts of one linkset sums each part's three getters
    /// **once**: 2, 2 and 1 for two boxes. The same two ids under
    /// `selected_roots` price the group once per id and answer 4, 4 and 2, which
    /// is the difference the pin's own comment at 1874-1876 calls wrong. The
    /// comment at 1898-1900 says neither viewer uses this list.
    #[tokio::test]
    async fn selected_prims_prices_each_part_beside_its_own() {
        let (first, second) = (id(1), id(2));
        let costs = costs(frame(vec![group(&[
            part_of(first, 1, 0),
            part_of(second, 2, 0),
        ])]));
        let answer = ask(
            &costs,
            RESOURCE_COST_SELECTED_CAP,
            "POST",
            &list(SELECTED_PRIMS, &[first, second]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            "<llsd><map><key>selected</key><map>\
             <key>physics</key><real>2</real>\
             <key>streaming</key><real>2</real>\
             <key>simulation</key><real>1</real>\
             </map></map></llsd>"
        );
    }

    /// The two lists are an `else if` (1870 and 1894), so a request naming both
    /// is priced as the first and the second is never read. The two answer
    /// differently for a linkset of two boxes — the roots list walks the group
    /// once per id and sums it twice, 4, 4 and 2, while the prims list reads
    /// each part once, 2, 2 and 1 — so the expected bytes name which list ran.
    #[tokio::test]
    async fn a_request_naming_both_lists_is_priced_as_the_first() {
        let (first, second) = (id(1), id(2));
        let costs = costs(frame(vec![group(&[
            part_of(first, 1, 0),
            part_of(second, 2, 0),
        ])]));
        let both = format!(
            "<llsd><map><key>{SELECTED_ROOTS}</key><array><uuid>{first}</uuid>\
             <uuid>{second}</uuid></array>\
             <key>{SELECTED_PRIMS}</key><array><uuid>{first}</uuid>\
             <uuid>{second}</uuid></array></map></llsd>"
        );
        let answer = ask(&costs, RESOURCE_COST_SELECTED_CAP, "POST", &both).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            "<llsd><map><key>selected</key><map>\
             <key>physics</key><real>4</real>\
             <key>streaming</key><real>4</real>\
             <key>simulation</key><real>2</real>\
             </map></map></llsd>",
            "the prims list was read as well as, or instead of, the roots list"
        );
    }

    /// The same selection asked with one id **repeated**, over two linksets
    /// (`BunchOfCaps.cs` 1877-1892): the roots list prices the group once per
    /// requested id, so naming the two-part linkset twice sums it twice and the
    /// one-part linkset once — 5, 5 and 2.5, being (2, 2, 1) added twice and
    /// (1, 1, 0.5) once.
    ///
    /// This is the shape `selected_root_costs`'s per-root cache is written
    /// against, and it is the shape that cache must not change. The cache holds
    /// each root's three sums for the request and adds them once per requested
    /// id, so the repeat still counts; adding a root once per **distinct** root
    /// instead would answer 3, 3 and 1.5, the duplicate lost, and a cache that
    /// bled one root's sums into another would answer 4, 4, 2 with the second
    /// linkset's part never read. Both halves are in one request here on purpose:
    /// the repeat is what witnesses the duplicate is kept and the second linkset
    /// is what witnesses the key is the root's and not the last one walked.
    #[tokio::test]
    async fn a_repeated_id_under_selected_roots_sums_its_group_once_per_id() {
        let (first, second, alone) = (id(1), id(2), id(3));
        let costs = costs(frame(vec![
            group(&[part_of(first, 1, 0), part_of(second, 2, 0)]),
            group(&[part_of(alone, 3, 0)]),
        ]));
        let answer = ask(
            &costs,
            RESOURCE_COST_SELECTED_CAP,
            "POST",
            &list(SELECTED_ROOTS, &[first, first, alone]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            "<llsd><map><key>selected</key><map>\
             <key>physics</key><real>5</real>\
             <key>streaming</key><real>5</real>\
             <key>simulation</key><real>2.5</real>\
             </map></map></llsd>",
            "the repeat lost, or the two linksets' sums bled into each other"
        );
    }

    // The transport's rules, and the two handlers' part company.

    /// `SimpleOSDMapHandler.Handle` 91-95: a verb other than the handler's own
    /// is the 404 with the buffer untouched, so the body is empty. The three
    /// caps are built `"POST"` (192-199).
    #[tokio::test]
    async fn a_verb_other_than_post_is_a_404_with_no_body() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        for name in [
            PHYSICS_DATA_CAP,
            OBJECT_COST_CAP,
            RESOURCE_COST_SELECTED_CAP,
        ] {
            for method in ["GET", "POST ", "post", "PUT", "HEAD"] {
                let answer = ask(&costs, name, method, "").await;
                assert_eq!(answer.status, StatusCode::NOT_FOUND, "{name} {method}");
                assert!(answer.body.is_empty(), "{name} {method} carried a body");
            }
        }
    }

    /// 97-110: a body that will not deserialize, and one that deserializes to
    /// something the cast to `OSDMap` cannot take, are both the 400. Ferroan's
    /// reader answers those same two cases with an error and a non-map.
    #[tokio::test]
    async fn a_body_that_is_no_map_is_a_400() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        for request in [
            "",
            "not xml at all",
            "<llsd><array><integer>1</integer></array></llsd>",
            "<llsd><integer>1</integer></llsd>",
            "<llsd><string>x</string></llsd>",
        ] {
            let answer = ask(&costs, PHYSICS_DATA_CAP, "POST", request).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{request:?}");
            assert!(answer.body.is_empty(), "{request:?} carried a body");
        }
    }

    /// The part company. `GetObjectPhysicsData` and `GetObjectCost` each put
    /// their own `try` around the cast (1471-1478, 1516-1523) and answer the
    /// 400; `ResourceCostSelected` has none (1872, 1896), so the same cast
    /// throws out of the handler into `Handle`'s catch and answers the 500 at
    /// 120-130 with the buffer untouched. An absent key reaches the same cast,
    /// because `OSDMap`'s indexer answers `new OSD()` for one it does not hold.
    #[tokio::test]
    async fn the_two_caps_catch_the_cast_and_the_third_does_not() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let not_an_array = "<llsd><map><key>object_ids</key><string>x</string></map></llsd>";
        for name in [PHYSICS_DATA_CAP, OBJECT_COST_CAP] {
            let answer = ask(&costs, name, "POST", not_an_array).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{name}");
        }
        let answer = ask(
            &costs,
            RESOURCE_COST_SELECTED_CAP,
            "POST",
            "<llsd><map><key>selected_roots</key><string>x</string></map></llsd>",
        )
        .await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(answer.body.is_empty());
        // An absent key is the same throw in the first two and the same absence
        // of a branch in the third.
        for name in [PHYSICS_DATA_CAP, OBJECT_COST_CAP] {
            let answer = ask(&costs, name, "POST", "<llsd><map /></llsd>").await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{name}");
        }
    }

    /// `OSD.AsUUID` switches on the element's type and answers `UUID.Zero` for
    /// every type but string and UUID, and `UUID.TryParse` answers false on text
    /// that is not one, so a malformed element names no part and throws nothing.
    /// The nil id then resolves to no part, which for the physics cap is the
    /// stray-close document and not an error.
    #[tokio::test]
    async fn an_element_that_is_not_a_uuid_names_nothing_rather_than_throwing() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let answer = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            "<llsd><map><key>object_ids</key><array><string>not a uuid</string>\
             <integer>7</integer></array></map></llsd>",
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        // Two elements, both nil and both unresolved, so two strays and no
        // entry: the stray count follows the request and not the resolution.
        assert_eq!(body(&answer), "<llsd><map></map></map></llsd>");
        let answer = ask(
            &costs,
            RESOURCE_COST_SELECTED_CAP,
            "POST",
            "<llsd><map><key>selected_roots</key><array><string></string></array></map></llsd>",
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            body(&answer),
            "<llsd><map><key>selected</key><map>\
             <key>physics</key><real>0</real><key>streaming</key><real>0</real>\
             <key>simulation</key><real>0</real></map></map></llsd>"
        );
    }

    /// The 16 bytes the review's fourth finding supplied: an id the scene holds,
    /// whose dashed form ends `0003`.
    fn id_ending_0003() -> Uuid {
        let mut bytes = [0u8; 16];
        bytes[15] = 0x03;
        Uuid::from_bytes(bytes)
    }

    /// Q919's fourth finding, answered the way the pin answers it. A binary
    /// element carrying the 16 bytes of an id the scene **does** hold is the nil
    /// id at all three handlers and not that id: `OSD.AsUUID` switches on the
    /// element's type, and binary is neither of the two types it reads, so the
    /// request names nothing and each handler gives its nil-id answer — the
    /// stray-close document, the nil-UUID block, and three zeroes. The pin's
    /// answer is the review's measurement at Pin10 over these same three
    /// handlers (`BunchOfCaps.cs` 1489, 1535 and 1903); the element's spelling
    /// is the LLSD XML binary form [`ferroan_llsd`]'s reader takes, and the
    /// conversion is [`crate::experience_caps::osd_as_uuid`], measured in the
    /// experience capture's `coercions` rather than written here.
    ///
    /// [`Llsd::as_uuid`] answered the part's own fields and costs for this
    /// element, which is the divergence the finding measured: its binary arm is
    /// the old crate's rule, and its own doc carried the difference.
    #[tokio::test]
    async fn a_binary_id_element_is_the_nil_id_and_names_no_part() {
        use base64::Engine as _;
        let wanted = id_ending_0003();
        let costs = costs(frame(vec![held(wanted, 1)]));
        let element = base64::engine::general_purpose::STANDARD.encode(wanted.as_bytes());
        let binary = |key: &str| {
            format!(
                "<llsd><map><key>{key}</key><array><binary>{element}</binary></array></map></llsd>"
            )
        };

        // The control: the same id written as a `<uuid>` element resolves, so
        // the three answers below are the nil id's and not a part the scene
        // never held.
        let control = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            &list(OBJECT_IDS, &[wanted]),
        )
        .await;
        assert_eq!(control.status, StatusCode::OK);
        assert!(
            body(&control).contains(&wanted.to_string()),
            "the uuid control did not resolve: {}",
            body(&control)
        );

        // One requested id, unresolved: the stray at 1504 still closes, so the
        // document is the one an id the scene holds no part for gives.
        let physics = ask(&costs, PHYSICS_DATA_CAP, "POST", &binary(OBJECT_IDS)).await;
        assert_eq!(physics.status, StatusCode::OK);
        assert_eq!(body(&physics), "<llsd><map></map></llsd>");

        let cost = ask(&costs, OBJECT_COST_CAP, "POST", &binary(OBJECT_IDS)).await;
        assert_eq!(cost.status, StatusCode::OK);
        assert_eq!(
            body(&cost),
            "<llsd><map><key>00000000-0000-0000-0000-000000000000</key><map>\
             <key>linked_set_resource_cost</key><integer />\
             <key>resource_cost</key><integer />\
             <key>physics_cost</key><integer />\
             <key>linked_set_physics_cost</key><integer />\
             <key>resource_limiting_type</key><string>legacy</string>\
             </map></map></llsd>"
        );

        let selected = ask(
            &costs,
            RESOURCE_COST_SELECTED_CAP,
            "POST",
            &binary(SELECTED_ROOTS),
        )
        .await;
        assert_eq!(selected.status, StatusCode::OK);
        assert_eq!(
            body(&selected),
            "<llsd><map><key>selected</key><map>\
             <key>physics</key><real>0</real><key>streaming</key><real>0</real>\
             <key>simulation</key><real>0</real></map></map></llsd>"
        );
    }

    /// A name the registry did not grant is the registry's to refuse, and this
    /// handler must not take it: `CapAnswer::miss` is the unanswered answer the
    /// chain falls through with.
    #[tokio::test]
    async fn another_name_is_not_this_handler() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        for name in [
            "MeshUploadFlag",
            "GetObjectCosts",
            "ObjectCost",
            "",
            "GetObjectPhysicsData2",
        ] {
            assert!(
                !ask(&costs, name, "POST", "<llsd><map /></llsd>")
                    .await
                    .handled,
                "{name:?} was taken"
            );
        }
    }

    /// A region whose frame has not come up answers the 500 the handler's throw
    /// path gives (the module note): the pin's `m_Scene` is set by its
    /// constructor and is never null, so it has no state for this one.
    #[tokio::test]
    async fn a_region_with_no_frame_answers_the_500() {
        let costs = ObjectCosts::new(None);
        for name in [
            PHYSICS_DATA_CAP,
            OBJECT_COST_CAP,
            RESOURCE_COST_SELECTED_CAP,
        ] {
            let answer = ask(&costs, name, "POST", "<llsd><map /></llsd>").await;
            assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR, "{name}");
            assert!(answer.body.is_empty(), "{name}");
        }
    }

    /// `region.build-cost-ids`: the pin caps nothing and walks the whole list,
    /// so a request past the bound is Ferroan's refusal. It reports the id with
    /// the observed count under the cap's own name as the route and answers the
    /// 400 the cast would have given, so the viewer sees no difference.
    #[tokio::test]
    async fn a_list_past_the_bound_is_refused_and_reported() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let ids = vec![id(7); MAX_IDS + 1];
        // The three keys the bound guards, each with the same over-long list:
        // `object_ids` under the first two and `selected_roots` under the third,
        // which is the key its `else if` reaches first.
        for (name, key) in [
            (PHYSICS_DATA_CAP, OBJECT_IDS),
            (OBJECT_COST_CAP, OBJECT_IDS),
            (RESOURCE_COST_SELECTED_CAP, SELECTED_ROOTS),
        ] {
            let request = list(key, &ids);
            let before = refused(&ferroan_diag::metrics(), BUILD_COST_IDS);
            let answer = ask(&costs, name, "POST", &request).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{name}");
            assert!(answer.body.is_empty(), "{name}");
            assert_eq!(
                refused(&ferroan_diag::metrics(), BUILD_COST_IDS),
                before + 1,
                "{name} crossed the bound without reporting it once"
            );
        }
    }

    /// One id short of the bound is admitted, so the bound is a bound on the
    /// count and not an off-by-one under it. Every id names nothing, so the
    /// document is the stray close once per requested id and the count is
    /// exactly the list's length — the same number the bound compares against.
    #[tokio::test]
    async fn a_list_one_id_inside_the_bound_is_admitted() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        let answer = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            &list(OBJECT_IDS, &vec![id(7); MAX_IDS]),
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(body(&answer).matches("</map>").count(), MAX_IDS);
    }

    /// The zero a float writes is the encoder's own (`e == 0f` at 523-536), and
    /// it catches `-0f`, which `format_single` would write `-0`. A part whose
    /// stored density is zero therefore answers `<real>0</real>`.
    #[tokio::test]
    async fn a_zero_float_writes_the_encoders_own_zero_and_not_a_sign() {
        let mut group = held(id(1), 1);
        group.parts[0].density = 0.0;
        group.parts[0].friction = -0.0;
        let costs = costs(frame(vec![group]));
        let answer = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            &list(OBJECT_IDS, &[id(1)]),
        )
        .await;
        let text = body(&answer);
        assert!(text.contains("<key>Density</key><real>0</real>"), "{text}");
        assert!(text.contains("<key>Friction</key><real>0</real>"), "{text}");
        assert!(
            !text.contains("<real>-0<"),
            "a signed zero reached the reply: {text}"
        );
    }

    /// A float that is not zero writes `Single.ToString(InvariantCulture)`, the
    /// shortest form that reads back: 0.1f is `0.1` and not the widened double
    /// `0.10000000149011612`, which is what a `double` renderer gives for the
    /// same stored value. The widened spelling is the witness here — it is what
    /// [`ferroan_llsd`]'s own writers would produce, so a reply that carried it
    /// would round-trip through Ferroan and still not be the pin's bytes.
    #[tokio::test]
    async fn a_float_writes_the_shortest_form_that_reads_back() {
        let mut group = held(id(1), 1);
        group.parts[0].density = 0.1;
        let costs = costs(frame(vec![group]));
        let answer = ask(
            &costs,
            PHYSICS_DATA_CAP,
            "POST",
            &list(OBJECT_IDS, &[id(1)]),
        )
        .await;
        let text = body(&answer);
        assert!(
            text.contains("<key>Density</key><real>0.1</real>"),
            "{text}"
        );
        assert!(
            !text.contains("0.10000000149011612"),
            "the float was widened to a double before it was written: {text}"
        );
    }

    /// The content type every answer carries, because none of the three sets
    /// one and the layer writes its default (`OSHttpServer/HttpResponse.cs` 10).
    #[tokio::test]
    async fn every_answer_carries_the_layers_default_content_type() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        for name in [
            PHYSICS_DATA_CAP,
            OBJECT_COST_CAP,
            RESOURCE_COST_SELECTED_CAP,
        ] {
            let answer = ask(&costs, name, "POST", "<llsd><map /></llsd>").await;
            assert_eq!(answer.content_type, CONTENT_TYPE, "{name}");
            assert!(answer.handled, "{name}");
        }
    }

    // The four encodings a request body may arrive in (Q919's third finding).

    /// The request the review posted to each of the three handlers: an empty
    /// `object_ids` list. Two of the three take their `Count == 0` branch to
    /// `<llsd><map /></llsd>` and the third reads no `object_ids` at all and
    /// answers its three zeros.
    fn empty_ids() -> Llsd {
        let mut request = Llsd::new_map();
        request.insert(OBJECT_IDS, Llsd::new_array());
        request
    }

    /// One request in the four encodings the sniff at `SimpleOSDMapHandler.cs`
    /// 99 reads: LLSD XML, headered notation, headered binary and LLSD JSON.
    ///
    /// The binary arm is spliced and not written by [`to_binary_framed`], whose
    /// header is the **unspaced** `<?llsd/binary?>` the pin's own serializer
    /// emits. That spelling names no arm of the sniff, falls through to LitJson
    /// and throws, which is the 400 the review measured on both sides; the
    /// spaced `<? llsd/binary ?>` is the one the sniff tests for, and
    /// `fixtures/region-write/cases/sniff.txt` records the pin answering
    /// `parsed=Map` to it.
    ///
    /// `json` is the request spelled as LLSD JSON by the caller, because the
    /// fourth arm reads what a viewer sends and this crate writes no JSON.
    fn encodings(request: &Llsd, json: &str) -> [Vec<u8>; 4] {
        let mut binary = b"<? llsd/binary ?>\n".to_vec();
        binary.extend_from_slice(&to_binary(request));
        [
            to_xml_string(request).into_bytes(),
            to_notation_full(request).into_bytes(),
            binary,
            json.as_bytes().to_vec(),
        ]
    }

    /// An id list written as LLSD JSON, the way a viewer writes one when it
    /// sends the fourth arm: the dashed uuid in quotes and its comma, 39 bytes
    /// an id, which is the figure both byte-bound rows are measured against.
    fn json_list(key: &str, ids: &[Uuid]) -> String {
        let mut out = format!("{{\"{key}\":[");
        for (index, id) in ids.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&format!("\"{id}\""));
        }
        out.push_str("]}");
        out
    }

    /// Q919's third finding, measured: one request to all three handlers in all
    /// four encodings, and one answer per handler however it arrives. The review
    /// posted an empty id list to each handler in JSON, headered notation and
    /// binary LLSD with the spaced header, found Pin10 answering 200 in all nine
    /// cases and this listener answering 400 in all nine, because
    /// `object_costs.rs` read XML alone while `SimpleOSDMapHandler.cs` 99
    /// dispatches on the body's format. XML is the control the review also
    /// posted and both sides answered 200 on.
    #[tokio::test]
    async fn the_same_request_answers_alike_in_all_four_encodings() {
        let request = empty_ids();
        let costs = costs(frame(vec![held(id(1), 1)]));
        for name in [
            PHYSICS_DATA_CAP,
            OBJECT_COST_CAP,
            RESOURCE_COST_SELECTED_CAP,
        ] {
            let mut answers = Vec::new();
            for encoded in encodings(&request, r#"{"object_ids":[]}"#) {
                let answer = ask_bytes(&costs, name, "POST", &encoded).await;
                assert_eq!(
                    answer.status,
                    StatusCode::OK,
                    "{name}: {}",
                    String::from_utf8_lossy(&encoded)
                );
                answers.push(body(&answer));
            }
            assert_eq!(answers, vec![answers[0].clone(); 4], "{name}");
        }
    }

    /// The four encodings over a request that names a part the scene holds, so
    /// the arms are proved to reach the handler and not merely to parse: all
    /// four answer the same 200 and the same bytes, and those bytes name the
    /// part, which is the evidence the id survived the conversion out of the
    /// JSON arm's `Osd` and into the `Llsd` the three handlers read.
    #[tokio::test]
    async fn a_request_naming_a_held_part_answers_alike_in_all_four_encodings() {
        let wanted = id(1);
        let mut ids = Llsd::new_array();
        ids.push(wanted);
        let mut request = Llsd::new_map();
        request.insert(OBJECT_IDS, ids);
        let costs = costs(frame(vec![held(wanted, 1)]));
        let json = format!(r#"{{"object_ids":["{wanted}"]}}"#);
        let mut answers = Vec::new();
        for encoded in encodings(&request, &json) {
            let answer = ask_bytes(&costs, PHYSICS_DATA_CAP, "POST", &encoded).await;
            assert_eq!(answer.status, StatusCode::OK);
            answers.push(body(&answer));
        }
        assert_eq!(answers, vec![answers[0].clone(); 4]);
        assert!(
            answers[0].contains(&wanted.to_string()),
            "the id did not reach the scene: {}",
            answers[0]
        );
    }

    /// The unspaced `<?llsd/binary?>` the pin's own serializer writes names no
    /// arm of the sniff, falls through to LitJson and throws there, so it is the
    /// 400 on both sides — the one row of the four the review measured agreeing
    /// before the fix. [`to_binary_framed`] is that spelling, so the test uses
    /// it rather than a literal of its own.
    #[tokio::test]
    async fn the_unspaced_binary_header_is_the_400_on_both_sides() {
        let framed = to_binary_framed(&empty_ids());
        assert!(framed.starts_with(b"<?llsd/binary?>"));
        assert!(!sniffs_framed(&framed));
        let costs = costs(frame(vec![held(id(1), 1)]));
        for name in [
            PHYSICS_DATA_CAP,
            OBJECT_COST_CAP,
            RESOURCE_COST_SELECTED_CAP,
        ] {
            let answer = ask_bytes(&costs, name, "POST", &framed).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{name}");
            assert!(answer.body.is_empty(), "{name}");
        }
    }

    /// The cast at `SimpleOSDMapHandler.cs` 96-105 and the null test at 106-110,
    /// reached from the JSON arm: a body that deserializes to something the cast
    /// to `OSDMap` cannot take is the 400, and an array, a number, a string and
    /// a null are four of them.
    #[tokio::test]
    async fn a_json_body_that_is_not_a_map_is_the_400() {
        let costs = costs(frame(vec![held(id(1), 1)]));
        for body in ["[]", "1", "\"text\"", "null", "{}[){"] {
            let answer = ask(&costs, PHYSICS_DATA_CAP, "POST", body).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
            assert!(answer.body.is_empty(), "{body}");
        }
    }

    /// The JSON arm's two bounds, each reported under its own id and each
    /// answering the 400 the pin's `catch` at 101-105 answers for a body
    /// `Deserialize` will not read. Both nesting bodies are unterminated and
    /// both answer the 400, so the witness is the readout and not the status:
    /// 128 brackets cross no bound and report nothing, 129 cross it and report
    /// one, and that pair is what puts the cap at this call site and not at a
    /// smaller number.
    #[tokio::test]
    async fn the_json_bounds_refuse_and_report() {
        let costs = costs(frame(vec![held(id(1), 1)]));

        let wide = vec![b'x'; MAX_RPC_BODY_BYTES + 1];
        let before = refused(&ferroan_diag::metrics(), CAP_JSON_BYTES);
        let answer = ask_bytes(&costs, PHYSICS_DATA_CAP, "POST", &wide).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(answer.body.is_empty());
        assert_eq!(
            refused(&ferroan_diag::metrics(), CAP_JSON_BYTES),
            before + 1,
            "a body past the byte bound refused without reporting it"
        );

        let deep = vec![b'['; MAX_RPC_DEPTH];
        let before = refused(&ferroan_diag::metrics(), CAP_JSON_DEPTH);
        let answer = ask_bytes(&costs, PHYSICS_DATA_CAP, "POST", &deep).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert_eq!(
            refused(&ferroan_diag::metrics(), CAP_JSON_DEPTH),
            before,
            "a body at the nesting cap reported a bound it did not cross"
        );

        let over = vec![b'['; MAX_RPC_DEPTH + 1];
        let before = refused(&ferroan_diag::metrics(), CAP_JSON_DEPTH);
        let answer = ask_bytes(&costs, PHYSICS_DATA_CAP, "POST", &over).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert_eq!(
            refused(&ferroan_diag::metrics(), CAP_JSON_DEPTH),
            before + 1,
            "a body past the nesting bound refused without reporting it"
        );
    }

    /// The arithmetic both byte-bound rows are measured against, computed rather
    /// than quoted: 16 384 ids — the widest request `region.build-cost-ids`
    /// admits — are 624 KiB in JSON against `region.cap-json-bytes`' 1 MiB, and
    /// the XML form the recording measures is the wider of the two.
    #[test]
    fn the_widest_request_the_count_bound_admits_is_inside_the_byte_bound() {
        let ids = vec![id(7); MAX_IDS];
        let json = json_list(OBJECT_IDS, &ids);
        let xml = list(OBJECT_IDS, &ids);
        assert!(
            json.len() <= MAX_RPC_BODY_BYTES,
            "{} bytes of JSON past the 1 MiB bound",
            json.len()
        );
        assert!(
            xml.len() > json.len(),
            "the XML form was not the wider of the two: {} against {}",
            xml.len(),
            json.len()
        );
    }

    /// How many times a limit id has refused in this process, read out of
    /// `ferroan_diag::metrics()` — the shape the give drive's counter helper
    /// (`crates/ferroan-region/src/give_drive.rs`) already reads. The counter
    /// is the witness and not the line, because the rate limit suppresses a
    /// duplicate readout while always incrementing the count.
    fn refused(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }
}
