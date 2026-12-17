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
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs
//   Source/OpenSim.Framework.Servers/MainServer.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The remote-admin XML-RPC listener and its auth (P5.74, Q688).
//!
//! Everything here follows `RemoteAdminPlugin.cs` at Pin10 `7dbaf74dd6`: the
//! configuration read (91–121 and 170), the name table (124–167 and 177), the
//! registration branches (176–194), the request dispatch
//! (`BaseHttpServer.HandleXmlRpcRequests` 1133–1287) and the auth
//! (`InvokeXmlRpcMethod` 215–242, `FailIfRemoteAdminNotAllowed` 244–259,
//! `CheckStringParameters` 2431–2446). The recordings are
//! `fixtures/remote-admin/`, written by `tools/remote-admin-oracle` from the
//! pinned C#: `auth.json` runs the plugin's own `InvokeXmlRpcMethod`,
//! `http.json` runs the pinned `BaseHttpServer` and posts to it, `methods.json`
//! is the two-way cross-read of the name table and `ini.json` is the pin's own
//! Nini answering for the shipped file.
//!
//! # What this module is not
//!
//! It carries no method body. Every name in [`METHOD_NAMES`] belongs to a later
//! row: P5.75 creates a region, P5.75b alerts, broadcasts, dialogs and reports
//! the version, P5.76 lists agents and teleports, P5.76a manages users, P5.76b
//! resets land, P5.77 loads and saves an OAR, P5.77b reads the access list and
//! runs a console command, and P5.77a does the XML and the heightmap. A
//! registered name whose body has not landed answers what the pin answers when
//! a method throws — `InvokeXmlRpcMethod`'s catch at 232–239, so `success`
//! false and a message. The message is Ferroan's own and is recorded in
//! [docs/found/Q688.md](../../../docs/found/Q688.md); the shape is the pin's.
//!
//! # The bind policy
//!
//! Section 5 item 4 of [the Phase 5 region
//! plan](../../../docs/plans/PHASE5-REGION-FEATURES.md) was accepted on
//! 10 December 2026 and recorded as [D179](../../../docs/DECISIONS.md): stay off
//! unless `enabled` is true, and refuse to bind while the password is empty or
//! still the shipped word. The last clause is a
//! departure from the pin, which binds and then accepts any non-empty password
//! when none is configured (TB226, recorded in `auth.json` under "no password is
//! configured"). The shipped `RegionServerDefaults.ini` sets
//! `access_password = unknown` (1893), so [`SHIPPED_PASSWORD`] is the word that
//! trips it, and the shipped file's `enabled = false` (1883) already leaves the
//! listener off.
//!
//! # Member order
//!
//! A reply's struct members go out in ordinal key order. A `Hashtable` of
//! strings enumerates in a per-process order because .NET randomises string
//! hashes, so the pin's own member order is not reproducible between runs;
//! `tools/login-oracle` sorts for the same reason and `auth.json` records the
//! sorted order.

use std::borrow::Cow;
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::body::HttpBody;
use axum::extract::State;
use axum::extract::connect_info::ConnectInfo;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use base64::Engine;
use flate2::read::GzDecoder;
use std::future::poll_fn;
use std::io::Read;
use std::pin::Pin;

use ferroan_diag::{self, Kind, REMOTE_ADMIN_REQUEST_BODY};
use ferroan_llsd::xml::{self, Element};
use ferroan_scene::{PresenceRow, ServerTeleport, TerrainFrame};
use uuid::Uuid;

use crate::config::RemoteAdminSettings;
use crate::region_info_write::parse_double_en_us;

/// `Constants.TeleportFlags.ViaLocation` (`Constants.cs` 122, `1 << 4`), the
/// flag `XmlRpcTeleportAgentMethod` passes at 2258.
const TELEPORT_FLAG_VIA_LOCATION: u32 = 1 << 4;

/// The region the P5.76 method bodies read (Q693).
///
/// The pin reaches its scene through `m_application.SceneManager`
/// (`GetSceneFromRegionParams` 2475–2505, and the two root lookups at
/// `SceneManager.cs` 469–481 and 505–517), which walks every scene the
/// simulator hosts. A Ferroan region process hosts one, so the walk resolves to
/// this struct's identity or answers the pin's not-found text, and the frame
/// behind it holds the presences.
#[derive(Clone)]
pub struct AdminRegion {
    /// `Scene.RegionInfo.RegionID` — `[RegionInfo] id`, which
    /// `GetSceneFromRegionParams` compares against a parsed `region_id`.
    pub id: Uuid,
    /// `Scene.Name` — the configured region name, which the same helper
    /// compares against a `region_name` and `XmlRpcGetAgentsMethod` reports at
    /// 2164.
    pub name: String,
    /// `Scene.RegionInfo.RegionHandle` — `[Network] region_handle`'s derived
    /// handle, the one `RequestTeleportLocation` 5404 writes for a name that is
    /// the region's own.
    pub handle: u64,
    /// The scope id the grid lookup would carry (`RegionInfo.ScopeID`, 5409).
    pub scope: Uuid,
    /// The frame that holds the presences, or `None` before the scene loaded.
    /// `None` is the pin's "no scene matches" case for every lookup: a region
    /// with no scene answers the not-found text, never a list.
    pub frame: Option<Arc<TerrainFrame>>,
}

impl AdminRegion {
    /// Every presence the frame holds, sorted by uuid (`PresenceRow` records
    /// why the order is Ferroan's own). `None` with no frame.
    async fn presence_rows(&self) -> Option<Vec<PresenceRow>> {
        self.frame.as_ref()?.presence_rows().ok()?.wait().await.ok()
    }
}

/// Bytes in one remote-admin XML-RPC request body (`remote-admin.request-body`).
///
/// The pin's only cap is the one its HTTP parser puts on every request:
/// `OSHttpServer/HttpRequest.cs` 15 declares `MAXCONTENTLENGTH` as
/// `250 * 1024 * 1024`, and 327–328 answers `413 Request Entity Too Large` when
/// the declared `Content-Length` is past it. `XmlRpcRequestDeserializer` itself
/// has no cap, so this bound is the pin's HTTP-layer one and nothing tighter.
pub const MAX_REQUEST_BODY: usize = 250 * 1024 * 1024;

/// The password the shipped `RegionServerDefaults.ini` sets (1893).
///
/// Section 5 item 4 refuses to bind while the configured password is this word,
/// because an operator who left it has not chosen one.
pub const SHIPPED_PASSWORD: &str = "unknown";

/// `XmlRpcErrorCodes.SERVER_ERROR_METHOD`, the fault code
/// `BaseHttpServer.HandleXmlRpcRequests` answers for a method nobody registered
/// (1266–1268). `fixtures/remote-admin/http.json` records the value under
/// `error_codes`.
pub const SERVER_ERROR_METHOD: i32 = -32601;

/// The method `RemoteAdminPlugin.cs` 176–177 adds only when `enabled_methods`
/// is not empty, and P5.77b gives its body.
pub const CONSOLE_COMMAND_METHOD: &str = "admin_console_command";

/// The names `RemoteAdminPlugin.Initialise` puts in its `availableMethods`
/// table, in the order it adds them (124–167), before the conditional
/// [`CONSOLE_COMMAND_METHOD`] (177).
///
/// `fixtures/remote-admin/methods.json` is the cross-read: the oracle lifts
/// these names out of the pinned source in source order and the test compares
/// the two, so a name the pin adds or drops fails the build.
pub const METHOD_NAMES: &[&str] = &[
    "admin_alert_user",
    "admin_broadcast",
    "admin_create_region",
    "admin_delete_region",
    "admin_close_region",
    "admin_modify_region",
    "admin_region_query",
    "admin_shutdown",
    "admin_dialog",
    "admin_restart",
    "admin_load_heightmap",
    "admin_save_heightmap",
    "admin_reset_land",
    "admin_get_agents",
    "admin_teleport_agent",
    "admin_create_user",
    "admin_create_user_email",
    "admin_exists_user",
    "admin_update_user",
    "admin_authenticate_user",
    "admin_load_xml",
    "admin_save_xml",
    "admin_load_oar",
    "admin_save_oar",
    "admin_acl_clear",
    "admin_acl_add",
    "admin_acl_remove",
    "admin_acl_list",
    "admin_estate_reload",
    "admin_refresh_search",
    "admin_refresh_map",
    "admin_get_opensim_version",
    "admin_get_agent_count",
];

/// What the configuration decides about the listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindPolicy {
    /// `[RemoteAdmin]` is absent or `enabled` is false (91–95). Nothing binds
    /// and no route is served, which is what the shipped file gives.
    Off,
    /// Section 5 item 4: `enabled` is true but no usable password is configured.
    /// Nothing binds, and the refusal is logged.
    Refused(BindRefusal),
    /// `port` is zero, so the plugin gets the region's own HTTP server
    /// (`MainServer.GetHttpServer` 377–380 answers `DefaultServer` for port 0
    /// and never reads the address). The XML-RPC dispatch goes on that server's
    /// root, which is the only path `BaseHttpServer.HandleRequest` dispatches it
    /// from (639–701).
    Shared,
    /// `port` is non-zero, so a server of its own is created and started
    /// (`MainServer.cs` 387–399). `address` is `None` when `bind_ip_address` is
    /// empty, and the server then binds where `[Network] bind_ip_address` says
    /// (118–120).
    Listen { address: Option<IpAddr>, port: u16 },
}

/// Why section 5 item 4 refused to bind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindRefusal {
    /// `access_password` is absent or empty. The pin binds here and accepts any
    /// non-empty password (TB226, `FailIfRemoteAdminNotAllowed` 253).
    EmptyPassword,
    /// `access_password` is still [`SHIPPED_PASSWORD`].
    ShippedPassword,
    /// `bind_ip_address` is not an address. `RemoteAdminPlugin.cs` 120 parses it
    /// with `IPAddress.Parse`, not `TryParse`, so the pin throws an
    /// `ArgumentException` that its `catch (NullReferenceException)` at 197 does
    /// not catch and no listener is created. Ferroan refuses to bind and logs
    /// the value instead of falling back to every interface, which is the other
    /// way a typo would move a listener.
    BadAddress(String),
}

impl BindRefusal {
    /// The reason the log line and the found record carry.
    pub fn reason(&self) -> Cow<'_, str> {
        match self {
            Self::EmptyPassword => Cow::Borrowed("access_password is empty"),
            Self::ShippedPassword => Cow::Borrowed("access_password is still the shipped word"),
            Self::BadAddress(value) => Cow::Owned(format!(
                "[RemoteAdmin] bind_ip_address \"{value}\" is not an IP address"
            )),
        }
    }
}

/// A configured name that is not a registered method (TB242).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownMethod(pub String);

impl std::fmt::Display for UnknownMethod {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "[RemoteAdmin] enabled_methods names {0}, which RemoteAdminPlugin does not register",
            self.0
        )
    }
}

impl std::error::Error for UnknownMethod {}

