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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateRequestHandler.cs
//     (`ProcessRequest` 57–142, the five method bodies 144–280, `BoolResult`
//     292–312)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateModule.cs
//     (`Initialise` 67–96, `SetLocalCovenant` 190–204, `OnEstateMessage`
//     216–237, `OnEstateTeleportOneUserHomeRequest` 239–279 and
//     `OnEstateTeleportAllUsersHomeRequest` 281–312)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateConnector.cs
//     (the five forms 59–134, the post target 203–205)
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//     (`SendNotificationToUsersInRegion` 189–195)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (`ReloadEstateData`
//     6319–6332)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The estate handler: `POST /estate` (Q663, P5.17b).
//!
//! `EstateModule.Initialise` (`EstateModule.cs` 67–96 at Pin10
//! `7dbaf74dd6`) registers `EstateSimpleRequestHandler` at `/estate`
//! (`EstateRequestHandler.cs` 51) on the region's default HTTP server when the
//! module is on — which the absent `[Estates]` section leaves it (83–86), the
//! shipped `RegionServerDefaults.ini` carrying no such section — and the
//! handler answers the five forms the estate's other regions post to it
//! (`EstateConnector.cs` 59–134): `update_covenant`, `update_estate`,
//! `estate_message`, `teleport_home_one_user` and `teleport_home_all_users`
//! (113–125). This module is the transport and the decision: it bounds and
//! reads the body, parses it with the port of the pin's
//! `ServerUtils.ParseQueryString` (`ferroan_http`), checks the token, dispatches
//! the method, parses the method's fields with the pin's own parse semantics,
//! compares the request's estate id against the live model the way each of the
//! five compares it, answers the pin's `<RESULT>` document, and runs the
//! action through the frame, the teleport hub and the estate store.
//!
//! The decision is the pure half — [`parse_call`] then [`decide`] — and the
//! transport is the half that touches the scene. The fixtures under
//! `fixtures/estate-handler` record the pin's own answers for the inputs both
//! halves run over the empty scene list (the parse, the field verdicts and
//! the reply bytes), written by the http oracle's estate cases and compared
//! by `tests/estate_handler_fixtures.rs`; the estate id comparisons the empty
//! list makes unobservable — both rules answer True over loops that run zero
//! times — are carried by the unit tests below, and
//! [docs/found/Q663.md](../../../docs/found/Q663.md) records the gap.
//!
//! # What the pin does, and what Ferroan does instead
//!
//! - **The token.** The pin's default is the published literal at
//!   `EstateModule.cs` 51; Ferroan does not ship it (section 5 question 16 of
//!   the phase plan, decided by the maintainer on 10 December 2026), so a
//!   region with no `[Estates] Token` refuses every request — the handler's
//!   own token-failure answer, 200 and `<RESULT>False</RESULT>`, not an error
//!   status. A C# neighbour in a shared estate must set `[Estates] Token` to
//!   match. That sentence is TB235's, and [docs/found/Q663.md](../../../docs/found/Q663.md)
//!   records it.
//! - **The port.** `[Estates] Port` (79) names a second listener at the pin
//!   (`MainServer.GetHttpServer(port)`, 94); Ferroan serves `/estate` on the
//!   region's HTTP port whatever the key says — the port the grid's
//!   `ServerURI` resolves to and the connector posts to
//!   (`EstateConnector.cs` 203–205) — and the key is read, validated and
//!   logged but not bound. The divergence is recorded in the found doc.
//! - **The body bound.** The pin reads the stream whole (73–74) with no cap;
//!   Ferroan refuses a longer body under `estate.body-bytes` with a 413, the
//!   shape the sibling form surface answers, and a stream that fails for
//!   another reason answers the pin's catch: 200 and False (136–141), because
//!   the 200 was set at 66 before the read.
//! - **The scene list.** `m_Scenes` is the pin's per-process scene list; one
//!   Ferroan process is one region (the note at `crates/ferroan-region/src/currency.rs`
//!   401–403), so every loop here has one scene, and the fan-out closing
//!   "`OnEstateMessage` notifying every scene of that estate in this process"
//!   degenerates to the one scene's alert — recorded rather than pretended in
//!   the found doc.
//! - **The teleports.** The two home methods end at `SendTeleportStart(16)`
//!   plus `TeleportClientHome` (162–163, 196–197), which is the Q482c door:
//!   the pre-start rides the agent's seat as [`ferroan_client::ServerTeleportCommand::PreStart`]
//!   and the home rides `ServerTeleport::Home`, whose child and in-transit
//!   legs the circuit answers. The pin's `IsDeleted` leg is Ferroan's map
//!   membership (Q615), and the presence gate is the frame's
//!   [`TerrainFrame::estate_home_targets`].

use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::AtomicU32;

use axum::Router;
use axum::extract::Request;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::any;
use uuid::Uuid;

use ferroan_client::ServerTeleportHub;
use ferroan_client::VIA_LOCATION;
use ferroan_diag::Kind;
use ferroan_diag::{self, ESTATE_BODY_BYTES as ESTATE_BODY_BYTES_ID};
use ferroan_http::Field;
use ferroan_http::FieldMap;
use ferroan_http::parse_query_string_limited;
use ferroan_http::read_body;
use ferroan_scene::ObjectStoreKind;
use ferroan_scene::ServerTeleport;
use ferroan_scene::TerrainFrame;
use ferroan_scene::omv_uuid_parsed;
use ferroan_scene::open_stored_estate_on;
use ferroan_scene::region_info::EstateInfo;
use ferroan_services::parse_i32;

use crate::config::RegionConfig;
use crate::estate_connector::EstateConnector;
use crate::simulation::SimulationState;

/// The module name the `[Estates] EstateCommunicationsHandler` key is
/// compared against (`EstateModule.cs` 74, `Name` 143–146).
pub const ESTATE_MODULE_NAME: &str = "EstateModule";

/// The route the pin registers (`EstateRequestHandler.cs` 51,
/// `base("/estate")`).
pub const ESTATE_PATH: &str = "/estate";

/// The inbound body bound, the sibling form surface's cap
/// (`xmlrpc.body-bytes`, 16,384 bytes). Reported under `estate.body-bytes`;
/// its row is [docs/limits/estate.body-bytes.md](../../../docs/limits/estate.body-bytes.md).
pub const ESTATE_BODY_BYTES: usize = 16 * 1024;

/// The parse's field cap for this surface. `ServerUtils.ParseQueryString`
/// bounds nothing; the port's default 4,096 (`http.fields`) would not sit
/// above the largest field count the body bound admits — 90 one-character
/// names with 4,007 two-character ones carry 4,097 distinct fields in 12,201
/// bytes as =-less terms, inside 16,384 — and a field-count refusal the pin cannot produce
/// would answer where the pin parses. The cap sits above every field count a
/// bounded body can hold: the parser counts distinct stored keys, a repeated
/// name raises nothing, and a term with no `=` stores the empty value rather
/// than dropping, so even granting a hundred one-character names at two
/// bytes with every rest two-character at three, 16,384 bytes admit fewer
/// than 5,500 distinct fields — and decoding cannot raise the count, the
/// separators being ASCII and invalid bytes collapsing into the one
/// replacement character. Neither parser cap can fire on a body the transport
/// admits: the field cap by that arithmetic, and the byte cap because it is
/// charged on the decoded text at [`ESTATE_PARSED_BYTES`]. The
/// `estate.body-bytes` row carries the arithmetic and the test below runs it.
const PARSE_FIELD_CAP: usize = 8192;

/// The parser's byte bound on this surface, charged on the decoded text:
/// three times the wire bound. The transport bounds the wire at
/// [`ESTATE_BODY_BYTES`], and `String::from_utf8_lossy` replaces each invalid
/// byte with one three-byte U+FFFD while every valid byte passes through, so
/// no body the transport admits decodes past this bound. The pin caps no parse
/// (`EstateRequestHandler.cs` 73–74, 79 at Pin10 `7dbaf74dd6`): a wire body of
/// bad bytes that decodes past the wire bound parses here as the pin's uncapped
/// parse parses it, answering True where charging the parser the wire bound
/// would answer False. The bound reports under `http.query-bytes` if anything
/// ever reached it, and holds no row of its own, as the `estate.body-bytes`
/// row states for the field cap.
const ESTATE_PARSED_BYTES: usize = 3 * ESTATE_BODY_BYTES;

/// `BoolResult(true)` through `Util.DocToBytes` (`EstateRequestHandler.cs`
/// 292–312, `Util.cs` 791–800): the indented document, the declaration the
/// empty-name `XmlDeclaration` node serializes to, and title-case `True`. The
/// same bytes the Robust handler's document measures in
/// `crates/ferroan-services/src/offlineim/http.rs`; the estate oracle's
/// `reply-bytes` cases re-measure them through the pin's own serializer at
/// this pin.
pub const SUCCESS_XML: &[u8] =
    b"<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>True</RESULT>\n</ServerResponse>";

/// `BoolResult(false)`, the same serializer: every refusal the pin answers —
/// a missing or mismatched `TOKEN`, an unknown method, a missing or
/// unparsable field, and the catch at 136–141 — is this document under the
/// 200 the status was set to at 66.
pub const FAILURE_XML: &[u8] =
    b"<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>False</RESULT>\n</ServerResponse>";

/// What `List<string>.ToString()` answers — the value a `NAME[]` term's field
/// carries into the handler's `.ToString()` reads (90, 104, 152, 183, 186,
/// 220, 223, 226–227, 254, 257, 271). No uuid or integer parses out of it and
/// no method name matches it, so a list-valued `METHOD`, `TOKEN` or field is a
/// refusal — unless the operator configured the token to this exact string,
/// which the pin's ordinal comparison then accepts too. The oracle records the
/// pin's spelling.
const LIST_TO_STRING: &str = "System.Collections.Generic.List`1[System.String]";

/// One parsed request, the pin's `ProcessRequest` up to the dispatch
/// (57–128).
#[derive(Clone, Debug, PartialEq)]
pub enum EstateCall {
    /// The pin answers `FailureResult()`: `METHOD` or `TOKEN` missing
    /// (84–88), the token unequal (90–93), the method unknown (111–128 falling
    /// to 141), or a field the method requires missing or unparsable.
    Refused,
    /// A method parsed, with the fields its body reads.
    Parsed(EstateFields),
}

/// The fields one method body parses, each with the pin's own parse
/// semantics: `UUID.TryParse` is [`omv_uuid_parsed`] and `Int32.TryParse` is
/// [`ferroan_services::parse_i32`], both measured at the pin.
#[derive(Clone, Debug, PartialEq)]
pub enum EstateFields {
    /// `UpdateCovenant` (246–263): `CovenantID` and `EstateID`, both required.
    UpdateCovenant { covenant_id: Uuid, estate_id: i32 },
    /// `UpdateEstate` (265–280): `EstateID`.
    UpdateEstate { estate_id: i32 },
    /// `EstateMessage` (205–244): `FromID`, `FromName`, `Message` and
    /// `EstateID`, all four required; the two text fields are read as written.
    EstateMessage {
        from_id: Uuid,
        from_name: String,
        message: String,
        estate_id: i32,
    },
    /// `TeleportHomeOneUser` (172–203): `PreyID` and `EstateID`.
    TeleportHomeOneUser { prey: Uuid, estate_id: i32 },
    /// `TeleportHomeAllUsers` (144–170): `EstateID`.
    TeleportHomeAllUsers { estate_id: i32 },
}

impl EstateFields {
    /// The request's `EstateID`, for the comparisons below.
    pub fn estate_id(&self) -> i32 {
        match self {
            Self::UpdateCovenant { estate_id, .. }
            | Self::UpdateEstate { estate_id }
            | Self::EstateMessage { estate_id, .. }
            | Self::TeleportHomeOneUser { estate_id, .. }
            | Self::TeleportHomeAllUsers { estate_id } => *estate_id,
        }
    }
}

