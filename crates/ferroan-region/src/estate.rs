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
//     216–237)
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
//! `fixtures/estate-handler` record the pin's own answers for both halves'
//! shared inputs (the parse, the field verdicts, the comparison and the reply
//! bytes), written by the http oracle's estate cases and compared by
//! `tests/estate_handler_fixtures.rs`.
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
/// bounds nothing; the port's default 4,096 (`http.fields`) sits **below** the
/// largest field count the body bound admits — the shortest stored field is
/// three bytes, so 16,384 bytes hold 5,462 — and a field-count refusal the pin
/// cannot produce would answer where the pin parses. The cap therefore sits
/// above any body the transport reads, and the byte bound is the reachable
/// one.
const PARSE_FIELD_CAP: usize = 8192;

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
    /// `SetLocalCovenant((uint)EstateID, CovenantID)` (260): the cast value,
    /// the covenant, and whether this region's estate matches it — the write
    /// `EstateModule.cs` 196–201 runs, memory-only.
    SetLocalCovenant {
        estate_id: u32,
        covenant: Uuid,
        wrote: bool,
    },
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
    let parsed = match parse_query_string_limited(body.trim(), ESTATE_BODY_BYTES, PARSE_FIELD_CAP) {
        Ok(parsed) => parsed,
        // Unreachable: the transport bounds the body at ESTATE_BODY_BYTES and
        // PARSE_FIELD_CAP sits above the largest field count that bound
        // admits, so neither cap can fire on what the transport reads. A parse
        // the pin cannot fail is answered as the pin answers an unparsable
        // request: False.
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
            // 260: the handler casts and calls; the filter is
            // SetLocalCovenant's own — `uint` against `uint` (196) — so the
            // cast value is what compares, and a negative request wraps to a
            // large `uint` and can match an estate id that high.
            let cast = estate_id as u32;
            EstateAction::SetLocalCovenant {
                estate_id: cast,
                covenant: *covenant_id,
                wrote: live.is_some_and(|id| id == cast),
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

/// What the `/estate` route needs at request time: the scene, the teleport
/// hub, the configured token and the estate store the reload reads. Built
/// once at startup beside [`crate::currency::attach`]'s call and shared by
/// every request through the router's state.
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
}

/// The startup wiring `serve` calls once, beside the currency routes
/// (`crates/ferroan-region/src/main.rs`): the `/estate` route when the module
/// is on, or nothing when `[Estates]` names another handler
/// (`EstateModule.cs` 74–77 returns before the registration at 94–95, and a
/// request to the path then reaches whatever else the server has — in
/// Ferroan the capability fallback's 404, as
/// [`crate::currency::routes`] documents for the money paths).
pub fn attach(
    app: Router,
    config: &RegionConfig,
    frame: Option<&Arc<TerrainFrame>>,
    hub: &ServerTeleportHub,
) -> Router {
    if !config.estates.enabled {
        // A disabled module registers no route: `Initialise` returns at 77
        // before the registration at 94–95, and the `Port` and `Token` reads
        // sit behind that return, so a disabled section is not validated and
        // its keys are not logged (the resolver gives it port 0 and no token).
        return app;
    }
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
    let handler = Arc::new(EstateHandler {
        frame: frame.cloned(),
        hub: hub.clone(),
        token: config.estates.token.clone(),
        estate_store: config.estate_store.clone(),
        estate_kind: config.estate_kind,
        region_id: config.id,
    });
    app.merge(
        Router::new()
            .route(ESTATE_PATH, any(handle))
            .with_state(handler),
    )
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
    // the strip the mark.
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
                ..
            } => {
                // `SetLocalCovenant`'s loop (EstateModule.cs 192–203): the
                // filter and the one memory-only assignment, which the frame
                // request runs on the frame thread. The bool it answers is the
                // `wrote` the decision computed; the handler reads neither, as
                // the pin's method answers void (190).
                if let Some(frame) = &self.frame {
                    match frame.set_local_covenant(estate_id, covenant) {
                        Ok(pending) => {
                            if let Err(error) = pending.wait().await {
                                tracing::warn!(
                                    "ferroan-region: the estate covenant was not written: {error}"
                                );
                            }
                        }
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
    /// the estate half of the live model replaced in place (6327).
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
        let estate = match open_stored_estate_on(connection, kind, self.region_id).await {
            Ok(Some(row)) => EstateInfo::from_stored(&row),
            // No row for this region. The pin's data layer answers a fresh
            // `EstateSettings` on every store — SQLite's `DoLoad` constructs
            // one and fills it from the reader when the row reads
            // (SQLiteEstateData.cs), PostgreSQL and MySQL likewise — so the
            // assignment at 6327 stores the defaults, and the region's live
            // estate keeps those.
            Ok(None) => EstateInfo::default(),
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
                EstateInfo::default()
            }
        };
        if let Some(frame) = &self.frame {
            match frame.swap_estate(estate) {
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

    /// The two home methods' teleport leg: the frame's target list (the
    /// presence gate for one prey, the root walk for all), then per target the
    /// pin's two calls in the pin's order — `SendTeleportStart(16)`
    /// (`EstateRequestHandler.cs` 162, 196; the flags are `ViaLocation`,
    /// `Constants.cs` 109–149) and `TeleportClientHome` (163, 197), whose
    /// result the handler ignores. Both ride the agent's seat queue in that
    /// order, so the viewer's packets are the pin's: the pre-start, then
    /// whatever the home resolution answers through the Q482c door.
    async fn teleport_home(&self, prey: Option<Uuid>) {
        let Some(frame) = &self.frame else {
            return;
        };
        let targets = match frame.estate_home_targets(prey) {
            Ok(pending) => match pending.wait().await {
                Ok(targets) => targets,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the estate teleport targets were not read: {error}"
                    );
                    return;
                }
            },
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate teleport targets were not read: {error}"
                );
                return;
            }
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

    /// `EstateModule.OnEstateMessage` (`EstateModule.cs` 216–237 at Pin10
    /// `7dbaf74dd6`), the local half (Q663): the estate message event's
    /// delivery to every scene of that estate in this process. The producer
    /// is Q664's — `TriggerEstateMessage` (2407–2410) fires the event from
    /// the viewer's `instantmessage`, and nothing raises it in Ferroan until
    /// that row lands — and the connector's post to the estate's other
    /// regions (235–236) is P5.17c's, with the dead `m_InInfoUpdate` guard
    /// around it recorded in the found doc.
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
    /// The two from-fields are carried for the signature the producer and the
    /// P5.17c connector need and never read here: the pin's
    /// `SendNotificationToUsersInRegion` drops both (`DialogModule.cs`
    /// 189–195), and the alert is the message alone.
    pub async fn on_estate_message(
        &self,
        event_region: Uuid,
        _from_id: Uuid,
        _from_name: &str,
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
        true
    }
}

/// One XML answer: the bytes, the closed connection (59), and no content
/// type — the pin's handler sets none, and `RawBuffer` goes out under
/// whatever the server's default is, which the connector reads for its
/// `IndexOf("true")` and nothing else (`EstateConnector.cs` 205–215).
fn xml_answer(body: &'static [u8]) -> Response {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        header::CONNECTION,
        header::HeaderValue::from_static("close"),
    );
    (StatusCode::OK, headers, body).into_response()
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