/// The listener's state: the password, the address list and the registered
/// names. Built once from the configuration, as the plugin builds them once in
/// `Initialise`.
#[derive(Clone)]
pub struct RemoteAdmin {
    /// `m_requiredPassword` (100). Empty means the pin accepts any non-empty
    /// password; [`BindPolicy::Refused`] keeps that case from binding, so the
    /// listener never runs with it empty.
    password: String,
    /// `m_accessIP` (103–115). Empty means every address is allowed (246).
    allowed: HashSet<String>,
    /// The names `AddXmlRPCHandler` registered (185, 192).
    registered: HashSet<String>,
    /// The region the P5.76 bodies read (Q693). `None` on a listener built
    /// without one — a test, or a region whose scene has not loaded — which is
    /// the pin's "no scene matches" case: every region-parameter lookup answers
    /// the not-found text and no body lists an agent.
    region: Option<AdminRegion>,
}

impl RemoteAdmin {
    /// Build the listener from the configuration, or report the configured name
    /// that is not a method (TB242).
    ///
    /// The pin lower-cases only the comparison against `"all"` (181) and looks
    /// every whitelist name up case-sensitively (192), so the whitelist is
    /// case-sensitive here too. A name it does not know throws
    /// `KeyNotFoundException`, and `Initialise` catches only
    /// `NullReferenceException` (197), so the pin fails to start. Ferroan
    /// returns the error and the caller stops startup rather than serve a
    /// whitelist it did not apply.
    pub fn new(settings: &RemoteAdminSettings) -> Result<Self, UnknownMethod> {
        Ok(Self {
            password: settings.access_password.clone(),
            allowed: settings.access_ip_addresses.iter().cloned().collect(),
            registered: register(&settings.enabled_methods)?,
            region: None,
        })
    }

    /// Attach the region the P5.76 method bodies read (Q693, P5.76). The pin's
    /// plugin reaches it through `m_application.SceneManager`, which is set by
    /// the constructor from the `IOpenSimBase`; Ferroan's listener is built
    /// before the scene loads on one path and after it on another, so the
    /// region is attached here rather than read in `new`. A listener without
    /// one answers the pin's not-found text for every region parameter.
    pub fn with_region(mut self, region: AdminRegion) -> Self {
        self.region = Some(region);
        self
    }

    /// What the configuration decides about the listener.
    ///
    /// A [`BindPolicy::Listen`] whose `address` is `None` binds where
    /// `[Network] bind_ip_address` says: the plugin passes `null` for the
    /// address when `bind_ip_address` is empty (118–120) and
    /// `MainServer.GetHttpServer` then uses `DefaultListenIPAddress`
    /// (`MainServer.cs` 394).
    pub fn bind_policy(settings: &RemoteAdminSettings, http_port: u16) -> BindPolicy {
        if !settings.enabled {
            return BindPolicy::Off;
        }
        if settings.access_password.is_empty() {
            return BindPolicy::Refused(BindRefusal::EmptyPassword);
        }
        if settings.access_password == SHIPPED_PASSWORD {
            return BindPolicy::Refused(BindRefusal::ShippedPassword);
        }
        // 119-120 reads and parses the address before 121 asks for the server,
        // so an unusable one is refused even when the port is zero and the
        // address would not be used.
        let address = match settings.bind_ip_address.as_str() {
            "" => None,
            text => match text.parse() {
                Ok(address) => Some(address),
                Err(_) => {
                    return BindPolicy::Refused(BindRefusal::BadAddress(text.to_owned()));
                }
            },
        };
        // GetHttpServer answers DefaultServer for port 0 (377–380) and again
        // when the port is the default server's own (382–385), so the dispatch
        // lands on the region's HTTP server and no socket of its own is bound.
        // Ferroan refuses `http_listener_ssl` and `https_listener` outright
        // (`config.rs` 437–445), so the default server is always that server and
        // the second test is `http_port`; where the pin's default server could be
        // the SSL one on `http_listener_sslport`, that configuration does not
        // start here.
        if settings.port == 0 || settings.port == http_port {
            return BindPolicy::Shared;
        }
        BindPolicy::Listen {
            address,
            port: settings.port,
        }
    }

