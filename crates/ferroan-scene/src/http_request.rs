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
// Cite IHttpRequests.cs 1-26.
// The full OpenSimulator terms are also in
// licenses/OpenSimulator-BSD-3-Clause.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (HttpForbiddenHeaders 15258-15272: the forty-nine forbidden names and
//     their fatal-or-silent flags, carried in the pin's own order)
//   Source/OpenSim.Region.Framework/Interfaces/IHttpRequests.cs
//     (IsValid 55-91 with its SkipToken and IsTokenChar, which `mime_valid`,
//     `is_control` and `skip_token` follow step for step)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The HTTP-request door (Q372, the P4.F3.8 row): the seam the frame's
//! `llHTTPRequest` handler and the frame's response pump reach the region's
//! HTTP request module through, and the port of the pin's option-list
//! helpers the handler runs between the two.
//!
//! The crate direction puts the module out of the frame's reach — the region
//! depends on the scene, not the other way round — so the frame owns the
//! trait and the region installs an implementation over
//! [`ScriptHttp`](ferroan_region) the way the remote-data row installs a
//! [`RemoteDataDoor`](crate::remote_data::RemoteDataDoor). Nothing installs
//! one in production yet: the transport row mounts the module and its wire,
//! and until then the scene runs the pin's null-module case —
//! `RequestModuleInterface<IHttpRequestModule>()` answers null for the world
//! that never registered one (`HttpRequestModule.cs` 224-226 registers it on
//! every region the pin loads it into, and the shipped ini's script-engine
//! section is what carries it) — which is the all-zeros key text with no
//! sleep on every path (`LSLSystemAPI.cs` 15051-15054 at Pin10
//! 7dbaf74dd6).
//!
//! The trait carries the module calls the pin's bodies make and the pump's
//! drain; it does not carry the module's own types, so the frame never names
//! a region type. The pin's bodies are the contract, cited per method:
//!
//! - `llHTTPRequest` itself (`LSLSystemAPI.cs` 15049-15181) — the handler in
//!   `frame.rs` runs the body and calls the door at the three points the pin
//!   reaches the module: `CheckThrottle` (15059), the outbound pre-check
//!   (15071, `OutboundAllowed` 15193-15202 over `HttpRequestModule.CheckAllowed`
//!   452-455) and the start (15173-15175, the plugin's caps and tracking
//!   around `HttpRequestModule.StartHttpRequest` 354-446).
//! - The pump (`Phlox.ScriptEngine/AsyncCommand/Plugins/HttpRequest.cs`
//!   58-115) — the frame's tick drains the module's completed queue, and the
//!   ownership check the pin's plugin runs (149-224: the outstanding map, the
//!   forgotten map a reset or removal keeps 10 minutes, and the drop of a
//!   late response) happens in the door, which is the engine side.
//!
//! The helpers below are the pin's option-list grammar: the flag and value
//! renderings (`LSLList.GetLSLStringItem` 437-462 and `LSLList.ToString`
//! 212-226 over `Util.Encoding` 128-165), the `int.TryParse` flag parse, the
//! verbose-throttle scan (15238-15251), the custom-header rule
//! (15286-15295), the forbidden-header table (15258-15272), the media-type
//! check (`HttpRequestMimeType.IsValid`, `IHttpRequests.cs` 55-91) and the
//! two error-shout forms (`ShoutError` 658-663 through
//! `crates/ferroan-scene/src/notecard.rs`'s `script_error_shout`, and
//! `YEngineError` 15212-15219 with its 1023-unit cut).

use ferroan_scripting::{HttpResponsePost, ListValue, format_f32};
use uuid::Uuid;

use crate::fixed6::format_fixed6;

/// `HttpRequestConstants` (`IHttpRequests.cs` 32-41): the option flags the
/// pin's two loops read. HTTP_METHOD (0) needs no constant — the body never
/// tests it; its value rides the parameter list through as given.
pub(crate) const HTTP_MIMETYPE: i32 = 1;
pub(crate) const HTTP_VERBOSE_THROTTLE: i32 = 4;
pub(crate) const HTTP_CUSTOM_HEADER: i32 = 5;

/// `HTTP_CAPPED_DELAY` (`LSLSystemAPI.cs` 282): the 80 ms the pin's
/// `llHTTPRequest` sleeps after any request that answers NULL_KEY under
/// `HttpInFlightThrottle`, the in-flight caps' refusal and the throttle's own
/// refusal alike (15065, 15179).
pub(crate) const HTTP_CAPPED_DELAY_MS: u32 = 80;

/// The all-zeros key text: `UUID.Zero.ToString()` (OpenMetaverse), the key a
/// refused or capped `llHTTPRequest` answers (15051, 15054, 15066, 15087,
/// 15095, 15103, 15118, 15180).
pub(crate) const NIL_KEY_TEXT: &str = "00000000-0000-0000-0000-000000000000";

/// Why a door call did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpDoorError {
    /// The module's parameter walk threw where `int.Parse` throws — an
    /// `HTTP_VERIFY_CERT` or `HTTP_PRAGMA_NO_CACHE` value that is not an
    /// integer (`HttpRequestModule.cs` 397-399, 426-428). The pin's throw
    /// leaves `llHTTPRequest` and the scheduler's timeslice catch terminates
    /// the script with a shout carrying the .NET message and the asset id
    /// (`PhloxExecutionScheduler.cs` 3452-3480); Ferroan stops the script at
    /// the door's refusal without that shout (`docs/found/Q372.md` records
    /// the divergence, and no recording reads the path).
    Throw,
    /// A Ferroan bound the module refused and reported under its own limit id
    /// (`script.http-url-bytes`, `script.http-request-bytes`,
    /// `script.http-parameters`, `script.http-header-count`,
    /// `script.http-value-bytes`, `script.http-pending`,
    /// `script.http-throttle-keys`): a bound the pin does not have, so the
    /// handler answers the refusal and the script stops, the frame's
    /// established shape for a bound (the remote-data row's `DoorError::Bound`,
    /// `docs/found/Q568.md` records the module's bounds).
    Bound,
}