/// What a parsed method runs against the scene. `NoMatch` is the pin's loop
/// finding no scene whose estate equals the request's — the method still
/// answers `SuccessResult()` (169, 202, 243, 262, 279).
#[derive(Clone, Debug, PartialEq)]
pub enum EstateAction {
    /// `SetLocalCovenant((uint)EstateID, CovenantID)` (260): the cast value
    /// and the covenant. The write the pin's module runs (EstateModule.cs
    /// 196-201, memory-only) is the frame request's own filter, and the
    /// handler compares nothing, so no decision-side flag exists.
    SetLocalCovenant { estate_id: u32, covenant: Uuid },
    /// `s.ReloadEstateData()` (277) for the matched scene.
    ReloadEstate,
    /// `dm.SendNotificationToUsersInRegion(FromID, FromName, Message)` (237)
    /// for the matched scene; the two from-fields never cross the alert
    /// (`DialogModule.cs` 189–195), so the text is the action.
    Alert { message: String },
    /// The prey's home teleport: `SendTeleportStart(16)` plus
    /// `TeleportClientHome(PreyID, ...)` (196–197), behind the presence gate
    /// (193–194) the frame answers.
    TeleportHomeOne { prey: Uuid },
    /// Every root's home teleport: the `ForEachScenePresence` walk behind the
    /// same two calls per presence (159–165).
    TeleportHomeAll,
    /// The loop matched no scene.
    NoMatch,
}

/// The decision: [`EstateCall::Refused`] answers False, [`EstateOutcome::Ran`]
/// answers True after the action.
#[derive(Clone, Debug, PartialEq)]
pub enum EstateOutcome {
    /// The pin's `FailureResult()`.
    Refused,
    /// A method ran; the action is what the region executes.
    Ran(EstateAction),
}

/// The reply bytes an outcome answers, under the 200 the pin sets at 66.
pub fn response_bytes(outcome: &EstateOutcome) -> &'static [u8] {
    match outcome {
        EstateOutcome::Refused => FAILURE_XML,
        EstateOutcome::Ran(_) => SUCCESS_XML,
    }
}

/// Phase one of `ProcessRequest`: the body in, the call out. The pin trims
/// (76), parses with `ServerUtils.ParseQueryString` (79 — the port is
/// [`parse_query_string_limited`], fixture-proven against the pin's own in
/// `fixtures/http`), requires `METHOD` and `TOKEN` (84–88), compares the token
/// ordinally (90–93), reads the method (104) and dispatches the five names
/// (111–128); each method's body then requires its fields and parses them in
/// the source's order. The `while (true)` at 82 with its four `break`s is a
/// straight-line check — no loop body can run twice — and is ported as the
/// straight line it is equivalent to.
pub fn parse_call(body: &str, token: Option<&str>) -> EstateCall {
    let parsed = match parse_query_string_limited(body.trim(), ESTATE_PARSED_BYTES, PARSE_FIELD_CAP)
    {
        Ok(parsed) => parsed,
        // Unreachable: the transport bounds the wire at ESTATE_BODY_BYTES
        // and lossy decoding stretches it at most threefold, so the parser
        // is charged ESTATE_PARSED_BYTES on the decoded text; PARSE_FIELD_CAP
        // sits above the largest field count the wire bound admits, and the
        // term count is decode-invariant because the separators are ASCII.
        // A parse the pin cannot fail is answered as the pin answers an
        // unparsable request: False.
        Err(_) => return EstateCall::Refused,
    };
    if !parsed.contains_key("METHOD") || !parsed.contains_key("TOKEN") {
        return EstateCall::Refused;
    }
    let req_token = to_display(&parsed["TOKEN"]);
    // No configured token refuses every request, the empty `TOKEN=` field
    // included: the pin's fallback is the published literal (51), which
    // Ferroan does not ship (section 5 question 16), so `None` is not the
    // empty string the pin's operator-configured `Token=` would give. The
    // comparison itself is the pin's ordinal string equality (90–93).
    let Some(configured) = token else {
        return EstateCall::Refused;
    };
    if configured != req_token {
        return EstateCall::Refused;
    }
    let method = to_display(&parsed["METHOD"]);
    let fields = match method.as_str() {
        "update_covenant" => parse_update_covenant(&parsed),
        "update_estate" => parse_update_estate(&parsed),
        "estate_message" => parse_estate_message(&parsed),
        "teleport_home_one_user" => parse_teleport_home_one_user(&parsed),
        "teleport_home_all_users" => parse_teleport_home_all_users(&parsed),
        // The switch has no default arm (111–128): an unknown method falls
        // out of the inner try to the 141 `FailureResult`.
        _ => None,
    };
    match fields {
        Some(fields) => EstateCall::Parsed(fields),
        None => EstateCall::Refused,
    }
}

/// Phase two: the estate comparison each method's scene loop runs, against the
/// live model. `live` is `None` when the region holds no scene — the pin's
/// empty `m_Scenes` list, where every loop runs zero times — or, for
/// `update_covenant`, the id the handler never reads (260): `SetLocalCovenant`
/// carries its own filter (196), which the frame request runs.
pub fn decide(call: &EstateCall, live: Option<u32>) -> EstateOutcome {
    let EstateCall::Parsed(fields) = call else {
        return EstateOutcome::Refused;
    };
    let estate_id = fields.estate_id();
    let action = match fields {
        EstateFields::UpdateCovenant { covenant_id, .. } => {
            // 260: the handler casts and calls; SetLocalCovenant's own
            // filter (uint against uint, 196) does the comparing, so the
            // action carries the cast value and nothing else: a negative
            // request wraps to a large uint and can match an estate id that
            // high, and the frame's filter is the write's single verdict.
            let cast = estate_id as u32;
            EstateAction::SetLocalCovenant {
                estate_id: cast,
                covenant: *covenant_id,
            }
        }
        EstateFields::UpdateEstate { .. } => {
            // 276: `== (uint)EstateID` — the same cast semantics.
            if matches_cast(live, estate_id) {
                EstateAction::ReloadEstate
            } else {
                EstateAction::NoMatch
            }
        }
        EstateFields::EstateMessage { message, .. } => {
            // 231: the loop's `uint == int`.
            if matches_long(live, estate_id) {
                EstateAction::Alert {
                    message: message.clone(),
                }
            } else {
                EstateAction::NoMatch
            }
        }
        EstateFields::TeleportHomeOneUser { prey, .. } => {
            // 191: the loop's `uint == int`; the presence gate behind it
            // (193–194) is the frame's.
            if matches_long(live, estate_id) {
                EstateAction::TeleportHomeOne { prey: *prey }
            } else {
                EstateAction::NoMatch
            }
        }
        EstateFields::TeleportHomeAllUsers { .. } => {
            // 157: the loop's `uint == int`.
            if matches_long(live, estate_id) {
                EstateAction::TeleportHomeAll
            } else {
                EstateAction::NoMatch
            }
        }
    };
    EstateOutcome::Ran(action)
}

/// `s.RegionInfo.EstateSettings.EstateID == EstateID` with the request's
/// `int` (`EstateRequestHandler.cs` 157, 191, 231): C# resolves `uint` against
/// `int` by promoting both to `long`, and a `uint` is never negative, so a
/// negative request value matches no estate.
pub fn matches_long(live: Option<u32>, request: i32) -> bool {
    live.is_some_and(|id| i64::from(id) == i64::from(request))
}

/// `== (uint)EstateID` (276) and `SetLocalCovenant((uint)EstateID, ...)` (260,
/// whose own filter at `EstateModule.cs` 196 compares `uint` to `uint`): the
/// cast wraps a negative to a large `uint` and can match an estate id that
/// high. The two rules are the pin's, per method; one rule for all five
/// diverges on the four it does not come from.
pub fn matches_cast(live: Option<u32>, request: i32) -> bool {
    live.is_some_and(|id| id == request as u32)
}

/// `UpdateCovenant`'s field reads (251–258), in the source's order.
fn parse_update_covenant(request: &FieldMap) -> Option<EstateFields> {
    if !request.contains_key("CovenantID") || !request.contains_key("EstateID") {
        return None;
    }
    let covenant_id = omv_uuid_parsed(&to_display(&request["CovenantID"]))?;
    let estate_id = parse_i32(&to_display(&request["EstateID"]))?;
    Some(EstateFields::UpdateCovenant {
        covenant_id,
        estate_id,
    })
}

/// `UpdateEstate`'s field reads (269–272).
fn parse_update_estate(request: &FieldMap) -> Option<EstateFields> {
    if !request.contains_key("EstateID") {
        return None;
    }
    let estate_id = parse_i32(&to_display(&request["EstateID"]))?;
    Some(EstateFields::UpdateEstate { estate_id })
}

/// `EstateMessage`'s field reads (212–227), in the source's order: the four
/// keys, then `FromID`, then `EstateID`, then the two text fields as written.
fn parse_estate_message(request: &FieldMap) -> Option<EstateFields> {
    if !request.contains_key("FromID")
        || !request.contains_key("FromName")
        || !request.contains_key("Message")
        || !request.contains_key("EstateID")
    {
        return None;
    }
    let from_id = omv_uuid_parsed(&to_display(&request["FromID"]))?;
    let estate_id = parse_i32(&to_display(&request["EstateID"]))?;
    let from_name = to_display(&request["FromName"]);
    let message = to_display(&request["Message"]);
    Some(EstateFields::EstateMessage {
        from_id,
        from_name,
        message,
        estate_id,
    })
}

/// `TeleportHomeOneUser`'s field reads (177–187), in the source's order.
fn parse_teleport_home_one_user(request: &FieldMap) -> Option<EstateFields> {
    if !request.contains_key("PreyID") || !request.contains_key("EstateID") {
        return None;
    }
    let prey = omv_uuid_parsed(&to_display(&request["PreyID"]))?;
    let estate_id = parse_i32(&to_display(&request["EstateID"]))?;
    Some(EstateFields::TeleportHomeOneUser { prey, estate_id })
}

/// `TeleportHomeAllUsers`' field reads (149–153).
fn parse_teleport_home_all_users(request: &FieldMap) -> Option<EstateFields> {
    if !request.contains_key("EstateID") {
        return None;
    }
    let estate_id = parse_i32(&to_display(&request["EstateID"]))?;
    Some(EstateFields::TeleportHomeAllUsers { estate_id })
}

/// The handler's `.ToString()` on one parsed value: a string answers itself;
/// a list answers its .NET type name ([`LIST_TO_STRING`]); and a shape
/// `ParseQueryString` cannot store answers the empty string, which every parse
/// here refuses and no method name matches.
fn to_display(field: &Field) -> String {
    match field {
        Field::Str(text) => text.clone(),
        Field::List(_) => LIST_TO_STRING.to_owned(),
        Field::Null | Field::Bool(_) | Field::Int(_) | Field::Uuid(_) | Field::Map(_) => {
            String::new()
        }
    }
}

/// What the `/estate` route needs at request time, and what the estate
/// message's raise delivers through (Q664): the scene, the teleport hub, the
/// configured token and the estate store the reload reads. Built once at
/// startup beside [`crate::currency::attach`]'s call and shared by every
/// request through the router's state, by [`crate::estate_messages`]' raise
/// helper and by the dispatch harness beside them.
#[derive(Clone)]
pub struct EstateHandler {
    /// The region's scene, when it loaded one. `None` is the pin's empty
    /// `m_Scenes` list: the module registers the route either way
    /// (`Initialise` 94–95 runs before any `AddRegion`), and every method
    /// answers True over a loop that runs zero times.
    frame: Option<Arc<TerrainFrame>>,
    /// The region's server-teleport hub (Q482c), for the two home methods'
    /// pre-start packet.
    hub: ServerTeleportHub,
    /// The configured `[Estates] Token`, or `None` — the published default
    /// not shipped, and every request refused.
    token: Option<String>,
    /// `[EstateDataStore] ConnectionString` and its provider: the reload's
    /// row read (`EstateConnector`-free; the store is the region's own).
    estate_store: Option<String>,
    estate_kind: Option<ObjectStoreKind>,
    /// The region's id, the `FindScene` leg of [`EstateHandler::on_estate_message`].
    region_id: Uuid,
    /// The region's estate connector (Q725), when the module is on and the
    /// token is set. Two receive-side legs run through it: the
    /// `SetLocalCovenant` action's known-covenant record (the
    /// `m_knownCovenants` write `EstateModule.cs` 200–201 makes, which
    /// `frame.rs`'s `Request::SetLocalCovenant` doc assigned to this row) and
    /// the estate message's post to the estate's other regions (235–236).
    /// `None` is the tokenless region — the route stays and refuses every
    /// request, and nothing is posted (docs/found/Q725.md).
    connector: Option<Arc<EstateConnector>>,
}