    /// `BaseHttpServer.HandleXmlRpcRequests` (1133–1287) for one request body,
    /// with `RemoteAdminPlugin.InvokeXmlRpcMethod` (215–242) inside it.
    ///
    /// `caller` is the address the pin compares against the list, which is
    /// `remoteClient.Address.ToString()` (228). `gzip` is true when either
    /// `Content-Encoding` or `X-Content-Encoding` says `gzip` (1158).
    pub async fn handle(&self, body: &[u8], caller: IpAddr, gzip: bool) -> Reply {
        // 1140–1153: an unreadable or empty body is 404 with no body and the
        // connection closed.
        if body.is_empty() {
            return Reply::NotFound;
        }
        let plain;
        let body: &[u8] = if gzip {
            let mut decoder = GzDecoder::new(body);
            let mut inflated = Vec::new();
            // The reader stops one byte past the cap, so the buffer can never
            // grow past it. Checking the length after `read_to_end` would admit
            // a few hundred KiB of gzip that expands to gigabytes and allocate
            // all of it first; the declared `Content-Length` check above says
            // nothing about what the stream holds.
            let mut bounded = (&mut decoder).take(MAX_REQUEST_BODY as u64 + 1);
            // 1155–1163 wraps the stream when either header says gzip, and the
            // catch at 1164–1173 covers only that construction, which reads nothing.
            // A body that is not gzip therefore fails inside the deserialize
            // block at 1176–1189, whose catch logs and leaves the request null,
            // so the answer is the 404 set at 1137 and not a 400. `http.json`
            // records both halves: a gzip body runs the method, and a body that
            // is not gzip answers 404 with no body. The reason here is flate2's
            // and not .NET's, which the pin logs instead.
            if let Some(error) = bounded.read_to_end(&mut inflated).err() {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "Fail to decode XMLRPC request from {caller}: {error}"
                );
                return Reply::NotFound;
            }
            // One byte past the cap means the stream held more than the cap,
            // and it is refused before it is parsed.
            if inflated.len() > MAX_REQUEST_BODY {
                refuse_body(inflated.len());
                return Reply::TooLarge;
            }
            plain = inflated;
            &plain
        } else {
            body
        };
        self.dispatch(body, caller).await
    }

    /// The dispatch once the body is plain text.
    async fn dispatch(&self, body: &[u8], caller: IpAddr) -> Reply {
        let request = match MethodCall::parse(body) {
            Ok(request) => request,
            Err(error) => {
                // 1176–1189: a body the deserializer refuses is logged as a
                // warning and answered 404 with no body. The body argument
                // stays whole: the record takes the body's length alone, its
                // hex excerpt stops at `ferroan_diag`'s 256 bytes and its
                // error field at the crate's 4096, so the ring line is
                // bounded without a sample here. The error text is the half
                // the record does not bound — it also goes into the warning
                // below, which carries no cap of its own — so the parse
                // quotes it through [`sample`].
                ferroan_diag::log_malformed("remote-admin", body, &error);
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "Fail to decode XMLRPC request from {caller}: {error}"
                );
                return Reply::NotFound;
            }
        };
        // 1201–1203: a blank method name is 404 with no body. The pin tests
        // IsNullOrWhiteSpace on the name the deserializer produced and then
        // takes that name as it is: the lookup at 1212 is a dictionary hit on
        // the raw string and the fault at 1267 writes it back inside brackets.
        // The padded-name cases `http.json` records settle it — a registered
        // method posted ` admin_broadcast ` faults with the caller's own spaces
        // inside the brackets rather than dispatching — so nothing here trims
        // the name. The blank test keeps the pin's rule, a name of only
        // whitespace being blank.
        let name = &request.method;
        if name.trim().is_empty() {
            return Reply::NotFound;
        }
        if !self.registered.contains(name) {
            // 1262–1269: nobody registered the name, so the server answers a
            // fault. The CORS header is added only inside the branch where a
            // method was found (1260), so this reply carries none.
            return Reply::Xml {
                body: fault(
                    SERVER_ERROR_METHOD,
                    &format!("Requested method [{name}] not found"),
                ),
                cors: false,
            };
        }
        Reply::Xml {
            body: self.invoke(name, &request, caller).await,
            cors: true,
        }
    }

    /// `InvokeXmlRpcMethod` (215–242): the password and address checks, then
    /// the method body, with every failure answered as the pin answers it.
    async fn invoke(&self, name: &str, request: &MethodCall, caller: IpAddr) -> Vec<u8> {
        let mut data: Vec<(String, Value)> = Vec::new();
        let outcome = match self.check(request, caller, &mut data) {
            // 2145 onward is the body of P5.76's two methods. What the pin
            // answers when a body throws is what answers for every other name
            // this build has not ported.
            Ok(()) => self.body(name, request_members(request)).await,
            Err(message) => Err(message),
        };
        match outcome {
            Ok(rows) => data.extend(rows),
            // 232–239: the body threw, the catch logs and records the message.
            // `accepted` is already false when a check set it.
            Err(message) => {
                tracing::error!(
                    target: "ferroan::remote-admin",
                    "Method {name} failed.  Exception {message}"
                );
                data.push(("success".to_owned(), Value::Boolean(false)));
                data.push(("error".to_owned(), Value::String(message)));
            }
        }
        data.sort_by(|left, right| left.0.cmp(&right.0));
        response(&data)
    }

    /// One method body, in the pin's own order of names.
    ///
    /// `members` is the request struct the two checks at 224–228 admitted. A
    /// name this build has not ported answers what the pin answers when a
    /// method throws: `InvokeXmlRpcMethod`'s catch at 232–239, so `success`
    /// false and a message. The message is Ferroan's own and is recorded in
    /// [docs/found/Q688.md](../../../docs/found/Q688.md); the shape is the
    /// pin's.
    async fn body(
        &self,
        name: &str,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, String> {
        match name {
            ADMIN_GET_AGENTS => self.get_agents(members).await,
            ADMIN_TELEPORT_AGENT => self.teleport_agent(members).await,
            _ => Err(format!("method {name} is not implemented in this build")),
        }
    }

    /// The two checks and the body call, in the pin's order.
    fn check(
        &self,
        request: &MethodCall,
        caller: IpAddr,
        data: &mut Vec<(String, Value)>,
    ) -> Result<(), String> {
        // 224: the first parameter must be the request struct. A parameter that
        // is missing or of another type throws here, before any check runs, and
        // the reply then carries only `success` and `error`.
        let endpoint = Value::Endpoint;
        let first = request.params.first().unwrap_or(&endpoint);
        let members = match first {
            Value::Struct(members) => members,
            Value::Nil => {
                // A `<nil/>` parameter casts to a null `Hashtable`, so the cast
                // at 224 succeeds and `CheckStringParameters`' `Contains` at
                // 2435 throws instead. The message is .NET's null-reference
                // text, which `auth.json` records under "the first parameter is
                // nil" rather than Ferroan reading it.
                return Err("Object reference not set to an instance of an object.".to_owned());
            }
            other => {
                return Err(format!(
                    "Unable to cast object of type '{0}' to type 'System.Collections.Hashtable'.",
                    other.clr_type()
                ));
            }
        };
        // 226 -> 2431-2446: the password key must be present and not empty.
        let password = match members.iter().find(|(key, _)| key == "password") {
            None => {
                data.push(("accepted".to_owned(), Value::Boolean(false)));
                return Err("missing string parameter password".to_owned());
            }
            Some((_, Value::String(text))) if text.is_empty() => {
                data.push(("accepted".to_owned(), Value::Boolean(false)));
                return Err("parameter password is empty".to_owned());
            }
            // 2435 then 2440: a `<nil/>` member leaves the key present with a null
            // value, so `Contains` is true and `(string)null` does not throw at
            // 228 either. The throw is `String.IsNullOrEmpty(null)` at 2440, which
            // gives the same message as an empty string and the same `accepted`
            // member. `auth.json` records it under "the password member is nil",
            // and it is not the cast fault the next arm answers: only a value that
            // is neither null nor a string boxes as something `(string)` refuses.
            Some((_, Value::Nil)) => {
                data.push(("accepted".to_owned(), Value::Boolean(false)));
                return Err("parameter password is empty".to_owned());
            }
            Some((_, Value::String(text))) => text,
            Some((_, other)) => {
                return Err(format!(
                    "Unable to cast object of type '{0}' to type 'System.String'.",
                    other.clr_type()
                ));
            }
        };
        // 228 -> 244-259: the address list first, then the password.
        let address = caller.to_string();
        if !self.allowed.is_empty() && !self.allowed.contains(&address) {
            tracing::warn!(
                target: "ferroan::remote-admin",
                "Unauthorized access blocked from IP {address}"
            );
            data.push(("accepted".to_owned(), Value::Boolean(false)));
            return Err("not authorized".to_owned());
        }
        if !self.password.is_empty() && password != &self.password {
            tracing::warn!(
                target: "ferroan::remote-admin",
                "Wrong password, blocked access from IP {address}"
            );
            data.push(("accepted".to_owned(), Value::Boolean(false)));
            return Err("wrong password".to_owned());
        }
        Ok(())
    }

    /// `XmlRpcGetAgentsMethod` (2145–2208), registered as `admin_get_agents`
    /// (140): the region's presences as one region row of agent rows.
    ///
    /// Every member the pin adds is a `ToString()` of the value it reads, so
    /// every one is an XML-RPC `<string>` — the position, the look and the
    /// velocity are float texts, the three flags are `True`/`False`, the type is
    /// `User` or `Npc`, and the ids and the parcel are uuid texts. The reply is
    /// re-ordered into ordinal key order at every level, as
    /// `fixtures/remote-admin/README.md` records for the pin's per-process hash
    /// order.
    async fn get_agents(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, String> {
        // 2151–2153: `includeChildren` starts false. A member named
        // `include_children` is cast to a string and `bool.TryParse`d, and a
        // text that does not parse leaves it false — `TryParse` writes false to
        // its out parameter when it refuses — so an unreadable value is the
        // default rather than a failure. A `<nil/>` member casts to null and
        // `bool.TryParse(null, …)` refuses the same way.
        let include_children = match find(members, "include_children") {
            None | Some(Value::Nil) => false,
            Some(Value::String(text)) => dotnet_bool_parse(text),
            Some(other) => return Err(cast_fault(other, "System.String")),
        };
        // 2156: `GetSceneFromRegionParams`. Unlike most bodies this one does not
        // call `CheckRegionParams` first, so a request with no region parameter
        // reaches 2500's own throw rather than 2469's.
        let region = self.region_for(members)?;
        let rows = region.presence_rows().await.unwrap_or_default();
        let mut agents = Vec::with_capacity(rows.len());
        for row in &rows {
            // 2166–2167: a child agent is skipped unless the caller asked for
            // them. `IsChildAgent` is the flag (ScenePresence.cs 1001, 1185),
            // not the frame's wider "not root" test.
            if row.child && !include_children {
                continue;
            }
            // 2170–2192, in the pin's own member set. `Lookat` is the stored
            // camera at axis with Z dropped and normalised (648–655), which
            // `PresenceRow::look_at` already holds; `currentParcelUUID` is the
            // pin's `UUID.Zero` field initial (197) when the frame holds no
            // parcel for the presence.
            agents.push(Value::Struct(ordinal(vec![
                ("name".to_owned(), Value::String(row.name.clone())),
                ("id".to_owned(), Value::String(row.uuid.to_string())),
                (
                    "type".to_owned(),
                    Value::String(presence_type_text(row.kind).to_owned()),
                ),
                (
                    "current_parcel_id".to_owned(),
                    Value::String(row.parcel.unwrap_or_else(Uuid::nil).to_string()),
                ),
                (
                    "pos_x".to_owned(),
                    Value::String(float_text(row.position[0])),
                ),
                (
                    "pos_y".to_owned(),
                    Value::String(float_text(row.position[1])),
                ),
                (
                    "pos_z".to_owned(),
                    Value::String(float_text(row.position[2])),
                ),
                (
                    "lookat_x".to_owned(),
                    Value::String(float_text(row.look_at[0])),
                ),
                (
                    "lookat_y".to_owned(),
                    Value::String(float_text(row.look_at[1])),
                ),
                (
                    "lookat_z".to_owned(),
                    Value::String(float_text(row.look_at[2])),
                ),
                (
                    "vel_x".to_owned(),
                    Value::String(float_text(row.velocity[0])),
                ),
                (
                    "vel_y".to_owned(),
                    Value::String(float_text(row.velocity[1])),
                ),
                (
                    "vel_z".to_owned(),
                    Value::String(float_text(row.velocity[2])),
                ),
                (
                    "is_flying".to_owned(),
                    Value::String(dotnet_bool_text(row.flying).to_owned()),
                ),
                (
                    "is_sat_on_ground".to_owned(),
                    Value::String(dotnet_bool_text(row.sit_ground).to_owned()),
                ),
                (
                    "is_sat_on_object".to_owned(),
                    Value::String(dotnet_bool_text(row.sat_on_object).to_owned()),
                ),
            ])));
        }
        // 21205–2206: one region row, then `success`. The pin adds `name` and
        // `id` to the region before it walks the presences and `agents` after,
        // and the ordinal order the fixture records is what Ferroan writes.
        Ok(vec![
            (
                "regions".to_owned(),
                Value::Array(vec![Value::Struct(ordinal(vec![
                    ("name".to_owned(), Value::String(region.name.clone())),
                    ("id".to_owned(), Value::String(region.id.to_string())),
                    ("agents".to_owned(), Value::Array(agents)),
                ]))]),
            ),
            ("success".to_owned(), Value::Boolean(true)),
        ])
    }

    /// `XmlRpcTeleportAgentMethod` (2210–2263), registered as
    /// `admin_teleport_agent` (141).
    ///
    /// The reply is `success` true for every agent the two lookups find, and a
    /// throw for every request that names none: 2261's comment is the pin's own
    /// — "We have no way of telling the failure of the actual teleport". What
    /// the teleport does after that belongs to the frame's door and the
    /// circuit's seat (Q482c), which own the presence check, the packets and the
    /// hop; this body resolves the agent, reads the position and the look the
    /// pin defaults to, and hands the spec over.
    async fn teleport_agent(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, String> {
        // 2219–2239: the name pair first when both keys are present, then the
        // id, then the throw. The two lookups reach root presences only —
        // `SceneManager.TryGetRootScenePresence` 469–481 requires
        // `!IsChildAgent` through `TryGetSceneRootPresence`
        // (SceneGraph.cs 1091–1102), and `TryGetRootScenePresenceByName`
        // 505–517 requires it of the presence the name match returned.
        let named = match (
            find(members, "agent_first_name"),
            find(members, "agent_last_name"),
        ) {
            (Some(first), Some(last)) => Some((dotnet_to_string(first)?, dotnet_to_string(last)?)),
            _ => None,
        };
        // The scene both lookups walk. A listener with no region — a test, or a
        // region whose scene has not loaded — holds no presences, so every
        // lookup below answers its not-found text, which is what the pin answers
        // when its manager holds no scene.
        let region = self.region.as_ref();
        let rows = match region {
            Some(region) => region.presence_rows().await.unwrap_or_default(),
            None => Vec::new(),
        };
        let row = if let Some((first, last)) = named {
            // `SceneGraph.GetScenePresence(firstName, lastName)` 1027–1037
            // compares the two parts with `StringComparison.CurrentCultureIgnoreCase`
            // and returns the first match; `TryGetRootScenePresenceByName` then
            // tests that one presence and moves to the next *scene* when it is a
            // child. With one scene a child that matches the name first is
            // therefore the answer the lookup fails on, even where a root behind
            // it carries the same name. The comparison is ASCII-folded here:
            // the fixture's names are ASCII, where the two agree, and
            // docs/found/Q693.md records the rest of the current-culture rule.
            let found = rows.iter().find(|row| {
                row.first.eq_ignore_ascii_case(&first) && row.last.eq_ignore_ascii_case(&last)
            });
            match found {
                Some(row) if !row.child => row.clone(),
                _ => {
                    return Err(format!(
                        "No agent found with agent_first_name {first} and agent_last_name {last}"
                    ));
                }
            }
        } else if let Some(raw) = find(members, "agent_id") {
            // 2231–2238: the id is a real `(string)` cast, unlike the two name
            // parts above, which are `.ToString()` on whatever the member holds.
            let raw = cast_string(raw)?;
            match dotnet_uuid_parse(raw) {
                None => {
                    return Err(format!(
                        "agent_id {raw} does not have the correct id format"
                    ));
                }
                Some(id) => {
                    match rows.iter().find(|row| row.uuid == id && !row.child) {
                        Some(row) => row.clone(),
                        // 2236: the pin prints the parsed id, not the caller's
                        // text, so a name it accepted reads back in its own
                        // spelling.
                        None => {
                            return Err(format!(
                                "No agent with agent_id {id} found in this simulator"
                            ));
                        }
                    }
                }
            }
        } else {
            return Err(
                "No agent_id or agent_first_name and agent_last_name parameters specified"
                    .to_owned(),
            );
        };

        // 2240–2241: `region_name` is read only when the key is present. An
        // absent key and a `<nil/>` member both leave the pin's `regionName`
        // null, and both reach the same throw below, so the two read alike.
        let region_name = optional_string(members, "region_name")?;
        // 2243–2249: `ParseFloat` 2413–2430 defaults each component to the
        // presence's own value, and a text that does not parse throws rather
        // than defaulting. `pos` and `lookAt` are declared bare at 2214, so
        // every one of the six components is assigned here.
        let position = [
            parse_float(members, "pos_x", row.position[0])?,
            parse_float(members, "pos_y", row.position[1])?,
            parse_float(members, "pos_z", row.position[2])?,
        ];
        let look_at = [
            parse_float(members, "lookat_x", row.look_at[0])?,
            parse_float(members, "lookat_y", row.look_at[1])?,
            parse_float(members, "lookat_z", row.look_at[2])?,
        ];

        // 2257–2258 → `Scene.RequestTeleportLocation` (Scene.cs 5382–5418) with
        // `Constants.TeleportFlags.ViaLocation` (16).
        let Some(region) = region else {
            // Unreachable: `rows` is empty without a region, so the lookup above
            // has already answered its not-found text. The arm answers the
            // pin's own reply rather than panicking on an outside request.
            tracing::info!(
                target: "ferroan::remote-admin",
                "admin_teleport_agent: the region has no scene; no teleport is requested"
            );
            return Ok(vec![("success".to_owned(), Value::Boolean(true))]);
        };
        let spec = match region_name.as_deref() {
            // 5403–5405: a name that is this region's own is its own handle, so
            // the landing is inside the region.
            Some(name) if *name == region.name => ServerTeleport::WithinRegion {
                position,
                look_at,
                flags: TELEPORT_FLAG_VIA_LOCATION,
            },
            // 5406–5415: any other name — and the absent one, whose
            // `RegionURI(null)` is invalid at RegionURI.cs 109–110 — goes
            // through the grid service, which answers no region this process
            // does not host. The pin then sends the viewer a `TeleportFailed`
            // and teleports nothing (5412–5416). Ferroan teleports nothing; the
            // packet is the gap docs/found/Q693.md records, and the reply is
            // the pin's either way, because 2261 says the method cannot tell.
            _ => {
                let name = region_name.unwrap_or_default();
                tracing::info!(
                    target: "ferroan::remote-admin",
                    "admin_teleport_agent: region '{name}' is not this region; no teleport is requested"
                );
                return Ok(vec![("success".to_owned(), Value::Boolean(true))]);
            }
        };
        let Some(frame) = region.frame.as_ref() else {
            return Err("The region's scene is not loaded".to_owned());
        };
        match frame.server_teleport(row.uuid, spec) {
            Ok(pending) => {
                // The door's refusal is the pin's silent return: a null or
                // deleted presence answers nothing (Scene.cs 5391–5393), and a
                // seat that is absent or full drops the command with the cause
                // reported through its own limit id. Neither reaches the reply,
                // which 2261 says cannot tell.
                if let Err(refusal) = pending.wait().await {
                    tracing::info!(
                        target: "ferroan::remote-admin",
                        "admin_teleport_agent: the teleport for {} was not queued: {refusal:?}",
                        row.uuid
                    );
                }
            }
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "admin_teleport_agent: the frame refused the teleport for {}: {error}",
                    row.uuid
                );
            }
        }
        Ok(vec![("success".to_owned(), Value::Boolean(true))])
    }

    /// `GetSceneFromRegionParams` (2475–2505): the scene a `region_id` or a
    /// `region_name` names, or the pin's throw.
    ///
    /// The pin walks every scene the simulator hosts through
    /// `SceneManager.TryGetScene` (363–371), which is a dictionary hit on the
    /// id or on the name — the name comparison is therefore ordinal, not
    /// case-insensitive, unlike the presence lookup above. A Ferroan region
    /// process hosts one scene, so the walk resolves to this region's own
    /// identity or answers the not-found text. With no region attached — a
    /// listener built without one, or a region whose scene has not loaded —
    /// every id and every name misses, which is what the pin answers when its
    /// manager holds none.
    fn region_for(&self, members: &[(String, Value)]) -> Result<&AdminRegion, String> {
        // 2479–2489: `region_id` first, and only when the key is present and
        // not empty after the `(string)` cast. An empty value, a `<nil/>` member
        // and an absent key all fall through to the name.
        if let Some(text) = optional_string(members, "region_id")? {
            // 2481: `(UUID)(string)` is OpenMetaverse's explicit operator, which
            // parses and answers the nil uuid on text it refuses rather than
            // throwing, so a malformed id reads as a lookup of the nil uuid.
            let id = dotnet_uuid_parse(&text).unwrap_or_else(Uuid::nil);
            return match &self.region {
                Some(region) if region.id == id => Ok(region),
                _ => Err(format!("Region ID {id} not found")),
            };
        }
        if let Some(text) = optional_string(members, "region_name")? {
            return match &self.region {
                Some(region) if region.name == text => Ok(region),
                _ => Err(format!("Region {text} not found")),
            };
        }
        // 2500–2503: no parameter at all. The pin sets `responseData["error"]`
        // here too, and the catch at 232–239 writes the same text over it with
        // `success` false, so the reply carries `error` and `success` and no
        // `accepted`.
        Err("no region_name or region_id given".to_owned())
    }

    /// The router a server of its own serves (`MainServer.cs` 387–399).
    ///
    /// A fresh `BaseHttpServer` carries the root handler and nothing else, so
    /// the root is the only path that answers anything. `HandleRequest` tests
    /// the path at 639 and never the method, so a GET at the root reaches the
    /// XML-RPC dispatch like a POST does; every other path finds no handler and
    /// falls out with no buffer, which is 200, no body and the default content
    /// type. `OPTIONS` is answered before the path is tested (622–637), on any
    /// path. `fixtures/remote-admin/http.json` records each of those.
    pub fn router(admin: Arc<RemoteAdmin>) -> Router {
        Router::new()
            .route("/", any(root))
            .fallback(unmatched)
            .with_state(admin)
    }

    /// The middleware the region's own HTTP server carries when `port` is zero.
    ///
    /// Applied to the whole app, it answers the root for every method except
    /// `OPTIONS` and passes everything else on, so the caps fallback keeps
    /// answering `/` for `OPTIONS` exactly as it does today and no other route
    /// changes.
    pub async fn middleware(
        State(admin): State<Arc<RemoteAdmin>>,
        request: BoxedRequest,
        next: axum::middleware::Next,
    ) -> Response {
        if request.method() == Method::OPTIONS || request.uri().path() != "/" {
            return next.run(request).await;
        }
        root_with(&admin, request).await
    }
}

