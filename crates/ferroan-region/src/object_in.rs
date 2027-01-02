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
//   Source/OpenSim.Server.Handlers/Simulation/ObjectHandlers.cs (ProcessRequest
//     55–99, DoObjectPost 102–246, RespondWithBool 260–264, ReadIds 266–275)
//   Source/OpenSim.Server.Handlers/Simulation/Utils.cs (DeserializeJSONOSMap
//     78–101, falseStrBytes 44)
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Simulation/LocalSimulationConnector.cs
//     (GetScene 154–166, CreateObject 314–353 and 355–374, SupportsHeldCrossing
//     348–353, RecallObject 376–382, CrossingCompleted 384–391)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (m_allowScriptCrossings
//     230 and 1071, AllowScriptCrossings 6149–6153)
//   Source/OpenSim.Server.Handlers/Base/ControlPlaneAccess.cs (Authorize
//     98–117, read for the 403 the agent route already answers)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The OSD coercion rules — AsString, AsUUID and the Vector3.TryParse grammar
// the new_position read binds through — were measured on the shipped
// UtopiaSkye.OpenMetaverse 1.2.9 assemblies, the logs under the worktree's
// .scratch/probe-objectpost*, and are recorded in docs/found/Q78.md.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The inbound `CreateObject` (P2.10c, Q78): `POST /object/{id}/` from a
//! sending region, answered the way `ObjectSimpleHandler` answers it. The
//! route takes the whole POST the way the pin's handler does — the object id
//! in the path is decoration, `Utils.GetParams` being commented out
//! (`ObjectHandlers.cs` 67–74) — and hands the parsed job to the frame
//! thread, which runs the receiving gates and commits the group (D39,
//! [`TerrainFrame::incoming_create`]).
//!
//! The status map, `ObjectHandlers.cs` 55–99 and 102–264 at Pin10:
//!
//! * a non-`POST` method, 405 with no body;
//! * the script marker header or an untrusted peer, 403 with no body, as the
//!   agent route answers it;
//! * a body that will not parse as a JSON object, or that will not read at
//!   all — the pin's `DeserializeJSONOSMap` catches a failed read into the
//!   same null — 400 with `false`;
//! * a body past [`CROSS_IN_BYTES`], 413 with `false` — Ferroan's own bound
//!   (`region.cross-in-bytes`), the pin having none;
//! * an unknown `action`, 400 with no body;
//! * a `sog` that will not deserialize, 400 with no body: the pin's
//!   `FromXml2Format` returns null for malformed XML, for a document with no
//!   `SceneObjectPart` element and for a repeated part uuid, and the null
//!   fails `ExtraFromXmlString` with a NullReferenceException inside the
//!   handler's try, so every parse failure lands on this one shape;
//! * `supports_held`, `recall` and `complete`, 200 with the bool below;
//! * everything else, 200 with the raw `True` or `False` the sender's
//!   `CanonicalizeResults` reads.
//!
//! The three held-crossing actions answer the way D39 leaves them:
//! `supports_held` is always `False` (`EnableStandingRiderCrossing` is never
//! on), `recall` answers `True` when the destination names this region
//! (`RecallHeldObject` answers true when no hold exists, and Ferroan holds
//! nothing), and `complete` answers `True` likewise (the connector answers
//! true whenever the region is one of its scenes). A `hold_riders` list the
//! pin would hold the object for is refused `False` with a log: Ferroan has
//! no arrival hold, and taking the object in without its riders would split
//! the crossing.
//!
//! Four keys the pin reads have no counterpart here and are not read: the
//! destination coordinates and name (only `destination_uuid` reaches the
//! receiving path — `LocalSimulationConnector.CreateObject` looks the scene
//! up by region id), `modified` (`AddRestoredSceneObject` overwrites
//! `HasGroupChanged` to true on every admitted group) and the three
//! sample-age keys (Ferroan's engine does not apply a crossing sample age,
//! and `IncomingCreateObject` clears them again for such an engine). A
//! non-empty `state` is logged and dropped: the pin stores script state
//! through `SetState`, and Ferroan starts no scripts on arrival (Phase 4, as
//! every other add path), so the state has nowhere to go — the pin's own
//! failure path ignores it and continues, and so does this.
//!
//! Every reply carries the content type the C# stack sends when the handler
//! sets none (`OSHttpServer/HttpResponse.cs` 10 and 262): the fixture's
//! lowercase `utf-8` spelling is the capture extractor's own normalization —
//! `Message::parse` lowercases the header value before it writes the `.http`
//! file — not what the server put on the wire. The `Date`, `Content-Length`
//! and `Server` headers the stack adds are omitted, as every verified
//! Ferroan fixture reply omits them.

use std::io::Read;
use std::net::SocketAddr;
use std::sync::OnceLock;

