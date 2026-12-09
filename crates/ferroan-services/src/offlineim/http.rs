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
//   Addons/OpenSim.Addons.OfflineIM/Remote/OfflineIMServiceRobustConnector.cs
//   Source/OpenSim.Server.Base/ServerUtils.cs
//   Source/OpenSim.Framework/Util.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: GPL-3.0-or-later

//! `POST /offlineim`, the `OfflineIMServicePostHandler`.
//!
//! `METHOD` selects `GET`, `STORE` or `DELETE`; anything else, a missing
//! `METHOD`, an unparseable body, a bad uuid, a refused form field and a store
//! or read that failed all answer the same `Util.DocToBytes` document, which is
//! LF, no BOM, no encoding attribute and a two-space indent. `GET` and `STORE`
//! answer `ServerUtils.BuildXmlResponse` instead: the declaration, no space
//! before `=`, and no indentation.
//!
//! A request that carries `X-SecondLife-Shard` is 403 `text/plain` with an
//! empty body before the body is read, unless `AllowllHTTPRequestIn` is true.
//! A body over `ferroan_http::MAX_QUERY_BYTES` is 413, which Tranquillity does
//! not do: it reads the whole stream.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ferroan_http::{Field, FieldMap, MAX_QUERY_BYTES, build_xml_response, parse_query_string};

use super::message::StoredMessage;
use super::service::OfflineImService;
use super::uuid_text;

/// `BoolResult(false)`, `Util.DocToBytes`.
const FAILURE_XML: &[u8] =
    b"<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>False</RESULT>\n</ServerResponse>";
/// `BoolResult(true)`, `Util.DocToBytes`.
const SUCCESS_XML: &[u8] =
    b"<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>True</RESULT>\n</ServerResponse>";
/// `NullResult`'s reason, word for word.
const BAD_NETWORK_DATA: &str = "Bad network data";

#[derive(Clone)]
pub struct OfflineImHttp {
    inner: Arc<Inner>,
}

struct Inner {
    service: OfflineImService,
    reject_shard_header: bool,
}

impl OfflineImHttp {
    pub(crate) fn new(service: OfflineImService, reject_shard_header: bool) -> Self {
        Self {
            inner: Arc::new(Inner {
                service,
                reject_shard_header,
            }),
        }
    }

    /// Test-only: the service behind the router, for the row reads the fixture
    /// also records.
    #[cfg(test)]
    pub(crate) fn service(&self) -> &OfflineImService {
        &self.inner.service
    }

    pub fn pool_occupancy(&self) -> (u32, u32) {
        self.inner.service.pool_occupancy()
    }

    /// A handle that closes the service's pool after the service has moved
    /// into its router.
    pub fn closer(&self) -> ferroan_db::PoolCloser {
        self.inner.service.closer()
    }

    pub fn into_router(self) -> Router {
        Router::new()
            .route("/offlineim", post(post_offlineim))
            .route("/offlineim/", post(post_offlineim))
            .route("/offlineim/{*rest}", post(post_offlineim))
            .with_state(self)
    }
}

async fn post_offlineim(
    State(http): State<OfflineImHttp>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if http.inner.reject_shard_header && headers.contains_key("X-SecondLife-Shard") {
        return plain(StatusCode::FORBIDDEN);
    }
    let Ok(bytes) = axum::body::to_bytes(body, MAX_QUERY_BYTES).await else {
        ferroan_diag::refuse(
            ferroan_diag::HTTP_QUERY_BYTES,
            ferroan_diag::Kind::Hard,
            MAX_QUERY_BYTES as u64,
            MAX_QUERY_BYTES as u64 + 1,
            "offlineim",
        );
        return plain(StatusCode::PAYLOAD_TOO_LARGE);
    };
    let text = String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes));
    let reply = match parse_query_string(text.trim()) {
        Ok(fields) => dispatch(&http.inner, fields).await,
        // `ServerUtils.ParseQueryString` threw, which the handler's catch turns
        // into the failure result.
        Err(_) => None,
    };
    xml(reply.unwrap_or_else(|| FAILURE_XML.to_vec()))
}