/// The names `AddXmlRPCHandler` would register for `enabled_methods`.
///
/// 176–177 adds [`CONSOLE_COMMAND_METHOD`] whenever the key is not empty, and
/// 181–194 then either registers every name in the table or only the named ones.
/// An empty key therefore registers everything except the console command,
/// which is what the pin's own comment (172–175) says and what the code does.
pub fn registered_names(enabled_methods: &str) -> Vec<String> {
    let mut names: Vec<String> = METHOD_NAMES.iter().map(|name| (*name).to_owned()).collect();
    if !enabled_methods.is_empty() {
        names.push(CONSOLE_COMMAND_METHOD.to_owned());
    }
    if enabled_methods.to_lowercase() == "all" || enabled_methods.is_empty() {
        names
    } else {
        enabled_methods.split('|').map(str::to_owned).collect()
    }
}

/// The registered set, or [`UnknownMethod`] for the first configured name that
/// is not in the table (TB242).
fn register(enabled_methods: &str) -> Result<HashSet<String>, UnknownMethod> {
    let known: HashSet<String> = METHOD_NAMES
        .iter()
        .copied()
        .chain([CONSOLE_COMMAND_METHOD])
        .map(|name| name.to_owned())
        .collect();
    let names = registered_names(enabled_methods);
    for name in &names {
        if !known.contains(name) {
            return Err(UnknownMethod(name.clone()));
        }
    }
    Ok(names.into_iter().collect())
}

fn refuse_body(observed: usize) {
    ferroan_diag::refuse(
        REMOTE_ADMIN_REQUEST_BODY,
        Kind::Hard,
        MAX_REQUEST_BODY as u64,
        observed as u64,
        "remote-admin",
    );
}

/// The request type an axum handler or middleware receives.
type BoxedRequest = axum::http::Request<Body>;

/// What the dispatch answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// 404 with no body and the connection closed (1137–1153, 1198–1199).
    NotFound,
    /// 413 with no body: a body past [`MAX_REQUEST_BODY`], the refusal
    /// `HttpRequest.cs` 327–328 answers for an oversized `Content-Length`.
    TooLarge,
    /// A serialized `methodResponse`, answered 200 with `text/xml` and the
    /// connection closed, because the plugin registers every handler with
    /// `keepAlive` false (185, 192).
    Xml { body: Vec<u8>, cors: bool },
}

/// The content type the pin's server leaves on a reply that carries no body of
/// its own (`OSHttpResponse`'s default, recorded in `http.json`).
const DEFAULT_MIME: &str = "text/html; charset=UTF-8";

impl Reply {
    /// The HTTP answer. `Connection: close` is what the pin's `KeepAlive = false`
    /// writes (1285), and the CORS header is the one 1260 adds only when a
    /// method was found.
    pub fn into_response(self) -> Response {
        match self {
            Self::NotFound => bare(StatusCode::NOT_FOUND),
            Self::TooLarge => bare(StatusCode::PAYLOAD_TOO_LARGE),
            Self::Xml { body, cors } => {
                let mut headers = HeaderMap::new();
                headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/xml"));
                if cors {
                    headers.insert(
                        header::ACCESS_CONTROL_ALLOW_ORIGIN,
                        HeaderValue::from_static("*"),
                    );
                }
                headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
                (StatusCode::OK, headers, Body::from(body)).into_response()
            }
        }
    }
}

fn bare(status: StatusCode) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(DEFAULT_MIME));
    headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    (status, headers, Body::from(Vec::new())).into_response()
}

/// The root handler of a server of its own.
/// `BaseHttpServer.HandleRequest` 622–637: `OPTIONS` is answered before the
/// path is tested at 639, on any path, with these three headers, a 200, no body
/// and the connection left open.
fn cors_reply() -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, DELETE, PUT, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type"),
    );
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(DEFAULT_MIME));
    headers.insert(header::CONNECTION, HeaderValue::from_static("Keep-Alive"));
    (StatusCode::OK, headers, Body::from(Vec::new())).into_response()
}

async fn root(State(admin): State<Arc<RemoteAdmin>>, request: BoxedRequest) -> Response {
    if request.method() == Method::OPTIONS {
        return cors_reply();
    }
    root_with(&admin, request).await
}

/// A server of its own carries the root handler and nothing else, so every path
/// but `/` finds no handler and falls out of the dispatch with no buffer: 200,
/// no body, the default content type and the connection left open. The recorded
/// case is `fixtures/remote-admin/http.json`, "a path that is not the root".
async fn unmatched(request: BoxedRequest) -> Response {
    if request.method() == Method::OPTIONS {
        return cors_reply();
    }
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(DEFAULT_MIME));
    headers.insert(header::CONNECTION, HeaderValue::from_static("Keep-Alive"));
    (StatusCode::OK, headers, Body::from(Vec::new())).into_response()
}

