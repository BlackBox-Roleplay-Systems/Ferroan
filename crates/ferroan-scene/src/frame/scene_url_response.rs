// Copyright (c) 2015, InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite LSLSystemAPI.cs 1–7 and 9–37.
// The full Halcyon terms are also in licenses/Halcyon.txt.
//
// This port remains available under the licence above and forms part of
// Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (llHTTPResponse 15337–15344, llGetHTTPHeader 15346–15352,
//      llSetContentType 15354–15374 with the mime `switch` at 15360–15370,
//      IsFromOwnersViewerInRegion 15381–15391, osSetContentType 12681–12686
//      and the OsslCheck helper that gate runs at 11747–11749)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q844b's URL-response bindings: the four scene handlers of P4.33b and
//! P4.F3.10 — `llHTTPResponse`, `llGetHTTPHeader`, `llSetContentType` and
//! `osSetContentType` — with the content-type table and the owner's-viewer
//! test, in their own child module per the busy-file rule: `frame.rs` carries
//! the `mod` line and the four dispatch arms, and every body is here, as the
//! Q795c split asks.
//!
//! The pin's bodies are `LSLSystemAPI.cs` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, cited per handler below, over
//! the URL module they call in
//! `Source/OpenSim.Region.CoreModules/Scripting/LSLHttp/UrlModule.cs`. The
//! module itself is the port in `crate::lsl_http` (Q334) and the bridge is
//! `crate::url_host` (Q373, Q844a). This file is itself a port, of the four
//! bodies, of the mime table `llSetContentType`'s `switch` carries, and of
//! `IsFromOwnersViewerInRegion`, the first reader of the circuit address Q374a
//! put on the presence; the header above carries the source's notice.
//!
//! All four are inline shims in the pin (`SyscallShim.cs` 4429-4437,
//! 4439-4447, 5067-5073 and 8045-8050), so the module runs inside the call and
//! on the script thread there; here the frame thread answers (D39) and reaches
//! the same one module through the session's bridge, which is `Send + Sync`
//! over the module's own lock.

use std::sync::Arc;

use ferroan_scripting::UrlHost;

use super::*;

/// The mime strings `llSetContentType`'s `switch` stores
/// (`LSLSystemAPI.cs` 15360-15370 at Pin10), and the constant values they key
/// off (`SlConst.CONTENT_TYPE_*`, `LSL_Constants.cs` 417-425). The default arm
/// is `text/plain`, and it is also what `CONTENT_TYPE_TEXT` (0) lands on: the
/// pin's `switch` names no arm for 0, so there is no constant for it here
/// either, and every value the table does not name — 0 and 99 alike — stores
/// `text/plain` rather than being refused. The recording holds both.
const CONTENT_TYPE_HTML: i32 = 1;
const CONTENT_TYPE_XML: i32 = 2;
const CONTENT_TYPE_XHTML: i32 = 3;
const CONTENT_TYPE_ATOM: i32 = 4;
const CONTENT_TYPE_JSON: i32 = 5;
const CONTENT_TYPE_LLSD: i32 = 6;
const CONTENT_TYPE_FORM: i32 = 7;
const CONTENT_TYPE_RSS: i32 = 8;

/// The mime the default arm stores, and the two the HTML path re-stores.
const MIME_PLAIN: &str = "text/plain";
const MIME_HTML: &str = "text/html";

/// The two headers the owner's-viewer test reads off the request
/// (`LSLSystemAPI.cs` 15385 and 15389). Both go through the module's
/// lowercase lookup, so a request that sent either under another case is not
/// found and the test fails — the module's own quirk, reproduced by the port.
const HEADER_USER_AGENT: &str = "user-agent";
const HEADER_REMOTE_IP: &str = "x-remote-ip";

/// The viewer's agent string has to carry this, case-sensitively
/// (`LSLSystemAPI.cs` 15386: `IndexOf("SecondLife", StringComparison.Ordinal)`).
const VIEWER_AGENT_MARK: &str = "SecondLife";