async fn dispatch(inner: &Arc<Inner>, mut fields: FieldMap) -> Option<Vec<u8>> {
    let method = match fields.get("METHOD") {
        Some(Field::Str(text)) => text.clone(),
        // A missing key, or a `name[]` term that parsed to a list.
        Some(_) | None => return None,
    };
    // `request.Remove("METHOD")` before the handler sees the rest.
    fields.shift_remove("METHOD");
    match method.as_str() {
        "GET" => handle_get(&inner.service, &fields).await,
        "STORE" => handle_store(&inner.service, &fields).await,
        "DELETE" => handle_delete(&inner.service, &fields).await,
        _ => None,
    }
}

/// `HandleStore`.
async fn handle_store(service: &OfflineImService, fields: &FieldMap) -> Option<Vec<u8>> {
    let message = StoredMessage::from_fields(fields).ok()?;
    let (success, reason) = service.store_message(&message).await.ok()?;
    let mut map = FieldMap::new();
    map.insert("RESULT".to_string(), Field::Str(bool_text(success)));
    if !success {
        map.insert("REASON".to_string(), Field::Str(reason));
    }
    document(&map)
}

/// `HandleGet`.
async fn handle_get(service: &OfflineImService, fields: &FieldMap) -> Option<Vec<u8>> {
    // `HandleGet` 142-146 answers `NullResult` only when the key is absent. A
    // key whose value is not a string — which a `PrincipalID[]` term parses to,
    // a `List<string>` — is present, so the pin reaches
    // `new UUID(request["PrincipalID"].ToString())`, which throws into the
    // handler's catch and answers the failure document. Folding the two together
    // would answer `<RESULT>NULL</RESULT>` with "Bad network data" where the pin
    // answers `<RESULT>False</RESULT>`, so the `?` below is the failure document
    // for a key that is present, and the NULL result above is only for one that
    // is absent.
    let Some(value) = fields.get("PrincipalID") else {
        let mut map = FieldMap::new();
        map.insert("RESULT".to_string(), Field::Str("NULL".to_string()));
        map.insert(
            "REASON".to_string(),
            Field::Str(BAD_NETWORK_DATA.to_string()),
        );
        return document(&map);
    };
    let text = string_value(value)?;
    let principal = uuid_text::parse(&text)?;
    let messages = service.get_messages(principal).await.ok()?;
    let mut list = FieldMap::new();
    for (index, message) in messages.iter().enumerate() {
        list.insert(format!("im-{index}"), Field::Map(message.to_fields()));
    }
    let mut map = FieldMap::new();
    map.insert("RESULT".to_string(), Field::Map(list));
    document(&map)
}

/// `HandleDelete`.
async fn handle_delete(service: &OfflineImService, fields: &FieldMap) -> Option<Vec<u8>> {
    let text = string(fields, "UserID")?;
    let user = uuid_text::parse(&text)?;
    service.delete_messages(user).await.ok()?;
    Some(SUCCESS_XML.to_vec())
}

fn document(map: &FieldMap) -> Option<Vec<u8>> {
    Some(build_xml_response(map).ok()?.into_bytes())
}

fn string(fields: &FieldMap, key: &str) -> Option<String> {
    string_value(fields.get(key)?)
}

/// The two forms `ServerUtils.ParseQueryString` gives a value the handlers read
/// as text. Anything else — a `name[]` term, which parses to a list — is not one
/// the pin's `(string)` cast and `new UUID` read, and each handler answers what
/// the pin answers for it: `HandleDelete` and the `GET` path's parse failure both
/// reach the handler's catch and its failure result, while `HandleGet` answers
/// `NullResult` only for an absent key.
fn string_value(field: &Field) -> Option<String> {
    match field {
        Field::Str(text) => Some(text.clone()),
        Field::Uuid(text) => Some(text.clone()),
        _ => None,
    }
}

/// `bool.ToString()`, which the C# `RESULT` carries in title case.
fn bool_text(value: bool) -> String {
    if value {
        "True".to_string()
    } else {
        "False".to_string()
    }
}

fn xml(body: Vec<u8>) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/xml")],
        body,
    )
        .into_response()
}

fn plain(status: StatusCode) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "text/plain")],
        Body::empty(),
    )
        .into_response()
}