/// Read the body, dispatch, and answer. The caller address is the connect info
/// the server was started with, which is what `remoteClient.Address` is.
async fn root_with(admin: &RemoteAdmin, request: BoxedRequest) -> Response {
    let gzip = is_gzip(request.headers());
    let caller = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| address.ip());
    let Some(caller) = caller else {
        // A server started without connect info has no address to check the
        // list against. Refusing is the only answer that is not a guess.
        tracing::error!(
            target: "ferroan::remote-admin",
            "A remote-admin request arrived with no connect info"
        );
        return Reply::NotFound.into_response();
    };
    // HttpRequest.cs 327-328 refuses on the declared Content-Length before any
    // handler runs, so that is the check first; the frame loop below then covers
    // a body with no header at all, which a chunked request has.
    if let Some(declared) = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        && declared > MAX_REQUEST_BODY as u64
    {
        refuse_body(declared as usize);
        return Reply::TooLarge.into_response();
    }
    // The body is read frame by frame rather than with `axum::body::to_bytes`,
    // which is `Limited::new(body, limit).collect()` (axum 0.8.9
    // `src/body/mod.rs` 48-54) and so reports the limit and every other failure
    // a body can have — a connection reset mid-body, a framing error — through
    // one error type. The two must not read alike: the limit is a refusal this
    // row charges to `remote-admin.request-body` with a size it actually read,
    // while anything else is a transport fault, which the pin answers as a
    // request whose body it could not read (404 with no body, the catch at
    // 1176-1189) and which this row logs instead of charging to a bound it did
    // not observe. The observed size below is the bytes read up to and including
    // the frame that crossed the bound, not the bound itself.
    let mut body = request.into_body();
    let mut collected: Vec<u8> = Vec::new();
    loop {
        let next = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await;
        match next {
            None => break,
            Some(Err(error)) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the request body from {caller} could not be read: {error}"
                );
                return Reply::NotFound.into_response();
            }
            Some(Ok(frame)) => {
                // A frame carrying trailers holds no data. `BodyDataStream`
                // skips those and so does this loop.
                let Ok(chunk) = frame.into_data() else {
                    continue;
                };
                let observed = collected.len().saturating_add(chunk.len());
                if observed > MAX_REQUEST_BODY {
                    refuse_body(observed);
                    return Reply::TooLarge.into_response();
                }
                collected.extend_from_slice(&chunk);
            }
        }
    }
    admin.handle(&collected, caller, gzip).await.into_response()
}

/// `HandleXmlRpcRequests` 1158: either header saying `gzip` selects the
/// decompressing stream. The comparison is the pin's own, `== "gzip"` on the
/// header value, which is ordinal and case-sensitive: `GZIP` does not select
/// the stream there and is refused by the deserializer, so it does not here.
/// A header name is not case-sensitive and `HeaderMap` folds it.
fn is_gzip(headers: &axum::http::HeaderMap) -> bool {
    ["content-encoding", "x-content-encoding"]
        .iter()
        .any(|name| {
            headers
                .get(*name)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value == "gzip")
        })
}

/// One parsed `methodCall`.
struct MethodCall {
    method: String,
    params: Vec<Value>,
}

impl MethodCall {
    /// `Nwc.XmlRpc.XmlRpcRequestDeserializer`, which `HandleXmlRpcRequests`
    /// runs over the body (1178–1181).
    fn parse(body: &[u8]) -> Result<Self, String> {
        let document = xml::parse_document(body).map_err(|error| error.to_string())?;
        if document.name != "methodCall" {
            return Err(format!("the root element is {}", sample(&document.name)));
        }
        let method = document
            .child("methodName")
            .map(|element| element.text())
            .unwrap_or_default();
        let mut params = Vec::new();
        if let Some(parameters) = document.child("params") {
            for param in parameters.elements() {
                if param.name != "param" {
                    continue;
                }
                for value in param.elements() {
                    if value.name == "value" {
                        params.push(Value::parse(value)?);
                    }
                }
            }
        }
        if params.iter().any(repeats_a_member) {
            return Err("a member name appears twice in one struct".to_owned());
        }
        Ok(Self { method, params })
    }
}

/// Whether a repeated member name makes this value undecodable.
///
/// The pin's own deserializer does: `XmlRpcDeserializer.DeserializeNode` builds a
/// struct through `Hashtable.Insert` in add mode, which throws
/// `ArgumentException: Item has already been added. Key in dictionary:
/// 'password'`, and the catch at 1176–1189 takes it, so the request stays null
/// and the answer is the 404 already set at 1137. `http.json` records both orders
/// of a repeated `password` as 404 with an empty body, and neither reaches
/// `InvokeXmlRpcMethod`, so a struct is checked here rather than a first-match
/// scan deciding which of two `password` members the auth reads. A first-match
/// scan would accept the order the pin refuses, which is the one an auth bypass
/// is built from. The walk is over the parsed tree, which `xml::parse_document`
/// has already bounded at 256 levels, so it cannot recurse further than the
/// reader did.
fn repeats_a_member(value: &Value) -> bool {
    match value {
        Value::Struct(members) => {
            let mut seen = HashSet::with_capacity(members.len());
            members
                .iter()
                .any(|(name, member)| !seen.insert(name.as_str()) || repeats_a_member(member))
        }
        Value::Array(items) => items.iter().any(repeats_a_member),
        _ => false,
    }
}

/// One XML-RPC value. The types are the ones `XmlRpcRequestDeserializer` boxes
/// them as, because the auth casts the first parameter to a `Hashtable` and the
/// password to a `String`, and a value of another type is a failure the pin
/// records (`fixtures/remote-admin/auth.json`).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Integer(i64),
    Double(f64),
    Boolean(bool),
    DateTime(String),
    Base64(Vec<u8>),
    Nil,
    Array(Vec<Value>),
    Struct(Vec<(String, Value)>),
    /// The `IPEndPoint` `HandleXmlRpcRequests` appends as `Params[1]` (1219–1220).
    /// It is `Params[0]` when the request carries no `<params>` at all, which is
    /// the case `auth.json` records for "the request carries no parameter at
    /// all".
    Endpoint,
}

/// The `<base64>` decode engine: the standard alphabet, padding required and
/// non-zero trailing bits ignored — the rules the pinned deserializer applies,
/// each recorded in `fixtures/remote-admin/http.json`: a member that is not
/// base64 answers 404, a member with no padding answers 404, and a member
/// whose trailing bits are not zero decodes exactly as a canonical one does.
/// `Convert.FromBase64String` on the pinned runtime answers all three inputs
/// the same way the recording does.
const REMOTE_ADMIN_BASE64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::general_purpose::GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true),
    );

impl Value {
    /// The .NET type name the pinned deserializer boxes this value as, which is
    /// what its cast exception names.
    fn clr_type(&self) -> &'static str {
        match self {
            Self::String(_) => "System.String",
            Self::Integer(_) => "System.Int32",
            Self::Double(_) => "System.Double",
            Self::Boolean(_) => "System.Boolean",
            Self::DateTime(_) => "System.DateTime",
            Self::Base64(_) => "System.Byte[]",
            Self::Nil => "System.Object",
            Self::Array(_) => "System.Collections.ArrayList",
            Self::Struct(_) => "System.Collections.Hashtable",
            Self::Endpoint => "System.Net.IPEndPoint",
        }
    }

    fn parse(element: &Element) -> Result<Self, String> {
        // A bare `<value>text</value>` is a string, as the spec and the
        // deserializer both read it.
        let Some(kind) = element.elements().next() else {
            return Ok(Self::String(element.text()));
        };
        Ok(match kind.name.as_str() {
            "string" => Self::String(kind.text()),
            // Int32 is the pinned width: `http.json` records the member past
            // it answering 404, and the whitespace, `+` and leading-zero
            // spellings the pinned reader takes are the ones a trim plus this
            // parse takes.
            "i4" | "int" => Self::Integer(
                kind.text()
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("'{}' is not an integer", sample(&kind.text())))
                    .map(i64::from)?,
            ),
            // The pinned deserializer converts the text by Int16 rules and
            // boxes only 0 and 1 as Booleans; every other integer stays the
            // raw text the caller wrote, spaces and all — `auth.json` records
            // that text passing a comparison against a configured password of
            // " 2 " — and what the converter refuses, the word `true` among
            // it, refuses the body: `http.json` records 404 for `yes` and
            // `true` and the cast fault for `1`, `0` and `2`.
            "boolean" => match kind.text().trim().parse::<i16>() {
                Ok(0) => Self::Boolean(false),
                Ok(1) => Self::Boolean(true),
                Ok(_) => Self::String(kind.text().to_owned()),
                Err(_) => return Err(format!("'{}' is not a boolean", sample(&kind.text()))),
            },
            // Overflow saturates to infinity on both sides, which `http.json`
            // records (`1e999` answers the cast fault, not a 404), the pinned
            // reader takes the signed words `NaN` and `Infinity` in any case
            // while throwing on the abbreviation `inf` a Rust float reader
            // would take, and the commas of a grouped integer part are
            // stripped by [`double_number`], whose three faces `http.json`
            // records.
            "double" => {
                let text = kind.text();
                let value = match text.trim().to_ascii_lowercase().as_str() {
                    "nan" => f64::NAN,
                    "infinity" | "+infinity" => f64::INFINITY,
                    "-infinity" => f64::NEG_INFINITY,
                    "inf" | "+inf" | "-inf" => {
                        return Err(format!("'{}' is not a number", sample(&text)));
                    }
                    _ => double_number(text.trim())
                        .map_err(|_| format!("'{}' is not a number", sample(&text)))?,
                };
                Self::Double(value)
            }
            // The pinned deserializer parses this member's text with
            // `DateTime.ParseExact(text, "yyyyMMdd\THH\:mm\:ss", ...)`, the
            // format literal carried in `Library/xmlrpc.dll` itself: the
            // spec's example compact date under ParseExact's strictness, and
            // nothing else boxes. [`iso8601_exact`] validates the text and a
            // member the pin's parse refuses refuses the body too — the throw
            // lands in the deserialize block at 1176–1189 and the answer is
            // the 404 `http.json` records for a deserializer throw.
            // `ini.json`'s `dateTime_probes` record the boundary from the
            // deserializer, and the unit test compares every probed text
            // against that capture through this arm.
            "dateTime.iso8601" => {
                let text = kind.text();
                iso8601_exact(&text)
                    .map_err(|_| format!("'{}' is not an ISO 8601 date and time", sample(&text)))?;
                Self::DateTime(text)
            }
            // The deserializer hands the plugin decoded bytes and not the
            // text, so the member is decoded here: `auth.json` records the
            // cast fault the bytes make at 2440, and a member the pin's
            // decoder refuses refuses the body too — the throw lands in the
            // deserialize block at 1176–1189 and the answer is the 404
            // `http.json` records for it. Whitespace is stripped first,
            // which the decoder ignores anyway.
            "base64" => Self::Base64(
                REMOTE_ADMIN_BASE64
                    .decode(
                        kind.text()
                            .chars()
                            .filter(|character| !character.is_whitespace())
                            .collect::<String>()
                            .as_bytes(),
                    )
                    .map_err(|_| format!("'{}' is not base64", sample(&kind.text())))?,
            ),
            "nil" => Self::Nil,
            "array" => {
                let mut items = Vec::new();
                if let Some(data) = kind.child("data") {
                    for value in data.elements() {
                        if value.name == "value" {
                            items.push(Self::parse(value)?);
                        }
                    }
                }
                Self::Array(items)
            }
            "struct" => {
                let mut members = Vec::new();
                for member in kind.elements() {
                    if member.name != "member" {
                        continue;
                    }
                    let name = member
                        .child("name")
                        .map(|element| element.text())
                        .unwrap_or_default();
                    let value = match member.child("value") {
                        Some(element) => Self::parse(element)?,
                        None => Self::Nil,
                    };
                    members.push((name, value));
                }
                Self::Struct(members)
            }
            other => return Err(format!("the value element is {}", sample(other))),
        })
    }
}