impl std::fmt::Display for HttpDoorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Throw => write!(f, "the module's parameter walk threw"),
            Self::Bound => write!(f, "the module refused the call on one of its bounds"),
        }
    }
}

/// The identities the start carries: the pin's `m_localID`, `m_itemID` and
/// the object the in-flight caps group by (`m_host.ParentGroup?.UUID ??
/// m_host.UUID`, `LSLSystemAPI.cs` 15170 — the group's UUID is its root
/// part's, `SceneObjectGroup.cs` 2033-2036).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpStartWho {
    /// The part's local id, the pin's `m_localID`.
    pub local: u32,
    /// The calling script's item, the pin's `m_itemID`.
    pub item: Uuid,
    /// The group's UUID — the root part's UUID, the part's own for a single
    /// prim. The pin keys its per-object in-flight cap by it.
    pub object: Uuid,
}

/// What a start did, as the pin's body reads it (15173-15180): the request
/// id — the all-zeros UUID when the plugin's caps refused (`capped`) or the
/// module's own mime refusal answered `UUID.Zero` (377-382, which the body's
/// pre-check at 15154 makes unreachable from `llHTTPRequest`) — and whether
/// the caps refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpStartOutcome {
    /// The request id, or the all-zeros UUID.
    pub request_id: Uuid,
    /// True when the plugin's in-flight caps refused without starting.
    pub capped: bool,
}

/// The door the frame's `llHTTPRequest` handler and response pump run through
/// (Q372).
///
/// Every method mirrors one call the pin's bodies make, cited per method.
/// The implementation runs on the frame thread: the scene-call handler runs
/// inside the frame's request loop while the calling script thread waits, and
/// the pump runs on the frame's tick. The wire itself runs off the frame —
/// the pin's job engine (`HttpRequestModule.cs` 218, 601-604) carries every
/// `SendRequest` off the calling thread, and the request's completion reaches
/// the pump later; the implementation must not run the wire on the frame
/// thread and must not block on the script thread.
pub trait HttpRequestDoor: Send + Sync {
    /// `CheckThrottle(m_localID, m_host.OwnerID)` (`LSLSystemAPI.cs` 15059,
    /// `HttpRequestModule.cs` 287-352): the prim's and the owner's rate
    /// buckets on the module's wall clock. The answer is the pin's `ret`:
    /// false refuses the request, and the refusal's whole shape — the shout,
    /// the 80 ms and the all-zeros key — is the handler's (15061-15067).
    fn check_throttle(&self, local: u32, owner: Uuid) -> Result<bool, HttpDoorError>;

    /// `OutboundAllowed(httpMod, "llHttpRequest", url)`
    /// (`LSLSystemAPI.cs` 15071, 15193-15202) over the world's HTTP filter:
    /// the body's gates first — a text `Uri.TryCreate(url, UriKind.Absolute)`
    /// does not accept is admitted (15196), and so is any scheme but http and
    /// https (15197, the module opens nothing else) — then
    /// `HttpRequestModule.CheckAllowed` (452-455). A refused call gets
    /// YEngine's result, which is the handler's: the shout, the 1 s sleep and
    /// the empty text (15199-15201, 15072); the door answers the boolean and
    /// the module never runs.
    fn outbound_allowed(&self, url: &str) -> bool;

    /// The start (`LSLSystemAPI.cs` 15173-15175): the plugin's
    /// `HttpRequest.Start(m_itemID, objectID, start, out capped)`
    /// (`AsyncCommand/Plugins/HttpRequest.cs` 182-194) — the in-flight caps
    /// under `HttpInFlightThrottle` (10 per object grouped by `objectID`, 200
    /// per region), the outstanding tracking, and inside them the module's
    /// `StartHttpRequest(m_localID, m_itemID, url, paramList, headers, body)`
    /// (`HttpRequestModule.cs` 354-446) — the parameter walk, the bounds and
    /// the pending entry the job engine's wire takes from. A capped or
    /// refused start answers [`HttpStartOutcome::request_id`] all-zeros and
    /// [`HttpStartOutcome::capped`] as the pin's `out capped` carries it;
    /// nothing is started and nothing is tracked.
    fn start(
        &self,
        who: HttpStartWho,
        url: &str,
        parameters: &[String],
        headers: &[(String, String)],
        body: &str,
    ) -> Result<HttpStartOutcome, HttpDoorError>;

    /// The pump's drain
    /// (`AsyncCommand/Plugins/HttpRequest.cs` 58-115): the module's completed
    /// queue, the ownership check the pin's plugin runs before posting
    /// (210-224), and the four-argument event's payload — the request id's
    /// text, the status, the always-empty metadata list the pin's own comment
    /// leaves unimplemented (94-100) and the body, CRs removed by the
    /// module's read (`HttpRequestModule.cs` 676-680). Each entry carries the
    /// prim's local id the pin posts it through (`PostObjectEvent(req.LocalID,
    /// …)`, 102-103), and the frame fans it out to the prim's scripts. A
    /// response whose script was reset or removed since is dropped here and
    /// never posted, as the pin's `Complete` answers `Dropped` (81-86).
    fn drain(&self) -> Vec<(u32, HttpResponsePost)>;

    /// `HttpRequestPlugin.RemoveEvents(m_localID, m_itemID, stopInCore:
    /// false)` plus `StopHttpRequestsInCore` (`LSLSystemAPI.cs` 826, 831-836,
    /// `AsyncCommand/Plugins/HttpRequest.cs` 231-256): the script is reset or
    /// removed — its outstanding requests are forgotten (kept 10 minutes so a
    /// late response from another engine's pump is dropped too) and the core
    /// stops the ones still in flight.
    ///
    /// The caller is the frame (Q372's review FIX): installing this door
    /// installs a release hook on the script thread, and the script thread's
    /// `apply_reset` runs it at every `llResetScript` — the pin's
    /// `OnScriptReset` place (`LSLSystemAPI.cs` 693, 826, 829-836). A state
    /// change releases nothing: `ReleaseScriptResources`' StateChange arm
    /// keeps the requests. A killed or faulted script's requests stay tracked
    /// — the pin's `TerminateWithError` releases nothing
    /// (`PhloxExecutionScheduler.cs` 3452-3476). An unload release has no
    /// caller yet; Ferroan holds no path that unloads a held session
    /// (`docs/found/Q372.md` records both).
    fn forget(&self, local: u32, item: Uuid);
}