use axum::{
    body::to_bytes,
    extract::{ConnectInfo, Request, State},
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use ferroan_diag::{self, Kind, REGION_CROSS_IN_BYTES, log_boundary, log_malformed, refuse};
use ferroan_scene::{
    IncomingCreate, IncomingCreateOutcome, ObjectGroup,
    arrival::{extra_from_xml_string, strict_uuid},
    from_xml2,
};
use flate2::read::GzDecoder;
use http_body_util::LengthLimitError;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::simulation::{SimulationState, is_gzip};

/// The largest inbound `CreateObject` body this handler reads
/// (`region.cross-in-bytes`, `docs/LIMITS.md`). The pin caps no inbound
/// object body; the ceiling mirrors the sender's `region.cross-post-bytes`
/// and the reader's `object.xml-bytes`, so the two ends of one crossing agree
/// on the largest body either sends.
const CROSS_IN_BYTES: usize = 50_000_000;

/// The content type every reply on this route carries (`ObjectHandlers.cs`
/// sets none, so the stack's default answers — `HttpResponse.cs` 10 and 262
/// at Pin10).
const CONTENT_TYPE: &str = "text/html;charset=UTF-8";

/// `ObjectSimpleHandler.ProcessRequest` and `DoObjectPost`
/// (`ObjectHandlers.cs` 55–246 at Pin10), over the frame the region serves.
/// Ferroan's router is only built with its simulation service present, so
/// the pin's no-service 500 has no counterpart; a frame that is gone answers
/// the 500 an empty scene list would throw into the handler's catch.
pub(crate) async fn handle(
    State(state): State<SimulationState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
    // `KeepAlive` is false on every reply, so every answer carries
    // `Connection: close` (`ObjectHandlers.cs` 57, `HttpResponse.cs`
    // 273–292). The method switch runs before the control-plane gate, as the
    // pin's does: a non-POST answers 405 from any address.
    if request.method() != Method::POST {
        return object_reply(StatusCode::METHOD_NOT_ALLOWED, "");
    }
    if request.headers().contains_key("x-secondlife-shard")
        || !state.control_plane().allows(peer.ip()).await
    {
        return object_reply(StatusCode::FORBIDDEN, "");
    }
    let gzip = is_gzip(request.headers());
    let body = match to_bytes(request.into_body(), CROSS_IN_BYTES).await {
        Ok(body) => body,
        Err(error) => return refused_body(error.into_inner()),
    };
    let args = match decode_body(&body, gzip) {
        Ok(args) => args,
        Err(DecodeError::BodyLimit) => {
            return object_reply(StatusCode::PAYLOAD_TOO_LARGE, "false");
        }
        Err(_) => {
            // `DeserializeJSONOSMap` turns any parse failure into null, and
            // null is this 400 with the lower-case `false` the pin writes
            // (`Utils.cs` 44, `ObjectHandlers.cs` 84–89).
            return object_reply(StatusCode::BAD_REQUEST, "false");
        }
    };

    // The destination fields (`ObjectHandlers.cs` 106–121): only
    // `destination_uuid` reaches the receiving path, so the coordinates and
    // the name are not read. The action switch runs before the `sog` parse
    // (129–149).
    let action = osd_as_string(args.get("action"));
    match action.as_str() {
        // D39: Ferroan has no rider crossing, so
        // `EnableStandingRiderCrossing` (`Scene.cs` 244–250, default false)
        // is never on and the answer is `False` whether or not the
        // destination names this region (`LocalSimulationConnector.cs`
        // 348–353).
        "supports_held" => return object_reply(StatusCode::OK, "False"),
        // `RecallObject` (376–382) answers the scene's `RecallHeldObject`,
        // which is true when no hold exists for the id
        // (`Scene.CrossingHold.cs` 142–152) — always, Ferroan holding
        // nothing — and `CrossingCompleted` (384–391) answers true whenever
        // the region is one of its scenes, the scene's own no-op on an
        // object that was never held (`Scene.CrossingHold.cs` 167–185). The
        // `object_id` and `missing` reads change neither answer.
        "recall" | "complete" => {
            let destination = osd_as_uuid(args.get("destination_uuid"));
            return object_reply(
                StatusCode::OK,
                if destination == state.region_id() {
                    "True"
                } else {
                    "False"
                },
            );
        }
        "" | "create" => {}
        _ => {
            // `action` comes from the request body, which `to_bytes` caps
            // at `CROSS_IN_BYTES`; a single log record must not scale with
            // that, so only a bounded prefix is logged. A value this long
            // is not a known action regardless, so the 400 stands.
            const ACTION_LOG_CHARS: usize = 64;
            let logged: String = action.chars().take(ACTION_LOG_CHARS).collect();
            tracing::info!("ferroan-region: unknown object action {logged}");
            return object_reply(StatusCode::BAD_REQUEST, "");
        }
    }

    // A frame that is gone answers the 500 the pin's empty scene list throws
    // into `SimpleStreamHandler.Handle`'s catch (`SimpleStreamHandler.cs`
    // 97–101): no body.
    let Some(frame) = state.frame() else {
        tracing::warn!("ferroan-region: an object POST arrived with no frame");
        return object_reply(StatusCode::INTERNAL_SERVER_ERROR, "");
    };

    // The `sog` and `extra` strings (155–158) and the deserialization the
    // pin runs in a try whose failure answers 400 with no body (160–170).
    // The reader's ceilings (`object.xml-bytes`, `region.linkset-prims`) sit
    // behind this one and report their own limits; a refusal there is this
    // 400 as well.
    let Some(group) = from_xml2(&osd_as_string(args.get("sog"))) else {
        return object_reply(StatusCode::BAD_REQUEST, "");
    };
    let from_item_id = extra_from_xml_string(&osd_as_string(args.get("extra")));

    // The state gate (177–195): `AllowScriptCrossings` defaults true
    // (`Scene.cs` 230, 1071) and Ferroan has no key that turns it off, so
    // the gate always runs; a non-empty state is dropped with a log, as
    // above.
    if !osd_as_string(args.get("state")).is_empty() {
        tracing::info!(
            "ferroan-region: an arriving object carries script state; Ferroan starts no scripts on arrival, so the state is dropped"
        );
    }

    // `LocalSimulationConnector.CreateObject` (314–353): the destination id
    // is the only destination field the receiver acts on. A POST naming
    // another region answers false without a log, and the source keeps the
    // object.
    let destination = osd_as_uuid(args.get("destination_uuid"));
    if destination != state.region_id() {
        return object_reply(StatusCode::OK, "False");
    }

    // The hold (218–231): a rider list the pin holds the object for until
    // the riders arrive. Ferroan has no arrival hold (D39), so it refuses
    // the crossing rather than take the object in without its riders.
    if args
        .get("hold_riders")
        .is_some_and(|riders| riders.as_array().is_some_and(|list| !list.is_empty()))
    {
        tracing::warn!(
            "ferroan-region: refused a crossing with riders to hold; Ferroan has no arrival hold, so the source keeps the object"
        );
        return object_reply(StatusCode::OK, "False");
    }

    // `new_position` (119–120): the string the value coerces to, parsed by
    // `Vector3.TryParse`, whose grammar the probe logs record. A parse
    // failure leaves `Vector3.Zero`, and a zero leaves the group where its
    // XML put it (`EntityTransferModule.cs` 3091–3092). Ferroan diverges on
    // the non-finite: the pin stores a NaN or an infinity position and
    // places the object with it; this refuses those components, so a
    // non-finite position answers as a failed parse. A conforming sender
    // never writes one.
    let new_position = parse_position(&osd_as_string(args.get("new_position"))).unwrap_or([0.0; 3]);

    // `RespondWithBool` (260–264): 200 with the raw `True` or `False`. The
    // create runs on the frame thread (D39); the answer is that bool. The
    // sender reads any HTTP error as a failed create and keeps its source
    // (`WebUtil.CanonicalizeResults`), so the frame's absence answers the
    // same 500 as above.
    let job = IncomingCreate {
        group: ObjectGroup {
            from_item_id,
            rez_parameter: group.rez_parameter,
            parts: group.parts,
        },
        new_position,
    };
    match frame.incoming_create(job) {
        Ok(pending) => match pending.wait().await {
            Ok(IncomingCreateOutcome::Added) => object_reply(StatusCode::OK, "True"),
            Ok(IncomingCreateOutcome::Refused) => object_reply(StatusCode::OK, "False"),
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the frame stopped before the crossing finished: {error}"
                );
                object_reply(StatusCode::INTERNAL_SERVER_ERROR, "")
            }
        },
        Err(error) => {
            tracing::warn!("ferroan-region: the crossing was not queued: {error}");
            object_reply(StatusCode::INTERNAL_SERVER_ERROR, "")
        }
    }
}

/// The answer a body [`to_bytes`] refused gets, which is not one answer.
///
/// `http_body_util::Limited` boxes [`LengthLimitError`] when the body passes
/// the cap and boxes the inner body's own error when the read fails, and the
/// pin answers those apart. It caps no inbound object body, so the cap is
/// Ferroan's own bound and answers 413 with `false` while reporting
/// `region.cross-in-bytes` — with the floor the cap allows, since `Limited`
/// stops reading at it and all that is known is that the body was longer.
/// [`decode_body`]'s inflated path can measure what it refuses, because the
/// whole compressed body is read before the cap is crossed.
///
/// A read failure is not a limit hit. It is what
/// `Utils.DeserializeJSONOSMap`'s catch turns into null
/// (`Simulation/Utils.cs` 91–94 at Pin10) and the handler into 400 with
/// `false` (`ObjectHandlers.cs` 83–89), so no limit is reported and the error
/// chain goes to the diag log instead: the pin logs nothing here, and a
/// refused request that leaves no readout is what this crate's diagnostics
/// rule exists to prevent. The sender reads any HTTP error as a failed create
/// and keeps its source either way (`EntityTransferModule.cs` 2978–2988).
fn refused_body(error: axum::BoxError) -> Response {
    if error.downcast_ref::<LengthLimitError>().is_none() {
        ferroan_diag::log_error("/object", &*error);
        return object_reply(StatusCode::BAD_REQUEST, "false");
    }
    refuse(
        REGION_CROSS_IN_BYTES,
        Kind::Hard,
        CROSS_IN_BYTES as u64,
        CROSS_IN_BYTES as u64 + 1,
        "/object",
    );
    object_reply(StatusCode::PAYLOAD_TOO_LARGE, "false")
}

/// One reply on this route: the status, the stack's default content type,
/// `Connection: close` and the raw body. An empty body is the pin's shape
/// for the 405, the 403, the unknown action and the `sog` failure — those
/// set only the status (`ObjectHandlers.cs` 96, 145–148, 168, 173,
/// `ControlPlaneAccess.cs` 104–105).
fn object_reply(status: StatusCode, body: &str) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, CONTENT_TYPE),
            (header::CONNECTION, "close"),
        ],
        body.to_owned(),
    )
        .into_response()
}

/// Why a body did not decode. The body limit already reported its limit.
enum DecodeError {
    Json,
    Compression,
    BodyLimit,
}