/// The prefix of an offending text that a parse error quotes. The offending
/// text is the caller's own and may be as large as `remote-admin.request-body`
/// allows, and the error reaches two records: `ferroan_diag`'s ring line,
/// which the crate's own caps bound, and `dispatch`'s warning, which carries
/// no cap. The prefix keeps the warning bounded and appends the text's full
/// length, so the size of the request stays observable without its bytes in
/// the record.
fn sample(text: &str) -> String {
    const LIMIT: usize = 160;
    if text.len() <= LIMIT {
        return text.to_owned();
    }
    let mut end = LIMIT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… ({} bytes)", &text[..end], text.len())
}

/// One `<double>` member's text, measured against the pinned deserializer in
/// `Library/xmlrpc.dll`: a comma may sit only inside the integer part, where
/// every one is stripped — `1,000`, `1,,000`, `12,34,567`, `1,000,` and
/// `1,000e2` all convert — while a leading comma, a comma after the sign, a
/// comma beside a space and any comma after the decimal point refuse, and
/// `http.json` records three of those faces. The decimal point is the
/// member's own and stays where it sits: `7.5`, `0.5`, `1.5`, `1.000`, `.5`,
/// `5.`, `1.e2`, `1.5e2`, `-.5`, `+7.5` and `1,000.5` convert to the values
/// the dll boxes — 7.5, 0.5, 1.5, 1, 0.5, 5, 100, 150, -0.5, 7.5 and 1000.5
/// — which `ini.json`'s `double_probes` record from the deserializer itself
/// and the unit test compares against, because a Double password member's
/// cast fault names the type and never the value, so the reply cannot show
/// it. The integer members take no comma at all and their parses refuse one.
fn double_number(trimmed: &str) -> Result<f64, ()> {
    let (integer, rest) = match trimmed.split_once('.') {
        Some((head, tail)) => (head, Some(tail)),
        None => (trimmed, None),
    };
    if integer.starts_with(',') {
        return Err(());
    }
    let unsigned = integer.strip_prefix(['+', '-']).unwrap_or(integer);
    if unsigned.starts_with(',') {
        return Err(());
    }
    if rest.is_some_and(|tail| tail.contains(',')) {
        return Err(());
    }
    let integer = integer.replace(',', "");
    match rest {
        Some(tail) => format!("{integer}.{tail}").parse::<f64>().map_err(|_| ()),
        None => integer.parse::<f64>().map_err(|_| ()),
    }
}

/// The exact acceptance boundary of a `<dateTime.iso8601>` member text in the
/// pinned deserializer: `DateTime.ParseExact(text, "yyyyMMdd\THH\:mm\:ss",
/// CultureInfo.InvariantCulture)`, the format literal lifted out of
/// `Library/xmlrpc.dll`. The spec's example compact date under ParseExact's
/// strictness: exactly 17 bytes, a literal `T`, coloned time, every field
/// ASCII digits, and a real calendar moment from year 1 up — .NET's `DateTime`
/// starts at year 1, validates month and day against a Gregorian calendar with
/// the century leap exception, and refuses hour 24, minute 60 and second 60.
/// `ini.json`'s `dateTime_probes` record the boundary from the deserializer
/// itself, four of the probes placing one non-conforming character at each
/// position that decides acceptance.
fn iso8601_exact(text: &str) -> Result<(), ()> {
    let bytes = text.as_bytes();
    if bytes.len() != 17 {
        return Err(());
    }
    let field = |range: std::ops::Range<usize>| -> Result<u32, ()> {
        let mut value = 0u32;
        for byte in &bytes[range] {
            if !byte.is_ascii_digit() {
                return Err(());
            }
            value = value * 10 + u32::from(*byte - b'0');
        }
        Ok(value)
    };
    let year = field(0..4)?;
    let month = field(4..6)?;
    let day = field(6..8)?;
    let hour = field(9..11)?;
    let minute = field(12..14)?;
    let second = field(15..17)?;
    if bytes[8] != b'T' || bytes[11] != b':' || bytes[14] != b':' {
        return Err(());
    }
    if year == 0 || !(1..=12).contains(&month) {
        return Err(());
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day < 1 || day as usize > days[(month - 1) as usize] {
        return Err(());
    }
    if hour > 23 || minute > 59 || second > 59 {
        return Err(());
    }
    Ok(())
}

/// A `methodResponse` carrying one struct.
///
/// Members go out in ordinal key order, for the reason the module doc gives.
fn response(members: &[(String, Value)]) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param><value><struct>",
    );
    for (name, value) in members {
        out.push_str("<member><name>");
        rpc_escape(name, &mut out);
        out.push_str("</name><value>");
        write_value(&mut out, value);
        out.push_str("</value></member>");
    }
    out.push_str("</struct></value></param></params></methodResponse>");
    out.into_bytes()
}

/// Sort a struct's members into ordinal key order, recursively (Q693).
///
/// A reply's member order is the per-process hash order of a C# `Hashtable`, so
/// the pin's own order is not reproducible between runs and
/// `fixtures/remote-admin` records every reply re-ordered into ordinal key
/// order, as `tools/login-oracle` does for the same reason. The top level is
/// sorted in [`RemoteAdmin::invoke`]; a nested struct needs the same rule at
/// its own level, because the pin's agent list is a struct inside an array
/// inside a struct and each of those `Hashtable`s enumerates in its own random
/// order. Arrays keep their order — the pin writes an `ArrayList` as written.
/// `admin_get_agents` (`RemoteAdminPlugin.cs` 140, body 2145–2208).
const ADMIN_GET_AGENTS: &str = "admin_get_agents";
/// `admin_teleport_agent` (141, body 2210–2263).
const ADMIN_TELEPORT_AGENT: &str = "admin_teleport_agent";

/// The `.null-reference text the pin's runtime throws (224 and 2222), which
/// `auth.json` already records for a `<nil/>` first parameter. A `.ToString()`
/// on a null value throws the same text, so the name pair at 2222–2223 reaches
/// it through [`dotnet_to_string`].
const NULL_REFERENCE: &str = "Object reference not set to an instance of an object.";

/// The request struct a passed check admitted, for the body to read.
///
/// [`RemoteAdmin::check`] has already answered 224's cast, so `Params[0]` is a
/// struct here; the empty slice is the internal invariant's answer and no
/// outside request reaches it.
fn request_members(request: &MethodCall) -> &[(String, Value)] {
    match request.params.first() {
        Some(Value::Struct(members)) => members,
        _ => &[],
    }
}

/// One member of a request struct, by key. A repeated member name never reaches
/// here: [`MethodCall::parse`] refuses the whole request first, as the pin's
/// deserializer does.
fn find<'a>(members: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    members
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// `Unable to cast object of type '{0}' to type '{1}'.` (2440 and every
/// `(string)` the bodies make), with the type the pinned deserializer boxed the
/// value as.
fn cast_fault(value: &Value, target: &str) -> String {
    format!(
        "Unable to cast object of type '{0}' to type '{1}'.",
        value.clr_type(),
        target
    )
}

/// `(string)value`: the member as text, or the cast fault. A `<nil/>` member
/// casts to null and reads as the empty text, which is what
/// `String.IsNullOrEmpty(null)` and `float.TryParse(null, …)` both take.
fn cast_string(value: &Value) -> Result<&str, String> {
    match value {
        Value::String(text) => Ok(text),
        Value::Nil => Ok(""),
        other => Err(cast_fault(other, "System.String")),
    }
}

/// The `(string)` cast at 2479, 2487, 2231, 2241 and 2152, folded with the
/// `Contains` and `IsNullOrEmpty` test around it: `None` for an absent key, a
/// `<nil/>` member and an empty string alike, because every one of the three
/// fails the pin's `!String.IsNullOrEmpty((string)…)`.
fn optional_string(members: &[(String, Value)], key: &str) -> Result<Option<String>, String> {
    match find(members, key) {
        None => Ok(None),
        Some(value) => match cast_string(value)? {
            "" => Ok(None),
            text => Ok(Some(text.to_owned())),
        },
    }
}

/// `value.ToString()` (2222–2223 reads the two name parts this way, not as a
/// cast), which renders every boxed value the deserializer produces in its own
/// spelling and throws the null-reference text on a `<nil/>` member.
fn dotnet_to_string(value: &Value) -> Result<String, String> {
    Ok(match value {
        Value::String(text) => text.clone(),
        Value::Integer(text) => text.to_string(),
        Value::Boolean(text) => dotnet_bool_text(*text).to_owned(),
        Value::Double(text) => ferroan_scripting::format_f64(*text),
        Value::DateTime(text) => text.clone(),
        // `Byte[].ToString()` is not overridden either, so the type name is
        // what 2222 renders for a `<base64>` member.
        Value::Base64(_) => value.clr_type().to_owned(),
        // `ArrayList.ToString()` and `Hashtable.ToString()` are not overridden,
        // so 2222 renders the type name rather than the contents.
        Value::Array(_) | Value::Struct(_) | Value::Endpoint => value.clr_type().to_owned(),
        Value::Nil => return Err(NULL_REFERENCE.to_owned()),
    })
}

/// `bool.TryParse` (2152): `True` or `False` in any case with white space
/// around, and nothing else. A refusal writes false to the out parameter, so
/// the caller's default stands; the NUL a `<nil/>` member leaves is not white
/// space to `Char.IsWhiteSpace`, and `fixtures/remote-admin/agents.json`
/// records what the pin does with it.
fn dotnet_bool_parse(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.eq_ignore_ascii_case("true")
}

/// `bool.ToString()`, which is `True` or `False` with a capital first letter.
fn dotnet_bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// `UUID.TryParse` (2233), OpenMetaverse's: the hyphenated and the simple forms
/// in either case, and nothing else. The explicit `(UUID)` cast at 2481 is this
/// parse with the nil uuid on a refusal, which is why [`region_for`] reads a
/// malformed `region_id` as a lookup of the nil uuid rather than as a fault.
fn dotnet_uuid_parse(text: &str) -> Option<Uuid> {
    Uuid::parse_str(text).ok()
}

/// `float.ToString()` (2181–2190 reads nine of them off a `Vector3`), the
/// invariant-culture shortest round trip the scripting crate's probe-verified
/// formatter holds. Not the GridUser wire spelling, which writes U+221E.
fn float_text(value: f32) -> String {
    ferroan_scripting::format_f32(value)
}

/// `ParseFloat` (2413–2430): the member as text when the key is present, the
/// caller's default when it is not, and a throw rather than a default when the
/// text does not parse. The message quotes the parameter name and the caller's
/// own text, so a `<nil/>` member reads with an empty one.
fn parse_float(members: &[(String, Value)], key: &str, default: f32) -> Result<f32, String> {
    let Some(value) = find(members, key) else {
        return Ok(default);
    };
    let raw = cast_string(value)?;
    // The one-argument `float.TryParse` at 2420 carries
    // `NumberStyles.Float | NumberStyles.AllowThousands` and reads the group and
    // the decimal separator off the current culture, so a grouped text parses:
    // `fixtures/remote-admin/agents.json` records `lookat_y` `1,024` reaching
    // `EntityTransferModule.Teleport` as 1024, under the culture its own
    // `culture` member names. The region-info parser this row reuses skips a
    // comma inside the integer part and only after a digit, which is the same
    // reading for a well-formed group. The two differ where the group size is
    // not three: the invariant `NumberFormatInfo` carries group sizes of three,
    // so the pin refuses `1,00` and this parser reads it as 100. That case is
    // not in the recording and docs/found/Q693.md names it as a reading of the
    // styles rather than a measurement.
    match parse_double_en_us(raw) {
        // `float.TryParse` parses to a `Single` where the region-info writer
        // parses to a `Double`; the cast is the only difference and the fixture
        // records the faces where the two widths could part company.
        Some(parsed) => Ok(parsed as f32),
        None => Err(format!("{key} {raw} is not a valid float")),
    }
}