/// The handler when the estate module is on, and `None` when `[Estates]`
/// names another handler. The `None` is the pin's inert module:
/// `EstateModule.Initialise` returns at 77 before the registration at 94–95
/// and `m_enabled` stays false (52), so `AddRegion` (108) and `RegionLoaded`
/// (117) both return and the `OnEstateMessage` subscription (127) never
/// happens — the pin's `instantmessage` raise then meets an event with no
/// listener, and [`crate::estate_messages`]' raise helper answers the same
/// `None` with the pin's silence. The route and the raise share the one
/// instance [`attach`] returns. The connector (Q725) is passed in, not built
/// here: `stage_estate` builds it after the region-info model is installed, so
/// its seed reads the load's covenant, and a `None` — the module off, or no
/// token — leaves the handler's two connector legs (the known-covenant record
/// and the message post) inert.
pub fn handler(
    config: &RegionConfig,
    frame: Option<&Arc<TerrainFrame>>,
    hub: &ServerTeleportHub,
    connector: Option<Arc<EstateConnector>>,
) -> Option<Arc<EstateHandler>> {
    if !config.estates.enabled {
        // A disabled module is not validated and its keys are not logged (the
        // resolver gives it port 0 and no token): `Initialise` returns at 77
        // before the `Port` and `Token` reads.
        return None;
    }
    Some(Arc::new(EstateHandler {
        frame: frame.cloned(),
        hub: hub.clone(),
        token: config.estates.token.clone(),
        estate_store: config.estate_store.clone(),
        estate_kind: config.estate_kind,
        region_id: config.id,
        connector,
    }))
}

/// The startup wiring `serve` calls once, beside the currency routes
/// (`crates/ferroan-region/src/startup.rs`): the `/estate` route when the
/// module is on, or nothing when `[Estates]` names another handler
/// (`EstateModule.cs` 74–77 returns before the registration at 94–95, and a
/// request to the path then reaches whatever else the server has — in
/// Ferroan the capability fallback's 404, as
/// [`crate::currency::routes`] documents for the money paths). The answer
/// carries the handler beside the router (Q664): the circuit dispatch's
/// `instantmessage` raise delivers through the same instance the route reads,
/// and `None` is the module off — no route and no subscriber. The connector
/// (Q725) is passed through to [`handler`], which holds it for the
/// receive-side record and the estate message's post.
pub fn attach(
    app: Router,
    config: &RegionConfig,
    frame: Option<&Arc<TerrainFrame>>,
    hub: &ServerTeleportHub,
    connector: Option<Arc<EstateConnector>>,
) -> (Router, Option<Arc<EstateHandler>>) {
    let Some(handler) = handler(config, frame, hub, connector) else {
        // A disabled module registers no route: `Initialise` returns at 77
        // before the registration at 94–95, and the `Port` and `Token` reads
        // sit behind that return, so a disabled section is not validated and
        // its keys are not logged (the resolver gives it port 0 and no token).
        return (app, None);
    };
    if config.estates.port != 0 {
        // The pin binds the handler on the port the key names
        // (`MainServer.GetHttpServer(port)`, 94); Ferroan serves `/estate` on
        // the region's HTTP port whatever the key says — the port the grid's
        // `ServerURI` resolves to and the connector posts to
        // (`EstateConnector.cs` 203–205) — so the key is logged, not bound.
        // The divergence is recorded in docs/found/Q663.md.
        tracing::warn!(
            "ferroan-region: [Estates] Port {} names a second listener; \
             Ferroan serves /estate on the region's HTTP port only",
            config.estates.port
        );
    }
    if config.estates.token.is_none() {
        // TB235's sentence: the pin's default token is not shipped, so a
        // region with no `[Estates] Token` refuses every request until the
        // operator sets one (and a C# neighbour in the estate sets the same).
        tracing::info!(
            "ferroan-region: [Estates] Token is not configured; every /estate \
             request is refused until one is set"
        );
    }
    let merged = app.merge(
        Router::new()
            .route(ESTATE_PATH, any(handle))
            .with_state(Arc::clone(&handler)),
    );
    (merged, Some(handler))
}

/// One request: the method check, the bounded body, the decision, the action,
/// the reply. The statuses are the pin's — a non-POST is the 404 at 60–64, and
/// the 200 at 66 is set before the body is read, the query parsed and the
/// token checked, so every outcome below answers it — and the one refusal
/// Ferroan adds is the body bound.
async fn handle(State(state): State<Arc<EstateHandler>>, request: Request) -> Response {
    // 59: `httpResponse.KeepAlive = false` on every answer, the 404 included.
    if request.method() != axum::http::Method::POST {
        return closed(StatusCode::NOT_FOUND);
    }
    let bytes = match read_body(request.into_body(), ESTATE_BODY_BYTES).await {
        Ok(bytes) => bytes,
        // The one refusal Ferroan adds: the pin caps no body (73–74). Reported
        // under `estate.body-bytes` with the reader's stop as the observed
        // value, and answered 413 — the sibling form surface's shape.
        Err(ferroan_http::HttpError::Limit { .. }) => {
            ferroan_diag::refuse(
                ESTATE_BODY_BYTES_ID,
                Kind::Hard,
                ESTATE_BODY_BYTES as u64,
                (ESTATE_BODY_BYTES as u64) + 1,
                ESTATE_PATH,
            );
            return closed(StatusCode::PAYLOAD_TOO_LARGE);
        }
        // A stream that could not be read at all throws inside the pin's try
        // (73–74) and is caught at 136: the 200 was already set at 66, so the
        // answer is 200 and False (141), not an error status.
        Err(_) => return xml_answer(FAILURE_XML),
    };
    // The pin's `StreamReader` decodes UTF-8 with replacement and drops one
    // leading byte-order mark; `from_utf8_lossy` is the replacement half and
    // the strip the mark — measured, not assumed: the fixture's two raw-byte
    // rows carry a wire 0xFF and the pin's recorded answer to it, which the
    // transport test feeds back over the real handler.
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let call = parse_call(text, state.token.as_deref());
    // The live estate id, read where the pin's loops read it: after the parse
    // and dispatch, per matched scene loop. `update_covenant` never reads it
    // (260 — `SetLocalCovenant` carries its own filter), and a refused call
    // touches no scene.
    let live = match &call {
        EstateCall::Refused | EstateCall::Parsed(EstateFields::UpdateCovenant { .. }) => None,
        EstateCall::Parsed(_) => match state.frame.as_ref() {
            Some(frame) => match frame.region_info_state() {
                Ok(pending) => match pending.wait().await {
                    Ok((model, _scripts)) => Some(model.estate.estate_id),
                    Err(error) => {
                        tracing::warn!(
                            "ferroan-region: the estate handler could not read the live model: \
                             {error}"
                        );
                        None
                    }
                },
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the estate handler could not read the live model: {error}"
                    );
                    None
                }
            },
            None => None,
        },
    };
    let outcome = decide(&call, live);
    // The reply bytes are static, so they are read before the action is moved
    // out of the outcome.
    let answer = response_bytes(&outcome);
    if let EstateOutcome::Ran(action) = outcome {
        state.run(action).await;
    }
    xml_answer(answer)
}

impl EstateHandler {
    /// One decided action, executed the way the pin's method bodies run it.
    /// The pin answers `SuccessResult()` after every one of them (169, 202,
    /// 243, 262, 279), and this answers True whatever the action found — a
    /// stopped frame, a store that reads nothing, a seat that is gone — the
    /// way the pin's null legs answer silently.
    async fn run(&self, action: EstateAction) {
        match action {
            EstateAction::NoMatch => {}
            EstateAction::SetLocalCovenant {
                estate_id,
                covenant,
            } => {
                // `SetLocalCovenant`'s loop (EstateModule.cs 192-203): the
                // filter and the one memory-only assignment, which the frame
                // request runs on the frame thread. The bool it answers is
                // that filter's own verdict — whether this region's estate
                // matched and the write ran — and Q725 reads it: the pin notes
                // the covenant as known inside the same loop (200-201), so the
                // record lands when the write did.
                if let Some(frame) = &self.frame {
                    match frame.set_local_covenant(estate_id, covenant) {
                        Ok(pending) => match pending.wait().await {
                            Ok(true) => {
                                // The receive side's record: the connector's
                                // known map notes the covenant, and this
                                // region's own later region-info trigger does
                                // not send it back — what keeps the ping-pong
                                // down (A posts, B records, B's trigger
                                // dedups). Nothing posts here: the pin's
                                // handler calls the dialog module directly and
                                // fires no event (EstateRequestHandler.cs
                                // 246-263), and the dead `m_InInfoUpdate`
                                // guard is not ported (docs/found/Q725.md).
                                if let Some(connector) = &self.connector {
                                    connector.record_local_covenant(covenant);
                                }
                            }
                            Ok(false) => {}
                            Err(error) => tracing::warn!(
                                "ferroan-region: the estate covenant was not written: {error}"
                            ),
                        },
                        Err(error) => tracing::warn!(
                            "ferroan-region: the estate covenant was not written: {error}"
                        ),
                    }
                }
            }
            EstateAction::ReloadEstate => self.reload_estate().await,
            EstateAction::Alert { message } => {
                if let Some(frame) = &self.frame {
                    match frame.estate_alert(message) {
                        Ok(pending) => {
                            if let Err(error) = pending.wait().await {
                                tracing::warn!(
                                    "ferroan-region: the estate message was not delivered: {error}"
                                );
                            }
                        }
                        Err(error) => tracing::warn!(
                            "ferroan-region: the estate message was not delivered: {error}"
                        ),
                    }
                }
            }
            EstateAction::TeleportHomeOne { prey } => self.teleport_home(Some(prey)).await,
            EstateAction::TeleportHomeAll => self.teleport_home(None).await,
        }
    }