/// `Utils.DeserializeJSONOSMap` (`Simulation/Utils.cs` 78–101 at Pin10): the
/// three gzip markers this crate already sniffs for the agent route, then a
/// JSON parse whose every failure — malformed text, a non-object value, a
/// stream that will not inflate — is the same null the handler turns into
/// the 400 with `false`. The inflated size is bounded here; the raw body was
/// bounded before this ran.
fn decode_body(body: &[u8], gzip: bool) -> Result<Map<String, Value>, DecodeError> {
    let decoded;
    let bytes: &[u8] = if gzip {
        let mut inflated = Vec::new();
        GzDecoder::new(body)
            .take((CROSS_IN_BYTES + 1) as u64)
            .read_to_end(&mut inflated)
            .map_err(|_| DecodeError::Compression)?;
        if inflated.len() > CROSS_IN_BYTES {
            refuse(
                REGION_CROSS_IN_BYTES,
                Kind::Hard,
                CROSS_IN_BYTES as u64,
                inflated.len() as u64,
                "/object",
            );
            return Err(DecodeError::BodyLimit);
        }
        decoded = inflated;
        &decoded
    } else {
        body
    };
    match serde_json::from_slice(bytes) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => {
            log_malformed("/object", bytes, "json value is not an object");
            log_boundary("/object", "json value is not an object");
            Err(DecodeError::Json)
        }
        Err(error) => {
            log_malformed("/object", bytes, &error.to_string());
            log_boundary("/object", &error.to_string());
            Err(DecodeError::Json)
        }
    }
}

/// `OSD.AsString` for the JSON values a body can carry, measured on the
/// shipped `UtopiaSkye.OpenMetaverse` 1.2.9 assemblies: a string coerces to
/// itself, an integer to its digits, a real to the en-US general format
/// [`osd_real`] spells, a boolean to `1` or `0`, and an array, an object or a
/// JSON null — which the parser leaves an `Unknown` OSD, the same value a
/// missing key's indexer answers — to the empty string.
fn osd_as_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => {
            if let Some(digits) = number.as_i64() {
                digits.to_string()
            } else if let Some(digits) = number.as_u64() {
                digits.to_string()
            } else {
                number.as_f64().map(osd_real).unwrap_or_default()
            }
        }
        Some(Value::Bool(flag)) => u8::from(*flag).to_string(),
        _ => String::new(),
    }
}

/// One JSON real through the general format the pin's `OSDReal.AsString`
/// runs: `value.ToString("g", Utils.EnUsCulture)`
/// (`OpenMetaverse.StructuredData/StructuredData.cs` 1306 at libopenmetaverse
/// `a3596616c`, the culture `OpenMetaverse.Types/Utils.cs` 52–53 builds as
/// `en-us`). Measured on the shipped 1.2.9 DLL under .NET 10.0.14, the
/// strings are the shortest round-trip spelling written positionally while
/// the decimal exponent stays in `-4..=16` and scientifically outside it,
/// with a lowercase `e`, a sign and at least two exponent digits: `256000.7`,
/// `9007199254740992`, `1e+20`, `1e-05`, and `-0` for a negative zero. Rust's
/// `Display` writes the expanded decimal and the expanded small form where
/// the pin writes those two `e` forms, so the text comes from
/// `ferroan-format`, the port of .NET 10's number formatting that
/// `tools/format-oracle` writes and `fixtures/format-numbers` replays — its
/// `{0:g}` rows carry `1e+20` for the bits of `1e20` and the positional
/// `120020260341320.62` beside them. The constant pattern and its one float
/// argument can neither fail to parse nor fail to render; the fallback keeps
/// a future regression in the log instead of printing Rust's text. A non-finite
/// real never arrives: `serde_json` refuses a literal that overflows to one
/// (`1e400`), where the pin's reader stores the infinity and coerces it to the
/// culture's `∞`.
fn osd_real(real: f64) -> String {
    static PARSED: OnceLock<Option<ferroan_format::Parsed>> = OnceLock::new();
    let Some(parsed) = PARSED.get_or_init(|| ferroan_format::parse(Some("{0:g}")).ok()) else {
        tracing::error!("ferroan-region: the constant \"{{0:g}}\" format failed to parse");
        return real.to_string();
    };
    match ferroan_format::render(parsed, &[ferroan_format::Value::Float(real)]) {
        Ok(text) => text,
        Err(error) => {
            tracing::error!("ferroan-region: a real argument failed to render: {error}");
            real.to_string()
        }
    }
}

/// `OSD.AsUUID`: the string coercion parsed as a uuid, and the nil uuid for
/// anything that is not one — a missing key, a JSON null, an integer, a
/// real, a boolean, a braced or a short form.
fn osd_as_uuid(value: Option<&Value>) -> Uuid {
    // The measured parse trims spaces — and only spaces: a trailing tab
    // fails it — then reads the strict form; `strict_uuid` owns both, and the
    // scene's `extra` field read runs the same grammar.
    strict_uuid(&osd_as_string(value)).unwrap_or_default()
}

/// `Vector3.TryParse` for the string the `new_position` value coerces to
/// (`OpenMetaverse.Types/Vector3.cs`), per the grammar probes 3 through 7
/// record line by line: whitespace trimmed, one leading `<` and one trailing
/// `>` stripped, everything from the first `>` on dropped, then exactly three
/// comma-separated components. The first two parse strictly; the third keeps
/// its first space-separated token and drops what follows, so `3 4`, `3 x`
/// and `3 - 4` all read as 3 while `3x`, a tab and `3-4` fail. A failure
/// leaves the zero position the caller supplies. Ferroan diverges on the
/// non-finite: the pin stores a NaN or an infinity and places the object
/// with it, while this refuses those components, so a non-finite position
/// answers as a failed parse. A conforming sender never writes one.
fn parse_position(text: &str) -> Option<[f32; 3]> {
    let trimmed = text.trim();
    let mut inner = trimmed.strip_prefix('<').unwrap_or(trimmed);
    inner = inner.strip_suffix('>').unwrap_or(inner);
    if let Some(cut) = inner.find('>') {
        inner = &inner[..cut];
    }
    let mut parts = inner.split(',');
    let x = parts.next()?.trim();
    let y = parts.next()?.trim();
    let z = parts.next()?.trim();
    if parts.next().is_some() {
        return None;
    }
    let x: f32 = x.parse().ok()?;
    let y: f32 = y.parse().ok()?;
    let z: f32 = z.split(' ').next()?.parse().ok()?;
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        return None;
    }
    Some([x, y, z])
}

#[cfg(test)]
mod tests {
    use super::*;

    // The coercion tables the probe logs record, pinned value for value.

    #[test]
    fn as_string_matches_the_measured_osd_table() {
        let string = Value::String("Ferroan Test".into());
        assert_eq!(osd_as_string(Some(&string)), "Ferroan Test");
        let integer = serde_json::from_str::<Value>("256000").unwrap();
        assert_eq!(osd_as_string(Some(&integer)), "256000");
        let real = serde_json::from_str::<Value>("256000.7").unwrap();
        assert_eq!(osd_as_string(Some(&real)), "256000.7");
        // A whole real loses the `.0`, as C#'s double form does.
        let whole = serde_json::from_str::<Value>("256000.0").unwrap();
        assert_eq!(osd_as_string(Some(&whole)), "256000");
        let half = serde_json::from_str::<Value>("2.5").unwrap();
        assert_eq!(osd_as_string(Some(&half)), "2.5");
        let flag = Value::Bool(true);
        assert_eq!(osd_as_string(Some(&flag)), "1");
        let down = Value::Bool(false);
        assert_eq!(osd_as_string(Some(&down)), "0");
        let array = serde_json::from_str::<Value>("[]").unwrap();
        assert_eq!(osd_as_string(Some(&array)), "");
        let object = serde_json::from_str::<Value>("{}").unwrap();
        assert_eq!(osd_as_string(Some(&object)), "");
        let null = serde_json::from_str::<Value>("null").unwrap();
        assert_eq!(osd_as_string(Some(&null)), "");
        assert_eq!(osd_as_string(None), "");
    }