/// `HttpRequestMimeType.IsValid` (`IHttpRequests.cs` 55-91): a media type
/// with optional parameters — `type` `/` `subtype` as RFC 9110 tokens,
/// optional whitespace, then either nothing or `;` and the parameters — with
/// no control character anywhere (CR and LF included; a tab is allowed). The
/// pin's body checks every `HTTP_MIMETYPE` value with it before the module
/// runs (15154) and the module checks it again inside the walk
/// (`HttpRequestModule.cs` 374-383); the region re-exports this for both of
/// its call sites, so the two checks cannot drift.
pub fn mime_valid(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    for c in value.chars() {
        if is_control(c) && c != '\t' {
            return false;
        }
    }
    let chars: Vec<char> = value.chars().collect();
    let mut i = 0;
    if !skip_token(&chars, &mut i) || i >= chars.len() || chars[i] != '/' {
        return false;
    }
    i += 1;
    if !skip_token(&chars, &mut i) {
        return false;
    }
    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
        i += 1;
    }
    i == chars.len() || chars[i] == ';'
}

fn is_control(c: char) -> bool {
    c <= '\u{1F}' || ('\u{7F}'..='\u{9F}').contains(&c)
}

fn skip_token(chars: &[char], i: &mut usize) -> bool {
    let start = *i;
    while *i < chars.len() && is_token(chars[*i]) {
        *i += 1;
    }
    *i > start
}

fn is_token(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c)
}

/// What an `HTTP_CUSTOM_HEADER` may set
/// (`CustomHeaderRule`, `LSLSystemAPI.cs` 15274-15295): every name starting
/// "x-secondlife", in any letter case, is reserved for internal use and
/// dropped silently; Content-Type is SL's runtime script error; a name or
/// value with a line break, or a name that is not an HTTP token, cannot be
/// one header and is dropped — it would write a second header line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CustomHeader {
    Allowed,
    Dropped,
    RuntimeError,
}

/// HTTP token separators (RFC 7230), the pin's `HeaderNameSeparators`
/// (`LSLSystemAPI.cs` 15277).
const HEADER_NAME_SEPARATORS: &str = "()<>@,;:\\\"/[]?={}";

/// `CustomHeaderRule(name, value)` (`LSLSystemAPI.cs` 15286-15295). The name
/// test walks the characters the pin's `foreach` does: a space or control at
/// or below, anything at or above 127, and any of the separators is not a
/// name.
pub(crate) fn custom_header_rule(name: &str, value: &str) -> CustomHeader {
    if name.is_empty() {
        return CustomHeader::Dropped;
    }
    if name.eq_ignore_ascii_case("Content-Type") {
        return CustomHeader::RuntimeError;
    }
    if starts_with_ignore_ascii_case(name, "x-secondlife") {
        return CustomHeader::Dropped;
    }
    for c in name.chars() {
        if c <= ' ' || c as u32 >= 127 || HEADER_NAME_SEPARATORS.contains(c) {
            return CustomHeader::Dropped;
        }
    }
    if value.contains('\r') || value.contains('\n') {
        return CustomHeader::Dropped;
    }
    CustomHeader::Allowed
}

/// YEngine's `HttpForbiddenHeaders` (`LSLSystemAPI.cs` 15258-15272): `true`
/// stops the request with an error, `false` leaves the header out silently.
/// Content-Type and the X-SecondLife-* names are refused before this table is
/// read (`custom_header_rule`), so the table's Content-Type entry never runs
/// from `llHTTPRequest`; it is carried verbatim.
const FORBIDDEN_HEADERS: &[(&str, bool)] = &[
    ("Accept", true),
    ("Accept-Charset", true),
    ("Accept-CH", false),
    ("Accept-CH-Lifetime", false),
    ("Access-Control-Request-Headers", false),
    ("Access-Control-Request-Method", false),
    ("Accept-Encoding", false),
    ("Accept-Patch", false),
    ("Accept-Post", false),
    ("Accept-Ranges", false),
    ("Cache-Control", false),
    ("Connection", false),
    ("Content-Length", false),
    ("Content-Type", true),
    ("Cookie", false),
    ("Cookie2", false),
    ("Date", false),
    ("Device-Memory", false),
    ("DTN", false),
    ("Early-Data", false),
    ("Expect", false),
    ("Feature-Policy", false),
    ("From", true),
    ("Host", true),
    ("Keep-Alive", false),
    ("If-Match", false),
    ("If-Modified-Since", false),
    ("If-None-Match", false),
    ("If-Unmodified-Since", false),
    ("Max-Forwards", false),
    ("Origin", false),
    ("Pragma", false),
    ("Referer", true),
    ("Server", false),
    ("Set-Cookie", false),
    ("Set-Cookie2", false),
    ("TE", true),
    ("Trailer", true),
    ("Transfer-Encoding", false),
    ("Upgrade", true),
    ("User-Agent", true),
    ("Vary", false),
    ("Via", true),
    ("Viewport-Width", false),
    ("Warning", false),
    ("Width", false),
    ("X-Forwarded-For", false),
    ("X-Forwarded-Host", false),
    ("X-Forwarded-Proto", false),
];

/// The table's answer for a name, `None` when the name is not in it
/// (`HttpForbiddenHeaders.TryGetValue`, 15131, 15136): the lookup is
/// `StringComparer.OrdinalIgnoreCase`, which is ASCII case folding on both
/// sides — `eq_ignore_ascii_case` answers the same names on every input the
/// table's own ASCII spellings can meet.
pub(crate) fn forbidden_header(name: &str) -> Option<bool> {
    FORBIDDEN_HEADERS
        .iter()
        .find(|(header, _)| header.eq_ignore_ascii_case(name))
        .map(|(_, fatal)| *fatal)
}