    /// `Scene.ReloadEstateData` (`Scene.cs` 6319–6332 at Pin10
    /// `7dbaf74dd6`), the `update_estate` action: the store's row read, then
    /// the estate half of the live model replaced in place (6327), with the row
    /// itself carried along as the base every later estate write overlays onto
    /// (Q723).
    ///
    /// The `ClearAllParcelEnvironments` leg (6328–6330) has no Ferroan
    /// counterpart yet — the parcel environment cells are read live, with no
    /// cache to clear, and `WindlightRefresh` is Q5.80d's — so the gate
    /// computes nothing here and the found doc records the deferral.
    async fn reload_estate(&self) {
        // The pin's `estateDataService is not null` gate (6321): a region
        // with no estate tables does nothing and answers True.
        let (Some(connection), Some(kind)) = (self.estate_store.as_deref(), self.estate_kind)
        else {
            return;
        };
        // The model and the write base are one read and both travel: a base
        // left behind by a reload would store the pre-reload experience lists
        // and sun columns onto the next write, and a base installed without
        // the model would answer the pin's 6327 with the old flags.
        let (estate, base) = match open_stored_estate_on(connection, kind, self.region_id).await {
            Ok(Some(row)) => (EstateInfo::from_stored(&row), Some(row)),
            // No row for this region. The pin's data layer answers a fresh
            // `EstateSettings` on every store — SQLite's `DoLoad` constructs
            // one and fills it from the reader when the row reads
            // (SQLiteEstateData.cs), PostgreSQL and MySQL likewise — so the
            // assignment at 6327 stores the defaults, and the region's live
            // estate keeps those. There is no row to write either, so the base
            // is `None` and no estate write is admitted.
            Ok(None) => (EstateInfo::default(), None),
            // A read the store refused. The pin's SQLite leg logs and answers
            // the fresh settings too (`DoLoad` catches the `SQLiteException`
            // and returns the constructed object); the PostgreSQL and MySQL
            // legs throw, which the handler's catch answers False — the
            // found doc records the divergence. A bound refusal already
            // reported itself under its own id at the check that refused it.
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate reload read failed: {error}; the live estate \
                     keeps the fresh EstateSettings defaults"
                );
                (EstateInfo::default(), None)
            }
        };
        if let Some(frame) = &self.frame {
            match frame.swap_estate(estate, base) {
                Ok(pending) => {
                    if let Err(error) = pending.wait().await {
                        tracing::warn!(
                            "ferroan-region: the reloaded estate was not installed: {error}"
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!("ferroan-region: the reloaded estate was not installed: {error}")
                }
            }
        }
    }

    /// The two home methods' target list: the frame's presence gate for one
    /// prey — `[prey]` when it is a root presence of this region, else empty —
    /// or the root walk for all (`SceneGraph.ForEachScenePresence`,
    /// `Scene.cs` 5778–5782). A stopped frame or a refused read answers the
    /// pin's empty list: no target, so no packet and no connector post.
    async fn home_targets(&self, prey: Option<Uuid>) -> Vec<Uuid> {
        let Some(frame) = &self.frame else {
            return Vec::new();
        };
        match frame.estate_home_targets(prey) {
            Ok(pending) => match pending.wait().await {
                Ok(targets) => targets,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the estate teleport targets were not read: {error}"
                    );
                    Vec::new()
                }
            },
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate teleport targets were not read: {error}"
                );
                Vec::new()
            }
        }
    }

    /// The home leg both the inbound `/estate` route and Q726's viewer raises
    /// ride: per target the pin's two calls in the pin's order —
    /// `SendTeleportStart(16)` (`EstateRequestHandler.cs` 162, 196;
    /// `EstateModule.cs` 265, 300; the flags are `ViaLocation`,
    /// `Constants.cs` 109–149) and `TeleportClientHome`
    /// (`EstateRequestHandler.cs` 163, 197; `EstateModule.cs` 266, 301), whose
    /// result the pin ignores. Both ride the agent's seat queue in that order,
    /// so the viewer's packets are the pin's: the pre-start, then whatever the
    /// home resolution answers through the Q482c door.
    async fn deliver_home(&self, targets: Vec<Uuid>) {
        let Some(frame) = &self.frame else {
            return;
        };
        for agent in targets {
            // The seat answers `false` when it is absent or full; the full
            // case reports `client.server-teleport-queue` at the hub, and the
            // absent case is the viewer that never opened or whose serve
            // ended — the pin's silent null leg has no packet either. The
            // handler ignores both answers, as it ignores
            // `TeleportClientHome`'s (163, 197).
            self.hub.deliver_pre_start(agent, VIA_LOCATION);
            if let Ok(pending) = frame.server_teleport(agent, ServerTeleport::Home) {
                let _ = pending.wait().await;
            }
        }
    }

    /// The inbound `/estate` route's home action (Q663, Q725): the target list,
    /// then the home leg. Q726's viewer raises ([`raise_home_one`],
    /// [`raise_home_all`]) share both halves and add the kick and the connector
    /// post around them.
    async fn teleport_home(&self, prey: Option<Uuid>) {
        let targets = self.home_targets(prey).await;
        self.deliver_home(targets).await;
    }

    /// Q726's viewer `teleporthomeuser` (`kick: false`) and `kickestate`
    /// (`kick: true`) raise — `EstateModule.OnEstateTeleportOneUserHomeRequest`
    /// (`EstateModule.cs` 239–279). The pin's gate (`CanIssueEstateCommand`,
    /// 248) is asked by the dispatch arm before this runs, so a refusal never
    /// reaches it; the `prey.IsZero()` guard (241) is here, ahead of the
    /// connector post.
    ///
    /// The prey that is a root presence of this region (258) is handled here and
    /// the method returns (274): kicked with the pin's own text (260–261), or
    /// sent home by the shared leg (265–266). The pin's failure kick and close
    /// (267–271) are not reproduced — `TeleportClientHome`'s false is the home
    /// resolution's own answer, and ferroan ignores it as the inbound leg does
    /// (docs/found/Q726.md). A prey no local scene took falls through to the
    /// connector's one-user post (278); a tokenless region holds no connector
    /// and posts nothing, as the pin's null connector does.
    pub async fn raise_home_one(&self, simulation: &SimulationState, prey: Uuid, kick: bool) {
        // 241: a nil prey is the pin's silent return, made ahead of the gate,
        // the scene read and the connector post alike.
        if prey.is_nil() {
            return;
        }
        let targets = self.home_targets(Some(prey)).await;
        if !targets.is_empty() {
            if kick {
                // 260–261: `Kick("You have been kicked out")` then
                // `CloseAgent`. The kick sends this session's own KickUser
                // packet and ends the circuit, and the logout that drops the
                // presence runs as it does for any single-agent close.
                simulation.kick_agent(prey, "You have been kicked out");
            } else {
                // 265–266: the home leg, the result ignored as the pin's is.
                self.deliver_home(targets).await;
            }
            // 274: the local branch returns, so the connector post below does
            // not run for a prey this region took.
            return;
        }
        // 278: no local scene took the prey, so the estate's other regions are
        // asked. A refusal — the queue full, the worker gone — is logged and
        // carried on from, as the estate message's post is (docs/found/Q725.md).
        let Some(connector) = &self.connector else {
            return;
        };
        let Some(estate_id) = connector.live_estate_id().await else {
            return;
        };
        if let Err(error) = connector.send_teleport_home_one_user(estate_id, prey) {
            tracing::warn!(
                "ferroan-region: the one-user teleport home was not posted to the estate: {error}"
            );
        }
    }

    /// Q726's viewer `teleporthomeallusers` raise —
    /// `EstateModule.OnEstateTeleportAllUsersHomeRequest`
    /// (`EstateModule.cs` 281–312). The pin's gate (287) is asked by the
    /// dispatch arm; this form reads no parameter, so it has no `IsZero` guard.
    ///
    /// Every root presence of this region is sent home by the shared leg
    /// (298–301), the result ignored. The pin calls `TeleportClientHome` a
    /// second time at 302 and kicks and closes on its false — a double-call bug
    /// recorded under docs/tranquillity-bugs/ and not reproduced: one call per
    /// avatar, as the receive side makes. The connector's all-users post (311)
    /// runs after the loop unconditionally, no local scene answering for it, so
    /// this region's roots go home and the estate's other regions are asked too.
    pub async fn raise_home_all(&self) {
        let targets = self.home_targets(None).await;
        self.deliver_home(targets).await;
        // 311: the post runs after the loop whatever the local delivery found.
        let Some(connector) = &self.connector else {
            return;
        };
        let Some(estate_id) = connector.live_estate_id().await else {
            return;
        };
        if let Err(error) = connector.send_teleport_home_all_users(estate_id) {
            tracing::warn!(
                "ferroan-region: the all-users teleport home was not posted to the estate: {error}"
            );
        }
    }

    /// `EstateModule.OnEstateMessage` (`EstateModule.cs` 216–237 at Pin10
    /// `7dbaf74dd6`), the local half (Q663): the estate message event's
    /// delivery to every scene of that estate in this process. The producer
    /// landed with Q664: the region's `instantmessage` raise
    /// (`crate::estate_messages`) calls this method the way
    /// `TriggerEstateMessage` (2407–2410) fires the event off the viewer's
    /// `instantmessage`, and a region whose `[Estates]` section names another
    /// handler holds no subscriber — `RegionLoaded` (117–127) never ran the
    /// subscription — so its raise is the pin's silence. The connector's post
    /// to the estate's other regions (235–236) landed with Q725
    /// (`crate::estate_connector`): it runs after the local delivery and
    /// before this answer, and the dead `m_InInfoUpdate` guard around it is
    /// recorded in the found doc.
    ///
    /// The answer says whether the notification ran, the pin's method being
    /// void: `false` is `FindScene`'s null leg (218–220) — the event's region
    /// is another region's, or this process holds no scene.
    ///
    /// The estate filter (222–233) is degenerate here and is not ported as a
    /// comparison: one process is one region, the sender's estate is this
    /// region's estate, and the loop's `uint == uint` — the same scene's id
    /// against itself — always matches. The found doc records the
    /// degeneration rather than a test that pretends there are several scenes.
    ///
    /// The two from-fields are the sender's id and name. The pin's local leg
    /// drops both (`SendNotificationToUsersInRegion`, `DialogModule.cs`
    /// 189–195 — the alert is the message alone) and its post carries them
    /// (235–236), so Q725 reads them here and passes them to the connector.
    pub async fn on_estate_message(
        &self,
        event_region: Uuid,
        from_id: Uuid,
        from_name: &str,
        message: &str,
    ) -> bool {
        // FindScene(RegionID) (218–220): no scene holds the event's region,
        // and neither the notification nor the connector post runs.
        if event_region != self.region_id {
            return false;
        }
        let Some(frame) = &self.frame else {
            return false;
        };
        match frame.estate_alert(message.to_owned()) {
            Ok(pending) => {
                if let Err(error) = pending.wait().await {
                    tracing::warn!("ferroan-region: the estate message was not delivered: {error}");
                }
            }
            Err(error) => {
                tracing::warn!("ferroan-region: the estate message was not delivered: {error}")
            }
        }
        // The connector's post (235–236), after the local delivery as the
        // pin's runs. A refusal — the queue full, the worker gone — is logged
        // and carried on from: the notification ran, and the answer says so.
        if let Some(connector) = &self.connector
            && let Err(error) = connector
                .on_estate_message(from_id, from_name, message)
                .await
        {
            tracing::warn!(
                "ferroan-region: the estate message was not sent to the estate: {error}"
            );
        }
        true
    }
}

/// One XML answer: the bytes, the closed connection (59), and no content
/// type — the pin's handler sets none, and `RawBuffer` goes out under
/// whatever the server's default is, which the connector reads for its
/// `IndexOf("true")` and nothing else (`EstateConnector.cs` 205–215). The
/// body rides as an `axum::body::Body`: the byte-slice `IntoResponse` would
/// stamp `application/octet-stream`, and the pin stamps nothing.
fn xml_answer(body: &'static [u8]) -> Response {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        header::CONNECTION,
        header::HeaderValue::from_static("close"),
    );
    (StatusCode::OK, headers, axum::body::Body::from(body)).into_response()
}