/// What one of the four bodies found before it reached the module. The
/// pin's bodies have three returns that leave the script alone — a null
/// module, an id `UUID.TryParse` refuses, and (for `llSetContentType` alone)
/// the zero UUID — and one that stops the script as an internal mismatch the
/// generated arm's own count check should have caught.
enum UrlCallView {
    /// The region installed no URL source, which stands in for the pin's
    /// `World.RequestModuleInterface<IUrlModule>()` answering null.
    NoModule,
    /// The request id the parse refused, or the zero id `llSetContentType`
    /// refuses beside it.
    Refused,
    /// The call's bridge, the request it addresses and the owner of the part
    /// the script runs in.
    Ready {
        /// The session's bridge over the region's one module.
        host: Arc<dyn UrlHost>,
        /// The parsed request id.
        request: Uuid,
        /// The root part's owner, `m_host.ParentGroup.OwnerID`; `None` when
        /// the scene holds no facts for the part, which the owner's-viewer
        /// test reads as no presence and so fails.
        owner: Option<Uuid>,
    },
    /// An internal mismatch: the call arrived without a part of the shape the
    /// marker names.
    Broken(&'static str),
}

impl Scene {
    // ── Q844b's URL-response bindings ──────────────────────────────────────

    /// The three reads every one of the four bodies runs first: the request
    /// id off the call's first argument, the calling script's own ids, and
    /// the region's bridge for that script. `zero_refuses` is
    /// `llSetContentType`'s extra test (`LSLSystemAPI.cs` 15359:
    /// `|| reqID == UUID.Zero`), which the other three do not run.
    fn url_call_view(&self, call: &SceneCall, zero_refuses: bool) -> UrlCallView {
        let Some(raw) = call.args.texts.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its first text is the shape that check
            // cannot produce.
            return UrlCallView::Broken("the URL response call arrived without its request id");
        };
        let text = String::from_utf8_lossy(raw);
        // `UUID.TryParse` on all four (15342, 15350, 15359 and 12684), and
        // `try_parse_uuid` is the port's own parse, so the same text the pin
        // refuses is refused here.
        let Some(request) = try_parse_uuid(&text) else {
            return UrlCallView::Refused;
        };
        if zero_refuses && request == Uuid::nil() {
            return UrlCallView::Refused;
        }
        let Some(item) = call.item else {
            // Every script the pin runs has an item id, as the remote-data
            // handlers refuse (Q443): the bridge is boxed over the seat the
            // pin's `RequestURL` reads off the script's host.
            return UrlCallView::Broken("the URL response call arrived without the script's item");
        };
        let Some(local) = self.scene_owner_local(&call.owner) else {
            return UrlCallView::Broken("the URL response call arrived without its part");
        };
        let Some(part) = self.objects.script_part(local) else {
            return UrlCallView::Broken("the URL response call's part is gone");
        };
        let facts = self.objects.describe(local);
        // `m_host.ParentGroup.OwnerID`: the group's owner is its root's, and a
        // solo prim is its own root (`PartFacts::owner_id` is the root's).
        let owner = facts.map(|facts| facts.owner_id);
        let group = facts
            .filter(|facts| !facts.is_root)
            .map_or_else(Uuid::nil, |facts| {
                self.objects
                    .script_part(facts.root_local_id)
                    .map_or(Uuid::nil(), |root| root.uuid)
            });
        let Some(host) = self.url_bridge(item, part.uuid, group) else {
            // The pin's null module (15340-15341, 15348-15349, 15357-15358
            // and 12685): `World.RequestModuleInterface<IUrlModule>()` answers
            // null for a region that registered none, and every body returns
            // before it touches the module.
            return UrlCallView::NoModule;
        };
        UrlCallView::Ready {
            host,
            request,
            owner,
        }
    }