    /// The general format's two notation ranges, measured on the shipped
    /// `UtopiaSkye.OpenMetaverse` 1.2.9 DLL under .NET 10.0.14 through the
    /// handler's own parse path (`OSDParser.DeserializeJson` then `AsString`),
    /// positional spellings first and the `e` forms after the switch at
    /// exponent -5 and 17. 61 of the 69 real literals the probe measured are
    /// here; the six whose parse diverges by one ULP are not, and
    /// [`osd_real_spells_the_double_the_pin_spells`] carries them at the pin's
    /// double. `docs/found/Q78.md` carries the probe and every divergence
    /// measured beside it.
    #[test]
    fn as_string_renders_a_real_the_way_the_pin_does() {
        for (literal, expected) in [
            // positional: the decimal exponent stays in -4..=16
            ("0.0", "0"),
            ("-0.0", "-0"),
            ("256000.7", "256000.7"),
            ("256000.0", "256000"),
            ("2.0", "2"),
            ("2.5", "2.5"),
            ("0.1", "0.1"),
            ("0.3333333333333333", "0.3333333333333333"),
            ("1.0000000000000005", "1.0000000000000004"),
            ("0.5000000000000005", "0.5000000000000006"),
            ("0.0001", "0.0001"),
            ("1e-4", "0.0001"),
            ("0.00012345678901234567", "0.00012345678901234567"),
            ("1e9", "1000000000"),
            ("1e14", "100000000000000"),
            ("1e15", "1000000000000000"),
            ("1e16", "10000000000000000"),
            ("1.5e16", "15000000000000000"),
            ("1.2345678901234567e16", "12345678901234568"),
            ("9007199254740992.0", "9007199254740992"),
            ("1.5000000000000005e15", "1500000000000000.5"),
            ("1.2345678901234567e15", "1234567890123456.8"),
            ("9.999999999999999e15", "10000000000000000"),
            ("99999.9999", "99999.9999"),
            ("100000.0", "100000"),
            ("0.123456789012345678", "0.12345678901234568"),
            ("0.1234567890123456789", "0.12345678901234568"),
            ("0.01", "0.01"),
            ("0.001", "0.001"),
            ("1e4", "10000"),
            ("1e10", "10000000000"),
            // scientific: below -4 and at 17 and above, a lowercase `e`, a
            // sign and at least two exponent digits
            ("1e17", "1e+17"),
            ("1.5e17", "1.5e+17"),
            ("1e20", "1e+20"),
            ("1E+20", "1e+20"),
            ("1e99", "1e+99"),
            ("1e100", "1e+100"),
            ("1.5e300", "1.5e+300"),
            ("1e308", "1e+308"),
            ("1.7976931348623157e308", "1.7976931348623157e+308"),
            ("-1.7976931348623157e308", "-1.7976931348623157e+308"),
            ("1e-5", "1e-05"),
            ("0.00001", "1e-05"),
            ("1.5e-5", "1.5e-05"),
            ("1e-6", "1e-06"),
            ("1.2345678901234567e-5", "1.2345678901234568e-05"),
            ("0.000012345678901234567", "1.2345678901234568e-05"),
            ("1e-9", "1e-09"),
            ("1e-10", "1e-10"),
            ("1e-99", "1e-99"),
            ("1e-100", "1e-100"),
            ("1e-308", "1e-308"),
            ("2.2250738585072014e-308", "2.2250738585072014e-308"),
            ("2.5e-320", "2.5e-320"),
            ("5e-324", "5e-324"),
            ("4.9e-324", "5e-324"),
            ("4.9406564584124654e-324", "5e-324"),
            ("0.0000000001", "1e-10"),
            ("8.98846567431158e307", "8.98846567431158e+307"),
            ("1.5e308", "1.5e+308"),
            ("1e-400", "0"),
        ] {
            let value = serde_json::from_str::<Value>(literal)
                .unwrap_or_else(|error| panic!("{literal} did not parse: {error}"));
            assert_eq!(osd_as_string(Some(&value)), expected, "{literal}");
        }
    }

    /// The same spellings from the double the pin's reader stores, by its bit
    /// pattern, so the formatter is measured apart from the parse. Six of the
    /// measured literals land one ULP away when `serde_json` reads them,
    /// because it rounds the digit string to an `f64` and then scales it — two
    /// roundings where LitJson and .NET round once — so those six are pinned
    /// here at the pin's own double. `docs/found/Q78.md` records both bit
    /// patterns and why none of them changes an answer: the pin's sender
    /// writes every key this handler reads with `OSD.FromString` or
    /// `OSD.FromBoolean`, and a real in any of them fails the read that
    /// follows under either spelling.
    #[test]
    fn osd_real_spells_the_double_the_pin_spells() {
        for (bits, expected) in [
            // the six literals whose parse diverges, at the pin's double
            (0x4376_3457_85d8_9fff, "99999999999999980"),
            (0x4345_ee2a_2eb5_a5c4, "12345678901234568"),
            (0x402a_2d97_d400_0000, "13.089048981666565"),
            (0x3f1a_36e2_eb1c_432c, "9.999999999999999e-05"),
            (0x000f_ffff_ffff_ffff, "2.225073858507201e-308"),
            (0x441a_c53a_7e04_bcd9, "1.2345678901234567e+20"),
            // the two notation switches, from both sides
            (0x4341_c379_37e0_8000, "10000000000000000"),
            (0x4376_3457_85d8_a000, "1e+17"),
            (0x3f1a_36e2_eb1c_432d, "0.0001"),
            (0x3ee4_f8b5_88e3_68f1, "1e-05"),
            // the sign of zero, the extremes and the subnormals
            (0x8000_0000_0000_0000, "-0"),
            (0x0000_0000_0000_0000, "0"),
            (0x7fef_ffff_ffff_ffff, "1.7976931348623157e+308"),
            (0x0000_0000_0000_0001, "5e-324"),
            (0x0010_0000_0000_0000, "2.2250738585072014e-308"),
            // the bits `fixtures/format-numbers` records for `{0:g}`
            (0x4415_af1d_78b5_8c40, "1e+20"),
            (0x42db_4a19_3ef1_9228, "120020260341320.62"),
            (0x0410_0000_0000_0000, "4.104536801298376e-289"),
            (0x8410_0000_0000_0000, "-4.104536801298376e-289"),
            (0x3e60_0000_0000_0000, "2.980232238769531e-08"),
            (0xbe60_0000_0000_0000, "-2.980232238769531e-08"),
        ] {
            assert_eq!(osd_real(f64::from_bits(bits)), expected, "{bits:016x}");
        }
    }

    /// A literal that overflows the double the pin's reader stores is not a
    /// real here: `serde_json` refuses it, so the body answers the 400 with
    /// `false` where the pin stores the infinity and coerces it to the
    /// culture's `∞` (`StructuredData.cs` 1306 under `Utils.EnUsCulture`).
    /// No conforming sender writes one; the refusal is the safe direction and
    /// `docs/found/Q78.md` records the divergence.
    #[test]
    fn a_real_past_the_double_range_is_refused_not_spelled() {
        assert!(serde_json::from_str::<Value>("1e400").is_err());
        let underflow = serde_json::from_str::<Value>("1e-400").unwrap();
        assert_eq!(osd_as_string(Some(&underflow)), "0");
    }

    /// The same general format replayed from the committed capture
    /// `fixtures/format-numbers/literals.json`: `tools/format-oracle` wrote it
    /// on .NET 10.0.14 under en-US and
    /// `crates/ferroan-format/tests/oracle_fixtures.rs` replays it against the
    /// port, so these `{0:g}` rows are the runtime's own text and not
    /// Ferroan's. Every 64-bit-float row goes through this handler's coercion.
    #[test]
    fn as_string_replays_the_format_oracles_general_rows() {
        const CAPTURE: &str = include_str!("../../../fixtures/format-numbers/literals.json");
        let capture: Value = serde_json::from_str(CAPTURE).expect("the capture");
        let cases = capture["cases"].as_array().expect("the capture's cases");
        let mut replayed = 0;
        for case in cases {
            if case.get("format").and_then(Value::as_str) != Some("{0:g}") {
                continue;
            }
            if case.get("ok").and_then(Value::as_bool) != Some(true) {
                continue;
            }
            let Some(arg) = case["args"].as_array().and_then(|args| args.first()) else {
                continue;
            };
            if arg.get("kind").and_then(Value::as_str) != Some("f64") {
                continue;
            }
            let Some(bits) = arg
                .get("bits")
                .and_then(Value::as_str)
                .and_then(|text| u64::from_str_radix(text, 16).ok())
            else {
                continue;
            };
            let real = f64::from_bits(bits);
            let Some(number) = serde_json::Number::from_f64(real) else {
                continue;
            };
            let Some(expected) = case.get("rendered").and_then(Value::as_str) else {
                continue;
            };
            assert_eq!(
                osd_as_string(Some(&Value::Number(number))),
                expected,
                "{case}"
            );
            replayed += 1;
        }
        // The capture is the evidence: a shape change that leaves no row to
        // replay must not read as a pass.
        assert!(replayed >= 6, "the capture carries {replayed} general rows");
    }