/// The loop's name test before the dictionary write (15129-15130): a
/// "proxy-" or "sec-" prefix, or a forbidden-table name marked fatal, stops
/// the request with YEngine's error. The prefix tests are
/// `StringComparison.OrdinalIgnoreCase` — the ASCII fold
/// [`starts_with_ignore_ascii_case`] runs.
pub(crate) fn invalid_custom_header_name(name: &str) -> bool {
    starts_with_ignore_ascii_case(name, "proxy-")
        || starts_with_ignore_ascii_case(name, "sec-")
        || forbidden_header(name) == Some(true)
}

/// `HttpForbiddenHeaders.ContainsKey(headerName)` (15132): the name is in the
/// table marked not fatal — the header is left out silently and the loop
/// continues.
pub(crate) fn forbidden_header_silent(name: &str) -> bool {
    forbidden_header(name) == Some(false)
}

/// `string.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)` (15129,
/// 15290): the byte walk cannot cut a character in half and cannot match a
/// prefix byte above ASCII against a continuation byte, which is the pin's
/// UTF-16 `StartsWith` on an ASCII prefix.
fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text
            .bytes()
            .take(prefix.len())
            .zip(prefix.bytes())
            .all(|(a, b)| a.eq_ignore_ascii_case(&b))
}

/// The flag side of an option pair: `parameters.GetLSLStringItem(i)`
/// (`LSLList.cs` 437-462) — a string as it is, a float as
/// `FloatToStringWith6FractionalDigits` spells it, a vector or rotation as
/// its six-digit tuple, and everything else (an integer, a key, a nested
/// list) as the member's .NET `ToString`. The pin's comment at 15090 is the
/// observable: a float flag reads "1.000000" and `int.TryParse` refuses it.
///
/// The float spelling is the header probe's
/// ([`format_fixed6`](crate::fixed6::format_fixed6)); the pin's own function
/// is `((double)f).ToString("F6", inv)` (`Encoding.cs` 128-165), and the two
/// are the open question `docs/found/Q372.md` records — no flag the engine
/// round-trips reaches a recording, and a float flag refuses either way.
///
/// The vector and rotation spellings are `Vector3ToStringWith6FractionalDigits`
/// and `QuaternionToStringWith6FractionalDigits` (`Encoding.cs` 152-160):
/// "<x, y, z>" and "<x, y, z, w>", the same open question behind their
/// digits.
pub(crate) fn lsl_string_item(item: &ListValue) -> String {
    match item {
        ListValue::Text(text) => String::from_utf8_lossy(text).into_owned(),
        ListValue::Float(value) => format_fixed6(*value),
        ListValue::Vector(value) => format!(
            "<{}, {}, {}>",
            format_fixed6(value[0]),
            format_fixed6(value[1]),
            format_fixed6(value[2])
        ),
        ListValue::Rotation(value) => format!(
            "<{}, {}, {}, {}>",
            format_fixed6(value[0]),
            format_fixed6(value[1]),
            format_fixed6(value[2]),
            format_fixed6(value[3])
        ),
        other => dotnet_to_string(other),
    }
}

/// The value side of an option pair: `data[i].ToString()` (15097, 15110) —
/// the member's own .NET `ToString`. An integer reads as its decimal, a float
/// as .NET 10's shortest round-trip (`format_f32`, the probed `float.ToString`
/// with the invariant culture — not the flag side's six-digit spelling), a
/// string or key as its text, and a nested list as `LSLList.ToString`
/// (`LSLList.cs` 212-226) spells it: "[" then each member's `ToString`,
/// ","-joined, then "]" — the members' own spellings, so a nested float
/// reads the value side's way inside it.
///
/// OpenMetaverse's `Vector3` and `Quaternion` `ToString` are the open
/// question: the pin's tree carries no source for them (a binary dependency),
/// and the only vector spelling verified on this path is the six-digit tuple
/// above, which the value side answers until a probe reads libomv's own
/// (`docs/found/Q372.md`).
pub(crate) fn dotnet_to_string(item: &ListValue) -> String {
    match item {
        ListValue::Int(value) => value.to_string(),
        ListValue::Float(value) => format_f32(*value),
        ListValue::Text(text) | ListValue::Key(text) => String::from_utf8_lossy(text).into_owned(),
        ListValue::List(children) => {
            let mut out = String::from("[");
            for (slot, child) in children.iter().enumerate() {
                if slot != 0 {
                    out.push(',');
                }
                out.push_str(&dotnet_to_string(child));
            }
            out.push(']');
            out
        }
        ListValue::Vector(value) => format!(
            "<{}, {}, {}>",
            format_fixed6(value[0]),
            format_fixed6(value[1]),
            format_fixed6(value[2])
        ),
        ListValue::Rotation(value) => format!(
            "<{}, {}, {}, {}>",
            format_fixed6(value[0]),
            format_fixed6(value[1]),
            format_fixed6(value[2]),
            format_fixed6(value[3])
        ),
        // An LSL list holds no null (`SafeOperandsPush` forbids it), so the
        // shape cannot arrive; the empty text is the pin's `null.ToString()`
        // guard's answer and nothing reads it.
        ListValue::Null => String::new(),
    }
}

/// The white the pin's integer parses trim, measured: the six ASCII controls
/// and the space, and nothing else. `fixtures/grid-port/measurements.txt`'s
/// `sweep` section carries the per-character verdicts on .NET 10.0.15
/// (`tools/grid-port-oracle`, en-US): U+000B and U+000C answer at either end
/// where the four-character set this row first carried dropped them, and
/// U+0085, U+00A0 and the Unicode spaces refuse both — the wider set
/// `char::is_whitespace` answers is not this set, and the divergence note's
/// old claim had it the wrong way round. The first-pass review re-ran the
/// sweep over the flag parse's own call sites with its probe
/// (`.scratch/probe-intparse`, 16 December 2026), and the digit-count rows
/// that re-run's grammar rests on are committed as the same file's `flag`
/// section.
const PIN_WHITE: &[char] = &['\t', '\n', '\x0B', '\x0C', '\r', ' '];