    /// `llHTTPResponse` (Q844b, P4.F3.10): the pin's body
    /// `LSLSystemAPI.llHTTPResponse`, `LSLSystemAPI.cs` 15337-15344. A null
    /// module returns (15340-15341), an id the parse refuses returns
    /// (15342) and the rest hands the module `HttpResponse(reqID,
    /// status, body ?? string.Empty)` (15343), which stores the code and the
    /// body under the stored content type's rule and sets `responseSent`
    /// (`UrlModule.cs` 393-434). The LSL declaration is void
    /// (`funcs.txt` 347), so every path answers nothing.
    ///
    /// The body argument is `string` and the pin's `?? string.Empty` turns a
    /// null into the empty text; a script cannot pass null here, and the
    /// bridge borrows the text the VM holds, so the empty text is what an
    /// empty argument already gives.
    pub(super) fn scene_http_response(&self, call: &SceneCall) -> SceneAnswer {
        match self.url_call_view(call, false) {
            UrlCallView::NoModule | UrlCallView::Refused => SceneAnswer::Value(SceneValue::Void),
            UrlCallView::Broken(text) => SceneAnswer::Failed(text.into()),
            UrlCallView::Ready { host, request, .. } => {
                // The marker is `args=kis` and the two text kinds share the
                // text slots, so the key is `texts[0]` and the body
                // `texts[1]`; the status is the one integer.
                let body = call
                    .args
                    .texts
                    .get(1)
                    .map_or_else(Vec::new, |body| body.to_vec());
                let body = String::from_utf8_lossy(&body);
                let status = call.args.ints.first().copied().unwrap_or_default();
                host.respond(request, status, &body);
                SceneAnswer::Value(SceneValue::Void)
            }
        }
    }

    /// `llGetHTTPHeader` (Q844b, P4.F3.10): the pin's body
    /// `LSLSystemAPI.llGetHTTPHeader`, `LSLSystemAPI.cs` 15346-15352. A null
    /// module answers the empty text (15348-15349), an id the parse refuses
    /// answers it (15350), and the rest answers
    /// `urlMod.GetHttpHeader(reqID, header) ?? string.Empty` (15351), which
    /// looks the request up under the name's lowercase form and answers the
    /// stored value or the empty text (`UrlModule.cs` 436-451). The lookup is
    /// the module's, not this handler's, so the case quirk the recording tells
    /// apart is the port's already.
    pub(super) fn scene_get_http_header(&self, call: &SceneCall) -> SceneAnswer {
        match self.url_call_view(call, false) {
            UrlCallView::NoModule | UrlCallView::Refused => {
                SceneAnswer::Value(SceneValue::Text(Vec::new()))
            }
            UrlCallView::Broken(text) => SceneAnswer::Failed(text.into()),
            UrlCallView::Ready { host, request, .. } => {
                let name = call
                    .args
                    .texts
                    .get(1)
                    .map_or_else(Vec::new, |name| name.to_vec());
                let name = String::from_utf8_lossy(&name);
                SceneAnswer::Value(SceneValue::Text(host.header(request, &name).into_bytes()))
            }
        }
    }

    /// `llSetContentType` (Q844b, P4.F3.10): the pin's body
    /// `LSLSystemAPI.llSetContentType`, `LSLSystemAPI.cs` 15354-15374. A null
    /// module returns (15357-15358), an id the parse refuses or that is the
    /// zero UUID returns (15359), and the rest maps the constant to its
    /// mime string (15360-15370) and stores it (15371), then — for
    /// `CONTENT_TYPE_HTML` alone — re-stores `text/html` when
    /// [`Self::url_from_owners_viewer`] says the request came from the owner's
    /// own viewer in this region (15372-15373).
    ///
    /// The two stores are why the HTML case is worth a recording of its own:
    /// a request that fails the test keeps the default arm's `text/plain`, and
    /// a body answered under it goes through the module's MSIE wrapping
    /// (`UrlModule.cs` 407-415), where a passing test's `text/html` does not.
    pub(super) fn scene_set_content_type(&self, call: &SceneCall) -> SceneAnswer {
        match self.url_call_view(call, true) {
            UrlCallView::NoModule | UrlCallView::Refused => SceneAnswer::Value(SceneValue::Void),
            UrlCallView::Broken(text) => SceneAnswer::Failed(text.into()),
            UrlCallView::Ready {
                host,
                request,
                owner,
            } => {
                let constant = call.args.ints.first().copied().unwrap_or_default();
                host.content_type(request, Self::content_type_mime(constant));
                if constant == CONTENT_TYPE_HTML
                    && self.url_from_owners_viewer(host.as_ref(), request, owner)
                {
                    host.content_type(request, MIME_HTML);
                }
                SceneAnswer::Value(SceneValue::Void)
            }
        }
    }