    #[test]
    fn as_uuid_matches_the_measured_osd_table() {
        let expected = Uuid::parse_str("6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01").unwrap();
        for text in [
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01",
            "6D1A7F4E-0C3B-4F53-9A1E-5F0E3C2A9B01",
            // The bare 32-digit form and space padding the parse also reads.
            "6d1a7f4e0c3b4f539a1e5f0e3c2a9b01",
            "6D1A7F4E0C3B4F539A1E5F0E3C2A9B01",
            " 6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01",
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01 ",
            "  6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01  ",
        ] {
            let value = Value::String(text.into());
            assert_eq!(osd_as_uuid(Some(&value)), expected, "{text}");
        }
        for text in [
            "{6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01}",
            "(6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01)",
            "urn:uuid:6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01",
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b0",
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01x",
            "6d1a7f4e -0c3b-4f53-9a1e-5f0e3c2a9b01",
            // The trailing tab the measured parse refuses.
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\t",
            "5",
            "",
            "   ",
        ] {
            let value = Value::String(text.into());
            assert_eq!(osd_as_uuid(Some(&value)), Uuid::nil(), "{text:?}");
        }
        let integer = serde_json::from_str::<Value>("5").unwrap();
        assert_eq!(osd_as_uuid(Some(&integer)), Uuid::nil());
        let real = serde_json::from_str::<Value>("5.0").unwrap();
        assert_eq!(osd_as_uuid(Some(&real)), Uuid::nil());
        let flag = Value::Bool(true);
        assert_eq!(osd_as_uuid(Some(&flag)), Uuid::nil());
        assert_eq!(osd_as_uuid(None), Uuid::nil());
    }