/// `int.TryParse` on the flag text (`LSLSystemAPI.cs` 15092, and the verbose
/// scan's own parses at 15245 and 15247), measured on .NET 10.0.15:
/// [`PIN_WHITE`] from the front, an optional leading sign and ASCII digits,
/// then NULs and white from the back in that order — `"7\0"` and `"7 \0"`
/// answer 7 while `"7\0 "` refuses, a NUL before white answers nothing, and a
/// leading NUL is not white. The digit run carries no length rule of its own:
/// the pin's only digit refusal is the i32 range, so `"00000000007"` answers
/// 7 and `"2147483648"` refuses. The module's own parameter walk re-exports
/// this one implementation (`script_http.rs`'s `parse_i32`), so the flag the
/// body accepts is the flag the module re-parses. Every verdict here is a row
/// of `fixtures/grid-port/measurements.txt`: the `flag` section carries the
/// digit-count and range rows, and
/// `the_flag_parse_follows_the_measured_grammar` re-drives them through this
/// parse.
pub fn parse_flag_int(text: &str) -> Option<i32> {
    let trimmed = text
        .trim_start_matches(PIN_WHITE)
        .trim_end_matches('\0')
        .trim_end_matches(PIN_WHITE);
    if trimmed.is_empty() {
        return None;
    }
    let (negative, digits) = if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else {
        (false, trimmed)
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // The magnitude accumulates checked: a run past u64 refuses where the
    // pin's range refuses, and leading zeros never grow it, so the pin's
    // "00000000007" answers 7. The scan allocates nothing and stops at the
    // first overflow. The module's path bounds every parameter item at
    // `script-http.value-bytes` before the walk runs (`script_http.rs`'s
    // `bound_request`); the frame's path reads the script's own list text
    // the engine already holds — a full scan of the run, which the
    // four-character set's digit check ran too.
    let mut magnitude: u64 = 0;
    for b in digits.bytes() {
        magnitude = magnitude
            .checked_mul(10)?
            .checked_add(u64::from(b - b'0'))?;
    }
    let value = if negative {
        i64::try_from(magnitude).ok()?.checked_neg()?
    } else {
        i64::try_from(magnitude).ok()?
    };
    i32::try_from(value).ok()
}

/// `VerboseThrottle(parameters)` (`LSLSystemAPI.cs` 15238-15251):
/// HTTP_VERBOSE_THROTTLE's value in the raw options list — TRUE unless the
/// script sets it FALSE. The scan reads the list as pairs, skips a custom
/// header's extra parameter, and a flag that does not parse ends the scan
/// with the value read so far; the throttle's refusal shouts under this
/// answer (15063-15064).
pub(crate) fn verbose_throttle(options: &[ListValue]) -> bool {
    let mut verbose = true;
    let mut i = 0usize;
    while i + 1 < options.len() {
        let Some(option) = parse_flag_int(&lsl_string_item(&options[i])) else {
            return verbose;
        };
        if option == HTTP_VERBOSE_THROTTLE {
            verbose = match parse_flag_int(&lsl_string_item(&options[i + 1])) {
                Some(value) => value != 0,
                None => verbose,
            };
        }
        if option == HTTP_CUSTOM_HEADER {
            // Its name and value: the loop's own step skips the flag.
            i += 1;
        }
        i += 2;
    }
    verbose
}

/// `YEngineError(command, message)` (`LSLSystemAPI.cs` 15212-15219): the
/// text "command: message" cut to 1023 characters — .NET's `string.Length`
/// counts UTF-16 code units and `Substring(0, 1023)` cuts there — with no
/// `"Script error: "` prefix, unlike the ShoutError form
/// ([`script_error_shout`](crate::notecard::script_error_shout)). A cut
/// inside a surrogate pair leaves the .NET string the pair's high half alone,
/// and the wire's UTF-8 encoder writes U+FFFD for it — the rule
/// `executor.cpp`'s `cap_yengine_error` runs for the remote-data row's
/// pre-check refusal, ported here because this row's handler shapes its
/// shouts in Rust and rides them on the answer.
pub(crate) fn yengine_error_shout(command: &str, message: &str) -> String {
    cut_yengine_units(&format!("{command}: {message}"), 1023)
}

/// The first `units` UTF-16 code units of `text`, a surrogate pair the cut
/// splits reduced to the half's U+FFFD.
fn cut_yengine_units(text: &str, units: usize) -> String {
    let mut count = 0usize;
    for (idx, ch) in text.char_indices() {
        let width = ch.len_utf16();
        if count + width <= units {
            count += width;
            continue;
        }
        if width == 2 && count + 1 == units {
            // The cut leaves the pair's high half alone: the high half is
            // unit `units - 1`, and the kept text ends before the pair.
            let mut out = text[..idx].to_owned();
            out.push('\u{FFFD}');
            return out;
        }
        // The kept units end where this character's bytes begin.
        return text[..idx].to_owned();
    }
    text.to_owned()
}

/// The number of UTF-16 code units a C# string of `text` holds — the count
/// the 253-character cut reads (`headerName.Length + headerValue.Length`,
/// 15137).
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The custom header's dictionary write (15144): a duplicate name appends
/// ", " and the new value to the earlier one — SL's "duplicate headers add
/// to the existing header after a comma+space" — and the first spelling of
/// the name is the one the dictionary keeps. The pin's dictionary is
/// `StringComparer.OrdinalIgnoreCase`, so the lookup folds ASCII case.
pub(crate) fn merge_custom_header(headers: &mut Vec<(String, String)>, name: String, value: &str) {
    match headers
        .iter_mut()
        .find(|(existing, _)| existing.eq_ignore_ascii_case(&name))
    {
        Some((_, slot)) => {
            slot.push_str(", ");
            slot.push_str(value);
        }
        None => headers.push((name, value.to_owned())),
    }
}

/// The simulator's own dictionary write (`headers["X-SecondLife-…"] = …`,
/// 15318-15326): the assignment replaces a present key and appends an absent
/// one. The nine names cannot meet a script's — `custom_header_rule` drops
/// every x-secondlife name before the loop reaches them, and the pin's
/// removal pass at 15305-15306 finds nothing for the same reason — so the
/// replace arm is the defense the pin's carries, and the push is the path
/// every recording reads.
pub(crate) fn set_simulator_header(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    match headers
        .iter_mut()
        .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
    {
        Some((_, slot)) => *slot = value,
        None => headers.push((name.to_owned(), value)),
    }
}

/// The 253-character cut's test (15137): the name and value lengths together,
/// in UTF-16 code units.
pub(crate) fn over_header_cut(name: &str, value: &str) -> bool {
    utf16_len(name) + utf16_len(value) > 253
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The media type check takes the RFC 9110 spelling the pin's fixture
    /// walks: the bare pair, the parameters, the tab, and the four refusals —
    /// empty, a control character, a missing half and a stray separator.
    #[test]
    fn the_media_type_check_holds() {
        assert!(mime_valid("text/plain"));
        assert!(mime_valid("text/plain;charset=utf-8"));
        assert!(mime_valid("application/json; boundary= x "));
        assert!(mime_valid("text/plain\t"));
        assert!(!mime_valid(""));
        assert!(!mime_valid("text/plain\r\nX-SecondLife-Owner-Key: 1"));
        assert!(!mime_valid("text"));
        assert!(!mime_valid("/plain"));
        assert!(!mime_valid("text/"));
    }

    /// The custom-header rule's five outcomes: the empty name, the reserved
    /// prefix and the token violations drop, Content-Type is the runtime
    /// error, and the clean pair is allowed.
    #[test]
    fn the_custom_header_rule_holds() {
        assert_eq!(custom_header_rule("", "v"), CustomHeader::Dropped);
        assert_eq!(
            custom_header_rule("Content-Type", "v"),
            CustomHeader::RuntimeError
        );
        assert_eq!(
            custom_header_rule("content-type", "v"),
            CustomHeader::RuntimeError
        );
        assert_eq!(
            custom_header_rule("X-SecondLife-Shard", "v"),
            CustomHeader::Dropped
        );
        assert_eq!(
            custom_header_rule("x-secondlife-x", "v"),
            CustomHeader::Dropped
        );
        assert_eq!(custom_header_rule("Bad Name", "v"), CustomHeader::Dropped);
        assert_eq!(custom_header_rule("Bad(Name", "v"), CustomHeader::Dropped);
        assert_eq!(
            custom_header_rule("Bad\u{7}Name", "v"),
            CustomHeader::Dropped
        );
        assert_eq!(custom_header_rule("Caf\u{e9}", "v"), CustomHeader::Dropped);
        assert_eq!(
            custom_header_rule("Good", "Bad\rValue"),
            CustomHeader::Dropped
        );
        assert_eq!(
            custom_header_rule("Good", "Bad\nValue"),
            CustomHeader::Dropped
        );
        assert_eq!(
            custom_header_rule("Good", "Bad\u{200b}Value"),
            CustomHeader::Allowed
        );
        assert_eq!(
            custom_header_rule("X-Custom", "value"),
            CustomHeader::Allowed
        );
    }

    /// The forbidden table's two answers: the fatal names stop the request,
    /// the rest drop silently, and the lookup folds case.
    #[test]
    fn the_forbidden_table_holds() {
        assert_eq!(forbidden_header("Host"), Some(true));
        assert_eq!(forbidden_header("user-agent"), Some(true));
        assert_eq!(forbidden_header("REFERER"), Some(true));
        assert_eq!(forbidden_header("Accept-Encoding"), Some(false));
        assert_eq!(forbidden_header("X-Forwarded-Proto"), Some(false));
        assert_eq!(forbidden_header("X-Custom"), None);
        assert_eq!(FORBIDDEN_HEADERS.len(), 49);
    }

    /// The two renderings part company exactly where the pin's does: a float
    /// flag reads six digits and refuses `int.TryParse`, a float value reads
    /// .NET's shortest round-trip, an integer reads the same on both sides,
    /// and a nested list reads `LSLList.ToString`'s bracket spelling on both.
    #[test]
    fn the_renderings_hold() {
        let one = ListValue::Float(1.0);
        assert_eq!(lsl_string_item(&one), "1.000000");
        assert!(parse_flag_int(&lsl_string_item(&one)).is_none());
        let half = ListValue::Float(1.5);
        assert_eq!(lsl_string_item(&half), "1.500000");
        assert_eq!(dotnet_to_string(&half), "1.5");
        let seven = ListValue::Int(7);
        assert_eq!(lsl_string_item(&seven), "7");
        assert_eq!(dotnet_to_string(&seven), "7");
        let nested = ListValue::List(vec![
            ListValue::Int(1),
            ListValue::Float(2.5),
            ListValue::Text(b"a".to_vec()),
        ]);
        assert_eq!(lsl_string_item(&nested), "[1,2.5,a]");
        assert_eq!(dotnet_to_string(&nested), "[1,2.5,a]");
        let text = ListValue::Text(b"plain".to_vec());
        assert_eq!(lsl_string_item(&text), "plain");
        assert_eq!(dotnet_to_string(&text), "plain");
        let vector = ListValue::Vector([1.0, 2.0, 3.0]);
        assert_eq!(lsl_string_item(&vector), "<1.000000, 2.000000, 3.000000>");
    }

    /// The flag parse takes the spellings `int.TryParse` and the module's own
    /// walk take alike, and refuses the rest.
    #[test]
    fn the_flag_parse_holds() {
        assert_eq!(parse_flag_int("7"), Some(7));
        assert_eq!(parse_flag_int(" 7 "), Some(7));
        assert_eq!(parse_flag_int("+7"), Some(7));
        assert_eq!(parse_flag_int("-7"), Some(-7));
        assert_eq!(parse_flag_int("2147483647"), Some(i32::MAX));
        assert_eq!(parse_flag_int("-2147483648"), Some(i32::MIN));
        assert_eq!(parse_flag_int("2147483648"), None);
        assert_eq!(parse_flag_int("7.0"), None);
        assert_eq!(parse_flag_int("1.000000"), None);
        assert_eq!(parse_flag_int(""), None);
        assert_eq!(parse_flag_int("0x7"), None);
        assert_eq!(parse_flag_int("99999999999"), None);
    }

    /// The trim the pin's parse actually runs, measured on .NET 10.0.15 by
    /// `tools/grid-port-oracle`: every case below composes from the committed
    /// recording's rows — the `sweep` section's per-character trims, the
    /// `port` section's NUL orders and signs — or was a row of the
    /// first-pass review's probe (`.scratch/probe-intparse`, 16 December
    /// 2026), whose digit-count and range rows the recording's `flag` section
    /// now commits. The first group is what the old four-character set
    /// refused while the pin answered: U+000B and U+000C at either end, the
    /// trailing NULs, and the leading-zero runs the old digit-count rule
    /// dropped.
    #[test]
    fn the_flag_parse_trims_the_pins_set() {
        // The finding's own example: the vertical tab leads, the flag is 0.
        assert_eq!(parse_flag_int("\u{000B}0"), Some(0));
        // The six white characters at either end, each alone and doubled.
        for white in ['\t', '\n', '\u{000B}', '\u{000C}', '\r', ' '] {
            assert_eq!(parse_flag_int(&format!("{white}7")), Some(7));
            assert_eq!(parse_flag_int(&format!("7{white}")), Some(7));
            assert_eq!(parse_flag_int(&format!("{white}7{white}")), Some(7));
        }
        // A full run of the six at both ends, and the repeated tab the probe
        // carries.
        assert_eq!(
            parse_flag_int(
                "\u{0009}\u{000A}\u{000B}\u{000C}\u{000D} 7 \u{000D}\u{000C}\u{000B}\u{000A}\u{0009}"
            ),
            Some(7)
        );
        assert_eq!(parse_flag_int("7\u{000B}\u{000B}"), Some(7));
        // The NULs ride at the back, behind any white; a NUL before white
        // refuses and a leading NUL is not white.
        assert_eq!(parse_flag_int("7\u{0000}"), Some(7));
        assert_eq!(parse_flag_int("7\u{0000}\u{0000}"), Some(7));
        assert_eq!(parse_flag_int("7 \u{0000}"), Some(7));
        assert_eq!(parse_flag_int("7\t\u{0000}"), Some(7));
        assert_eq!(parse_flag_int(" \t7 \u{0000}\u{0000}"), Some(7));
        assert_eq!(parse_flag_int("7\u{0000} "), None);
        assert_eq!(parse_flag_int("7 \u{0000} "), None);
        assert_eq!(parse_flag_int("7\u{0000} \u{0000}"), None);
        assert_eq!(parse_flag_int("\u{0000}7"), None);
        assert_eq!(parse_flag_int("\u{0000} 7"), None);
        assert_eq!(parse_flag_int(" 7\u{0000} "), None);
        // The Unicode white space `char::is_whitespace` answers refuses at
        // both ends — the pin's set is the six and nothing wider.
        for wide in [
            '\u{0085}', '\u{00A0}', '\u{1680}', '\u{2000}', '\u{2007}', '\u{2028}', '\u{2029}',
            '\u{202F}', '\u{205F}', '\u{3000}', '\u{FEFF}',
        ] {
            assert_eq!(parse_flag_int(&format!("{wide}7")), None);
            assert_eq!(parse_flag_int(&format!("7{wide}")), None);
        }
        // The sign rides behind the white and ahead of the digits; a white
        // between them refuses.
        assert_eq!(parse_flag_int("\u{000B}+7"), Some(7));
        assert_eq!(parse_flag_int("\u{000B}-7"), Some(-7));
        assert_eq!(parse_flag_int("+\u{000B}7"), None);
        assert_eq!(parse_flag_int("-\u{000C}7"), None);
        assert_eq!(parse_flag_int("+ 7"), None);
        // Leading zeros do not count against the range: the pin's only digit
        // refusal is the i32 range itself.
        assert_eq!(parse_flag_int("00000000007"), Some(7));
        assert_eq!(parse_flag_int("-00000000007"), Some(-7));
        assert_eq!(parse_flag_int("0000000000000000000000007"), Some(7));
        assert_eq!(parse_flag_int("000000002147483647"), Some(i32::MAX));
        assert_eq!(parse_flag_int("000000002147483648"), None);
        assert_eq!(parse_flag_int("-2147483649"), None);
        assert_eq!(parse_flag_int("9223372036854775808"), None);
        // The refusals the old set already held stay refused.
        assert_eq!(parse_flag_int("\u{000B}"), None);
        assert_eq!(parse_flag_int("\u{000B} "), None);
        assert_eq!(parse_flag_int(" \u{0000}"), None);
    }

    /// The measured grammar the committed recording carries: every `flag` line
    /// of `fixtures/grid-port/measurements.txt` (written by
    /// `tools/grid-port-oracle` on .NET 10.0.15 under en-US) re-driven through
    /// `parse_flag_int` — the digit-count and range rows the first-pass
    /// review's probe measured over the flag call sites now live in the tree,
    /// and the file's digest guard is the port test's beside them
    /// (`grid_info.rs`'s `the_port_parse_follows_the_pins_try_parse_grammar`,
    /// which fails if the file moves without its digest).
    #[test]
    fn the_flag_parse_follows_the_measured_grammar() {
        let text = include_str!("../../../fixtures/grid-port/measurements.txt");

        // The section: comment lines describe, and `# section <name>`
        // opens one.
        let mut flags: Vec<&str> = Vec::new();
        let mut in_section = false;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("# section ") {
                in_section = name == "flag";
            } else if in_section && !line.starts_with('#') && !line.trim().is_empty() {
                flags.push(line);
            }
        }
        assert_eq!(flags.len(), 13, "the flag section's line count moved");

        fn value<'a>(line: &'a str, key: &str) -> &'a str {
            for word in line.split(' ') {
                if let Some(rest) = word.strip_prefix(key)
                    && let Some(found) = rest.strip_prefix('=')
                {
                    return found;
                }
            }
            panic!("the line holds no {key}=: {line}");
        }

        /// The fixture's `in="..."` field, last on the line so its spaces are
        /// safe — none of the flag texts carries one: the oracle's escapes
        /// decoded, the copy `grid_info.rs`'s port-grammar test carries.
        fn flag_input(line: &str) -> String {
            let (_, rest) = line
                .split_once(" in=\"")
                .unwrap_or_else(|| panic!("the flag line holds no in= field: {line}"));
            let escaped = rest
                .strip_suffix('"')
                .unwrap_or_else(|| panic!("the in= field is not closed: {line}"));
            let mut decoded = String::new();
            let mut chars = escaped.chars();
            while let Some(c) = chars.next() {
                if c != '\\' {
                    decoded.push(c);
                    continue;
                }
                match chars.next() {
                    Some('t') => decoded.push('\t'),
                    Some('\\') => decoded.push('\\'),
                    Some('"') => decoded.push('"'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        let cp = u32::from_str_radix(&hex, 16)
                            .unwrap_or_else(|e| panic!("the measurement's \\u field {hex}: {e}"));
                        let c =
                            char::from_u32(cp).unwrap_or_else(|| panic!("the code point {hex}"));
                        decoded.push(c);
                    }
                    other => panic!("the measurement's escape \\{other:?}"),
                }
            }
            decoded
        }

        for line in flags {
            let parsed = match value(line, "parsed") {
                "True" => true,
                "False" => false,
                other => panic!("the measurement's boolean {other}: {line}"),
            };
            let tmp_word = value(line, "tmp");
            let want = if parsed {
                Some(
                    tmp_word
                        .parse::<i32>()
                        .unwrap_or_else(|e| panic!("the measurement's tmp {line}: {e}")),
                )
            } else {
                assert_eq!(tmp_word, "-", "a refused line carries no value");
                None
            };
            assert_eq!(
                parse_flag_int(&flag_input(line)),
                want,
                "the flag parse at {line}"
            );
        }
    }

    /// The verbose scan reads the flag's value, skips a custom header's extra
    /// parameter, and ends on a flag that does not parse.
    #[test]
    fn the_verbose_scan_holds() {
        let text = |s: &str| ListValue::Text(s.as_bytes().to_vec());
        let int = ListValue::Int;
        assert!(verbose_throttle(&[]));
        assert!(verbose_throttle(&[int(0), text("GET")]));
        assert!(verbose_throttle(&[int(4), text("1")]));
        assert!(!verbose_throttle(&[int(4), text("0")]));
        assert!(verbose_throttle(&[
            int(4),
            text("x"),
            int(5),
            text("n"),
            text("v")
        ]));
        assert!(!verbose_throttle(&[
            int(5),
            text("n"),
            text("v"),
            int(4),
            text("0")
        ]));
        // The trailing odd element is never a flag: the scan's last pair ends
        // before it (the pin's `i + 1 < data.Length`), so the value the pairs
        // set stands.
        assert!(!verbose_throttle(&[int(4), text("0"), text("broken")]));
        // A flag that does not parse ends the scan with the value read so
        // far — here the initializer, true.
        assert!(verbose_throttle(&[text("broken"), int(4), text("0")]));
    }

    /// The YEngine cut: the pin cuts the whole "command: message" text to
    /// 1023 UTF-16 units (15214-15215), so "cmd: " counts toward it. A text
    /// of 1023 units or fewer passes whole; a cut landing on a character
    /// boundary keeps the whole characters; a cut inside a surrogate pair
    /// leaves the high half alone and the encoder writes U+FFFD for it.
    #[test]
    fn the_yengine_cut_holds() {
        // "cmd: " is 5 units, so a 1018-unit message makes the text exactly
        // 1023 and passes whole — the pin's `> 1023` condition.
        let exact = "x".repeat(1018);
        assert_eq!(yengine_error_shout("cmd", &exact), format!("cmd: {exact}"));
        // One more unit and the cut keeps 1023 of the 1024.
        let over = "x".repeat(1019);
        let shout = yengine_error_shout("cmd", &over);
        assert_eq!(shout, format!("cmd: {}", "x".repeat(1018)));
        // 509 emoji: the text is exactly 1023 units, and the 510th would
        // start at unit 1023 — a cut on the boundary keeps whole characters
        // and no replacement.
        let whole = "\u{1F600}".repeat(509);
        let shout = yengine_error_shout("cmd", &whole);
        assert_eq!(shout, format!("cmd: {whole}"));
        assert!(!shout.contains('\u{FFFD}'));
        // One more emoji: the text is 1025 units and the cut lands between
        // the halves of the 510th — unit 1022 is that emoji's high half.
        let split = "\u{1F600}".repeat(510);
        let shout = yengine_error_shout("cmd", &split);
        assert_eq!(
            shout,
            format!("cmd: {}", "\u{1F600}".repeat(509)),
            "the boundary cut keeps 509 whole emoji"
        );
        // The high half at unit 1022: "cmd: a" is 6 units, 508 emoji are
        // 1016, so the 509th emoji starts at unit 1022 and the cut leaves
        // its high half alone — the encoder writes U+FFFD for it.
        let half = format!("a{}", "\u{1F600}".repeat(510));
        let shout = yengine_error_shout("cmd", &half);
        assert!(
            shout.ends_with('\u{FFFD}'),
            "the cut ends with the half: {shout:?}"
        );
        assert_eq!(
            shout.encode_utf16().count(),
            6 + 508 * 2 + 1,
            "the kept units count"
        );
    }

    /// The dictionary writes: a duplicate custom header appends after a
    /// comma+space under the first spelling, and a simulator header replaces
    /// and appends as the assignment does.
    #[test]
    fn the_header_writes_hold() {
        let mut headers = Vec::new();
        merge_custom_header(&mut headers, "X-Custom".to_owned(), "one");
        merge_custom_header(&mut headers, "x-custom".to_owned(), "two");
        merge_custom_header(&mut headers, "X-Other".to_owned(), "solo");
        assert_eq!(
            headers,
            vec![
                ("X-Custom".to_owned(), "one, two".to_owned()),
                ("X-Other".to_owned(), "solo".to_owned()),
            ]
        );
        set_simulator_header(&mut headers, "X-SecondLife-Shard", "OpenSim".to_owned());
        set_simulator_header(&mut headers, "x-secondlife-shard", "Grid".to_owned());
        assert_eq!(
            headers[2],
            ("X-SecondLife-Shard".to_owned(), "Grid".to_owned())
        );
        assert!(over_header_cut(&"a".repeat(200), &"b".repeat(54)));
        assert!(!over_header_cut(&"a".repeat(200), &"b".repeat(53)));
    }
}