    /// `osSetContentType` (Q844b, P4.F3.10): the pin's body
    /// `LSLSystemAPI.osSetContentType`, `LSLSystemAPI.cs` 12681-12686, and
    /// `OSSL_Api.osSetContentType`, `OSSL_Api.cs` 4561-4565. The gate runs
    /// first at the pin's `TlSevere` (12683), then an id the parse refuses
    /// returns (12684), and the rest hands `type` to
    /// `UrlModule.HttpContentType` **as given** (12685) — no mime table, and
    /// no zero-UUID test, which is the one thing `llSetContentType` does that
    /// this does not. The pin's own shipped configuration carries
    /// `Allow_osSetContentType = false` (`config-include/osslDefaultEnable.ini`
    /// 230), so on a stock region the gate refuses and the script stops before
    /// the module is reached.
    ///
    /// The gate runs on the frame's answer as the pin's `OsslCheck` does, and
    /// against the caller the pin hands it. `OsslCheck(TlSevere, function)` is
    /// `Ossl.Check(level, function, World, m_host, OsslItem)` (`LSLSystemAPI.cs`
    /// 11747-11749) with `OsslItem` the script's own inventory row
    /// (11746), so an `Allow_osSetContentType = <uuid>` line reads the calling
    /// part's owner — `OsslGate.cs` 217 tests `host.OwnerID` against the listed
    /// ones — and a `Creators_` line reads the item. `Scene::scene_ossl_check`
    /// is that caller: the part the call names, resolved off the region's own
    /// parts and reading the nil owner for one the region no longer holds, and
    /// the item's facts off that part's live inventory. Running this arm's gate
    /// through `scene_gated` instead refused a listed owner, because that helper
    /// hands the gate a nil host and no item; the review's first FIX found it.
    ///
    /// The position stays the origin and the world stays [`NoWorld`], so the
    /// parcel, estate and god tokens fail closed whatever the caller holds —
    /// Q418's, Q546's and D229's stance, and not a reason to refuse an owner
    /// list, which reads no world fact at all.
    pub(super) fn scene_os_set_content_type(&self, call: &SceneCall) -> SceneAnswer {
        // 1. The gate, at the pin's `TlSevere` (12683). A denial stops the
        //    script with the gate's thrown text, as `OsslCheck` throws it.
        if let Err(error) = self.scene_ossl_check(ThreatLevel::Severe, "osSetContentType", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        // 2. The body, in the pin's order: an id the parse refuses returns
        //    (12684), and the rest hands `type` to the module as given (12685).
        match self.url_call_view(call, false) {
            UrlCallView::NoModule | UrlCallView::Refused => SceneAnswer::Value(SceneValue::Void),
            UrlCallView::Broken(text) => SceneAnswer::Failed(text.into()),
            UrlCallView::Ready { host, request, .. } => {
                let name = call
                    .args
                    .texts
                    .get(1)
                    .map_or_else(Vec::new, |name| name.to_vec());
                let name = String::from_utf8_lossy(&name);
                host.content_type(request, &name);
                SceneAnswer::Value(SceneValue::Void)
            }
        }
    }

    /// The mime string one content-type constant names: the pin's `switch`
    /// (`LSLSystemAPI.cs` 15360-15370), whose default arm is `text/plain` and
    /// so covers `CONTENT_TYPE_TEXT` and every value the table does not name.
    fn content_type_mime(constant: i32) -> &'static str {
        match constant {
            CONTENT_TYPE_XML => "application/xml",
            CONTENT_TYPE_XHTML => "application/xhtml+xml",
            CONTENT_TYPE_ATOM => "application/atom+xml",
            CONTENT_TYPE_JSON => "application/json",
            CONTENT_TYPE_LLSD => "application/llsd+xml",
            CONTENT_TYPE_FORM => "application/x-www-form-urlencoded",
            CONTENT_TYPE_RSS => "application/rss+xml",
            _ => MIME_PLAIN,
        }
    }