    #[test]
    fn position_parse_matches_the_measured_grammar() {
        // Probes 3 through 7, every case. The first two components parse
        // strictly; the third keeps its first space-separated token.
        assert_eq!(parse_position("<248, 128, 40>"), Some([248.0, 128.0, 40.0]));
        assert_eq!(parse_position("248, 128, 40"), Some([248.0, 128.0, 40.0]));
        assert_eq!(
            parse_position("  248, 128, 40  "),
            Some([248.0, 128.0, 40.0])
        );
        assert_eq!(
            parse_position("< 248 , 128 , 40 >"),
            Some([248.0, 128.0, 40.0])
        );
        // One bracket may be missing from either side; the pin parses both.
        assert_eq!(parse_position("<248, 128, 40"), Some([248.0, 128.0, 40.0]));
        assert_eq!(parse_position("248, 128, 40>"), Some([248.0, 128.0, 40.0]));
        assert_eq!(parse_position("<1, 2, 3> "), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("  <1, 2, 3>  "), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("<248,128,40>"), Some([248.0, 128.0, 40.0]));
        assert_eq!(parse_position("<+1, -2.5, 3e2>"), Some([1.0, -2.5, 300.0]));
        assert_eq!(parse_position("<.5, 2, 3>"), Some([0.5, 2.0, 3.0]));
        assert_eq!(parse_position("<5., 2, 3>"), Some([5.0, 2.0, 3.0]));
        assert_eq!(parse_position("<1E2, 2, 3>"), Some([100.0, 2.0, 3.0]));
        assert_eq!(parse_position("<1e+2, 2E-2, 3>"), Some([100.0, 0.02, 3.0]));
        assert_eq!(
            parse_position("<2147483648, 0, 0>"),
            Some([2147483648.0, 0.0, 0.0])
        );
        assert_eq!(parse_position("<-0, 0, 0>"), Some([-0.0, 0.0, 0.0]));
        // Everything from the first `>` on is dropped.
        assert_eq!(parse_position("<1,2,3>4"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3>"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3>>>"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("<1, 2, 3>x"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("<1, 2, 3> <4, 5, 6>"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3 <4"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("<1, 2, 3><>"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("<1, 2, 3>#4"), Some([1.0, 2.0, 3.0]));
        // The third component's space token; the first two stay strict.
        assert_eq!(parse_position("1, 2, 3 #4"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3 4"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3  4"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3 4 5"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3 x"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3 - 4"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_position("1, 2, 3.5 4"), Some([1.0, 2.0, 3.5]));
        assert_eq!(parse_position("1, 2, 3e5 4"), Some([1.0, 2.0, 300000.0]));
        assert_eq!(parse_position("1, 2, -3 4"), Some([1.0, 2.0, -3.0]));
        assert_eq!(parse_position("1, 2, 3."), Some([1.0, 2.0, 3.0]));
        for text in [
            "<248, 128>",
            "248, 128, 40, 50",
            "<248, 128, 40,>",
            "1, 2, 3,",
            "1, 2, 3, 4, 5",
            "",
            "   ",
            "248 128 40",
            "<,1,2>",
            "<1,,2>",
            "<  , 2, 3>",
            "<0x10, 0, 0>",
            "3x, 2, 3",
            "3 4, 2, 3",
            "1, 2 3, 3",
            "+ 1, 2, 3",
            "- 1, 2, 3",
            "1, 2, 3x",
            "1, 2, 3\t4",
            "1, 2, 3;4",
            "1, 2, 3)4",
            "1, 2, 3-4",
            "1, 2, 3.4.5",
            "1, 2, 3e",
            "1, 2, 3e+",
            "1, 2, 3e5x",
            "1, 2, 3..",
            "1, 2, 3+",
            "1, 2, 3<4",
            "1, 2, 3<<",
            "<1, 2, 3<<",
            ">1, 2, 3",
            "x1, 2, 3",
            "<<1, 2, 3>>",
            "<<<1, 2, 3>>>",
            "<1;2;3>",
            "<>+1, +2, +3>",
            // The non-finite divergence: the pin stores these, this refuses.
            "<nan, 0, 0>",
            "<NAN, 0, 0>",
            "<inf, 0, 0>",
            "<1e40, 0, 0>",
        ] {
            assert_eq!(parse_position(text), None, "{text:?}");
        }
    }

    #[test]
    fn extra_from_xml_string_reads_the_crossing_field() {
        let item = Uuid::parse_str("65000000-0000-4000-8000-000000000009").unwrap();
        assert_eq!(
            extra_from_xml_string(&format!("<ExtraFromItemID>{item}</ExtraFromItemID>")),
            item
        );
        assert_eq!(
            extra_from_xml_string(&format!("<Other>1</Other><ExtraFromItemID>{item}")),
            item
        );
        // Every one of these leaves the nil item id: an empty document, a
        // missing field, a truncated value, a value that is not a uuid, and
        // the capture's own field, which carries the nil uuid.
        for text in [
            "",
            "<Other>1</Other>",
            "<ExtraFromItemID>",
            "<ExtraFromItemID>00000000-0000-0000-0000-000000000000</ExtraFromItemID>",
            "<ExtraFromItemID>garbage</ExtraFromItemID>",
        ] {
            assert_eq!(extra_from_xml_string(text), Uuid::nil(), "{text}");
        }
    }

    /// The item id rides `UUID.TryParse` (`SceneObjectGroup.cs` 6857–6859),
    /// so it answers on the same measured grammar as `destination_uuid`: the
    /// hyphenated and bare forms, case-insensitive and space-trimmed; braces,
    /// `urn:uuid:`, parentheses, a tab, a wrong length and an inner space
    /// leave the nil item id. The probe is `.scratch/probe-uuid-tryparse`
    /// (ephemeral, so the lines live here), and `strict_uuid` in
    /// `ferroan_scene::arrival` is the shared parse both reads run.
    #[test]
    fn the_extra_item_id_answers_on_the_measured_uuid_grammar() {
        let item = Uuid::parse_str("6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01").unwrap();
        for value in [
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01",
            "6D1A7F4E-0C3B-4F53-9A1E-5F0E3C2A9B01",
            "6d1a7f4e0c3b4f539a1e5f0e3c2a9b01",
            " 6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01 ",
        ] {
            assert_eq!(
                extra_from_xml_string(&format!("<ExtraFromItemID>{value}</ExtraFromItemID>")),
                item,
                "{value}"
            );
        }
        for value in [
            "{6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01}",
            "urn:uuid:6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01",
            "(6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01)",
            "\t6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01",
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b0",
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b012",
            "6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a 9b01",
        ] {
            assert_eq!(
                extra_from_xml_string(&format!("<ExtraFromItemID>{value}</ExtraFromItemID>")),
                Uuid::nil(),
                "{value}"
            );
        }
    }

    // The handler tests serve the real router against the captured westbound
    // POST, over a real frame whose default parcel belongs to the object's
    // owner, so the create path runs end to end. The fixture is the Pin8
    // capture `fixtures/object-cross/westbound.request.http`: a two-part
    // linkset crossing into the region the file names.

    use super::CROSS_IN_BYTES;
    use crate::config::RegionConfig;
    use ferroan_client::CapsRegistry;
    use ferroan_config::Config;
    use ferroan_scene::{
        AvatarLook, DeleteRights, ObjectStoreKind, PhysicsScaleLimits, TerrainFrame, ViewerLink,
        terse::ViewerUpdate,
    };
    use serde_json::json;
    use std::io::Write;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::AtomicU32;
    use std::time::Duration;
    use tokio::sync::mpsc;

    const REGION: Uuid = Uuid::from_u128(0x6d1a_7f4e_0c3b_4f53_9a1e_5f0e_3c2a_9b01);
    const ROOT: &str = "65000000-0000-4000-8000-000000000001";
    const OWNER: &str = "00000000-0000-0000-0000-000000000064";
    const OBJECT_PATH: &str = "/object/65000000-0000-4000-8000-000000000001/";
    const WESTBOUND: &str = include_str!("../../../fixtures/object-cross/westbound.request.http");

    fn westbound_body() -> Value {
        let raw = WESTBOUND
            .split_once("\r\n\r\n")
            .expect("the fixture has a header block");
        serde_json::from_str(raw.1).expect("the fixture body is JSON")
    }

    /// The captured body with the root's uuid replaced, so several accepted
    /// crossings can share one region. The uuid also sits in the `FolderID`,
    /// which no gate reads.
    fn with_root(mut body: Value, root: Uuid) -> Value {
        let sog = body["sog"]
            .as_str()
            .expect("the fixture carries a sog")
            .replace(ROOT, &root.to_string());
        body["sog"] = json!(sog);
        body
    }

    fn test_config(base: &str, region: Uuid) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n"
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(&format!(
            "[Fixture Region]\nRegionUUID={region}\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n"
        ))
        .unwrap();
        RegionConfig::from_configs(&server, &regions).unwrap()
    }

    /// A frame whose default parcel belongs to `estate`: the seed store has
    /// no land rows, and `open_stored_parcels` with no connection keeps the
    /// generated default in memory, as a fresh region's store does.
    async fn arrival_frame(estate: Uuid) -> Arc<TerrainFrame> {
        let parcels = ferroan_scene::parcels::open_stored_parcels(
            None,
            ObjectStoreKind::Sqlite,
            REGION,
            [256, 256],
            estate,
        )
        .await
        .unwrap();
        Arc::new(
            TerrainFrame::with_object_settings(
                None,
                Some(parcels),
                Arc::new(Vec::new()),
                None,
                PhysicsScaleLimits::default(),
                true,
                true,
                String::new(),
                Config::parse("[Startup]\nphysics = Jolt\n").unwrap(),
            )
            .unwrap(),
        )
    }

    async fn serve(frame: Option<Arc<TerrainFrame>>) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let caps = CapsRegistry::new(&base).unwrap();
        let (sender, _receiver) = mpsc::channel(2);
        let mut state = SimulationState::new(&test_config(&base, REGION), caps, sender);
        if let Some(frame) = frame {
            state.keep_scene(frame);
        }
        let app = state.router();
        let task = tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap();
        });
        (base, task)
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap()
    }

    async fn post_object(client: &reqwest::Client, base: &str, body: Value) -> reqwest::Response {
        client
            .post(format!("{base}{OBJECT_PATH}"))
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .unwrap()
    }

    /// One attached viewer on an open circuit, the shape the arrival offers
    /// its full updates to.
    async fn attach_viewer(
        frame: &TerrainFrame,
        agent: Uuid,
    ) -> Arc<ferroan_scene::terse::ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Test".to_string(),
                last_name: "User".to_string(),
                title: String::new(),
                visual_params: Vec::new(),
                texture: Vec::new(),
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        feed
    }

    /// The parts the arrival offered, in whatever order the queue delivers
    /// them. Anything else on the feed is counted, not asserted on: the
    /// subject is the arrival's own offers.
    struct Landed {
        uuid: Uuid,
        local_id: u32,
        parent_id: u32,
        position: [f32; 3],
        link_num: i32,
    }

    fn drain_full(feed: &ferroan_scene::terse::ViewerFeed) -> (Vec<Landed>, usize) {
        let mut landed = Vec::new();
        let mut other = 0;
        while let Some(update) = feed.take_update() {
            let ViewerUpdate::Full { part, update, .. } = update else {
                other += 1;
                continue;
            };
            assert!(
                update.as_ref().is_ok(),
                "the arrival's update block failed to build"
            );
            landed.push(Landed {
                uuid: part.uuid,
                local_id: part.local_id,
                parent_id: part.parent_id,
                position: part.group_position,
                link_num: part.link_num,
            });
        }
        (landed, other)
    }

    #[tokio::test]
    async fn the_captured_post_is_taken_in_and_the_linkset_lands() {
        let frame = arrival_frame(Uuid::parse_str(OWNER).unwrap()).await;
        let (base, task) = serve(Some(Arc::clone(&frame))).await;
        let client = client();
        let feed = attach_viewer(&frame, Uuid::from_u128(500)).await;

        let response = post_object(&client, &base, westbound_body()).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()["content-type"],
            "text/html;charset=UTF-8"
        );
        assert_eq!(response.headers()["connection"], "close");
        assert_eq!(response.text().await.unwrap(), "True");

        let (landed, _) = drain_full(&feed);
        assert_eq!(landed.len(), 2, "the arrival offers the root and the child");
        let root = landed
            .iter()
            .find(|part| part.uuid == Uuid::parse_str(ROOT).unwrap())
            .expect("the root landed");
        let child = landed
            .iter()
            .find(|part| part.uuid != root.uuid)
            .expect("the child landed");
        assert_ne!(root.local_id, 0);
        assert_eq!(
            root.local_id,
            child.local_id - 1,
            "the ids allocate root first"
        );
        assert_eq!(root.parent_id, 0, "the root parents to nothing");
        assert_eq!(
            child.parent_id, root.local_id,
            "the child parents to the new root"
        );
        assert_eq!(root.link_num, 1);
        assert_eq!(child.link_num, 2);
        for part in [root, child] {
            assert_eq!(
                part.position,
                [248.0, 128.0, 40.0],
                "the entry position places both parts"
            );
        }

        // The same crossing again is a duplicate the gate refuses, and a
        // refusal offers nothing.
        let again = post_object(&client, &base, westbound_body()).await;
        assert_eq!(again.status(), StatusCode::OK);
        assert_eq!(again.text().await.unwrap(), "False");
        let (landed, _) = drain_full(&feed);
        assert!(landed.is_empty(), "a refusal offers nothing");

        task.abort();
    }

