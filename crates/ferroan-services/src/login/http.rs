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
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs (604-700, 1133-1287, 1497-1521)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The login connector's seat on the merged root: the two XML-RPC
//! registrations `LLLoginServiceInConnector` makes and the LLSD handler it
//! sets as the server's default.
//!
//! The connector does not own `/`. `LLLoginServiceInConnector.cs` 103–114
//! hands its three registrations to the server it was built with —
//! `AddXmlRPCHandler("login_to_simulator", HandleXMLRPCLogin, false)` and
//! `AddXmlRPCHandler("set_login_level", HandleXMLRPCSetLoginLevel, false)` at
//! 111–112, and `SetDefaultLLSDHandler(HandleLLSDLogin)` at 113 — and
//! `BaseHttpServer` dispatches `UriPath == "/"` by content type over one table
//! shared with every other connector on the listener
//! (`BaseHttpServer.cs` 659–693 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`). [`crate::root`] owns that
//! path now, and [`LoginHttp::into_router`] mounts the dispatch this
//! connector fills.
//!
//! The wire the two modes carry is unchanged by the merge, and the recorded
//! evidence is the same: the XML-RPC mode keeps the pin's order — the empty
//! stream is the 404 (1143–1147), the `Content-Encoding` or
//! `X-Content-Encoding` header equal to `gzip` selects the decompressor
//! (1156–1173), a body the deserializer refuses is the logged 404 (1176–1198),
//! a whitespace method name is the 404 (1201–1202), a method nobody registered
//! is the `-32601` fault with no CORS header (1262–1269), and a handler that
//! throws is the `-32603` fault whose address is the connection's own, never
//! the forwarded-for one (1247–1261). A reply the handler answers is
//! `text/xml`, 200, and carries `Access-Control-Allow-Origin: *` — the found
//! branch adds that header whether the reply is a value or a fault (1260). The
//! LLSD mode is the pin's catch-all: a body that does not decode, a request
//! that is not a map, and a handler that throws all answer 400 with no body
//! (1497–1521); a reply is 200 `application/llsd+xml` with the informal LLSD
//! XML serialization.
//!
//! What the merge does change on this connector's wire is two headers on its
//! error answers, both the pin's and both recorded by
//! `fixtures/grid/gridinfo.json`: `Connection: close`, from the two
//! registrations' `keepAlive: false` — stored at `BaseHttpServer.cs` 415, read at
//! 1213, set at 1285, written by `OSHttpServer/HttpResponse.cs` 280 for the 200
//! and 287 for every other; and `Content-Type: text/html;charset=UTF-8` (262),
//! which the capture's "an empty body" step records on the XML-RPC 404 and which
//! the deleted builders set on none. No recorded login reply names either.
//!
//! Before the dispatch the pin appends three params — the caller endpoint,
//! `request.Url` and the `X-Forwarded-For` header (1218–1233) — and the
//! handlers read them through `LLLoginHandlers`' [`Appended`](super::handlers::Appended). `handlers.rs`
//! carries the rule and `fixtures/login/request-appended-params.json` the
//! recordings; [`crate::root::RootCall`] carries the same values across the
//! table's boundary, owned so a handler's future owns what it reads.
//!
//! The bounds are `http.post-body`'s 1 MiB on both modes, unchanged, and
//! `docs/found/Q36a.md` records each: the pin reads the request stream without
//! a bound; a read the stream fails for another reason is logged and answered
//! the 500 the pin's generic request-read path attempts (855–870); and the
//! peer address arrives through axum's connect-info, which the mount must
//! supply because the pin reads `request.RemoteIPEndPoint` itself.
//!
//! Two things this connector does not do, both recorded in
//! `docs/found/Q36a.md`: it registers no `application/json-rpc` handler, so
//! with no profiles connector selected the merged root answers that content
//! type the 404 it answered before the merge rather than the `-32600` the
//! pin's empty table answers; and the listener-level `OPTIONS` 200 with its
//! three CORS headers is not the router's to answer — the pin answers it
//! before the root branch, and this build answers it through the switch.