/// One status answer with no body: the pin's 404 returns at 63 before any
/// `RawBuffer` is set, and the 413 is Ferroan's own.
fn closed(status: StatusCode) -> Response {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        header::CONNECTION,
        header::HeaderValue::from_static("close"),
    );
    (status, headers).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estate_connector::{SendJob, connector_with};
    use ferroan_scene::AvatarLook;
    use ferroan_scene::AvatarPacket;
    use ferroan_scene::DeleteRights;
    use ferroan_scene::Presence;
    use ferroan_scene::ServerTeleportSender;
    use ferroan_scene::ViewerLink;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use tokio::sync::mpsc;

    /// The configured token these tests post with.
    const TOKEN: &str = "secret";

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    // ---------- the decision layer ----------

    /// `parse_call` reads each of the five methods with the pin's own field
    /// semantics: `UUID.TryParse` is [`omv_uuid_parsed`] (32 or 36 characters,
    /// spaces trimmed) and `Int32.TryParse` is [`parse_i32`], and the two text
    /// fields of `estate_message` arrive as written, `+` decoded to a space.
    #[test]
    fn parse_call_reads_the_five_methods_with_the_pins_field_semantics() {
        let covenant = id(0xc0);
        let from = id(0xb1);
        let prey = id(0xb2);
        for (body, want) in [
            (
                format!("METHOD=update_covenant&TOKEN={TOKEN}&CovenantID={covenant}&EstateID=120"),
                EstateFields::UpdateCovenant {
                    covenant_id: covenant,
                    estate_id: 120,
                },
            ),
            (
                format!("METHOD=update_estate&TOKEN={TOKEN}&EstateID=121"),
                EstateFields::UpdateEstate { estate_id: 121 },
            ),
            (
                format!(
                    "METHOD=estate_message&TOKEN={TOKEN}&FromID={from}&FromName=Bob&Message=the+estate+meeting&EstateID=122"
                ),
                EstateFields::EstateMessage {
                    from_id: from,
                    from_name: "Bob".to_owned(),
                    message: "the estate meeting".to_owned(),
                    estate_id: 122,
                },
            ),
            (
                format!("METHOD=teleport_home_one_user&TOKEN={TOKEN}&PreyID={prey}&EstateID=123"),
                EstateFields::TeleportHomeOneUser {
                    prey,
                    estate_id: 123,
                },
            ),
            (
                format!("METHOD=teleport_home_all_users&TOKEN={TOKEN}&EstateID=124"),
                EstateFields::TeleportHomeAllUsers { estate_id: 124 },
            ),
        ] {
            assert_eq!(
                parse_call(&body, Some(TOKEN)),
                EstateCall::Parsed(want),
                "{body}"
            );
        }
        // A negative `EstateID` parses — the comparison rules below are where
        // it bites — and the body's own surrounding whitespace trims (76).
        assert_eq!(
            parse_call(
                "  METHOD=update_estate&TOKEN=secret&EstateID=-1\r\n",
                Some(TOKEN)
            ),
            EstateCall::Parsed(EstateFields::UpdateEstate { estate_id: -1 })
        );
    }

    /// The refusals before dispatch: `METHOD` or `TOKEN` missing (84–88), the
    /// token unequal (90–93), an unknown method (111–128), and the no-token
    /// configuration — `None` refuses every request, the empty `TOKEN=` field
    /// included, because the published default is not shipped.
    #[test]
    fn parse_call_refuses_a_missing_or_stranger_token_and_an_unknown_method() {
        let good = format!("METHOD=update_estate&TOKEN={TOKEN}&EstateID=120");
        for body in [
            String::new(),
            "   \n ".to_owned(),
            "METHOD=update_estate&EstateID=120".to_owned(),
            format!("TOKEN={TOKEN}&EstateID=120"),
            good.clone(),
        ] {
            // No configured token at all.
            assert_eq!(parse_call(&body, None), EstateCall::Refused, "{body:?}");
        }
        // A configured token that is not the request's.
        assert_eq!(parse_call(&good, Some("wrong")), EstateCall::Refused);
        // The empty configured token matches the empty field only.
        let empty_field = "METHOD=update_estate&TOKEN=&EstateID=120".to_owned();
        assert_eq!(
            parse_call(&empty_field, Some("")),
            EstateCall::Parsed(EstateFields::UpdateEstate { estate_id: 120 })
        );
        assert_eq!(parse_call(&empty_field, Some(TOKEN)), EstateCall::Refused);
        assert_eq!(parse_call(&good, Some("")), EstateCall::Refused);
        // An unknown method falls out of the switch to the 141 failure.
        assert_eq!(
            parse_call(
                "METHOD=teleport_home&TOKEN=secret&EstateID=120",
                Some(TOKEN)
            ),
            EstateCall::Refused
        );
        // A list-valued `METHOD` or `TOKEN` carries the .NET type name into
        // the comparison, so it matches no method and no ordinary token — and
        // matches the token an operator configured to that exact string, as
        // the pin's ordinal equality does too.
        let listed = "METHOD=update_estate&TOKEN[]=a&TOKEN[]=b&EstateID=120".to_owned();
        assert_eq!(parse_call(&listed, Some(TOKEN)), EstateCall::Refused);
        assert_eq!(
            parse_call(&listed, Some(LIST_TO_STRING)),
            EstateCall::Parsed(EstateFields::UpdateEstate { estate_id: 120 })
        );
        let listed_method = "METHOD[]=update_estate&TOKEN=secret&EstateID=120".to_owned();
        assert_eq!(parse_call(&listed_method, Some(TOKEN)), EstateCall::Refused);
    }

    /// Each method's required fields, missing or unparsable, refuse the way
    /// the method body's `TryParse` failures do: the `Contains` guard first,
    /// then the parses in the source's order.
    #[test]
    fn parse_call_refuses_a_methods_missing_or_unparsable_fields() {
        let covenant = id(0xc0);
        // update_covenant (251–258)
        for body in [
            "METHOD=update_covenant&TOKEN=secret&EstateID=120".to_owned(),
            format!("METHOD=update_covenant&TOKEN=secret&CovenantID={covenant}"),
            "METHOD=update_covenant&TOKEN=secret&CovenantID=not-a-uuid&EstateID=120".to_owned(),
            format!("METHOD=update_covenant&TOKEN=secret&CovenantID={covenant}&EstateID="),
            format!("METHOD=update_covenant&TOKEN=secret&CovenantID={covenant}&EstateID=5.0"),
            format!("METHOD=update_covenant&TOKEN=secret&CovenantID={covenant}&EstateID=abc"),
        ] {
            assert_eq!(
                parse_call(&body, Some(TOKEN)),
                EstateCall::Refused,
                "{body}"
            );
        }
        // update_estate (269–272)
        for body in [
            "METHOD=update_estate&TOKEN=secret".to_owned(),
            "METHOD=update_estate&TOKEN=secret&EstateID=".to_owned(),
            "METHOD=update_estate&TOKEN=secret&EstateID=5.0".to_owned(),
        ] {
            assert_eq!(
                parse_call(&body, Some(TOKEN)),
                EstateCall::Refused,
                "{body}"
            );
        }
        // estate_message (212–227): all four keys, then FromID, then EstateID.
        for body in [
            "METHOD=estate_message&TOKEN=secret&FromName=Bob&Message=hi&EstateID=120".to_owned(),
            "METHOD=estate_message&TOKEN=secret&FromID=not-a-uuid&FromName=Bob&Message=hi&EstateID=120".to_owned(),
            "METHOD=estate_message&TOKEN=secret&FromID=00000000-0000-0000-0000-0000000000b1&Message=hi&EstateID=120".to_owned(),
            "METHOD=estate_message&TOKEN=secret&FromID=00000000-0000-0000-0000-0000000000b1&FromName=Bob&EstateID=120".to_owned(),
            "METHOD=estate_message&TOKEN=secret&FromID=00000000-0000-0000-0000-0000000000b1&FromName=Bob&Message=hi".to_owned(),
            "METHOD=estate_message&TOKEN=secret&FromID=00000000-0000-0000-0000-0000000000b1&FromName=Bob&Message=hi&EstateID=".to_owned(),
        ] {
            assert_eq!(parse_call(&body, Some(TOKEN)), EstateCall::Refused, "{body}");
        }
        // teleport_home_one_user (177–187) and teleport_home_all_users (149–153)
        for body in [
            "METHOD=teleport_home_one_user&TOKEN=secret&EstateID=120".to_owned(),
            "METHOD=teleport_home_one_user&TOKEN=secret&PreyID=not-a-uuid&EstateID=120".to_owned(),
            "METHOD=teleport_home_one_user&TOKEN=secret&PreyID=00000000-0000-0000-0000-0000000000b2".to_owned(),
            "METHOD=teleport_home_all_users&TOKEN=secret".to_owned(),
            "METHOD=teleport_home_all_users&TOKEN=secret&EstateID=abc".to_owned(),
        ] {
            assert_eq!(parse_call(&body, Some(TOKEN)), EstateCall::Refused, "{body}");
        }
        // A list-valued field carries the type name into every parse and
        // refuses all of them.
        assert_eq!(
            parse_call(
                &format!("METHOD=update_estate&TOKEN={TOKEN}&EstateID[]=120"),
                Some(TOKEN)
            ),
            EstateCall::Refused
        );
    }

    /// The limits row's arithmetic, run: the parser counts distinct stored
    /// keys, a term with no `=` stores the empty value rather than dropping,
    /// and the greedy fill below is the largest field count the body bound
    /// admits - above the port's default 4,096 and far below this surface's
    /// 8,192 cap, which the parse therefore never refuses. Lowering the cap
    /// reddens this test; the byte bound's own refusal is the transport
    /// test's (`the_statuses_are_the_pins_and_the_bound_is_413`).
    #[test]
    fn the_field_cap_sits_above_the_largest_field_count_the_bound_admits() {
        // Printable ASCII minus the three the parse reads as structure: the
        // one-character names, cheapest first, then every two-character pair.
        let alphabet: Vec<char> = (b'!'..=b'~')
            .map(|b| b as char)
            .filter(|c| !['%', '&', '='].contains(c))
            .collect();
        assert_eq!(alphabet.len(), 91, "the one-character alphabet");
        let mut names: Vec<String> = alphabet.iter().map(|c| c.to_string()).collect();
        for a in &alphabet {
            for b in &alphabet {
                if *a == '[' && *b == ']' {
                    // The parser reads a trailing `[]` as list syntax: the
                    // term's key is the bare name, and every one-character
                    // bare name is already stored, so the term would add no
                    // field - the first run of this test caught exactly that.
                    continue;
                }
                names.push(format!("{a}{b}"));
            }
        }
        let mut body = String::new();
        let mut fields = 0_usize;
        for name in &names {
            let term = if body.is_empty() {
                name.clone()
            } else {
                format!("&{name}")
            };
            if body.len() + term.len() > ESTATE_BODY_BYTES {
                break;
            }
            body.push_str(&term);
            fields += 1;
        }
        assert!(
            fields > 4096,
            "the fill must clear the port's default cap: {fields}"
        );
        assert!(body.len() <= ESTATE_BODY_BYTES);
        let parsed = parse_query_string_limited(&body, ESTATE_BODY_BYTES, PARSE_FIELD_CAP)
            .expect("the largest body the bound admits must parse whole");
        assert_eq!(parsed.len(), fields, "every distinct key stored");
    }

    /// `decide` runs each method's comparison the way its loop does: the
    /// `(uint)` cast for `update_estate` (276) and, carried in the action
    /// instead of compared, for `update_covenant` (260, whose write filter
    /// is `SetLocalCovenant`'s own `uint == uint` at `EstateModule.cs` 196
    /// and runs on the frame request), the `uint == int` long promotion for
    /// the other three (157, 191, 231). A negative request never matches
    /// under the promotion and wraps to a large `uint` under the cast;
    /// `live` of `None` is the empty scene list, where every loop runs zero
    /// times and the answer is still True.
    #[test]
    fn decide_compares_each_method_the_ways_the_pin_compares() {
        let covenant = id(0xc0);
        let prey = id(0xb2);
        // update_covenant: the cast value in the action and never NoMatch.
        // The live id changes nothing here — the pin's handler reads none
        // (260), and SetLocalCovenant's own filter, which the frame request
        // runs, is the write's verdict and the frame's test carries it — so
        // the None case asserts the invariance the transport relies on.
        assert_eq!(
            decide(
                &EstateCall::Parsed(EstateFields::UpdateCovenant {
                    covenant_id: covenant,
                    estate_id: 120,
                }),
                Some(120)
            ),
            EstateOutcome::Ran(EstateAction::SetLocalCovenant {
                estate_id: 120,
                covenant,
            })
        );
        assert_eq!(
            decide(
                &EstateCall::Parsed(EstateFields::UpdateCovenant {
                    covenant_id: covenant,
                    estate_id: -1,
                }),
                Some(u32::MAX)
            ),
            EstateOutcome::Ran(EstateAction::SetLocalCovenant {
                estate_id: u32::MAX,
                covenant,
            }),
            "the cast wraps -1 to the top uint, the id SetLocalCovenant's filter compares"
        );
        assert_eq!(
            decide(
                &EstateCall::Parsed(EstateFields::UpdateCovenant {
                    covenant_id: covenant,
                    estate_id: 120,
                }),
                None
            ),
            EstateOutcome::Ran(EstateAction::SetLocalCovenant {
                estate_id: 120,
                covenant,
            }),
            "no live id, the same action: the handler compares nothing (260)"
        );
        // update_estate: the cast rule, reload on a match.
        let update = || EstateCall::Parsed(EstateFields::UpdateEstate { estate_id: 120 });
        assert_eq!(
            decide(&update(), Some(120)),
            EstateOutcome::Ran(EstateAction::ReloadEstate)
        );
        assert_eq!(
            decide(&update(), Some(121)),
            EstateOutcome::Ran(EstateAction::NoMatch)
        );
        assert_eq!(
            decide(&update(), None),
            EstateOutcome::Ran(EstateAction::NoMatch)
        );
        assert_eq!(
            decide(
                &EstateCall::Parsed(EstateFields::UpdateEstate { estate_id: -1 }),
                Some(u32::MAX)
            ),
            EstateOutcome::Ran(EstateAction::ReloadEstate),
            "the cast rule wraps -1 and the pin's == (uint)EstateID matches"
        );
        // estate_message: the long rule, the alert on a match.
        let message = EstateCall::Parsed(EstateFields::EstateMessage {
            from_id: id(0xb1),
            from_name: "Bob".to_owned(),
            message: "hi".to_owned(),
            estate_id: 120,
        });
        assert_eq!(
            decide(&message, Some(120)),
            EstateOutcome::Ran(EstateAction::Alert {
                message: "hi".to_owned()
            })
        );
        assert_eq!(
            decide(&message, Some(121)),
            EstateOutcome::Ran(EstateAction::NoMatch)
        );
        assert_eq!(
            decide(
                &EstateCall::Parsed(EstateFields::EstateMessage {
                    from_id: id(0xb1),
                    from_name: "Bob".to_owned(),
                    message: "hi".to_owned(),
                    estate_id: -1,
                }),
                Some(u32::MAX)
            ),
            EstateOutcome::Ran(EstateAction::NoMatch),
            "the promotion never matches a negative request"
        );
        // The two teleports: the long rule.
        let one = || {
            EstateCall::Parsed(EstateFields::TeleportHomeOneUser {
                prey,
                estate_id: 120,
            })
        };
        assert_eq!(
            decide(&one(), Some(120)),
            EstateOutcome::Ran(EstateAction::TeleportHomeOne { prey })
        );
        assert_eq!(
            decide(&one(), Some(121)),
            EstateOutcome::Ran(EstateAction::NoMatch)
        );
        let all = || EstateCall::Parsed(EstateFields::TeleportHomeAllUsers { estate_id: 120 });
        assert_eq!(
            decide(&all(), Some(120)),
            EstateOutcome::Ran(EstateAction::TeleportHomeAll)
        );
        assert_eq!(
            decide(&all(), None),
            EstateOutcome::Ran(EstateAction::NoMatch)
        );
        // A refused call answers False, whatever the live model holds.
        assert_eq!(
            decide(&EstateCall::Refused, Some(120)),
            EstateOutcome::Refused
        );
        assert_eq!(decide(&EstateCall::Refused, None), EstateOutcome::Refused);
    }

    /// The two comparison helpers as tables: the promotion (157, 191, 231)
    /// and the cast (260, 276).
    #[test]
    fn the_comparison_helpers_take_the_pins_tables() {
        for (live, request, want) in [
            (Some(5), 5, true),
            (Some(0), 0, true),
            (Some(u32::MAX), i32::MAX, false),
            (Some(5), -1, false),
            (Some(u32::MAX), -1, false),
            (None, 0, false),
            (None, -1, false),
        ] {
            assert_eq!(
                matches_long(live, request),
                want,
                "long {live:?} vs {request}"
            );
        }
        for (live, request, want) in [
            (Some(5), 5, true),
            (Some(0), 0, true),
            (Some(u32::MAX), -1, true),
            (Some(5), -1, false),
            (Some(5), 6, false),
            (None, 0, false),
        ] {
            assert_eq!(
                matches_cast(live, request),
                want,
                "cast {live:?} vs {request}"
            );
        }
    }

    /// The reply bytes: the pin's two documents under the 200 it sets at 66.
    #[test]
    fn the_reply_bytes_are_the_pins_two_documents() {
        assert_eq!(response_bytes(&EstateOutcome::Refused), FAILURE_XML);
        assert_eq!(
            response_bytes(&EstateOutcome::Ran(EstateAction::NoMatch)),
            SUCCESS_XML,
            "the loop matching no scene still answers True"
        );
        assert_eq!(
            response_bytes(&EstateOutcome::Ran(EstateAction::TeleportHomeAll)),
            SUCCESS_XML
        );
    }

    // ---------- the transport layer ----------

    /// One region over the shipped defaults with the `[Estates]` section the
    /// caller chooses, the shape `config.rs`'s own tests build.
    fn region_config(estates: &str) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:9000\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:9000\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:9000\n\
             [Map]\nGenerateMaptiles=false\n{estates}"
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000663\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        RegionConfig::from_configs(&server, &regions).unwrap()
    }

    /// A serving task that stops with the test that started it, the guard
    /// `currency.rs`'s tests carry under the same name.
    struct Server(tokio::task::JoinHandle<()>);

    impl Drop for Server {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    /// The wiring `serve` calls, driven over a real listener: `attach`'s
    /// route plus the estate router, and the base URL to post to. The
    /// handler `attach` answers beside the router (Q664) is the route's own
    /// state here; the raise's use of it is `estate_messages`' and the
    /// dispatch harness's. The connector is `None` — these rows are the
    /// route's answers, which the connector's two receive-side legs (the
    /// known-covenant record and the message post) do not change; the legs
    /// themselves are [`serving_with`]'s rows, over a built connector.
    async fn serving(config: &RegionConfig, frame: Option<Arc<TerrainFrame>>) -> (String, Server) {
        serving_with(config, frame, None).await
    }

    /// [`serving`] with a connector the handler holds (Q725). The caller keeps
    /// the inbox, so a queued job is observable and the route's answer stays
    /// the route's: neither leg changes what the pin's handler answers.
    async fn serving_with(
        config: &RegionConfig,
        frame: Option<Arc<TerrainFrame>>,
        connector: Option<Arc<EstateConnector>>,
    ) -> (String, Server) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hub = ServerTeleportHub::new();
        let (app, _raise) = attach(Router::new(), config, frame.as_ref(), &hub, connector);
        let handle = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (base, Server(handle))
    }

    /// The enabled config these tests post with.
    fn enabled_config() -> RegionConfig {
        region_config("[Estates]\nToken=secret\n")
    }

    /// A frame holding the model with one live estate id, installed before
    /// any request reads it.
    async fn frame_with_estate(estate_id: u32, covenant: Uuid) -> Arc<TerrainFrame> {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let model = ferroan_scene::region_info::RegionInfoModel {
            estate: EstateInfo {
                estate_id,
                ..Default::default()
            },
            settings: ferroan_scene::region_info::RegionInfoSettings {
                covenant,
                ..Default::default()
            },
            ..Default::default()
        };
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// One seated root viewer: attached and arrived — the arrival is what
    /// makes the presence a root (`arrive_at_rest` holds no actor until it
    /// runs, and `is_child` reads the hold), and the handler's gate and the
    /// alert walk both read it. The answer is the viewer's feed.
    async fn seat(frame: &TerrainFrame, agent: Uuid) -> Arc<ferroan_scene::terse::ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Estate".to_owned(),
                last_name: "Resident".to_owned(),
                title: String::new(),
                visual_params: vec![1, 2, 3],
                texture: vec![4, 5],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        frame
            .arrive(
                agent,
                Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                [1.0, 0.0, 0.0],
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        feed
    }

    /// The agent alerts a feed holds, in queue order.
    fn alerts(feed: &ferroan_scene::terse::ViewerFeed) -> Vec<String> {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::AgentAlert(message) => Some(message),
                _ => None,
            })
            .collect()
    }

    /// A recording teleport sink installed on the frame: every `(agent, spec)`
    /// the handler's door call reaches, in order.
    async fn recording_sink(frame: &TerrainFrame) -> Arc<Mutex<Vec<(Uuid, ServerTeleport)>>> {
        let recorded: Arc<Mutex<Vec<(Uuid, ServerTeleport)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink: ServerTeleportSender = {
            let recorded = Arc::clone(&recorded);
            Arc::new(move |agent: Uuid, spec: ServerTeleport| {
                recorded
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push((agent, spec));
                true
            })
        };
        frame
            .set_server_teleport_sender(sink)
            .unwrap()
            .wait()
            .await
            .unwrap();
        recorded
    }

    /// The five methods over the real route with no scene behind it: the pin
    /// registers the handler before any `AddRegion` (`Initialise` 94–95), and
    /// every loop over an empty scene list runs zero times, so each parsed
    /// method answers the True document — bytes for bytes — under the 200 set
    /// at 66, with the connection closed (59) and no content type.
    #[tokio::test]
    async fn the_five_methods_answer_the_pins_documents_over_the_real_route() {
        let config = enabled_config();
        let (base, _server) = serving(&config, None).await;
        let client = reqwest::Client::new();
        for body in [
            format!(
                "METHOD=update_covenant&TOKEN={TOKEN}&CovenantID={}&EstateID=120",
                id(0xc0)
            ),
            format!("METHOD=update_estate&TOKEN={TOKEN}&EstateID=120"),
            format!(
                "METHOD=estate_message&TOKEN={TOKEN}&FromID={}&FromName=Bob&Message=hi&EstateID=120",
                id(0xb1)
            ),
            format!(
                "METHOD=teleport_home_one_user&TOKEN={TOKEN}&PreyID={}&EstateID=120",
                id(0xb2)
            ),
            format!("METHOD=teleport_home_all_users&TOKEN={TOKEN}&EstateID=120"),
        ] {
            let response = client
                .post(format!("{base}{ESTATE_PATH}"))
                .body(body.clone())
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK, "{body}");
            assert_eq!(
                response.headers().get("connection").map(|v| v.as_bytes()),
                Some("close".as_bytes()),
                "KeepAlive = false on every answer (59)"
            );
            assert!(
                response.headers().get("content-type").is_none(),
                "the pin's handler sets no content type"
            );
            let bytes = response.bytes().await.unwrap();
            assert_eq!(bytes.as_ref(), SUCCESS_XML, "{body}");
        }
    }

    /// The statuses: a non-POST is the 404 at 60–64 with no body, and the one
    /// refusal Ferroan adds — a body past `estate.body-bytes` — is the 413 the
    /// sibling form surface answers, reported under its own id.
    #[tokio::test]
    async fn the_statuses_are_the_pins_and_the_bound_is_413() {
        let config = enabled_config();
        let (base, _server) = serving(&config, None).await;
        let client = reqwest::Client::new();
        let response = client
            .get(format!("{base}{ESTATE_PATH}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
        assert_eq!(
            response.headers().get("connection").map(|v| v.as_bytes()),
            Some("close".as_bytes()),
            "the 404 closes the connection too"
        );
        assert!(
            response.bytes().await.unwrap().is_empty(),
            "the 404 carries no body"
        );

        let over = vec![b'a'; ESTATE_BODY_BYTES + 1];
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(over)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            reqwest::StatusCode::PAYLOAD_TOO_LARGE,
            "the bound refuses a longer body before the parse"
        );
        // Exactly the bound is read and answered whatever the parse earns.
        let at_bound = format!(
            "METHOD=update_estate&TOKEN={TOKEN}&EstateID=120{} ",
            "x".repeat(ESTATE_BODY_BYTES - 47)
        );
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(at_bound)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            reqwest::StatusCode::OK,
            "a body of exactly the bound is read"
        );
        let bytes = response.bytes().await.unwrap();
        assert_eq!(
            bytes.as_ref(),
            FAILURE_XML,
            "the padded field refuses the parse"
        );
    }

    /// No configured token refuses every request — the handler's own token
    /// failure, 200 and False, not an error status — the empty `TOKEN=` field
    /// included, because the published default is not shipped (section 5 Q16).
    #[tokio::test]
    async fn without_a_token_every_request_is_refused() {
        let config = region_config("[Estates]\nPort=8008\n");
        assert_eq!(config.estates.token, None, "no Token key: none configured");
        let (base, _server) = serving(&config, None).await;
        let response = reqwest::Client::new()
            .post(format!("{base}{ESTATE_PATH}"))
            .body("METHOD=update_estate&TOKEN=&EstateID=120")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let bytes = response.bytes().await.unwrap();
        assert_eq!(bytes.as_ref(), FAILURE_XML);
    }

    /// The empty configured token matches the empty `TOKEN=` field, and only
    /// it: `GetString`'s empty value is `Some("")`, the ordinal comparison the
    /// pin's is.
    #[tokio::test]
    async fn an_empty_configured_token_matches_an_empty_field() {
        let config = region_config("[Estates]\nToken=\n");
        assert_eq!(config.estates.token.as_deref(), Some(""));
        let (base, _server) = serving(&config, None).await;
        let client = reqwest::Client::new();
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body("METHOD=update_estate&TOKEN=&EstateID=120")
            .send()
            .await
            .unwrap();
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body("METHOD=update_estate&TOKEN=secret&EstateID=120")
            .send()
            .await
            .unwrap();
        assert_eq!(response.bytes().await.unwrap().as_ref(), FAILURE_XML);
    }

    /// The pin's `StreamReader` decodes UTF-8 with replacement and drops one
    /// leading byte-order mark: a BOM-prefixed body parses, a trimmed body
    /// parses, and a bad byte becomes the replacement character — which lands
    /// in the field that carries it and refuses that field's parse.
    #[tokio::test]
    async fn the_reader_leaves_a_bom_and_a_lossy_decode() {
        let config = enabled_config();
        let (base, _server) = serving(&config, None).await;
        let client = reqwest::Client::new();
        let bom = format!("\u{feff}METHOD=update_estate&TOKEN={TOKEN}&EstateID=120\r\n");
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(bom)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.bytes().await.unwrap().as_ref(),
            SUCCESS_XML,
            "the mark is dropped and the body parses"
        );
        let mut lossy = format!("METHOD=update_estate&TOKEN={TOKEN}&EstateID=12").into_bytes();
        lossy.push(0xff);
        lossy.push(b'0');
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(lossy)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            reqwest::StatusCode::OK,
            "the 200 was set at 66 before the read"
        );
        assert_eq!(
            response.bytes().await.unwrap().as_ref(),
            FAILURE_XML,
            "the replacement character fails Int32.TryParse"
        );
    }

    /// The fixture's three raw-byte rows over the real transport: the pin's
    /// own reader answered the recorded replies to a wire body carrying 0xFF,
    /// and `handle` must answer the pin's bytes over the same wire — the
    /// decode-expansion row included, where a port charging the parser the
    /// wire bound answers False where the pin's uncapped parse answers True.
    /// The fixture's decision-level test runs the parsed text; this runs the
    /// decode and the transport, so a port that refused an invalid byte — or
    /// a pin that did — would not match either layer.
    #[tokio::test]
    async fn the_recorded_raw_byte_rows_answer_over_the_transport() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/estate-handler/cases.json");
        let value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("the fixture reads"))
                .expect("the fixture is JSON");
        let config = enabled_config();
        let (base, _server) = serving(&config, None).await;
        let client = reqwest::Client::new();
        let mut compared = 0_usize;
        for case in value["cases"].as_array().expect("the cases array") {
            let Some(hex) = case["body_hex"].as_str() else {
                continue;
            };
            let name = case["name"].as_str().expect("a case without a name");
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("the hex decodes"))
                .collect();
            let response = client
                .post(format!("{base}{ESTATE_PATH}"))
                .body(bytes)
                .send()
                .await
                .unwrap();
            assert_eq!(
                response.status().as_u16(),
                case["status"].as_i64().expect("a status") as u16,
                "{name}: the status differs from the pin's"
            );
            assert_eq!(
                response.headers().get("connection").map(|v| v.as_bytes()),
                Some("close".as_bytes()),
                "{name}: KeepAlive = false on every answer (59)"
            );
            let reply = response.bytes().await.unwrap();
            assert_eq!(
                reply.as_ref(),
                case["reply"].as_str().expect("a reply").as_bytes(),
                "{name}: the reply bytes differ from the pin's"
            );
            compared += 1;
        }
        // The count guard: the three raw-byte rows are this test's whole
        // measurement, and a fixture that lost them must not read as green
        // over zero rows.
        assert!(compared >= 3, "only {compared} raw-byte rows compared");
    }

    /// A region naming another handler registers no route: `Initialise`
    /// returns at 77 before the registration, and a request to the path
    /// reaches whatever else the server has — here the router's own 404, with
    /// none of the handler's answers. The disabled section is not validated:
    /// an unparsable `Port` behind another handler's name does not stop
    /// startup.
    #[tokio::test]
    async fn a_region_naming_another_handler_serves_no_route() {
        let config = region_config(
            "[Estates]\nEstateCommunicationsHandler=SomeOtherModule\nPort=not-an-int\nToken=secret\n",
        );
        assert!(!config.estates.enabled);
        let (base, _server) = serving(&config, None).await;
        let response = reqwest::Client::new()
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!("METHOD=update_estate&TOKEN={TOKEN}&EstateID=120"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
        assert!(
            response.headers().get("connection").map(|v| v.as_bytes()) != Some("close".as_bytes()),
            "the handler's own 404 closes the connection; the router's fallback does not"
        );
    }

    // ---------- the actions over a real frame ----------

    /// `estate_message` end to end: the live model's estate id, the request's,
    /// the alert walk. A matching request answers True and alerts every root;
    /// a stranger's answers True over a loop that matched nothing, and alerts
    /// no one — the pin's NoMatch leg.
    #[tokio::test]
    async fn estate_message_alerts_the_roots_only_of_the_matching_estate() {
        let frame = frame_with_estate(120, Uuid::nil()).await;
        let first = id(0x6631);
        let second = id(0x6632);
        let first_feed = seat(&frame, first).await;
        let second_feed = seat(&frame, second).await;
        let config = enabled_config();
        let (base, _server) = serving(&config, Some(Arc::clone(&frame))).await;
        let client = reqwest::Client::new();

        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!(
                "METHOD=estate_message&TOKEN={TOKEN}&FromID={}&FromName=Bob&Message=the+estate+meeting&EstateID=120",
                id(0xb1)
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        assert_eq!(alerts(&first_feed), vec!["the estate meeting".to_owned()]);
        assert_eq!(alerts(&second_feed), vec!["the estate meeting".to_owned()]);

        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!(
                "METHOD=estate_message&TOKEN={TOKEN}&FromID={}&FromName=Bob&Message=stranger&EstateID=121",
                id(0xb1)
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.bytes().await.unwrap().as_ref(),
            SUCCESS_XML,
            "NoMatch still answers True"
        );
        assert!(
            alerts(&first_feed).is_empty(),
            "a stranger's message alerts no one"
        );
        assert!(alerts(&second_feed).is_empty());
    }

    /// The two home methods end to end: the presence gate, the door call per
    /// target, and the True answers. The sink records what the frame's rule
    /// was offered — the pre-start rides the seat (circuit and hub tests), and
    /// with no seat open here it is silently dropped, as the pin's null client
    /// leg is.
    #[tokio::test]
    async fn teleport_home_walks_the_door_behind_the_presence_gate() {
        let frame = frame_with_estate(120, Uuid::nil()).await;
        let prey = id(0x6641);
        let other = id(0x6642);
        seat(&frame, prey).await;
        seat(&frame, other).await;
        let recorded = recording_sink(&frame).await;
        let config = enabled_config();
        let (base, _server) = serving(&config, Some(Arc::clone(&frame))).await;
        let client = reqwest::Client::new();
        let post = |body: String| {
            let client = client.clone();
            let base = base.clone();
            async move {
                client
                    .post(format!("{base}{ESTATE_PATH}"))
                    .body(body)
                    .send()
                    .await
                    .unwrap()
            }
        };

        // One prey, matching estate: the door carries the seated prey's Home.
        let response = post(format!(
            "METHOD=teleport_home_one_user&TOKEN={TOKEN}&PreyID={prey}&EstateID=120"
        ))
        .await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        assert_eq!(
            recorded.lock().unwrap().as_slice(),
            [(prey, ServerTeleport::Home)].as_slice(),
            "the seated prey's Home, through the door"
        );
        recorded.lock().unwrap().clear();

        // An unknown prey: the gate refuses, True over nothing sent.
        let response = post(format!(
            "METHOD=teleport_home_one_user&TOKEN={TOKEN}&PreyID={}&EstateID=120",
            id(0x6643)
        ))
        .await;
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        assert!(
            recorded.lock().unwrap().is_empty(),
            "an absent prey sends nothing"
        );

        // A stranger's estate id: the loop matches nothing, True over nothing.
        let response = post(format!(
            "METHOD=teleport_home_one_user&TOKEN={TOKEN}&PreyID={prey}&EstateID=121"
        ))
        .await;
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        assert!(
            recorded.lock().unwrap().is_empty(),
            "a stranger's estate sends nothing"
        );

        // All users: every root, in viewer order.
        let response = post(format!(
            "METHOD=teleport_home_all_users&TOKEN={TOKEN}&EstateID=120"
        ))
        .await;
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        assert_eq!(
            recorded.lock().unwrap().as_slice(),
            [(prey, ServerTeleport::Home), (other, ServerTeleport::Home),].as_slice(),
            "the root walk in viewer order"
        );
    }

    /// `update_estate`'s reload, end to end, over a store that answers no row:
    /// the pin's data layer constructs a fresh `EstateSettings` on every store
    /// when the row reads nothing, and 6327 installs it — the live estate
    /// keeps the defaults, the settings half keeps its live values, and the
    /// answer is True.
    #[tokio::test]
    async fn update_estate_reloads_the_stored_row_into_the_live_model() {
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-reload");
        let absent = dir.path().join("absent.db");
        // The connection string is quoted the way an ini carries it: `;`
        // opens a Nini comment outside quotes, and the reader follows Nini
        // (`crates/ferroan-config/src/parse.rs` 420), as the pin's does.
        let config = region_config(&format!(
            "[Estates]\nToken={TOKEN}\n[EstateDataStore]\nConnectionString=\"Data Source={};Version=3\"\n",
            absent.display()
        ));
        assert!(config.estate_store.is_some());
        assert_eq!(config.estate_kind, Some(ObjectStoreKind::Sqlite));
        let frame = frame_with_estate(120, id(0xc0)).await;
        let (base, _server) = serving(&config, Some(Arc::clone(&frame))).await;
        let response = reqwest::Client::new()
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!("METHOD=update_estate&TOKEN={TOKEN}&EstateID=120"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        let (live, _) = frame.region_info_state().unwrap().wait().await.unwrap();
        assert_eq!(
            live.estate,
            EstateInfo::default(),
            "the fresh EstateSettings the pin's store constructs"
        );
        assert_eq!(
            live.settings.covenant,
            id(0xc0),
            "the settings half keeps its live values"
        );
    }

    /// A store that cannot be read takes the Err leg: the pin's SQLite `DoLoad`
    /// catches the throw and answers the fresh settings, and the handler
    /// answers True over them — the PostgreSQL and MySQL legs' throw diverges
    /// (the found doc records it), and Ferroan's one behavior is the SQLite's.
    #[tokio::test]
    async fn a_store_that_cannot_be_read_keeps_the_fresh_defaults() {
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-broken");
        let broken = dir.path().join("broken.db");
        std::fs::write(&broken, b"this is not a SQLite database").unwrap();
        let config = region_config(&format!(
            "[Estates]\nToken={TOKEN}\n[EstateDataStore]\nConnectionString=\"Data Source={};Version=3\"\n",
            broken.display()
        ));
        let frame = frame_with_estate(120, Uuid::nil()).await;
        let (base, _server) = serving(&config, Some(Arc::clone(&frame))).await;
        let response = reqwest::Client::new()
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!("METHOD=update_estate&TOKEN={TOKEN}&EstateID=120"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(
            response.bytes().await.unwrap().as_ref(),
            SUCCESS_XML,
            "the SQLite leg logs and answers the fresh settings"
        );
        let (live, _) = frame.region_info_state().unwrap().wait().await.unwrap();
        assert_eq!(live.estate, EstateInfo::default());
    }

    /// `update_covenant`'s write over the real route: the cast value reaches
    /// the frame request, the filter writes a matching estate's covenant and
    /// leaves a stranger's alone, and both answer True.
    #[tokio::test]
    async fn update_covenant_writes_only_a_matching_estates_covenant() {
        let frame = frame_with_estate(120, Uuid::nil()).await;
        let config = enabled_config();
        let (base, _server) = serving(&config, Some(Arc::clone(&frame))).await;
        let client = reqwest::Client::new();
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!(
                "METHOD=update_covenant&TOKEN={TOKEN}&CovenantID={}&EstateID=121",
                id(0xc1)
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        let (live, _) = frame.region_info_state().unwrap().wait().await.unwrap();
        assert_eq!(
            live.settings.covenant,
            Uuid::nil(),
            "a stranger writes nothing"
        );
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!(
                "METHOD=update_covenant&TOKEN={TOKEN}&CovenantID={}&EstateID=120",
                id(0xc1)
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        let (live, _) = frame.region_info_state().unwrap().wait().await.unwrap();
        assert_eq!(live.settings.covenant, id(0xc1));
    }

    /// The receive side's known-covenant record (Q725), end to end over the
    /// real route: `update_covenant`'s write runs the frame's
    /// `SetLocalCovenant`, whose bool answer is what tells the handler the
    /// estate matched, and the handler then records the covenant as known
    /// (`EstateModule.cs` 200-201, the `m_knownCovenants` write the pin's
    /// `SetLocalCovenant` makes). The witness is the dedup that follows: a
    /// trigger of the covenant just received queues nothing, because the
    /// record says the estate already knows it, while a trigger of a different
    /// one queues the post. Nothing posts on the receive itself — the pin's
    /// handler calls the dialog module directly and fires no event.
    #[tokio::test]
    async fn the_received_covenant_is_recorded_known_and_dedups_the_next_trigger() {
        let frame = frame_with_estate(120, Uuid::nil()).await;
        let config = enabled_config();
        let (connector, mut inbox) = connector_with(Arc::clone(&frame), config.id);
        let (base, _server) = serving_with(
            &config,
            Some(Arc::clone(&frame)),
            Some(Arc::clone(&connector)),
        )
        .await;
        let client = reqwest::Client::new();
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!(
                "METHOD=update_covenant&TOKEN={TOKEN}&CovenantID={}&EstateID=120",
                id(0xc1)
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        let (live, _) = frame.region_info_state().unwrap().wait().await.unwrap();
        assert_eq!(live.settings.covenant, id(0xc1));
        assert!(
            inbox.try_recv().is_err(),
            "the receive side posts nothing, as the pin's handler does not"
        );

        // The record is what the trigger dedups against: the covenant the
        // route just wrote is known, so raising it again queues nothing.
        connector.on_region_info_change().await.unwrap();
        assert!(
            inbox.try_recv().is_err(),
            "the received covenant is already known to the estate"
        );

        // A covenant the model does not carry as known is not deduped, and the
        // job names the live estate and the new covenant (177, 183).
        let mut model = frame.region_info_state().unwrap().wait().await.unwrap().0;
        model.settings.covenant = id(0xc2);
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        connector.on_region_info_change().await.unwrap();
        assert_eq!(
            inbox.try_recv().expect("a changed covenant posts"),
            SendJob::UpdateCovenant {
                estate_id: 120,
                covenant: id(0xc2)
            }
        );
    }

    /// The refused write records nothing (Q725), the gate the row above only
    /// implies. A stranger's estate id makes the frame's filter answer false
    /// (`EstateModule.cs` 192–203, the bool the handler reads), and the
    /// known-covenant record hangs on that bool, so the covenant the request
    /// carried is not noted as known. The witness is the trigger that follows:
    /// it still queues the model's own covenant under the live estate
    /// (`EstateModule.cs` 176–184, the dedup at 176–179), which a record made
    /// on the false arm would have inserted and deduped away. The request
    /// carries the covenant the model already holds, and that is the whole
    /// point of the row: with any other covenant the trigger queues either way
    /// and the record is unobservable, so the two outcomes differ by exactly
    /// the one insert.
    #[tokio::test]
    async fn a_refused_covenant_write_records_nothing_and_the_trigger_still_sends() {
        let frame = frame_with_estate(120, id(0xc1)).await;
        let config = enabled_config();
        let (connector, mut inbox) = connector_with(Arc::clone(&frame), config.id);
        let (base, _server) = serving_with(
            &config,
            Some(Arc::clone(&frame)),
            Some(Arc::clone(&connector)),
        )
        .await;
        let client = reqwest::Client::new();
        let response = client
            .post(format!("{base}{ESTATE_PATH}"))
            .body(format!(
                "METHOD=update_covenant&TOKEN={TOKEN}&CovenantID={}&EstateID=121",
                id(0xc1)
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.bytes().await.unwrap().as_ref(), SUCCESS_XML);
        let (live, _) = frame.region_info_state().unwrap().wait().await.unwrap();
        assert_eq!(
            (live.estate.estate_id, live.settings.covenant),
            (120, id(0xc1)),
            "the stranger's write landed on neither the estate nor the covenant"
        );
        assert!(
            inbox.try_recv().is_err(),
            "the receive side posts nothing, as the pin's handler does not"
        );

        // Nothing was recorded, so the model's own covenant is still not known
        // to the estate and the trigger sends it (177, 183).
        connector.on_region_info_change().await.unwrap();
        assert_eq!(
            inbox
                .try_recv()
                .expect("a refused write recorded no covenant to dedup against"),
            SendJob::UpdateCovenant {
                estate_id: 120,
                covenant: id(0xc1)
            }
        );
    }

    /// `OnEstateMessage`'s local half: `FindScene`'s null leg answers false
    /// for another region's event and for a process holding no scene; a
    /// matching event notifies the one scene's roots and answers true. The
    /// estate filter is degenerate here — one process is one region — and the
    /// found doc records that rather than a test with several scenes.
    #[tokio::test]
    async fn on_estate_message_filters_on_the_region_and_notifies_the_roots() {
        let region = id(0x663);
        let config = enabled_config();
        assert_eq!(config.id, region);

        // No scene at all: the null leg.
        let handler = EstateHandler {
            frame: None,
            hub: ServerTeleportHub::new(),
            token: Some(TOKEN.to_owned()),
            estate_store: None,
            estate_kind: None,
            region_id: region,
            connector: None,
        };
        assert!(
            !handler
                .on_estate_message(region, id(0xb1), "Bob", "hi")
                .await
        );

        // A scene: another region's event finds no scene; this region's does.
        let frame = frame_with_estate(120, Uuid::nil()).await;
        let viewer = id(0x6651);
        let feed = seat(&frame, viewer).await;
        let handler = EstateHandler {
            frame: Some(Arc::clone(&frame)),
            hub: ServerTeleportHub::new(),
            token: Some(TOKEN.to_owned()),
            estate_store: None,
            estate_kind: None,
            region_id: region,
            connector: None,
        };
        assert!(
            !handler
                .on_estate_message(id(0x999), id(0xb1), "Bob", "hi")
                .await,
            "another region's event finds no scene here"
        );
        assert!(alerts(&feed).is_empty());
        assert!(
            handler
                .on_estate_message(region, id(0xb1), "Bob", "the meeting starts")
                .await
        );
        assert_eq!(alerts(&feed), vec!["the meeting starts".to_owned()]);
    }

    /// The estate message's post (Q725), over the handler the route and the
    /// raise share: the local half runs first and the connector queues the
    /// post after it (`EstateModule.cs` 235–236), carrying the sender's id and
    /// the two text fields as the packet gave them. Another region's event
    /// finds no scene and posts nothing, the `FindScene` leg above.
    #[tokio::test]
    async fn the_estate_message_posts_after_the_local_delivery() {
        let frame = frame_with_estate(120, Uuid::nil()).await;
        let config = enabled_config();
        let (connector, mut inbox) = connector_with(Arc::clone(&frame), config.id);
        let handler = handler(
            &config,
            Some(&frame),
            &ServerTeleportHub::new(),
            Some(connector),
        )
        .expect("the module is on and the token is set");
        let from = id(0xb1);
        assert!(
            handler
                .on_estate_message(config.id, from, "Bob", "the meeting starts")
                .await
        );
        assert_eq!(
            inbox.try_recv().expect("the handler posted"),
            SendJob::EstateMessage {
                estate_id: 120,
                from_id: from,
                from_name: "Bob".to_owned(),
                message: "the meeting starts".to_owned(),
            },
            "the post carries the live estate and the sender the packet gave"
        );
        assert!(inbox.try_recv().is_err(), "one message, one post");

        assert!(
            !handler
                .on_estate_message(id(0x999), from, "Bob", "hi")
                .await,
            "another region's event finds no scene here"
        );
        assert!(inbox.try_recv().is_err(), "and posts nothing");
    }

    // ---------- Q726's viewer raises ----------

    /// [`EstateHandler::raise_home_all`] and [`EstateHandler::raise_home_one`]'s
    /// wiring: the enabled handler over a frame holding one live estate, a
    /// connector whose queue the row holds, a recording sink on the frame's
    /// teleport door, and the simulation state the kick leg takes. The
    /// connector has no worker over it, so a queued job stays queued and the
    /// inbox is the post's only readout — the shape
    /// [`crate::estate_connector::connector_with`] documents.
    struct Raiser {
        handler: Arc<EstateHandler>,
        simulation: SimulationState,
        frame: Arc<TerrainFrame>,
        recorded: Arc<Mutex<Vec<(Uuid, ServerTeleport)>>>,
        inbox: mpsc::Receiver<SendJob>,
    }

    async fn raiser(estate_id: u32) -> Raiser {
        let config = enabled_config();
        let frame = frame_with_estate(estate_id, Uuid::nil()).await;
        let (connector, inbox) = connector_with(Arc::clone(&frame), config.id);
        let recorded = recording_sink(&frame).await;
        let handler = handler(
            &config,
            Some(&frame),
            &ServerTeleportHub::new(),
            Some(connector),
        )
        .expect("the enabled config builds a handler");
        // Nothing admits an agent in these rows, so the receiving end is not
        // held: `SimulationState::new` only stores the sender, and the kick leg's
        // own wire effect — the `KickUser` the circuit forwards — is the harness
        // row's, which seats a real session.
        let (agents, _accepted) = mpsc::channel(4);
        let simulation = SimulationState::new(
            &config,
            ferroan_client::CapsRegistry::new("http://127.0.0.1:9").unwrap(),
            agents,
        );
        Raiser {
            handler,
            simulation,
            frame,
            recorded,
            inbox,
        }
    }

    /// `teleporthomeallusers` (`EstateModule.cs` 281–312): every root presence of
    /// this region goes home through the shared leg (298–301), then the estate's
    /// other regions are asked with the live estate id (311). The pin's second
    /// `TeleportClientHome` at 302 is the double-call bug recorded under
    /// `docs/tranquillity-bugs/` and is not reproduced, so one home leg per
    /// avatar is the expectation, in the viewer order the walk answers.
    #[tokio::test]
    async fn the_all_users_raise_walks_every_root_then_posts_the_estate() {
        let mut raiser = raiser(120).await;
        let prey = id(0x6641);
        let other = id(0x6642);
        seat(&raiser.frame, prey).await;
        seat(&raiser.frame, other).await;

        raiser.handler.raise_home_all().await;

        assert_eq!(
            raiser.recorded.lock().unwrap().as_slice(),
            [(prey, ServerTeleport::Home), (other, ServerTeleport::Home)].as_slice(),
            "the root walk in viewer order, one home leg each"
        );
        assert!(
            matches!(
                raiser.inbox.try_recv(),
                Ok(SendJob::TeleportHomeAllUsers { estate_id: 120 })
            ),
            "the post carries the live estate id, as 311's call does"
        );
        assert!(raiser.inbox.try_recv().is_err(), "one raise, one post");
    }

    /// The all-users post runs whatever the local walk found (311, which sits
    /// after the loop and outside it): a region holding no root presence still
    /// asks the estate's other regions, so a raise that answered early on an
    /// empty walk would leave them out.
    #[tokio::test]
    async fn the_all_users_raise_posts_the_estate_with_no_root_here() {
        let mut raiser = raiser(120).await;

        raiser.handler.raise_home_all().await;

        assert!(
            raiser.recorded.lock().unwrap().is_empty(),
            "no root presence, so the loop at 298 sends nothing"
        );
        assert!(
            matches!(
                raiser.inbox.try_recv(),
                Ok(SendJob::TeleportHomeAllUsers { estate_id: 120 })
            ),
            "the post at 311 runs unconditionally"
        );
    }

    /// `teleporthomeuser` for a prey no local scene took (`EstateModule.cs`
    /// 239–279): the home leg belongs to the local branch (258–274) and does not
    /// run, and the estate's other regions are asked with the prey's id (278).
    #[tokio::test]
    async fn the_one_user_raise_asks_the_estate_for_a_prey_no_root_holds() {
        let mut raiser = raiser(120).await;
        let prey = id(0x6643);

        raiser
            .handler
            .raise_home_one(&raiser.simulation, prey, false)
            .await;

        assert!(
            raiser.recorded.lock().unwrap().is_empty(),
            "the prey is not a root presence here, so no home leg runs"
        );
        match raiser.inbox.try_recv() {
            Ok(SendJob::TeleportHomeOneUser {
                estate_id,
                prey: asked,
            }) => {
                assert_eq!(estate_id, 120, "the live estate id");
                assert_eq!(asked, prey, "the prey the raise was given");
            }
            other => panic!("the one-user home post, got {other:?}"),
        }
        assert!(raiser.inbox.try_recv().is_err(), "one raise, one post");
    }

    /// The same raise for a prey this region holds (258): the home leg runs and
    /// the method returns (274), so the estate is not asked. With the override's
    /// `kick` set — `kickestate`, whose kick and close are 260–261 — the prey is
    /// kicked instead and still takes no home leg; the `KickUser` that leg puts
    /// on the wire is the harness's row, which seats a real session for it.
    #[tokio::test]
    async fn the_one_user_raise_takes_a_local_prey_home_or_kicks_it_out() {
        let mut raiser = raiser(120).await;
        let prey = id(0x6644);
        seat(&raiser.frame, prey).await;

        // `kickestate`: the kick branch, which sends no home leg.
        raiser
            .handler
            .raise_home_one(&raiser.simulation, prey, true)
            .await;
        assert!(
            raiser.recorded.lock().unwrap().is_empty(),
            "the kick branch returns without the home leg at 265–266"
        );
        assert!(
            raiser.inbox.try_recv().is_err(),
            "the local branch returns at 274, so the estate is not asked"
        );

        // `teleporthomeuser`: the home leg, and the same return.
        raiser
            .handler
            .raise_home_one(&raiser.simulation, prey, false)
            .await;
        assert_eq!(
            raiser.recorded.lock().unwrap().as_slice(),
            [(prey, ServerTeleport::Home)].as_slice(),
            "the seated prey's Home through the door"
        );
        assert!(
            raiser.inbox.try_recv().is_err(),
            "and the estate is still not asked"
        );
    }

    /// The `prey.IsZero()` guard (241), made ahead of the gate, the scene read
    /// and the post alike: a nil prey is the pin's silent return, so nothing
    /// goes home and the estate is not asked for a prey no one named.
    #[tokio::test]
    async fn a_nil_prey_raise_is_the_pins_silence() {
        let mut raiser = raiser(120).await;

        raiser
            .handler
            .raise_home_one(&raiser.simulation, Uuid::nil(), false)
            .await;

        assert!(
            raiser.recorded.lock().unwrap().is_empty(),
            "no home leg for an unnamed prey"
        );
        assert!(
            raiser.inbox.try_recv().is_err(),
            "the guard at 241 is ahead of the post at 278"
        );
    }
}