    #[tokio::test]
    async fn the_extra_field_rides_the_commit_as_the_item_id() {
        // The handler's `extra` read reaches the frame's job and the commit's
        // metadata, which the backup batch carries out: the only view the
        // region crate has of what the crossing's metadata became.
        let frame = arrival_frame(Uuid::parse_str(OWNER).unwrap()).await;
        frame
            .install_backup(ferroan_scene::BackupPolicy::default())
            .unwrap()
            .wait()
            .await
            .unwrap();
        let (base, task) = serve(Some(Arc::clone(&frame))).await;
        let client = client();
        let item_id = "00000000-0000-4000-8000-0000000000aa";
        let mut body = westbound_body();
        body["extra"] = json!(format!("<ExtraFromItemID>{item_id}</ExtraFromItemID>"));
        let answer = post_object(&client, &base, body).await;
        assert_eq!(answer.text().await.unwrap(), "True");

        let batch = frame.force_backup().unwrap().wait().await.unwrap().batch;
        assert_eq!(batch.save.len(), 1);
        assert!(batch.delete.is_empty());
        assert_eq!(
            batch.save[0].from_item_id,
            Uuid::parse_str(item_id).unwrap()
        );

        task.abort();
    }

    #[tokio::test]
    async fn the_status_shapes_match_the_handler_contract() {
        let (base, task) = serve(None).await;
        let client = client();

        // A non-POST method: 405 with no body, before the control-plane gate.
        let get = client
            .get(format!("{base}{OBJECT_PATH}"))
            .send()
            .await
            .unwrap();
        assert_eq!(get.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(get.text().await.unwrap(), "");

        // The script marker: 403 with no body.
        let marked = client
            .post(format!("{base}{OBJECT_PATH}"))
            .header("x-secondlife-shard", "1")
            .body(westbound_body().to_string())
            .send()
            .await
            .unwrap();
        assert_eq!(marked.status(), StatusCode::FORBIDDEN);
        assert_eq!(marked.text().await.unwrap(), "");

        // A body that will not parse as a JSON object: 400 with the
        // lower-case `false`.
        for body in ["not json", "[1,2]", "null", "\"text\"", ""] {
            let bad = client
                .post(format!("{base}{OBJECT_PATH}"))
                .header("content-type", "application/json")
                .body(body)
                .send()
                .await
                .unwrap();
            assert_eq!(bad.status(), StatusCode::BAD_REQUEST, "{body:?}");
            assert_eq!(bad.text().await.unwrap(), "false", "{body:?}");
        }

        // An unknown action: 400 with no body.
        let mut unknown = westbound_body();
        unknown["action"] = json!("bogus");
        let answer = post_object(&client, &base, unknown).await;
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
        assert_eq!(answer.text().await.unwrap(), "");

        // `supports_held` answers before the `sog` is read: `False` always,
        // D39, even with a broken `sog` beside it.
        let mut held = westbound_body();
        held["action"] = json!("supports_held");
        held["sog"] = json!("<broken");
        let answer = post_object(&client, &base, held).await;
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(answer.text().await.unwrap(), "False");

        // `recall` and `complete`: `True` when the destination names this
        // region, `False` when it does not. The object id is not read.
        for action in ["recall", "complete"] {
            let mut body = westbound_body();
            body["action"] = json!(action);
            let answer = post_object(&client, &base, body.clone()).await;
            assert_eq!(answer.text().await.unwrap(), "True", "{action}");

            let mut elsewhere = body.clone();
            elsewhere["destination_uuid"] = json!("00000000-0000-0000-0000-000000000002");
            let answer = post_object(&client, &base, elsewhere).await;
            assert_eq!(answer.text().await.unwrap(), "False", "{action}");

            let mut missing = body;
            missing
                .as_object_mut()
                .expect("an object")
                .remove("destination_uuid");
            let answer = post_object(&client, &base, missing).await;
            assert_eq!(answer.text().await.unwrap(), "False", "{action}");
        }

        // The create with no frame: the 500 an empty scene list throws into
        // the handler's catch, with no body.
        let create = post_object(&client, &base, westbound_body()).await;
        assert_eq!(create.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(create.text().await.unwrap(), "");

        task.abort();
    }

    #[tokio::test]
    async fn the_frame_gates_refuse_what_the_pin_refuses() {
        let frame = arrival_frame(Uuid::parse_str(OWNER).unwrap()).await;
        let (base, task) = serve(Some(Arc::clone(&frame))).await;
        let client = client();

        // A zero owner, in every owner field the capture carries.
        let mut body = westbound_body();
        let sog = body["sog"]
            .as_str()
            .expect("the fixture carries a sog")
            .replace(OWNER, &Uuid::nil().to_string());
        body["sog"] = json!(sog);
        let answer = post_object(&client, &base, body).await;
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(answer.text().await.unwrap(), "False");

        // An attachment-shaped root: refused, the source keeps it. Only the
        // root's state changes; the child stays a box.
        let mut body = westbound_body();
        let sog = body["sog"]
            .as_str()
            .expect("the fixture carries a sog")
            .replacen("<State>0</State>", "<State>1</State>", 1);
        body["sog"] = json!(sog);
        let answer = post_object(&client, &base, body).await;
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(answer.text().await.unwrap(), "False");

        // A rider list to hold: refused, D39 has no arrival hold. An empty
        // list is not a hold, and the create proceeds.
        let mut body = westbound_body();
        body["hold_riders"] = json!([ROOT]);
        let answer = post_object(&client, &base, body).await;
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(answer.text().await.unwrap(), "False");

        // A destination naming another region: `False` before the frame runs,
        // and the source keeps the object.
        let mut body = westbound_body();
        body["destination_uuid"] = json!("00000000-0000-0000-0000-000000000002");
        let answer = post_object(&client, &base, body).await;
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(answer.text().await.unwrap(), "False");

        // A missing, a malformed and a part-less `sog`: 400 with no body,
        // the pin's null-collapse.
        let mut missing = westbound_body();
        missing.as_object_mut().expect("an object").remove("sog");
        let answer = post_object(&client, &base, missing).await;
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
        assert_eq!(answer.text().await.unwrap(), "");

        for sog in [
            "<SceneObjectGroup>",
            "<SceneObjectGroup></SceneObjectGroup>",
        ] {
            let mut body = westbound_body();
            body["sog"] = json!(sog);
            let answer = post_object(&client, &base, body).await;
            assert_eq!(answer.status(), StatusCode::BAD_REQUEST, "{sog}");
            assert_eq!(answer.text().await.unwrap(), "", "{sog}");
        }

        // The accepted shapes, each with its own root uuid: an empty rider
        // list, a `state` the pin would store and this drops, an explicit
        // `create` action, and a path id that is decoration — the pin's
        // `GetParams` is commented out, so the path names nothing.
        let empty_holders = with_root(
            {
                let mut body = westbound_body();
                body["hold_riders"] = json!([]);
                body
            },
            Uuid::from_u128(0x6500_0000_0000_4000_8000_0000_00b0_0001),
        );
        let answer = post_object(&client, &base, empty_holders).await;
        assert_eq!(answer.text().await.unwrap(), "True");

        let with_state = with_root(
            {
                let mut body = westbound_body();
                body["state"] = json!("<ScriptState><Var Name=\"x\"/></ScriptState>");
                body
            },
            Uuid::from_u128(0x6500_0000_0000_4000_8000_0000_00b0_0002),
        );
        let answer = post_object(&client, &base, with_state).await;
        assert_eq!(answer.text().await.unwrap(), "True");

        let explicit = with_root(
            {
                let mut body = westbound_body();
                body["action"] = json!("create");
                body
            },
            Uuid::from_u128(0x6500_0000_0000_4000_8000_0000_00b0_0003),
        );
        let answer = client
            .post(format!("{base}/object/deeply/nested/path/"))
            .header("content-type", "application/json")
            .body(explicit.to_string())
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(answer.text().await.unwrap(), "True");

        task.abort();
    }

    #[tokio::test]
    async fn a_can_object_entry_refusal_deletes_the_object_it_added() {
        // A parcel owned by someone else, without the estate default's entry
        // bit: the crossing is refused at the parcel settings, after the add.
        let other = Uuid::from_u128(999);
        let frame = Arc::new(
            TerrainFrame::with_object_settings(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(other, 0)),
                Arc::new(Vec::new()),
                None,
                PhysicsScaleLimits::default(),
                true,
                true,
                String::new(),
                Config::parse("[Startup]\nphysics = Jolt\n").unwrap(),
            )
            .unwrap(),
        );
        let (base, task) = serve(Some(Arc::clone(&frame))).await;
        let client = client();

        let first = post_object(&client, &base, westbound_body()).await;
        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(first.text().await.unwrap(), "False");

        // The refused object is gone: the same uuid crosses again, now owned
        // by the parcel's owner, and is taken. Had the refusal kept the
        // object, the duplicate gate would answer `False` here.
        let owned = {
            let mut body = westbound_body();
            let sog = body["sog"]
                .as_str()
                .expect("the fixture carries a sog")
                .replace(OWNER, &other.to_string());
            body["sog"] = json!(sog);
            body
        };
        let second = post_object(&client, &base, owned.clone()).await;
        assert_eq!(second.status(), StatusCode::OK);
        assert_eq!(second.text().await.unwrap(), "True");

        // And it is there now: the same crossing once more is a duplicate.
        let third = post_object(&client, &base, owned).await;
        assert_eq!(third.status(), StatusCode::OK);
        assert_eq!(third.text().await.unwrap(), "False");

        task.abort();
    }

    #[tokio::test]
    async fn the_entry_position_clamps_into_the_region() {
        let frame = arrival_frame(Uuid::parse_str(OWNER).unwrap()).await;
        let (base, task) = serve(Some(Arc::clone(&frame))).await;
        let client = client();
        let feed = attach_viewer(&frame, Uuid::from_u128(501)).await;

        let cases: [(&str, u128, [f32; 3]); 4] = [
            // X past the border clamps to the size less one.
            (
                "<300, 128, 40>",
                0x6500_0000_0000_4000_8000_0000_00c0_0001,
                [255.0, 128.0, 40.0],
            ),
            // X below zero clamps to one.
            (
                "< -5, 128, 40>",
                0x6500_0000_0000_4000_8000_0000_00c0_0002,
                [1.0, 128.0, 40.0],
            ),
            // Z below the minimum height clamps to it.
            (
                "<248, 128, -200>",
                0x6500_0000_0000_4000_8000_0000_00c0_0003,
                [248.0, 128.0, -100.0],
            ),
            // A position that will not parse leaves the group where its XML
            // put it: (8, 128, 40).
            (
                "",
                0x6500_0000_0000_4000_8000_0000_00c0_0004,
                [8.0, 128.0, 40.0],
            ),
        ];
        for (position, root, expected) in cases {
            let body = with_root(
                {
                    let mut body = westbound_body();
                    body["new_position"] = json!(position);
                    body
                },
                Uuid::from_u128(root),
            );
            let answer = post_object(&client, &base, body).await;
            assert_eq!(answer.text().await.unwrap(), "True", "{position:?}");
            let (landed, _) = drain_full(&feed);
            assert_eq!(landed.len(), 2, "{position:?}");
            for part in &landed {
                assert_eq!(part.position, expected, "{position:?}");
            }
        }

        task.abort();
    }

    #[tokio::test]
    async fn a_gzipped_body_is_inflated_and_taken() {
        let frame = arrival_frame(Uuid::parse_str(OWNER).unwrap()).await;
        let (base, task) = serve(Some(Arc::clone(&frame))).await;
        let client = client();
        let body = with_root(
            westbound_body(),
            Uuid::from_u128(0x6500_0000_0000_4000_8000_0000_00d0_0001),
        );
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(body.to_string().as_bytes()).unwrap();
        let gz = encoder.finish().unwrap();
        let answer = client
            .post(format!("{base}{OBJECT_PATH}"))
            .header("content-type", "application/x-gzip")
            .body(gz)
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        assert_eq!(answer.text().await.unwrap(), "True");

        task.abort();
    }

    /// The three body-bound tests read the process-global refusal counter and
    /// assert their own refusal's delta, so they must not interleave: the
    /// shape the IAR drive's and the give drive's ceiling tests take, and the
    /// one `ferroan-scene`'s bound tests take through `parcels::limits_lock`
    /// (docs/found/Q78.md's check 4). An async mutex, because the refusal each
    /// one guards happens across awaits.
    static CROSS_IN_METRICS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// The refusal counter for one limit id, read out of the metrics render.
    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// One direct call into the handler, the two refusals below sharing the
    /// state `serve` builds. A socket cannot pin either of them: an over-cap
    /// body races the client's write against the server's early close, and an
    /// incomplete one is answered by the stack before the handler runs.
    async fn call_object(body: axum::body::Body) -> (StatusCode, String) {
        let base = "http://127.0.0.1:1".to_string();
        let caps = CapsRegistry::new(&base).unwrap();
        let (sender, _receiver) = mpsc::channel(2);
        let state = SimulationState::new(&test_config(&base, REGION), caps, sender);
        let request = Request::builder()
            .method(Method::POST)
            .uri(OBJECT_PATH)
            .body(body)
            .unwrap();
        let peer = ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4321)));
        let answer = handle(State(state), peer, request).await;
        let (parts, body) = answer.into_parts();
        let bytes = to_bytes(body, 1024).await.unwrap();
        (parts.status, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// A body whose read fails once it starts: what a client that drops the
    /// connection mid-`POST` looks like to `to_bytes`.
    struct FailingBody(Option<std::io::Error>);

    impl futures_core::Stream for FailingBody {
        type Item = Result<axum::body::Bytes, std::io::Error>;

        fn poll_next(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Self::Item>> {
            match self.get_mut().0.take() {
                Some(error) => std::task::Poll::Ready(Some(Err(error))),
                None => std::task::Poll::Ready(None),
            }
        }
    }

    #[tokio::test]
    async fn a_raw_body_past_the_cap_is_refused_with_the_limit() {
        let _metrics = CROSS_IN_METRICS.lock().await;
        let before = refuse_count(&ferroan_diag::metrics(), REGION_CROSS_IN_BYTES);
        let (status, body) =
            call_object(axum::body::Body::from(vec![b'x'; CROSS_IN_BYTES + 1])).await;
        assert_eq!(
            status,
            StatusCode::PAYLOAD_TOO_LARGE,
            "the cap is the bound the pin does not have"
        );
        assert_eq!(body, "false");
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_CROSS_IN_BYTES),
            before + 1,
            "the raw path reports the bound the inflated path reports"
        );
    }

    #[tokio::test]
    async fn a_body_that_will_not_read_is_the_pins_null_path_not_a_limit_hit() {
        let _metrics = CROSS_IN_METRICS.lock().await;
        let before = refuse_count(&ferroan_diag::metrics(), REGION_CROSS_IN_BYTES);
        let (status, body) = call_object(axum::body::Body::from_stream(FailingBody(Some(
            std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "the connection closed under the body",
            ),
        ))))
        .await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "`DeserializeJSONOSMap` catches the failed read into null and the \
             handler answers this, not a 413"
        );
        assert_eq!(body, "false");
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_CROSS_IN_BYTES),
            before,
            "no cap was crossed, so a read failure reports no limit"
        );
    }

    #[tokio::test]
    async fn an_oversized_body_is_refused_with_the_limit() {
        let _metrics = CROSS_IN_METRICS.lock().await;
        let before = refuse_count(&ferroan_diag::metrics(), REGION_CROSS_IN_BYTES);
        let (base, task) = serve(None).await;
        let client = client();
        // A gzip body that inflates past the ceiling: the compressed form is
        // small, the inflated one is not.
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&vec![b'x'; CROSS_IN_BYTES + 1]).unwrap();
        let gz = encoder.finish().unwrap();
        let answer = client
            .post(format!("{base}{OBJECT_PATH}"))
            .header("x-content-encoding", "gzip")
            .body(gz)
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(answer.text().await.unwrap(), "false");
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_CROSS_IN_BYTES),
            before + 1,
            "the inflated path reports the bound, with the length it measured"
        );

        task.abort();
    }
}