use std::sync::Arc;

use axum::Router;
use ferroan_llsd::Llsd;

use super::handlers::LLLoginHandlers;
use super::service::LoginService;
use crate::root::{RootCall, RootDispatch, RootLlsdMethod, RootTable, RootXmlRpcMethod};

/// The login router over one login service and one `HasProxy` flag: the
/// pin's `LLLoginHandlers(m_LoginService, m_Proxy)` pairing (111).
///
/// The bound `docs/LIMITS.md` lists as `http.post-body` now lives in
/// [`crate::root::MAX_ROOT_BODY`], the same 1 MiB on both modes.
#[derive(Clone)]
pub struct LoginHttp {
    service: Arc<dyn LoginService>,
    proxy: bool,
}

impl LoginHttp {
    /// The router holder the tests and, when the native service lands,
    /// `ferroan-robust` construct.
    pub fn new(service: Arc<dyn LoginService>, proxy: bool) -> Self {
        Self { service, proxy }
    }

    /// The service the handlers call.
    pub fn service(&self) -> &dyn LoginService {
        self.service.as_ref()
    }

    /// `HasProxy`: whether the classified address is the forwarded-for one.
    pub fn proxy(&self) -> bool {
        self.proxy
    }

    /// This connector's registrations as the merged root's dispatch: the two
    /// XML-RPC names and the LLSD default. `ferroan-robust` composes it with
    /// the grid-info connector's table and the profiles connector's registry
    /// (`crates/ferroan-robust/src/main.rs`), and `into_router` mounts it on
    /// its own for the tests that drive this connector alone.
    pub fn root_dispatch(&self) -> RootDispatch {
        RootDispatch::new()
            .with_xml_rpc(self.root_table())
            .with_llsd(self.root_llsd())
    }

    /// The two `AddXmlRPCHandler` calls (111–112), each into the pin's one
    /// dictionary. Both pass `keepAlive: false`, which is the
    /// `Connection: close` [`crate::root`] puts on every answer.
    pub fn root_table(&self) -> RootTable {
        let mut table = RootTable::new();
        let proxy = self.proxy;
        let login: RootXmlRpcMethod = Arc::new({
            let service = Arc::clone(&self.service);
            move |call: RootCall| {
                let service = Arc::clone(&service);
                Box::pin(async move {
                    let appended = call.appended();
                    LLLoginHandlers::new(service.as_ref(), proxy)
                        .handle_xmlrpc_login(&call.params, call.peer, &appended)
                        .await
                })
            }
        });
        table.insert("login_to_simulator", login);
        let set_level: RootXmlRpcMethod = Arc::new({
            let service = Arc::clone(&self.service);
            move |call: RootCall| {
                let service = Arc::clone(&service);
                Box::pin(async move {
                    let appended = call.appended();
                    LLLoginHandlers::new(service.as_ref(), proxy)
                        .handle_xmlrpc_set_login_level(&call.params, call.peer, &appended)
                        .await
                })
            }
        });
        table.insert("set_login_level", set_level);
        table
    }

    /// `SetDefaultLLSDHandler(HandleLLSDLogin)` (113): the one handler the
    /// `application/llsd+xml` arm reaches, and the reason a dispatch with no
    /// LLSD handler answers that content type the pin's default 404.
    pub fn root_llsd(&self) -> RootLlsdMethod {
        let service = Arc::clone(&self.service);
        let proxy = self.proxy;
        Arc::new(move |request: &Llsd, peer: std::net::SocketAddr| {
            let service = Arc::clone(&service);
            Box::pin(async move {
                LLLoginHandlers::new(service.as_ref(), proxy)
                    .handle_llsd_login(request, peer)
                    .await
            })
        })
    }

    /// The root route. Serve it with connect-info so the peer address is
    /// available — the module doc's bound paragraph.
    pub fn into_router(self) -> Router {
        self.root_dispatch().into_router()
    }
}