/// `PresenceType.ToString()` (`PresenceType.cs` 32–36): the two members and
/// their own spelling, which is what the reply's `type` member carries.
fn presence_type_text(kind: ferroan_scene::npc::PresenceType) -> &'static str {
    match kind {
        ferroan_scene::npc::PresenceType::User => "User",
        ferroan_scene::npc::PresenceType::Npc => "Npc",
    }
}

fn ordinal(members: Vec<(String, Value)>) -> Vec<(String, Value)> {
    let mut members = members;
    for (_, value) in &mut members {
        if let Value::Struct(nested) = value {
            *nested = ordinal(std::mem::take(nested));
        }
    }
    members.sort_by(|left, right| left.0.cmp(&right.0));
    members
}

/// A `methodResponse` carrying a fault, in the layout `http.json` records for
/// "a method nobody registered": `faultCode` as an `i4` and `faultString` as a
/// string, members in ordinal order.
fn fault(code: i32, message: &str) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><fault><value><struct>",
    );
    out.push_str("<member><name>faultCode</name><value><i4>");
    out.push_str(&code.to_string());
    out.push_str("</i4></value></member><member><name>faultString</name><value><string>");
    rpc_escape(message, &mut out);
    out.push_str("</string></value></member></struct></value></fault></methodResponse>");
    out.into_bytes()
}

/// Escape text for an XML-RPC reply the way the pinned writer escapes it.
///
/// `XmlRpcResponseSerializer` writes through `XmlTextWriter`
/// (`tools/remote-admin-oracle/Program.cs`, `Serialize`), which escapes `&`, `<`
/// and `>` in element text and leaves `"`, `'`, tab and line feed alone: the
/// recorded fault string for a method name carrying all five is byte-exact only
/// under those three. That is not [`xml::escape`], which writes all five
/// predefined entities, and the difference shows in a reply a caller can shape,
/// because `HandleXmlRpcRequests` 1262-1269 writes the requested method name
/// back into the fault.
///
/// A character XML 1.0 forbids cannot reach here: the request is parsed as XML
/// first, and the pin's reader refuses one and answers 404.
fn rpc_escape(text: &str, out: &mut String) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(character),
        }
    }
}

fn write_value(out: &mut String, value: &Value) {
    match value {
        Value::String(text) => {
            out.push_str("<string>");
            rpc_escape(text, out);
            out.push_str("</string>");
        }
        Value::Integer(number) => {
            out.push_str("<i4>");
            out.push_str(&number.to_string());
            out.push_str("</i4>");
        }
        Value::Double(number) => {
            out.push_str("<double>");
            out.push_str(&number.to_string());
            out.push_str("</double>");
        }
        Value::Boolean(flag) => {
            out.push_str("<boolean>");
            out.push_str(if *flag { "1" } else { "0" });
            out.push_str("</boolean>");
        }
        Value::DateTime(text) => {
            out.push_str("<dateTime.iso8601>");
            rpc_escape(text, out);
            out.push_str("</dateTime.iso8601>");
        }
        Value::Base64(bytes) => {
            out.push_str("<base64>");
            out.push_str(&base64::engine::general_purpose::STANDARD.encode(bytes));
            out.push_str("</base64>");
        }
        Value::Nil => out.push_str("<nil/>"),
        Value::Array(items) => {
            out.push_str("<array><data>");
            for item in items {
                out.push_str("<value>");
                write_value(out, item);
                out.push_str("</value>");
            }
            out.push_str("</data></array>");
        }
        Value::Struct(members) => {
            out.push_str("<struct>");
            for (name, item) in members {
                out.push_str("<member><name>");
                rpc_escape(name, out);
                out.push_str("</name><value>");
                write_value(out, item);
                out.push_str("</value></member>");
            }
            out.push_str("</struct>");
        }
        Value::Endpoint => out.push_str("<nil/>"),
    }
}

#[cfg(test)]
mod tests {
    use super::{MethodCall, Value, double_number, sample};

    /// Every `<double>` text the oracle probes, compared against the value the
    /// pinned deserializer boxes for it: `ini.json`'s `double_probes` carry
    /// the capture, and the conversion is compared to that capture rather than
    /// to literals written beside the code. A Double password member's cast
    /// fault names the type and never the value, so the reply is not where the
    /// number can show, and the deserializer's own boxing is.
    #[test]
    fn the_double_member_converts_to_the_value_the_dll_boxes() {
        let fixtures: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/remote-admin/ini.json"))
                .expect("the ini fixture");
        let probes = fixtures["double_probes"]
            .as_array()
            .expect("the double probes");
        // An empty or short section would satisfy every assert below while
        // comparing nothing, so the count is asserted first.
        assert_eq!(probes.len(), 26, "the fixture carries 26 double probes");
        for probe in probes {
            let text = probe["text"].as_str().expect("a probe text");
            if let Some(throw) = probe.get("throw").and_then(serde_json::Value::as_str) {
                assert!(
                    double_number(text).is_err(),
                    "the pin refuses {text:?} with {throw} and the conversion must refuse it too"
                );
                continue;
            }
            let boxed = probe["boxed"].as_str().expect("a boxed value");
            let inner = boxed
                .strip_prefix("Double = [")
                .and_then(|rest| rest.strip_suffix(']'))
                .unwrap_or_else(|| {
                    panic!("the probe records {boxed:?}, which is not a boxed Double")
                });
            let expected = match inner {
                "Infinity" => f64::INFINITY,
                "-Infinity" => f64::NEG_INFINITY,
                "NaN" => f64::NAN,
                other => other
                    .parse::<f64>()
                    .unwrap_or_else(|_| panic!("the recorded value {other:?} is not a number")),
            };
            let converted =
                double_number(text).unwrap_or_else(|()| panic!("{text:?} must convert"));
            if expected.is_nan() {
                assert!(converted.is_nan(), "{text:?} must convert to NaN");
            } else {
                assert_eq!(converted, expected, "the text {text:?}");
            }
        }
    }

    /// Every `<dateTime.iso8601>` text the oracle probes, through
    /// `MethodCall::parse` — the same call `dispatch` makes — compared against
    /// what the pinned deserializer boxes for it: `ini.json`'s
    /// `dateTime_probes` carry the capture. Driving the arm rather than the
    /// validator alone is the point: a change that unwires the validation
    /// fails here as a change that guts the validator does, and the accepted
    /// text's own spelling is required to survive the arm unchanged.
    #[test]
    fn the_date_time_member_accepts_exactly_what_the_dll_parses() {
        let fixtures: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/remote-admin/ini.json"))
                .expect("the ini fixture");
        let probes = fixtures["dateTime_probes"]
            .as_array()
            .expect("the dateTime probes");
        // An empty or short section would satisfy every assert below while
        // comparing nothing, so the count is asserted first.
        assert_eq!(probes.len(), 28, "the fixture carries 28 dateTime probes");
        for probe in probes {
            let text = probe["text"].as_str().expect("a probe text");
            let body = format!(
                "<methodCall><methodName>m</methodName><params><param><value><struct>\
                 <member><name>password</name><value><dateTime.iso8601>{text}\
                 </dateTime.iso8601></value></member>\
                 </struct></value></param></params></methodCall>"
            );
            if let Some(throw) = probe.get("throw").and_then(serde_json::Value::as_str) {
                assert!(
                    MethodCall::parse(body.as_bytes()).is_err(),
                    "the pin refuses {text:?} with {throw} and the arm must refuse it too"
                );
                continue;
            }
            let boxed = probe["boxed"].as_str().expect("a boxed value");
            assert!(
                boxed.starts_with("DateTime = ["),
                "the probe records {boxed:?}, which is not a boxed DateTime"
            );
            let request = MethodCall::parse(body.as_bytes())
                .unwrap_or_else(|error| panic!("the pin boxes {boxed:?} for {text:?}: {error}"));
            let Value::Struct(members) = request.params.first().expect("the parameter") else {
                panic!("the first parameter is not a struct");
            };
            let (_, member) = members
                .iter()
                .find(|(name, _)| name == "password")
                .expect("the password member");
            assert!(
                matches!(member, Value::DateTime(kept) if kept.as_str() == text),
                "the arm keeps the caller's own text: {member:?}"
            );
        }
    }

    /// A parse error quotes a fixed prefix of the caller's text, cut on a
    /// character boundary, with the text's full length: the warning line
    /// carries no cap of its own and the offending text is the caller's own.
    #[test]
    fn a_long_offending_text_is_cut_on_a_character_boundary() {
        let long = "a".repeat(4000);
        let cut = sample(&long);
        assert!(cut.starts_with(&long[..160]));
        assert!(cut.ends_with("(4000 bytes)"));
        assert!(cut.len() <= 160 + "… (4000 bytes)".len());

        // A cut inside a multi-byte character would panic the slice; this
        // text puts byte 160 in the middle of one.
        let split = format!("{}é{}", "a".repeat(159), "b".repeat(200));
        let cut = sample(&split);
        assert!(cut.starts_with(&"a".repeat(159)));
        assert!(!cut.contains('é'));

        assert_eq!(sample(&"a".repeat(160)).len(), 160);
        assert_eq!(sample("password"), "password");
    }
}

/// The P5.76 bodies' own rules (Q693), checked without a scene.
///
/// The recording is `fixtures/remote-admin/agents.json`, written by
/// `tools/remote-admin-oracle` from two real pinned scenes and verified against
/// the pin by `cargo xtask remote-admin verify`. **No test here replays it**:
/// seating a root presence in a Ferroan test scene needs the login path
/// (`crates/ferroan-region/src/simulation.rs`) and no test harness exposes it,
/// so these tests carry what does not need a scene — the spellings the pin's
/// `ToString()` calls decide, the throw texts the two bodies raise, and the
/// region lookup's three answers — each read off the pinned C# and cited to its
/// line. Four of the tests carry a request text and an answer a named case of
/// the recording states: the grouped float ("lookat_y is a grouped double"), the
/// region lookup's case rule ("the region name differs only in case"), and the
/// teleport's two pre-scene throws ("no agent parameter at all" and "the agent
/// id is not a uuid"). [docs/found/Q693.md] records what the row leaves open.
#[cfg(test)]
mod p576_rules {
    use super::*;

    fn listener() -> RemoteAdmin {
        RemoteAdmin::new(&RemoteAdminSettings {
            enabled: true,
            port: 0,
            bind_ip_address: String::new(),
            access_password: "s3cret-pass".to_owned(),
            access_ip_addresses: Vec::new(),
            enabled_methods: "all".to_owned(),
        })
        .expect("a listener")
    }