    /// `IsFromOwnersViewerInRegion` (Q844b, P4.F3.10): the pin's
    /// `LSLSystemAPI.IsFromOwnersViewerInRegion`, `LSLSystemAPI.cs`
    /// 15381-15391, the five reads in the pin's order.
    ///
    /// 1. `World.GetScenePresence(m_host.ParentGroup.OwnerID)` (15383) — the
    ///    region's presence for the root's owner. A presence the frame has
    ///    dropped is the pin's `IsDeleted` (15384), which has no counterpart
    ///    here: the map drops a presence when it dies, as the agent-list
    ///    handler records, so `None` answers both.
    /// 2. `agent.IsChildAgent || agent.IsDeleted` (15384) — the frame's
    ///    `body.is_child()`, the same test the agent-information handlers
    ///    read over the whole interval from the constructor to `MakeRootAgent`
    ///    (`ScenePresence.cs` 1185 to 1484 at Pin10).
    /// 3. the request's `user-agent` header, empty or without `SecondLife`
    ///    failing (15385-15386), the substring case-sensitive as the pin's
    ///    `StringComparison.Ordinal` is.
    /// 4. `agent.ControllingClient?.RemoteEndPoint?.Address?.ToString()`
    ///    (15387) — the viewer's own circuit address, which Q374a carries on
    ///    the presence whole and which this is the first reader of a decision
    ///    for. An address with no peer answers the empty string and fails.
    /// 5. the request's `x-remote-ip` header, trimmed, equal to that address
    ///    (15389-15390). Both sides are .NET's `IPAddress.ToString()` on the
    ///    pin, and the module writes the second from the same call
    ///    (`UrlModule.cs` 781), so an IPv4-mapped address is compared in its
    ///    mapped form on both sides and the plain and the mapped spellings of
    ///    one client are different strings the pin's `Equals` tells apart
    ///    (`docs/found/Q374a.md`). Rust's `SocketAddr::ip().to_string()` keeps
    ///    the mapped form the same way, so neither side un-maps.
    ///
    /// The pin's `requestFrom != null` test (15390) can never fail:
    /// `GetHttpHeader` answers `string.Empty` rather than null, and the owner's
    /// address is non-empty by the test above, so the empty text is already
    /// unequal to it.
    fn url_from_owners_viewer(
        &self,
        host: &dyn UrlHost,
        request: Uuid,
        owner: Option<Uuid>,
    ) -> bool {
        let Some(owner) = owner else {
            return false;
        };
        let Some(avatar) = self.presences.get(&owner) else {
            return false;
        };
        if avatar.body.is_child() {
            return false;
        }
        let agent = host.header(request, HEADER_USER_AGENT);
        if agent.is_empty() || !agent.contains(VIEWER_AGENT_MARK) {
            return false;
        }
        let Some(address) = avatar.viewer_address else {
            return false;
        };
        let logon_from = address.ip().to_string();
        if logon_from.is_empty() {
            return false;
        }
        let request_from = host.header(request, HEADER_REMOTE_IP);
        let request_from = request_from.trim();
        !request_from.is_empty() && request_from == logon_from
    }
}