    fn region(frame: Option<Arc<TerrainFrame>>) -> AdminRegion {
        AdminRegion {
            id: Uuid::parse_str("00000693-0000-4000-8000-000000000001").expect("an id"),
            name: "Ferroan Agents".to_owned(),
            handle: 0x0003e8000003e800,
            scope: Uuid::nil(),
            frame,
        }
    }

    fn members(pairs: &[(&str, Value)]) -> Vec<(String, Value)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect()
    }

    /// `bool.ToString()` (2188–2190), which is capitalised where XML-RPC's own
    /// boolean is not.
    #[test]
    fn the_flag_text_is_the_pinned_one() {
        assert_eq!(dotnet_bool_text(true), "True");
        assert_eq!(dotnet_bool_text(false), "False");
    }

    /// `bool.TryParse` at 2152: the two words in any case with white space
    /// around, and a refusal that leaves the caller's default standing rather
    /// than failing the call.
    #[test]
    fn include_children_parses_only_the_two_words() {
        for (text, want) in [
            ("true", true),
            ("True", true),
            ("TRUE", true),
            (" true ", true),
            ("false", false),
            ("False", false),
            ("yes", false),
            ("", false),
            ("2", false),
            ("trues", false),
            ("true false", false),
        ] {
            assert_eq!(dotnet_bool_parse(text), want, "{text:?}");
        }
    }

    /// `float.ToString()` on the nine vector members (2178–2190). `1E+20` is the
    /// pin's spelling and not Rust's expanded decimal, and the GridUser wire
    /// form's U+221E is not this one: a `Single` writes `Infinity`.
    #[test]
    fn the_float_text_is_the_pinned_spelling() {
        assert_eq!(float_text(1.5), "1.5");
        assert_eq!(float_text(-2.25), "-2.25");
        assert_eq!(float_text(30.0), "30");
        assert_eq!(float_text(128.0), "128");
        assert_eq!(float_text(0.1), "0.1");
        assert_eq!(float_text(1e9), "1E+09");
        assert_eq!(float_text(1e20), "1E+20");
        assert_eq!(float_text(1e-5), "1E-05");
        assert_eq!(float_text(-0.0), "-0");
        assert_eq!(float_text(f32::INFINITY), "Infinity");
        assert_eq!(float_text(f32::NEG_INFINITY), "-Infinity");
        assert_eq!(float_text(f32::NAN), "NaN");
    }

    /// `ParseFloat` 2413–2430: the default when the key is absent, a throw that
    /// quotes the parameter and the caller's own text when it does not parse, and
    /// the cast fault when the member is not text. A `<nil/>` member casts to
    /// null, `float.TryParse(null, …)` refuses, and the message carries an empty
    /// text — two spaces between the name and `is not`.
    #[test]
    fn parse_float_defaults_takes_and_a_refusal_throws() {
        let given = members(&[("pos_x", Value::String("10.5".to_owned()))]);
        assert_eq!(parse_float(&given, "pos_x", 1.0), Ok(10.5));
        assert_eq!(parse_float(&given, "pos_z", 3.0), Ok(3.0));

        let bad = members(&[("pos_x", Value::String("abc".to_owned()))]);
        assert_eq!(
            parse_float(&bad, "pos_x", 1.0),
            Err("pos_x abc is not a valid float".to_owned())
        );
        // A grouped value parses, because 2420's one-argument `TryParse` carries
        // `AllowThousands`: `fixtures/remote-admin/agents.json` records the pin's
        // own `lookat_y` `1,024` reaching `EntityTransferModule.Teleport` as
        // 1024, in the culture its `culture` member names.
        let grouped = members(&[("lookat_y", Value::String("1,024".to_owned()))]);
        assert_eq!(parse_float(&grouped, "lookat_y", 1.0), Ok(1024.0));
        let nil = members(&[("pos_x", Value::Nil)]);
        assert_eq!(
            parse_float(&nil, "pos_x", 1.0),
            Err("pos_x  is not a valid float".to_owned())
        );
        let integer = members(&[("pos_x", Value::Integer(4))]);
        assert_eq!(
            parse_float(&integer, "pos_x", 1.0),
            Err("Unable to cast object of type 'System.Int32' to type 'System.String'.".to_owned())
        );
    }

    /// `UUID.TryParse` at 2233 and the `(UUID)(string)` cast at 2481, which is
    /// the same parse answering the nil uuid on text it refuses.
    #[test]
    fn the_uuid_rules_are_the_pinned_ones() {
        let text = "00000693-0000-4000-8000-0000000000a1";
        assert_eq!(
            dotnet_uuid_parse(text).as_ref(),
            Some(&Uuid::parse_str(text).expect("a uuid"))
        );
        assert_eq!(dotnet_uuid_parse("not-a-uuid"), None);
        assert_eq!(dotnet_uuid_parse(""), None);
        assert_eq!(
            dotnet_uuid_parse(&Uuid::nil().to_string()),
            Some(Uuid::nil())
        );
    }

    /// `(string)` and the `Contains` plus `IsNullOrEmpty` test around it: an
    /// absent key, a `<nil/>` member and an empty string all read as none, so
    /// 2479's branch falls through to the name rather than answering a miss.
    #[test]
    fn the_optional_string_folds_absent_nil_and_empty() {
        let table = members(&[
            ("region_id", Value::String(String::new())),
            ("region_name", Value::String("Ferroan Agents".to_owned())),
            ("agent_id", Value::Nil),
        ]);
        assert_eq!(optional_string(&table, "region_id").expect("a cast"), None);
        assert_eq!(
            optional_string(&table, "region_name")
                .expect("a cast")
                .as_deref(),
            Some("Ferroan Agents")
        );
        assert_eq!(optional_string(&table, "agent_id").expect("a cast"), None);
        assert_eq!(optional_string(&table, "absent").expect("a cast"), None);
        assert_eq!(cast_string(&Value::Nil).expect("a cast"), "");
        assert!(cast_string(&Value::Boolean(true)).is_err());
        assert_eq!(
            cast_string(&Value::Boolean(true)).unwrap_err(),
            "Unable to cast object of type 'System.Boolean' to type 'System.String'."
        );
    }

    /// `object.ToString()` at 2222–2223, which renders a value in its own
    /// spelling and throws the null-reference text on a `<nil/>` member.
    #[test]
    fn to_string_renders_every_boxed_value() {
        assert_eq!(
            dotnet_to_string(&Value::String("x".into())).expect("a text"),
            "x"
        );
        assert_eq!(dotnet_to_string(&Value::Integer(5)).expect("a text"), "5");
        assert_eq!(
            dotnet_to_string(&Value::Boolean(false)).expect("a text"),
            "False"
        );
        assert_eq!(
            dotnet_to_string(&Value::Nil).unwrap_err(),
            "Object reference not set to an instance of an object."
        );
    }

    /// `GetSceneFromRegionParams` 2475–2505: the id first and only when present
    /// and not empty, then the name, then the throw at 2500. The name comparison
    /// is ordinal because `SceneManager.TryGetScene(string)` 363–366 is a
    /// dictionary hit, which is the opposite of the presence name lookup's rule.
    #[test]
    fn the_region_lookup_answers_the_three_pinned_texts() {
        let admin = listener().with_region(region(None));
        let none: Vec<(String, Value)> = Vec::new();
        assert_eq!(
            admin.region_for(&none).err(),
            Some("no region_name or region_id given".to_owned())
        );

        let own = members(&[(
            "region_id",
            Value::String(
                Uuid::parse_str("00000693-0000-4000-8000-000000000001")
                    .expect("an id")
                    .to_string(),
            ),
        )]);
        assert!(admin.region_for(&own).is_ok());

        let far = members(&[("region_id", Value::String(Uuid::max().to_string()))]);
        assert_eq!(
            admin.region_for(&far).err(),
            Some(format!("Region ID {} not found", Uuid::max()))
        );

        // A malformed id is the nil uuid's lookup, not a cast fault.
        let malformed = members(&[("region_id", Value::String("not-a-uuid".to_owned()))]);
        assert_eq!(
            admin.region_for(&malformed).err(),
            Some(format!("Region ID {} not found", Uuid::nil()))
        );

        let named = members(&[("region_name", Value::String("Ferroan Agents".to_owned()))]);
        assert!(admin.region_for(&named).is_ok());
        let case = members(&[("region_name", Value::String("ferroan agents".to_owned()))]);
        assert_eq!(
            admin.region_for(&case).err(),
            Some("Region ferroan agents not found".to_owned())
        );

        // An empty id falls through to the name rather than answering a miss.
        let empty_then_name = members(&[
            ("region_id", Value::String(String::new())),
            ("region_name", Value::String("Ferroan Agents".to_owned())),
        ]);
        assert!(admin.region_for(&empty_then_name).is_ok());
    }

    /// A listener with no region — a test's, or a region whose scene has not
    /// loaded — answers the pin's not-found text for every name and id, because
    /// the pin's manager holds no scene to match.
    #[tokio::test]
    async fn a_listener_without_a_region_lists_nothing() {
        let admin = listener();
        let request = b"<methodCall><methodName>admin_get_agents</methodName><params><param><value><struct><member><name>password</name><value><string>s3cret-pass</string></value></member><member><name>region_name</name><value><string>Ferroan Agents</string></value></member></struct></value></param></params></methodCall>";
        let Reply::Xml { body, .. } = admin
            .handle(request, "127.0.0.1".parse().expect("a caller"), false)
            .await
        else {
            panic!("a reply body");
        };
        let text = String::from_utf8(body).expect("utf-8");
        assert!(
            text.contains("<name>success</name><value><boolean>0</boolean>"),
            "{text}"
        );
        assert!(
            text.contains("<string>Region Ferroan Agents not found</string>"),
            "{text}"
        );
    }

    /// A teleport with no agent parameter throws 2238's text, and one whose id
    /// is malformed throws 2234's, before any scene is read.
    #[tokio::test]
    async fn the_teleport_throws_before_it_reads_a_scene() {
        let admin = listener().with_region(region(None));
        async fn call(admin: &RemoteAdmin, body: &[u8]) -> String {
            let Reply::Xml { body, .. } = admin
                .handle(body, "127.0.0.1".parse().expect("a caller"), false)
                .await
            else {
                panic!("a reply body");
            };
            String::from_utf8(body).expect("utf-8")
        }
        let none = b"<methodCall><methodName>admin_teleport_agent</methodName><params><param><value><struct><member><name>password</name><value><string>s3cret-pass</string></value></member></struct></value></param></params></methodCall>";
        let text = call(&admin, none).await;
        assert!(
            text.contains(
                "<string>No agent_id or agent_first_name and agent_last_name parameters specified</string>"
            ),
            "{text}"
        );

        let bad = b"<methodCall><methodName>admin_teleport_agent</methodName><params><param><value><struct><member><name>password</name><value><string>s3cret-pass</string></value></member><member><name>agent_id</name><value><string>not-a-uuid</string></value></member></struct></value></param></params></methodCall>";
        let text = call(&admin, bad).await;
        assert!(
            text.contains(
                "<string>agent_id not-a-uuid does not have the correct id format</string>"
            ),
            "{text}"
        );
    }
}
