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
//   Source/OpenSim.Services.Connectors/Simulation/SimulationServiceConnector.cs
//     (72-75 AgentPath, 77-94 PackData, 96-107 ApplyCreateAgentResponse,
//     109-175 CreateAgent, 300-443 QueryAccess)
//   Source/OpenSim.Framework/AgentCircuitData.cs (131-150 the Viewer getter,
//     183-259 PackAgentCircuitData)
//   Source/OpenSim.Framework/EntityTransferContext.cs (34-39 the constructor,
//     63-70 ReadAnswer, 72-80 Pack)
//   Source/OpenSim.Framework/AvatarAppearance.cs (201-227 the default
//     constructor, 238-295 the copy constructor, 568-580 GetAttachments,
//     582-605 AppendAttachment, 634-688 SetAttachment, 781-869 Pack)
//   Source/OpenSim.Framework/AvatarWearable.cs (68, 119-132 Pack, 151-165 Add)
//   Source/OpenSim.Framework/AvatarAttachment.cs (58-66 Pack)
//   Source/OpenSim.Framework/CapsUtil.cs (53-57 GetRandomCapsObjectPath)
//   Source/OpenSim.Framework/VersionInfo.cs (76-79)
//   Source/OpenSim.Framework/WebUtil.cs (511-520 the two posts, 584-696
//     ServiceOSDRequest, 706-743 CanonicalizeResults, 869-877
//     ErrorResponseMap)
//   Source/OpenSim.Services.LLLoginService/LLLoginService.cs (1061-1094
//     MakeAgent, 1096-1151 SetServiceURLs, 1153-1162 LaunchAgentDirectly)
//   Source/OpenSim.Services.Interfaces/IAvatarService.cs (274-460
//     ToAvatarAppearance; read, not copied — the avatar service's own port of
//     it is crates/ferroan-services/src/avatar)
//   OpenMetaverse.StructuredData/JSON/OSDJson.cs @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//     (SerializeJsonToBytes' member order, default-scalar omission and
//     appendJsonString, through the byte-compared port the region's
//     simulation client carries)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The launch client: `MakeAgent`'s circuit, `SetServiceURLs`' write-back and
//! the `SimulationServiceConnector` wire the login's `LaunchAgentDirectly`
//! speaks to a region's `ServerURI` — to a C# region and to the Ferroan region
//! alike (P1.13d, Q36d).
//!
//! `LLLoginService.cs` at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`:
//! `MakeAgent` (1061–1094) fills the circuit the pin's `AgentCircuitData`
//! carries and calls `SetServiceURLs` (1096–1151), which merges the stored
//! service URLs with the `SRV_` config keys and the gatekeeper URI, writes the
//! account back when any URL is new (1147–1148), and leaves the merged pairs
//! on the circuit; `LaunchAgentDirectly` (1153–1162) then creates a fresh
//! `EntityTransferContext`, asks the region `QueryAccess` (300–443) and, when
//! the question succeeds, posts `CreateAgent` (109–175) at the negotiated
//! context. The relaunch loop that walks the grid's fallback regions and the
//! failure path that answers `LLFailedLoginResponse("key", reason, "false")`
//! live in [`super::native`], which holds the stores; this module is the wire
//! and the circuit.
//!
//! The wire is `SimulationServiceConnector.cs`'s. `QueryAccess` sends one
//! `QUERYACCESS` request to `ServerURI + "agent/" + agentID + "/" +
//! regionID + "/"` (312, `AgentPath()` at 72–75 — the concatenation is
//! direct and the grid store's `serverURI` carries the trailing slash, the
//! convention the god-kill sender already answers) with the
//! version-negotiation keys, the transfer context and the feature list
//! (314–335), and reads the answer's `carried_riders` capability (355), its
//! `success` and `reason` (360–361), the negotiated versions (364–381), the
//! destination's `features` (414–425) and the wearable count they negotiate
//! (427–433). `CreateAgent` posts the packed circuit to
//! `ServerURI + "agent/" + agentID + "/"` (122) compressed first (132); only
//! the answer whose body is the bare text `false` earns the uncompressed
//! retry (139–164), and the member read of either post answers the attempt
//! (137–140, 152–158). Both go through `WebUtil.ServiceOSDRequest`
//! (584–696), whose `CanonicalizeResults` (706–743) guesses the reply's
//! shape and whose `ErrorResponseMap` (869–877) carries a capital `Success`
//! and no `success` member at all — so every transport failure lands on the
//! connector's `result["success"]` read throwing into its `catch`, and the
//! reason each endpoint answers with is the pin's own text where the pin has
//! one and [D74]'s fixed text where the pin exposes a runtime exception
//! message.
//!
//! [D74]: ../../../docs/DECISIONS.md
//!
//! Three things are Ferroan's own and join [D249](../../../docs/DECISIONS.md):
//!
//! - both replies are bounded at [`LAUNCH_REPLY_CAP`], 64 KiB, reported under
//!   `login.launch-reply-bytes`. The pin parses either reply at any size
//!   (`StreamReader.ReadToEnd` at 659 with no cap of its own), so a refusal
//!   is an observable departure and the row names it: the login answers
//!   through the launch-failure path exactly as the pin's caught reason does.
//! - the relaunch loop's attempt count is bounded at [`LAUNCH_ATTEMPTS`],
//!   reported under `login.launch-attempts`. The pin walks the grid database's
//!   fallback list uncapped (`GridService.cs` 819–843) and each attempt can
//!   block the full timeout; [`super::native`] stops the loop and reports.
//! - the caught `CreateAgent` reason is [`CREATE_CAUGHT_REASON`], the fixed
//!   transport text [D74] keeps in viewer-facing refusals, where the pin's
//!   `catch` (168–172) assigns the exception's own runtime message. The
//!   departure is recorded in `docs/found/Q36d.md`.
//!
//! The request keeps the pin's fixed 30 s timeout on all three sends
//! ([`LAUNCH_TIMEOUT`]: the compressed post at 132, the uncompressed retry at
//! 144 and the `QUERYACCESS` at 340), and on timeout, error or refusal the
//! client stops waiting with nothing left running: reqwest's per-request
//! deadline covers the body read the way [`super::god_kill`]'s does, and the
//! reply is read bounded while it streams.
//!
//! The packed JSON is the pin's `OSDParser.SerializeJsonToBytes`: members in
//! the map's insertion order, default scalars left out of maps (an empty
//! string, `false`, `0`, `0.0` and a nil UUID) and array elements kept,
//! strings escaped by `appendJsonString`. The floats are the pin's shortest
//! round-trip spelling (`0.8`, not the widened `0.800000011920929` the
//! region's own neighbour client writes): the launch wire is compared against
//! the pin's connector by the flow oracle, and the widened form the region
//! client uses was never compared that way. A float outside the launch's
//! range (versions 0.3–0.8, heights 0.1–32, hover Z zero) would spell an
//! exponent the way Rust writes it and .NET does not; nothing on this wire
//! carries one.
//!
//! The circuit's appearance is the pin's `AvatarAppearance.Pack` (781–869)
//! over what the avatar service fetched. The fetch path's appearance never
//! carries a texture entry of its own, a baked cache or a hover Z —
//! `ToAvatarAppearance` (274–460) starts from `new AvatarAppearance()`
//! (201–227), whose default texture entry is
//! `AppearanceManager.DEFAULT_AVATAR_TEXTURE` — so the pack synthesizes that
//! entry and its `te8`/`textures` forms, leaves `bakedcache`/`bc8` (845–853)
//! out and sends `aphz` as the default `0` the omission rule drops. The
//! `m_texture == null` early return (789–790) is unreachable on the login's
//! path for the same reason. The pin's copy constructor in `MakeAgent` (1071,
//! 273–282) round-trips the texture through its bakes bytes; those bytes are
//! a fixed point of that round trip, so Ferroan packs the entry's own
//! encoding.
//!
//! Two orderings are Ferroan's own normalizations, both recorded in
//! `docs/found/Q36d.md`: the attachments pack in ascending point order, where
//! the pin enumerates its attachment dictionary in first-seen row order
//! (568–580 over the order `ToAvatarAppearance` appended at 406–411), and the
//! stored URLs pack in the order the account column already reads, which the
//! pin's dictionary reproduces for the same rows.
//!
//! [`crates/ferroan-region/src/simulation_client.rs`] holds the same wire for
//! the region's own neighbour calls and does not share code with it:
//! `ferroan-region` depends on `ferroan-services`, so the login service
//! cannot name it, and the region's takes circuits, homes and contexts the
//! login service has no use for.

use std::borrow::Cow;
use std::time::Duration;

use ferroan_diag::{self, Kind};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::native::{AccountRow, RegionRow};
use super::response::Vector3;
use crate::avatar::{AppearanceItem, AvatarAppearance};

/// `WebUtil.GetNewGlobalHttpClient(timeout)`'s per-request deadline on the
/// three launch sends (`SimulationServiceConnector.cs` 132, 144, 340): the
/// pin's fixed 30 s on every one of them.
pub const LAUNCH_TIMEOUT: Duration = Duration::from_secs(30);

/// `docs/limits/login.launch-reply-bytes`: 64 KiB, the cap on either launch
/// reply's body. The pin parses it at any size.
pub const LAUNCH_REPLY_CAP: usize = 64 * 1024;

/// `docs/limits/login.launch-attempts`: the relaunch loop's bound, eight
/// `LaunchAgentDirectly` attempts in total — the primary plus up to seven
/// relaunches. The pin walks the fallback list uncapped.
pub const LAUNCH_ATTEMPTS: usize = 8;

/// `VersionInfo.SimulationServiceVersionSupportedMin` /
/// `SimulationServiceVersionAcceptedMin` (`VersionInfo.cs` 76, 78): the
/// legacy `my_version` text and the two "min" keys every `QueryAccess`
/// request carries (319–323).
const VERSION_MIN: f32 = 0.3;
/// `VersionInfo.SimulationServiceVersionSupportedMax` /
/// `SimulationServiceVersionAcceptedMax` (`VersionInfo.cs` 77, 79): the two
/// "max" keys, and the versions a fresh [`LaunchContext`] starts at — the
/// `EntityTransferContext` constructor (34–39) reads both maxima.
const VERSION_MAX: f32 = 0.8;

/// `AvatarWearable.LEGACY_VERSION_MAX_WEARABLES` (68) and
/// `AvatarAppearance.MAXWEARABLE_LEGACY` (61): the wearable count at an
/// outbound below 0.6, the legacy pack cap (809) and the count the access
/// answer's wearable negotiation answers below 0.5 (428–429).
const LEGACY_WEARABLES: usize = 15;
/// `AvatarAppearance.MAXWEARABLE_PV7` (60): the wearable count at an
/// outbound of 0.6 to 0.8 (806–807) and the split point of the 0.8 `wrbls8`
/// tail (811–819).
const PV7_WEARABLES: usize = 16;
/// `AvatarAppearance.TEXTURE_COUNT_PV7` (58): the texture UUIDs the
/// uncompressed-form pack sends, one per face (839–842).
const TEXTURES_PV7: usize = 29;

/// `AppearanceManager.DEFAULT_AVATAR_TEXTURE`, RFC byte order: the face id
/// `SetDefaultTexture` seeds the fetched appearance's texture entry with
/// (`AvatarAppearance.cs` 366–369). The same constant the client and scene
/// crates carry beside their own ports of `TextureEntry`; the login service
/// cannot name theirs, so it carries its own copy.
const DEFAULT_AVATAR_TEXTURE: Uuid = Uuid::from_bytes([
    0xc2, 0x28, 0xd1, 0xcf, 0x4b, 0x5d, 0x4b, 0xa8, 0x84, 0xf4, 0x89, 0x9a, 0x07, 0x96, 0xaa, 0x97,
]);

/// `QueryAccess`'s initializer (304): the reason a launch attempt answers
/// when the region's answer could not be read at all — a transport failure, a
/// timeout, a non-2xx status, a reply past the bound, or a member map whose
/// `success` or `reason` the pin's read throws on. The pin's `catch` (437–
/// 442) leaves this initializer standing, so the text is the pin's and not a
/// Ferroan substitution.
pub const QUERY_UNREADABLE_REASON: &str = "Failed to contact destination";

/// The pin's `CreateAgent` reason for a bare `false` answer that survives
/// both posts (165–167): the canonical map of the bare text carries no
/// `Message` member, so the ternary answers `error`.
pub const CREATE_FALSE_REASON: &str = "error";

/// Ferroan's fixed reason for the `CreateAgent` reads the pin throws on — a
/// transport failure, a timeout, a non-2xx status, a reply past the bound, or
/// a member map whose `reason`, `success` or `service_session_id` the pin's
/// read throws on. The pin's `catch` (168–172) assigns the exception's own
/// message, runtime text of the kind [D74] keeps out of a viewer-facing
/// refusal; Ferroan answers the same fixed transport text the god-kill sender
/// scrubs to, and `docs/found/Q36d.md` records the departure.
///
/// [D74]: ../../../docs/DECISIONS.md
pub const CREATE_CAUGHT_REASON: &str = "Service request failed: connection failed";

/// The launch region as the wire names it: the `ServerURI` the posts are
/// concatenated onto verbatim and the ids the paths and the `PackData` block
/// (77–94) carry. [`RegionRow`] is the same row the destination decision
/// answers and the god-kill send posts to verbatim.
pub type LaunchRegion = RegionRow;

// ---------------------------------------------------------------------------
// the seam
// ---------------------------------------------------------------------------

/// The two HTTP methods the connector uses: `POST` for both `CreateAgent`
/// sends (`WebUtil.PostToServiceCompressed` / `PostToService`, 511–520) and
/// the custom `QUERYACCESS` for the access question (340).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMethod {
    /// The `POST` both `CreateAgent` sends carry.
    Post,
    /// The `QUERYACCESS` the access question carries.
    QueryAccess,
}

impl LaunchMethod {
    /// The method token the request line carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Post => "POST",
            Self::QueryAccess => "QUERYACCESS",
        }
    }
}

/// One answer the seam returned: the reply body, read whole and bounded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchReply {
    /// The body the region answered. The pin reads it with
    /// `StreamReader.ReadToEnd` (659), which drops one UTF-8 byte-order mark;
    /// [`canonicalize`] does the same.
    pub body: Vec<u8>,
}

/// Why a send could not answer. The pin's `ServiceOSDRequest` catches every
/// one of them into its `ErrorResponseMap` (666–695, 869–877), which carries
/// no `success` member, and the connector's read of `result["success"]`
/// throws into its `catch` — so all the variants take the same caught path
/// downstream, and the variant names what happened for the log and the
/// reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LaunchError {
    /// The send timed out at [`LAUNCH_TIMEOUT`], or the transport or the
    /// reply read failed, or the status was outside 2xx (652's
    /// `EnsureSuccessStatusCode` at 666–670).
    #[error("the launch send could not be completed")]
    Transport,
    /// The reply was past [`LAUNCH_REPLY_CAP`], reported under
    /// `login.launch-reply-bytes`.
    #[error("the launch reply is past the bound")]
    ReplyLimit,
    /// The request could not be built or compressed: an internal failure
    /// nothing outside caused, and none of the pin's paths reaches.
    #[error("the launch request could not be built")]
    Unavailable,
}

/// The transport [`query_access`] and [`create_agent`] go through.
///
/// The service holds this rather than a `reqwest::Client` so that a test can
/// record the sends the launch makes instead of making them, the way
/// [`super::god_kill::GodKillSender`] carries the god-kill: the row's launch
/// wire is one of the behaviours the flow oracle compares against the pin's
/// own connector, and the region's `ServerURI` comes from a database row, so
/// the send cannot be pointed at anything real from a unit test. [`send`]
/// stays the only production implementation and the blanket impl below is
/// the only other; [`settle`] is the bound check a recording implementation
/// answers programmed replies through.
pub trait LaunchSender: Send + Sync {
    /// One send of `body` to `url`: `gzip` compresses it under the pin's
    /// `X-Content-Encoding: gzip` header (618–628) and `keepalive` carries
    /// the pin's keep-alive pair (640–645) instead of `Connection: close`
    /// (647). The deadline is [`LAUNCH_TIMEOUT`] on every send, the pin's
    /// fixed 30 s (601).
    fn send<'a>(
        &'a self,
        method: LaunchMethod,
        url: &'a str,
        body: &'a [u8],
        gzip: bool,
        keepalive: bool,
    ) -> super::service::LoginFuture<'a, Result<LaunchReply, LaunchError>>;
}

impl LaunchSender for reqwest::Client {
    fn send<'a>(
        &'a self,
        method: LaunchMethod,
        url: &'a str,
        body: &'a [u8],
        gzip: bool,
        keepalive: bool,
    ) -> super::service::LoginFuture<'a, Result<LaunchReply, LaunchError>> {
        Box::pin(send(self, method, url, body, gzip, keepalive))
    }
}

/// The production send: the pin's request shape (601–651) over reqwest, with
/// the reply bounded at [`LAUNCH_REPLY_CAP`] while it streams and the status
/// checked before the body is read, the way `EnsureSuccessStatusCode` (652)
/// does. A timeout ends the request with nothing left running.
pub async fn send(
    http: &reqwest::Client,
    method: LaunchMethod,
    url: &str,
    body: &[u8],
    gzip: bool,
    keepalive: bool,
) -> Result<LaunchReply, LaunchError> {
    let request_method = match method {
        LaunchMethod::Post => reqwest::Method::POST,
        LaunchMethod::QueryAccess => {
            reqwest::Method::from_bytes(b"QUERYACCESS").map_err(|_| LaunchError::Unavailable)?
        }
    };
    let bytes = if gzip { compress(body)? } else { body.to_vec() };
    let mut request = http
        .request(request_method, url)
        .timeout(LAUNCH_TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(bytes);
    if gzip {
        // 627: "can't set Content-Encoding because old OpenSims fail if they
        // get an unrecognized Content-Encoding" — the pin's own comment.
        request = request.header("X-Content-Encoding", "gzip");
    }
    request = if keepalive {
        request
            .header("Keep-Alive", "timeout=30, max=10")
            .header(reqwest::header::CONNECTION, "Keep-Alive")
    } else {
        request.header(reqwest::header::CONNECTION, "close")
    };
    let response = match request.send().await {
        Ok(response) => response,
        Err(error) => {
            // 666–675: the pin scrubs the URL out of the logged text; the
            // error map it answers carries no `success` member, so the
            // caller's read throws into its catch.
            tracing::debug!(
                "[WEB UTIL]: Exception making request: {}",
                error.without_url()
            );
            return Err(LaunchError::Transport);
        }
    };
    if !response.status().is_success() {
        // 652's EnsureSuccessStatusCode throwing into 666–670.
        tracing::debug!(
            "[WEB UTIL]: Exception making request: launch send to {url} answered status {}",
            response.status().as_u16()
        );
        return Err(LaunchError::Transport);
    }
    let mut bytes = Vec::new();
    let mut response = response;
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) => {
                tracing::debug!(
                    "[WEB UTIL]: Exception making request: {}",
                    error.without_url()
                );
                return Err(LaunchError::Transport);
            }
        };
        let next = bytes.len().saturating_add(chunk.len());
        if next > LAUNCH_REPLY_CAP {
            refuse_reply_limit(next as u64);
            return Err(LaunchError::ReplyLimit);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(LaunchReply { body: bytes })
}

/// The cap check a recording [`LaunchSender`] answers programmed replies
/// through, so a test's reply is bounded and reported the way the streaming
/// read is.
pub fn settle(body: Vec<u8>) -> Result<LaunchReply, LaunchError> {
    if body.len() > LAUNCH_REPLY_CAP {
        refuse_reply_limit(body.len() as u64);
        return Err(LaunchError::ReplyLimit);
    }
    Ok(LaunchReply { body })
}

/// The relaunch loop's attempt budget: `docs/limits/login.launch-attempts`'
/// [`LAUNCH_ATTEMPTS`] `LaunchAgentDirectly` attempts in total — the primary
/// plus the relaunches — where the pin walks the grid's fallback list
/// uncapped (`LLLoginService.cs` 995–1012 over `GridService.cs` 819–843).
/// [`super::native`]'s relaunch loop spends one per attempt and stops on the
/// refusal, reporting the stop under the limit id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttemptBudget {
    attempts: usize,
}

impl AttemptBudget {
    /// A budget for one login: the primary attempt and up to seven relaunches.
    pub fn new() -> Self {
        Self::default()
    }

    /// Spend one attempt. `false` answers when the bound is already at
    /// [`LAUNCH_ATTEMPTS`], and the loop stops on it.
    pub fn spend(&mut self) -> bool {
        if self.attempts >= LAUNCH_ATTEMPTS {
            return false;
        }
        self.attempts += 1;
        true
    }

    /// The attempts spent so far, the bound the loop stopped at.
    pub fn made(&self) -> usize {
        self.attempts
    }

    /// The report the bound makes when the fallback list runs past it: the
    /// stop, at the configured bound, with the attempts the loop made.
    pub fn report_stop(&self) {
        ferroan_diag::refuse(
            ferroan_diag::LOGIN_LAUNCH_ATTEMPTS,
            Kind::Hard,
            LAUNCH_ATTEMPTS as u64,
            self.attempts as u64,
            "login launch",
        );
    }
}

fn refuse_reply_limit(observed: u64) {
    ferroan_diag::refuse(
        ferroan_diag::LOGIN_LAUNCH_REPLY_BYTES,
        Kind::Hard,
        LAUNCH_REPLY_CAP as u64,
        observed,
        "login launch",
    );
}

/// `WebUtil.cs` 618–628: the gzip the compressed post carries under the
/// `X-Content-Encoding` header. The gzip stream's own bytes are not the
/// comparison — the wire tests gunzip both sides; the header and the
/// uncompressed body are.
fn compress(plain: &[u8]) -> Result<Vec<u8>, LaunchError> {
    use flate2::write::GzEncoder;
    use std::io::Write;
    let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(plain)
        .map_err(|_| LaunchError::Unavailable)?;
    encoder.finish().map_err(|_| LaunchError::Unavailable)
}

// ---------------------------------------------------------------------------
// the canonical JSON writer
// ---------------------------------------------------------------------------

/// One LLSD value on its way to the pin's JSON serializer.
enum Osd {
    Bool(bool),
    Int(i64),
    Real(f32),
    Str(String),
    Uuid(Uuid),
    Bytes(Vec<u8>),
    Array(Vec<Osd>),
    Map(Vec<(String, Osd)>),
}

/// `OSDParser.SerializeJsonToBytes` over one map: the members in insertion
/// order with the default scalars left out, arrays kept element for element
/// (a map inside an array still drops its own defaults), and every string
/// through `appendJsonString`.
fn serialize(entries: Vec<(String, Osd)>) -> Vec<u8> {
    let kept = omit_entries(entries);
    let mut out = Vec::new();
    write_json(&mut out, &Osd::Map(kept));
    out
}

fn omit_entries(entries: Vec<(String, Osd)>) -> Vec<(String, Osd)> {
    entries
        .into_iter()
        .filter_map(|(key, value)| omit_value(value).map(|value| (key, value)))
        .collect()
}

/// The serializer's omission rule: `false`, `0`, `0.0`, `""` and a nil UUID
/// are left out of a map; every array element is kept.
fn omit_value(value: Osd) -> Option<Osd> {
    match value {
        Osd::Bool(flag) if !flag => None,
        Osd::Int(0) => None,
        Osd::Real(0.0) => None,
        Osd::Str(text) if text.is_empty() => None,
        Osd::Uuid(id) if id.is_nil() => None,
        Osd::Array(items) => Some(Osd::Array(items.into_iter().map(omit_element).collect())),
        Osd::Map(entries) => Some(Osd::Map(omit_entries(entries))),
        other => Some(other),
    }
}

fn omit_element(value: Osd) -> Osd {
    match value {
        Osd::Map(entries) => Osd::Map(omit_entries(entries)),
        Osd::Array(items) => Osd::Array(items.into_iter().map(omit_element).collect()),
        other => other,
    }
}

fn write_json(out: &mut Vec<u8>, value: &Osd) {
    match value {
        Osd::Bool(flag) => out.extend_from_slice(if *flag { b"true" } else { b"false" }),
        Osd::Int(number) => out.extend_from_slice(number.to_string().as_bytes()),
        Osd::Real(number) => out.extend_from_slice(format!("{number}").as_bytes()),
        Osd::Str(text) => write_json_string(out, text),
        Osd::Uuid(id) => write_json_string(out, &id.to_string()),
        Osd::Bytes(bytes) => {
            out.push(b'[');
            for (index, byte) in bytes.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                out.extend_from_slice(byte.to_string().as_bytes());
            }
            out.push(b']');
        }
        Osd::Array(items) => {
            out.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_json(out, item);
            }
            out.push(b']');
        }
        Osd::Map(entries) => {
            out.push(b'{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_json_string(out, key);
                out.push(b':');
                write_json(out, item);
            }
            out.push(b'}');
        }
    }
}

/// `OSDJson.appendJsonString`: quote and backslash escaped, the five control
/// escapes, printable ASCII as is, and every other UTF-16 unit as an
/// upper-case `\uXXXX`. The same rule the region's neighbour writer carries
/// byte-compared.
fn write_json_string(out: &mut Vec<u8>, text: &str) {
    out.push(b'"');
    for unit in text.encode_utf16() {
        match unit {
            0x0a => out.extend_from_slice(b"\\n"),
            0x0d => out.extend_from_slice(b"\\r"),
            0x09 => out.extend_from_slice(b"\\t"),
            0x22 => out.extend_from_slice(b"\\\""),
            0x5c => out.extend_from_slice(b"\\\\"),
            0x0c => out.extend_from_slice(b"\\f"),
            0x08 => out.extend_from_slice(b"\\b"),
            32..=126 => out.push(unit.to_le_bytes()[0]),
            _ => out.extend_from_slice(format!("\\u{unit:04X}").as_bytes()),
        }
    }
    out.push(b'"');
}

/// `Vector3.ToString()`: `<x, y, z>` with the en-US component spelling,
/// negative zero kept.
fn format_vec3(position: Vector3) -> String {
    format!(
        "<{}, {}, {}>",
        format_component(position.x),
        format_component(position.y),
        format_component(position.z)
    )
}

fn format_component(value: f32) -> String {
    if value == 0.0 && value.is_sign_negative() {
        "-0".to_string()
    } else {
        value.to_string()
    }
}

// ---------------------------------------------------------------------------
// the circuit and the appearance
// ---------------------------------------------------------------------------

/// `EntityTransferContext` (32–93): the versions the transfer runs at, the
/// wearable count the answer negotiates, and the carried-rider capability
/// the access answer sets. A fresh context starts at both maxima with the
/// count at `-1` (34–39), and `QueryAccess` clears the capability before the
/// send (307).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaunchContext {
    /// `InboundVersion`, the version the sender accepts answers at.
    pub inbound: f32,
    /// `OutboundVersion`, the version the sender packs at — the `0.8`
    /// threshold `AvatarAppearance.Pack` splits the wearable and texture
    /// forms on (801–809, 832).
    pub outbound: f32,
    /// `WearablesCount`, negotiated from the outbound version (427–433).
    pub wearables_count: i32,
    /// `CarriedRiders`, the destination's answer to the access question
    /// (52, 63–70). Never packed (72–80) and never read on the login's path;
    /// the answer carries it so a recording can fix it.
    pub carried_riders: bool,
}

impl LaunchContext {
    /// `new EntityTransferContext()` (34–39), with the capability cleared
    /// the way `QueryAccess` clears it at 307.
    pub fn fresh() -> Self {
        Self {
            inbound: VERSION_MAX,
            outbound: VERSION_MAX,
            wearables_count: -1,
            carried_riders: false,
        }
    }
}

/// `AvatarWearable.Pack`'s one worn item: the item id and its asset, in the
/// `Add` order the wearable keeps (151–165).
pub type Wearable = AppearanceItem;

/// One attachment the packed appearance carries: the point and the item,
/// the asset always nil on the fetch path (`ToAvatarAppearance` appends with
/// `UUID.Zero` at 411, and the omission rule leaves a nil asset out).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attachment {
    /// `AvatarAttachment.AttachPoint`.
    pub point: i32,
    /// `AvatarAttachment.ItemID`.
    pub item: Uuid,
}

/// The appearance as the pack sends it: the pin's `AvatarAppearance` fields
/// `Pack` (781–869) reads. The fetch path fills every one of them from the
/// avatar service's rows or leaves it at the default `new AvatarAppearance()`
/// holds — no texture entry of its own, no baked cache, no hover Z.
#[derive(Clone, Debug, PartialEq)]
pub struct WireAppearance {
    /// `m_serial` (256, 284–285).
    pub serial: i32,
    /// `m_avatarHeight`, the `SetSize` Z the record carries, clamped to
    /// 0.1–32 the way the pin's `SetSize` clamps (293, 289).
    pub height: f32,
    /// `AvatarPreferencesHoverZ` (257) — always `0` on the fetch path, so
    /// the omission rule leaves `aphz` out (787).
    pub aphz: f32,
    /// `m_wearables`: one list per slot, in slot order, each list in the
    /// `AvatarWearable` order `Add` keeps (259–268).
    pub wearables: Vec<Vec<Wearable>>,
    /// `m_visualparams` (284–286).
    pub visual_params: Vec<u8>,
    /// The attachments in the pack's order: the points ascending, the items
    /// of each point in the order they were read. The pin enumerates its
    /// attachment dictionary in first-seen row order (568–580); the
    /// normalization is recorded in `docs/found/Q36d.md`.
    pub attachments: Vec<Attachment>,
}

impl WireAppearance {
    /// The stored appearance the avatar service answered, projected onto the
    /// pack: the rows' serial, height, wearables, visual parameters and
    /// attachments, and the synthesized defaults the fetch path never fills
    /// — the default texture entry, no baked cache and the hover Z zero.
    pub fn from_stored(stored: &AvatarAppearance) -> Self {
        Self {
            serial: stored.serial,
            height: stored.height,
            aphz: 0.0,
            wearables: stored
                .wearables
                .iter()
                .map(|layers| layers.items().to_vec())
                .collect(),
            visual_params: stored.visual_params.clone(),
            attachments: stored
                .attachments
                .iter()
                .flat_map(|(point, items)| {
                    items.iter().map(move |item| Attachment {
                        point: *point,
                        item: item.item,
                    })
                })
                .collect(),
        }
    }

    /// The `te8` of the default texture entry: `GetBakesBytes` of
    /// `new TextureEntry(DEFAULT_AVATAR_TEXTURE)`, the entry the pin's copy
    /// constructor round-trips through the same bytes (276–277), whose
    /// encoding is a fixed point of that round trip.
    fn default_te8() -> Vec<u8> {
        ferroan_types::TextureEntry::new(DEFAULT_AVATAR_TEXTURE).to_bakes_bytes()
    }
}

impl Default for WireAppearance {
    /// `new AvatarAppearance()` (201–227) projected onto the pack: the
    /// default wearables, the default visual parameters, the height the
    /// constructor's `SetSize` leaves at 1.9, and no attachments. The avatar
    /// service's own default is the same record, so the two spellings of
    /// "no appearance" agree on the wire.
    fn default() -> Self {
        WireAppearance::from_stored(&AvatarAppearance::default())
    }
}

/// `AgentCircuitData`, the fields `MakeAgent` (1061–1094) fills and
/// `PackAgentCircuitData` (183–259) sends. The fields the login never sets
/// keep the struct's defaults: `BaseFolder` and `InventoryFolder` nil (57,
/// 89 — the omission rule leaves both out), `startfar` `-1.0` (171 — so
/// `far` is left out), `ServiceSessionID` empty until the region's answer
/// rotates it (116, 96–107), and `teleportFlags` unused on the direct
/// launch — the flags travel in the `PackData` block instead (93).
#[derive(Clone, Debug, PartialEq)]
pub struct AgentCircuit {
    /// `AgentID` (1067): the account's principal.
    pub agent_id: Uuid,
    /// `Appearance` (1070–1073): the fetched avatar's copy, or a fresh
    /// default when the service answered none.
    pub appearance: WireAppearance,
    /// `CapsPath` (1076): `CapsUtil.GetRandomCapsObjectPath()` (53–57) — a
    /// random UUID's text, fresh per login.
    pub caps_path: String,
    /// `child` (1077): always false here, the first login agent is root.
    pub child: bool,
    /// `ChildrenCapSeeds` (1078): an empty dictionary, so the pack leaves
    /// `children_seeds` out (192–204).
    pub children_seeds: Vec<(u64, String)>,
    /// `circuitcode` (1079): `(uint)Random.Shared.Next()` (990) — a random
    /// `u32` under `2^31`, fresh per login.
    pub circuit_code: u32,
    /// `firstname` (1080).
    pub first_name: String,
    /// `lastname` (1082).
    pub last_name: String,
    /// `SecureSessionID` (1083).
    pub secure_session_id: Uuid,
    /// `SessionID` (1084).
    pub session_id: Uuid,
    /// `startpos` (1085): the destination decision's position.
    pub start_pos: Vector3,
    /// `IPAddress` (1086): the caller's address without its port.
    pub client_ip: String,
    /// `Viewer` (1087): the client version as reported. The property's
    /// getter (131–150) prefixes the channel when the text holds no space —
    /// the new-style version form (mantis 6851) — and the pack sends the
    /// getter's answer (216); this field holds what the setter stored.
    pub viewer: String,
    /// `Channel` (1088).
    pub channel: String,
    /// `Mac` (1089).
    pub mac: String,
    /// `Id0` (1090).
    pub id0: String,
    /// `ServiceSessionID`: empty until the region's `CreateAgent` answer
    /// rotates it (`ApplyCreateAgentResponse`, 96–107).
    pub service_session_id: String,
    /// `ServiceURLs` (`SetServiceURLs`, 1091, 1096–1151): the merged circuit
    /// URLs in the dictionary order the pack walks (233–255), old array form
    /// first and map form second.
    pub service_urls: Vec<(String, String)>,
}

impl AgentCircuit {
    /// `AgentCircuitData.Viewer`'s getter (138–149): the stored text when it
    /// holds a space, and `"{channel} {stored}"` when it holds none — the
    /// new-style version form. The pin's null arm (141–144) has no
    /// counterpart: the login's client version is never null.
    pub fn packed_viewer(&self) -> String {
        if self.viewer.contains(' ') {
            self.viewer.clone()
        } else {
            format!("{} {}", self.channel, self.viewer)
        }
    }
}

/// `MakeAgent` (1061–1094) with the circuit's identity fields: the account,
/// the fetched appearance (or none), the two session ids, the destination
/// decision's position and the request's viewer texts. `SetServiceURLs` runs
/// inside the pin's `MakeAgent` (1091); here the caller runs
/// [`set_service_urls`] first — the write-back at 1147–1148 has to precede
/// the launch sends either way — and hands the merged pairs in. The circuit
/// code is the pin's random draw, [`random_circuit_code`]; the caps path is
/// [`Uuid::new_v4`]'s text, standing in for `UUID.Random()` the way the
/// recording folds the session id at 367.
#[allow(clippy::too_many_arguments)]
pub fn make_agent(
    account: &AccountRow,
    avatar: Option<&WireAppearance>,
    session: Uuid,
    secure_session: Uuid,
    circuit_code: u32,
    position: Vector3,
    client_ip: &str,
    viewer: &str,
    channel: &str,
    mac: &str,
    id0: &str,
    service_urls: Vec<(String, String)>,
) -> AgentCircuit {
    AgentCircuit {
        agent_id: account.principal_id,
        // 1070–1073: the copy of the fetched avatar, or the fresh default.
        // The pin's copy constructor re-encodes the texture through its bakes
        // bytes (276–277); those bytes are a fixed point of that round trip,
        // so the synthesis in WireAppearance::from_stored stands in for it.
        appearance: avatar.cloned().unwrap_or_default(),
        // 1076: CapsUtil.GetRandomCapsObjectPath() (CapsUtil.cs 53–57).
        caps_path: Uuid::new_v4().to_string(),
        // 1077: the first login agent is root.
        child: false,
        // 1078: an empty dictionary; the pack leaves the key out (202–203).
        children_seeds: Vec::new(),
        circuit_code,
        first_name: account.first_name.clone(),
        last_name: account.last_name.clone(),
        secure_session_id: secure_session,
        session_id: session,
        start_pos: position,
        client_ip: client_ip.to_string(),
        viewer: viewer.to_string(),
        channel: channel.to_string(),
        mac: mac.to_string(),
        id0: id0.to_string(),
        // 116: empty until the region's answer rotates it (96–107).
        service_session_id: String::new(),
        // 1091: SetServiceURLs' merged circuit pairs.
        service_urls,
    }
}

/// `(uint)Random.Shared.Next()` (990): a random `u32` under `2^31`, the
/// range `Random.Shared.Next()`'s non-negative answer covers. The high bit
/// stays clear exactly as the pin's cast sees it.
pub fn random_circuit_code() -> u32 {
    let mut bytes = [0_u8; 4];
    // Uuid::new_v4 is the crate's random draw, the same source the session
    // id at 367 already uses; the mask keeps the pin's range.
    bytes.copy_from_slice(&Uuid::new_v4().as_bytes()[..4]);
    u32::from_le_bytes(bytes) & 0x7fff_ffff
}

/// `SetServiceURLs` (1096–1151)'s answer: the merged URLs on both sides and
/// the write-back's test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceUrls {
    /// The circuit's URLs (1098, 1103–1112, 1133): the stored ones with a
    /// trailing slash the loop adds to the circuit's copy only — the
    /// account's own values are never modified (1107–1110) — then the
    /// `SRV_` overrides in the config's key order, an existing key keeping
    /// its place and a new one appending (1131).
    pub circuit: Vec<(String, String)>,
    /// The account's URLs after the merge, for the `StoreUserAccount`
    /// write-back (1128–1132, 1138–1143): the `SRV_` values with their
    /// trailing slashes and the `GatekeeperURI` the config adds, in the
    /// dictionary's order — a replaced key keeps its place, a new one
    /// appends.
    pub account: Vec<(String, String)>,
    /// `newUrls` (1119, 1131, 1142, 1147): whether the account changed,
    /// which is the write-back's test.
    pub write_back: bool,
}

/// `SetServiceURLs` (1096–1151): the stored service URLs with a trailing
/// slash on the circuit's copy, the `SRV_` config keys overriding them, the
/// `GatekeeperURI` add, and the write-back's test. `stored` is the account's
/// `ServiceURLs` column as the row store reads it — the pin's null answer
/// (1099–1100) returns before the `SRV_` branch, leaving the circuit empty
/// and nothing written back. `login_keys` is the `[LoginService]` section's
/// keys in the order the pin's `GetKeys()` enumerates them (1115); Ferroan
/// reads them once at startup because the loaded config is immutable after
/// it and no console command writes the section, so the snapshot and the
/// pin's per-login read answer the same keys in the same order.
///
/// The pin's old-style loop skips a null value (1105); the account's stored
/// URLs are text pairs and never null here, so every pair is copied. The
/// `SRV_` branch runs only when the section holds any key at all (1117),
/// which a real config always does — the two required keys are in it.
pub fn set_service_urls(
    stored: Option<&[(String, String)]>,
    login_keys: &[(String, String)],
    gatekeeper_url: &str,
) -> ServiceUrls {
    let Some(stored) = stored else {
        // 1098–1100: a fresh empty circuit and an untouched account.
        return ServiceUrls {
            circuit: Vec::new(),
            account: Vec::new(),
            write_back: false,
        };
    };

    let mut circuit: Vec<(String, String)> = Vec::new();
    // 1103–1112: the stored keys, each value with a trailing slash in the
    // circuit's copy only.
    for (key, value) in stored {
        let mut url = value.clone();
        if !url.ends_with('/') {
            url.push('/');
        }
        put(&mut circuit, key, url);
    }

    let mut account = stored.to_vec();
    let mut write_back = false;

    if !login_keys.is_empty() {
        // 1120–1136: the SRV_ keys override the previous, in the section's
        // key order.
        for (key, value) in login_keys.iter().filter(|(key, _)| key.starts_with("SRV_")) {
            // 1123: Replace takes every occurrence, as the pin's does.
            let name = key.replace("SRV_", "");
            let mut url = value.to_string();
            if !url.ends_with('/') {
                url.push('/');
            }
            // 1128–1132: the account changes only when the key is new or its
            // stored text differs from the override — the comparison is
            // against the raw stored value, not the slashed one.
            match account.iter_mut().find(|(held, _)| *held == name) {
                Some((_, held)) if *held == url => {}
                Some((_, held)) => {
                    *held = url.clone();
                    write_back = true;
                }
                None => {
                    account.push((name.clone(), url.clone()));
                    write_back = true;
                }
            }
            // 1133: the circuit takes the override, in place or appended.
            put(&mut circuit, &name, url);
        }

        // 1138–1143: the gatekeeper URI, account-side only, with no slash
        // added.
        if !account.iter().any(|(held, _)| held == "GatekeeperURI") && !gatekeeper_url.is_empty() {
            account.push(("GatekeeperURI".to_string(), gatekeeper_url.to_string()));
            write_back = true;
        }
    }

    ServiceUrls {
        circuit,
        account,
        write_back,
    }
}

/// The dictionary's indexer set (1107, 1131): an existing key keeps its
/// place and takes the new value, a new key appends.
fn put(urls: &mut Vec<(String, String)>, key: &str, value: String) {
    match urls.iter_mut().find(|(held, _)| held == key) {
        Some((_, held)) => *held = value,
        None => urls.push((key.to_string(), value)),
    }
}

// ---------------------------------------------------------------------------
// the packs
// ---------------------------------------------------------------------------

/// What the caller asks `QueryAccess` (300–345): the agent, the home URI the
/// `agent_home_uri` member may carry, the teleport flag, the position and
/// the features. The login's caller passes an empty feature list and a null
/// home URI (1157–1158). The context is not a field: the pin's `ctx` is a
/// class reference the question both packs (326) and mutates (366–433), and
/// [`query_access`] takes it beside this struct so the pack reads it and the
/// write-back mutates it in order.
#[derive(Clone, Debug, PartialEq)]
pub struct LaunchQuery<'a> {
    /// `agentID` (312's path).
    pub agent_id: Uuid,
    /// `agentHomeURI` (334–335): added only when non-null.
    pub agent_home_uri: Option<&'a str>,
    /// `viaTeleport` (315).
    pub via_teleport: bool,
    /// `position` (316).
    pub position: Vector3,
    /// `featuresAvailable` (328–332).
    pub features: &'a [Uuid],
}

/// The `QueryAccess` request body (314–335), in the map's insertion order.
fn pack_query(query: &LaunchQuery, context: &LaunchContext) -> Vec<u8> {
    let mut entries = vec![
        ("viaTeleport".to_string(), Osd::Bool(query.via_teleport)),
        (
            "position".to_string(),
            Osd::Str(format_vec3(query.position)),
        ),
        (
            "my_version".to_string(),
            // 319: String.Format("SIMULATION/{0}", SupportedMin) — the
            // float's shortest spelling.
            Osd::Str(format!("SIMULATION/{VERSION_MIN}")),
        ),
        (
            "simulation_service_supported_min".to_string(),
            Osd::Real(VERSION_MIN),
        ),
        (
            "simulation_service_supported_max".to_string(),
            Osd::Real(VERSION_MAX),
        ),
        (
            "simulation_service_accepted_min".to_string(),
            Osd::Real(VERSION_MIN),
        ),
        (
            "simulation_service_accepted_max".to_string(),
            Osd::Real(VERSION_MAX),
        ),
        ("context".to_string(), pack_context(context)),
        (
            "features".to_string(),
            Osd::Array(
                query
                    .features
                    .iter()
                    .map(|id| Osd::Str(id.to_string()))
                    .collect(),
            ),
        ),
    ];
    if let Some(home) = query.agent_home_uri {
        entries.push(("agent_home_uri".to_string(), Osd::Str(home.to_string())));
    }
    serialize(entries)
}

/// `EntityTransferContext.Pack` (72–80): the three members, in order.
/// `CarriedRiders` is not packed — the capability travels in the answer, not
/// the request.
fn pack_context(context: &LaunchContext) -> Osd {
    Osd::Map(vec![
        ("InboundVersion".to_string(), Osd::Real(context.inbound)),
        ("OutboundVersion".to_string(), Osd::Real(context.outbound)),
        (
            "WearablesCount".to_string(),
            Osd::Int(i64::from(context.wearables_count)),
        ),
    ])
}

/// The `CreateAgent` body (126–130): `PackAgentCircuitData(ctx)`, then
/// `args["context"] = ctx.Pack()` (127–129 — the context the access answer
/// negotiated), then `PackData` (77–94) with the null source the direct
/// launch passes (1161) — so no `source_*` member (79–87) — and the
/// destination's coordinates, name, uuid and the flags as strings (89–93).
fn pack_create(
    destination: &LaunchRegion,
    circuit: &AgentCircuit,
    flags: u32,
    context: &LaunchContext,
) -> Vec<u8> {
    let mut entries = pack_circuit(circuit, context.outbound);
    entries.push(("context".to_string(), pack_context(context)));
    entries.extend([
        (
            "destination_x".to_string(),
            Osd::Str(destination.region_loc_x.to_string()),
        ),
        (
            "destination_y".to_string(),
            Osd::Str(destination.region_loc_y.to_string()),
        ),
        (
            "destination_name".to_string(),
            Osd::Str(destination.region_name.clone()),
        ),
        (
            "destination_uuid".to_string(),
            Osd::Str(destination.region_id.to_string()),
        ),
        ("teleport_flags".to_string(), Osd::Str(flags.to_string())),
    ]);
    serialize(entries)
}

/// `PackAgentCircuitData` (183–259), in the map's order. The three guards
/// the pin carries — `ChildrenCapSeeds` non-null with entries (192–204),
/// `Appearance` non-null (223–229), `ServiceURLs` non-null with entries
/// (233–255) — the login's path answers with the defaults `MakeAgent` (1078)
/// and the always-set appearance (1070–1073) leave, so the guards reduce to
/// the conditions written here.
fn pack_circuit(circuit: &AgentCircuit, outbound: f32) -> Vec<(String, Osd)> {
    let mut entries = vec![
        ("agent_id".to_string(), Osd::Uuid(circuit.agent_id)),
        // 188: BaseFolder, nil from the struct's default, left out.
        ("base_folder".to_string(), Osd::Uuid(Uuid::nil())),
        ("caps_path".to_string(), Osd::Str(circuit.caps_path.clone())),
    ];
    // 192–204: the seeds, and the key only when the dictionary holds any.
    if !circuit.children_seeds.is_empty() {
        entries.push((
            "children_seeds".to_string(),
            Osd::Array(
                circuit
                    .children_seeds
                    .iter()
                    .map(|(handle, seed)| {
                        Osd::Map(vec![
                            ("handle".to_string(), Osd::Str(handle.to_string())),
                            ("seed".to_string(), Osd::Str(seed.clone())),
                        ])
                    })
                    .collect(),
            ),
        ));
    }
    entries.extend([
        ("child".to_string(), Osd::Bool(circuit.child)),
        // 206: FromString(circuitcode.ToString()) — the decimal text.
        (
            "circuit_code".to_string(),
            Osd::Str(circuit.circuit_code.to_string()),
        ),
        (
            "first_name".to_string(),
            Osd::Str(circuit.first_name.clone()),
        ),
        ("last_name".to_string(), Osd::Str(circuit.last_name.clone())),
        // 209: InventoryFolder, nil from the struct's default, left out.
        ("inventory_folder".to_string(), Osd::Uuid(Uuid::nil())),
        (
            "secure_session_id".to_string(),
            Osd::Uuid(circuit.secure_session_id),
        ),
        ("session_id".to_string(), Osd::Uuid(circuit.session_id)),
        (
            "service_session_id".to_string(),
            Osd::Str(circuit.service_session_id.clone()),
        ),
        (
            "start_pos".to_string(),
            Osd::Str(format_vec3(circuit.start_pos)),
        ),
        ("client_ip".to_string(), Osd::Str(circuit.client_ip.clone())),
        // 216: the Viewer property's getter, not the stored text.
        ("viewer".to_string(), Osd::Str(circuit.packed_viewer())),
        ("channel".to_string(), Osd::Str(circuit.channel.clone())),
        ("mac".to_string(), Osd::Str(circuit.mac.clone())),
        ("id0".to_string(), Osd::Str(circuit.id0.clone())),
    ]);
    // 220–221: startfar is -1.0 on this path, so `far` is left out; the
    // circuit carries no startfar field because no login path sets one.
    // 225–228: the appearance, always present after MakeAgent.
    entries.push((
        "appearance_serial".to_string(),
        Osd::Int(i64::from(circuit.appearance.serial)),
    ));
    entries.push((
        "packed_appearance".to_string(),
        pack_appearance(&circuit.appearance, outbound),
    ));
    // 231–255: the old array form and the map form, both when the
    // dictionary holds any URL.
    if !circuit.service_urls.is_empty() {
        entries.push((
            "service_urls".to_string(),
            Osd::Array(
                circuit
                    .service_urls
                    .iter()
                    .flat_map(|(key, value)| [Osd::Str(key.clone()), Osd::Str(value.clone())])
                    .collect(),
            ),
        ));
        entries.push((
            "serviceurls".to_string(),
            Osd::Map(
                circuit
                    .service_urls
                    .iter()
                    .map(|(key, value)| (key.clone(), Osd::Str(value.clone())))
                    .collect(),
            ),
        ));
    }
    entries
}

/// `AvatarAppearance.Pack` (781–869) at one outbound version. The fetch
/// path's appearance has no baked cache, so `bakedcache`/`bc8` (845–853) are
/// left out, and the texture is the synthesized default entry: `te8` at
/// 0.8 and above (832–836), the 29 face UUIDs below it (837–843). The
/// `m_texture == null` early return (789–790) is unreachable on the login's
/// path and has no counterpart here.
fn pack_appearance(appearance: &WireAppearance, outbound: f32) -> Osd {
    let mut entries = vec![
        ("serial".to_string(), Osd::Int(i64::from(appearance.serial))),
        ("height".to_string(), Osd::Real(appearance.height)),
        ("aphz".to_string(), Osd::Real(appearance.aphz)),
    ];
    let send_pv8 = outbound >= 0.8;
    // 795–820: the wearable count, and the 0.8 tail.
    let mut count = if send_pv8 {
        appearance.wearables.len()
    } else if outbound >= 0.6 {
        PV7_WEARABLES
    } else {
        LEGACY_WEARABLES
    };
    if send_pv8 && count > PV7_WEARABLES {
        entries.push((
            "wrbls8".to_string(),
            Osd::Array(
                appearance.wearables[PV7_WEARABLES..count]
                    .iter()
                    .map(|slot| pack_wearable(slot))
                    .collect(),
            ),
        ));
        // 818: the tail left the main array, which now stops at sixteen.
        count = PV7_WEARABLES;
    }
    // 822–823: the count never runs past the slots the record holds.
    let count = count.min(appearance.wearables.len());
    entries.push((
        "wearables".to_string(),
        Osd::Array(
            appearance.wearables[..count]
                .iter()
                .map(|slot| pack_wearable(slot))
                .collect(),
        ),
    ));
    // 830–843: the texture forms.
    if send_pv8 {
        entries.push(("te8".to_string(), Osd::Bytes(WireAppearance::default_te8())));
    } else {
        entries.push((
            "textures".to_string(),
            Osd::Array(
                (0..TEXTURES_PV7)
                    .map(|_| Osd::Uuid(DEFAULT_AVATAR_TEXTURE))
                    .collect(),
            ),
        ));
    }
    entries.push((
        "visualparams".to_string(),
        Osd::Bytes(appearance.visual_params.clone()),
    ));
    // 859–867: the attachments, each `AvatarAttachment.Pack` (58–66): the
    // point, the item and the nil asset the omission rule leaves out.
    entries.push((
        "attachments".to_string(),
        Osd::Array(
            appearance
                .attachments
                .iter()
                .map(|attachment| {
                    Osd::Map(vec![
                        ("point".to_string(), Osd::Int(i64::from(attachment.point))),
                        ("item".to_string(), Osd::Uuid(attachment.item)),
                        ("asset".to_string(), Osd::Uuid(Uuid::nil())),
                    ])
                })
                .collect(),
        ),
    ));
    Osd::Map(entries)
}

/// `AvatarWearable.Pack` (119–132): one map per worn item, in the `Add`
/// order, the item and the asset.
fn pack_wearable(items: &[Wearable]) -> Osd {
    Osd::Array(
        items
            .iter()
            .map(|item| {
                Osd::Map(vec![
                    ("item".to_string(), Osd::Uuid(item.item)),
                    ("asset".to_string(), Osd::Uuid(item.asset)),
                ])
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// the answers
// ---------------------------------------------------------------------------

/// `CanonicalizeResults` (706–743) over one reply body: the top-level
/// `success` — false only for the bare text `false` — and `_Result`, the
/// parsed member map when the body parsed as one and the empty map when it
/// did not (726–733).
struct Canon {
    /// The canonical map's `success` member.
    success: bool,
    /// The canonical map's `_Result`: the body's object, or empty.
    result: Map<String, Value>,
}

/// `CanonicalizeResults` (706–743): the `true` and `false` bodies answer
/// before any parse, everything else parses as LLSD-JSON and the member map
/// becomes `_Result`; a body that does not parse keeps the empty map. The
/// pin reads through a `StreamReader` (658–659), which drops one UTF-8
/// byte-order mark, so the mark goes before the comparisons.
fn canonicalize(body: &[u8]) -> Canon {
    let text = strip_bom(body);
    if text.eq_ignore_ascii_case("true") {
        return Canon {
            success: true,
            result: Map::new(),
        };
    }
    if text.eq_ignore_ascii_case("false") {
        return Canon {
            success: false,
            result: Map::new(),
        };
    }
    let result = serde_json::from_str::<Value>(text.as_ref())
        .ok()
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    Canon {
        success: true,
        result,
    }
}

/// The byte-order mark `StreamReader`'s UTF-8 decoding drops (658): the
/// three bytes go before the comparison and the parse, at the byte level,
/// the way the reader strips them before it decodes.
fn strip_bom(body: &[u8]) -> Cow<'_, str> {
    match body.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        Some(rest) => String::from_utf8_lossy(rest),
        None => String::from_utf8_lossy(body),
    }
}

/// `QueryAccess`'s answer (300–443): the success the connector returns, the
/// reason it carries out, the negotiated versions and wearable count it
/// leaves the context with, and the features and capability the answer
/// carried.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryOutcome {
    /// The connector's `return success` (435).
    pub success: bool,
    /// The `out reason`: the member text when the answer carried it far
    /// enough, and [`QUERY_UNREADABLE_REASON`] when the read threw before
    /// the assignment or the answer could not be read at all.
    pub reason: String,
    /// `ctx.InboundVersion` after the read (364–381).
    pub inbound: f32,
    /// `ctx.OutboundVersion` after the read.
    pub outbound: f32,
    /// `ctx.WearablesCount` after the negotiation (427–433).
    pub wearables_count: i32,
    /// The destination's `features` answer (414–425), each entry a UUID the
    /// parse accepted.
    pub features: Vec<Uuid>,
    /// `ctx.CarriedRiders` after `ReadAnswer` (355, 63–70): an answer
    /// without the capability clears it.
    pub carried_riders: bool,
}

/// `CreateAgent`'s answer (109–175): the success, the reason, and whether
/// the uncompressed retry ran — the pin's "did not accept compressed
/// transfer" warning (156–157) names it.
#[derive(Clone, Debug, PartialEq)]
pub struct CreateOutcome {
    /// The connector's returned success.
    pub success: bool,
    /// The `out reason`.
    pub reason: String,
    /// Whether the compressed answer was the bare `false` and the
    /// uncompressed post ran (139–164).
    pub retried_uncompressed: bool,
}

/// One `LaunchAgentDirectly` attempt (1153–1162): the question's answer
/// when it failed and the create's when it ran, with the reason the method
/// carries out.
#[derive(Clone, Debug, PartialEq)]
pub struct LaunchAttempt {
    /// The attempt's success.
    pub success: bool,
    /// The attempt's reason.
    pub reason: String,
}

/// `LaunchAgentDirectly` (1153–1162): the fresh context, the access
/// question and the create. The context the question negotiates is the one
/// the create packs at — the pin's single `ctx` carries through both calls —
/// so the negotiated outbound version decides the appearance form the
/// circuit sends.
pub async fn launch_agent_directly(
    sender: &dyn LaunchSender,
    region: &LaunchRegion,
    circuit: &mut AgentCircuit,
    flags: u32,
) -> LaunchAttempt {
    // 1155: a fresh EntityTransferContext per attempt.
    let mut context = LaunchContext::fresh();
    // 1157–1158: the access question — the agent id, a null home URI, true,
    // the circuit's start position, an empty feature list. The question
    // fills the list; the method discards it, as 1157–1158's caller does.
    let query = LaunchQuery {
        agent_id: circuit.agent_id,
        agent_home_uri: None,
        via_teleport: true,
        position: circuit.start_pos,
        features: &[],
    };
    let outcome = query_access(sender, region, &query, &mut context).await;
    if !outcome.success {
        // 1159: the question's answer is the attempt's.
        return LaunchAttempt {
            success: false,
            reason: outcome.reason,
        };
    }
    // 1161: the create, at the negotiated context, with a null source.
    let created = create_agent(sender, region, circuit, flags, &context).await;
    LaunchAttempt {
        success: created.success,
        reason: created.reason,
    }
}

/// `QueryAccess` (300–443): one `QUERYACCESS` send to the region's
/// `ServerURI + "agent/" + agentID + "/" + regionID + "/"` (312), the reply
/// canonicalized and read member by member in the pin's order. The context
/// the question negotiates is written back into `context` — the pin mutates
/// its `ctx` through the call — and the answer's features and capability
/// come back for the caller that wants them.
///
/// The reads that can throw leave the reason where the pin's `catch` (437–
/// 442) leaves it: the 304 initializer until 361 assigns the member text,
/// and the member text from then on. A JSON `null` member reads as missing
/// throughout, which is what the pin's `!= null` guards (364, 369) and its
/// null-reference throws (360–361, 367, 377–378) answer on the same shapes.
pub async fn query_access(
    sender: &dyn LaunchSender,
    region: &LaunchRegion,
    query: &LaunchQuery<'_>,
    context: &mut LaunchContext,
) -> QueryOutcome {
    // 304: the initializer every throw leaves standing.
    let mut outcome = QueryOutcome {
        success: false,
        reason: QUERY_UNREADABLE_REASON.to_string(),
        inbound: context.inbound,
        outbound: context.outbound,
        wearables_count: context.wearables_count,
        features: Vec::new(),
        carried_riders: false,
    };
    // 307: the capability is the question's to clear. The pin's 347–349
    // second ReadAnswer over the top-level map is unreachable: the
    // canonical map always carries `_Result` (714).
    context.carried_riders = false;

    // 312: the agent path with the region id. The ServerURI is concatenated
    // onto verbatim — the grid store's `serverURI` carries the trailing
    // slash, the convention the god-kill sender answers — and the pin trims
    // nothing.
    let url = format!(
        "{}agent/{}/{}/",
        region.server_uri, query.agent_id, region.region_id
    );
    // 326: the context packs into the request here, before any of the
    // answer's writes back into it.
    let body = pack_query(query, context);
    // 340: ServiceOSDRequest(uri, request, "QUERYACCESS", 30000, false,
    // false, true) — uncompressed, keep-alive.
    let reply = match sender
        .send(LaunchMethod::QueryAccess, &url, &body, false, true)
        .await
    {
        Ok(reply) => reply,
        // 666–695: the error map has no `success` member; the pin's read of
        // it at 342 throws into the catch, which leaves the initializer.
        Err(_) => return outcome,
    };
    let canon = canonicalize(&reply.body);
    // 342: the top-level success. The canonical map always carries it, and
    // a false top means the bare `false` body, whose empty `_Result` throws
    // at 360 below — so the top answers nothing on its own here.
    let result = &canon.result;

    // 350–355: `_Result` is always present after the canonicalization, so
    // the member map is the answer and `has_Result` (347) is always true.
    // ReadAnswer over it reads the capability before the success and reason
    // reads can throw.
    let carried = result
        .get("carried_riders")
        .filter(|value| !value.is_null())
        .is_some_and(osd_bool);
    outcome.carried_riders = carried;
    context.carried_riders = carried;

    // 360–361: the success and the reason, in the pin's order — either read
    // throwing on a missing or null member leaves the initializer standing.
    let Some(raw_success) = result.get("success").filter(|value| !value.is_null()) else {
        return outcome;
    };
    let Some(raw_reason) = result.get("reason").filter(|value| !value.is_null()) else {
        return outcome;
    };
    outcome.success = osd_bool(raw_success);
    outcome.reason = osd_string(raw_reason);

    // 364–368: the negotiated versions. The inbound member's presence opens
    // the branch and the outbound member is read through the indexer, so a
    // missing or null outbound throws into the catch with the reason already
    // assigned — the failure below answers the region's reason, not the
    // initializer's.
    if result
        .get("negotiated_inbound_version")
        .is_some_and(|value| !value.is_null())
    {
        match result
            .get("negotiated_outbound_version")
            .filter(|value| !value.is_null())
        {
            Some(outbound) => {
                let Some(inbound) = result.get("negotiated_inbound_version") else {
                    return outcome;
                };
                outcome.inbound = json_f32(inbound);
                outcome.outbound = json_f32(outbound);
            }
            None => return outcome,
        }
    } else if let Some(version) = result
        .get("version")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
    {
        // 369–381: the legacy "SIMULATION/x.y" text sets both versions.
        // Split takes every occurrence and the second part parses; a
        // version with fewer than two parts leaves both standing, and a
        // part that does not parse throws with the reason already assigned.
        let parts: Vec<&str> = version.split('/').collect();
        if parts.len() > 1 {
            match parts[1].parse::<f32>() {
                Ok(parsed) => {
                    outcome.inbound = parsed;
                    outcome.outbound = parsed;
                }
                Err(_) => return outcome,
            }
        }
    }

    // 383–385: the pin's debug readout.
    tracing::debug!(
        "[REMOTE SIMULATION CONNECTOR]: QueryAccess to {} returned {}, reason {}, version {}/{}",
        url,
        outcome.success,
        outcome.reason,
        outcome.inbound,
        outcome.outbound
    );

    // 388–412: the failure test on the success and the negotiated versions.
    // The pin's `has_Result` branch inside (392–409) is unreachable — the
    // canonical map always carries `_Result` — so the old-style region's
    // `MethodNotAllowed` message and the "Communications failure" text have
    // no counterpart, and the failure answers the reason as it stands.
    if !outcome.success || outcome.inbound == 0.0 || outcome.outbound == 0.0 {
        return outcome;
    }

    // 414–425: the features the destination answered, each entry a UUID the
    // parse accepted. The answer is bounded by the reply cap, so the list
    // is too.
    outcome.features = features_of(result.get("features"));
    // 427–433: the wearable count the outbound version negotiates.
    outcome.wearables_count = if outcome.outbound < 0.5 {
        LEGACY_WEARABLES as i32
    } else if outcome.outbound < 0.6 {
        (LEGACY_WEARABLES + 1) as i32
    } else {
        -1
    };
    context.inbound = outcome.inbound;
    context.outbound = outcome.outbound;
    context.wearables_count = outcome.wearables_count;
    // 435: the success the test above let through.
    outcome.success = true;
    outcome
}

/// `CreateAgent` (109–175): the compressed post first, the bare `false`
/// answer the only thing that earns the uncompressed retry, and the member
/// map's `reason`, `success` and rotated `service_session_id` the answer.
/// The circuit's `ServiceSessionID` is written the way
/// `ApplyCreateAgentResponse` (96–107) writes it: on success only, and only
/// with a non-empty token.
///
/// The pin's null-destination guard (113–118) and its `PackData` source
/// members (79–87) have no counterpart: the login's only call site (1161)
/// passes a destination it already holds and a null source, and Ferroan's
/// types make the destination non-null.
pub async fn create_agent(
    sender: &dyn LaunchSender,
    destination: &LaunchRegion,
    circuit: &mut AgentCircuit,
    flags: u32,
    context: &LaunchContext,
) -> CreateOutcome {
    // 120: the pin's debug readout.
    tracing::debug!(
        "[REMOTE SIMULATION CONNECTOR]: Creating agent at {}",
        destination.server_uri
    );
    // 122: the agent path, the ServerURI concatenated onto verbatim.
    let url = format!("{}agent/{}/", destination.server_uri, circuit.agent_id);
    // 126–130: the packed circuit at the negotiated context, then the
    // context, then the destination block with the null source.
    let body = pack_create(destination, circuit, flags, context);

    // 132: the compressed post. Every failure of it — transport, timeout,
    // status, bound — is the error map the pin's `result["success"]` read
    // throws on, and the catch at 168–172 answers the fixed reason with no
    // retry: the retry belongs to the bare `false` answer alone (139).
    let first = match sender
        .send(LaunchMethod::Post, &url, &body, true, false)
        .await
    {
        Ok(reply) => reply,
        Err(_) => return caught_create(),
    };

    // 133–141: the top success is false only for the bare `false` body, and
    // that is the only answer that falls through to the retry; every
    // canonical map answers from its members.
    let canon = canonicalize(&first.body);
    if canon.success {
        // 134: the top success is true and `_Result` is always a map, so
        // the member read runs: the reason first, then the success, either
        // missing or null throwing into the catch.
        return match read_create_member(&canon.result, circuit) {
            MemberRead::Answered(outcome) => outcome,
            MemberRead::Caught => caught_create(),
        };
    }

    // 143–164: the old version, uncompressed.
    let second = match sender
        .send(LaunchMethod::Post, &url, &body, false, false)
        .await
    {
        Ok(reply) => reply,
        Err(_) => {
            return CreateOutcome {
                retried_uncompressed: true,
                ..caught_create()
            };
        }
    };
    let canon = canonicalize(&second.body);
    if !canon.success {
        // 146: the top success is false again — the bare `false` body — so
        // the member read is skipped and 165–167 answers: the canonical map
        // carries no `Message` member, and the ternary's else stands.
        // 162–164: the pin's warning.
        tracing::warn!(
            "[REMOTE SIMULATION CONNECTOR]: Failed to create agent {} {} at remote simulator {}",
            circuit.first_name,
            circuit.last_name,
            destination.region_name
        );
        return CreateOutcome {
            success: false,
            reason: CREATE_FALSE_REASON.to_string(),
            retried_uncompressed: true,
        };
    }
    // 147–159: the top success, so the member read runs and the retry's
    // answer is the attempt's.
    match read_create_member(&canon.result, circuit) {
        MemberRead::Answered(outcome) => {
            // 156–157: the pin's warning for a simulator that did not
            // accept the compressed transfer.
            tracing::warn!(
                "[REMOTE SIMULATION CONNECTOR]: Remote simulator {} did not accept compressed transfer, suggest updating that simulator.",
                destination.region_name
            );
            CreateOutcome {
                retried_uncompressed: true,
                ..outcome
            }
        }
        MemberRead::Caught => CreateOutcome {
            retried_uncompressed: true,
            ..caught_create()
        },
    }
}

/// The member read either post runs (136–140, 151–158): `Answered` carries
/// the attempt, `Caught` the throw the pin's `catch` answers with its fixed
/// reason.
enum MemberRead {
    Answered(CreateOutcome),
    Caught,
}

fn read_create_member(result: &Map<String, Value>, circuit: &mut AgentCircuit) -> MemberRead {
    // 137, 152: the reason is read first; a missing or null member throws
    // with the reason unassigned, and the catch answers the fixed text.
    let Some(raw_reason) = result.get("reason").filter(|value| !value.is_null()) else {
        return MemberRead::Caught;
    };
    // 138, 153: then the success.
    let Some(raw_success) = result.get("success").filter(|value| !value.is_null()) else {
        return MemberRead::Caught;
    };
    let success = osd_bool(raw_success);
    let outcome = CreateOutcome {
        success,
        reason: osd_string(raw_reason),
        retried_uncompressed: false,
    };
    // 139, 154: ApplyCreateAgentResponse (96–107) — on success only, and
    // only with a non-empty token. A null token member throws at 103's
    // AsString into the same catch.
    if success {
        match result.get("service_session_id") {
            None => {}
            Some(Value::Null) => return MemberRead::Caught,
            Some(token) => {
                let token = osd_string(token);
                if !token.is_empty() {
                    circuit.service_session_id = token;
                }
            }
        }
    }
    MemberRead::Answered(outcome)
}

fn caught_create() -> CreateOutcome {
    // 168–172: the pin logs the exception and answers its message; Ferroan
    // answers the fixed transport text [D74] keeps in viewer-facing
    // refusals, recorded in `docs/found/Q36d.md`.
    tracing::warn!("[REMOTE SIMULATION CONNECTOR]: CreateAgent answer could not be read");
    CreateOutcome {
        success: false,
        reason: CREATE_CAUGHT_REASON.to_string(),
        retried_uncompressed: false,
    }
}

/// `features` from the answer's array (416–425): each entry a UUID the parse
/// accepted. The list is bounded by the reply cap the body went through.
fn features_of(value: Option<&Value>) -> Vec<Uuid> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item.as_str().and_then(|text| Uuid::parse_str(text).ok()))
        .collect()
}

/// `OSD.AsBoolean` over one answer member: the JSON boolean, and the
/// permissive forms the region's own parser answers alike on — a non-zero
/// number and a text that is not empty, `0` or `false`.
fn osd_bool(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => {
            !text.is_empty() && text != "0" && !text.eq_ignore_ascii_case("false")
        }
        _ => false,
    }
}

/// `OSD.AsString` over one answer member: the text, and the empty string
/// for every other form. The pin's conversion reads a number member's text
/// too; the wire's answers carry strings, and `docs/found/Q36d.md` records
/// the shape the two differ on.
fn osd_string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn json_f32(value: &Value) -> f32 {
    value.as_f64().map_or(0.0, |number| number as f32)
}

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::*;

    fn circuit_with(wearables: usize) -> AgentCircuit {
        AgentCircuit {
            agent_id: Uuid::from_bytes([1; 16]),
            appearance: WireAppearance {
                serial: 7,
                height: 1.9,
                aphz: 0.0,
                wearables: (0..wearables)
                    .map(|slot| {
                        vec![AppearanceItem {
                            item: Uuid::from_bytes(
                                [u8::try_from(slot).unwrap_or_default() + 2; 16],
                            ),
                            asset: Uuid::from_bytes(
                                [u8::try_from(slot).unwrap_or_default() + 3; 16],
                            ),
                        }]
                    })
                    .collect(),
                visual_params: vec![33, 61],
                attachments: Vec::new(),
            },
            caps_path: "caps".to_string(),
            child: false,
            children_seeds: Vec::new(),
            circuit_code: 1234,
            first_name: "Test".to_string(),
            last_name: "Avatar".to_string(),
            secure_session_id: Uuid::from_bytes([4; 16]),
            session_id: Uuid::from_bytes([5; 16]),
            start_pos: Vector3 {
                x: 128.0,
                y: 256.0,
                z: 30.0,
            },
            client_ip: "127.0.0.1".to_string(),
            viewer: "7.2.0".to_string(),
            channel: "login".to_string(),
            mac: String::new(),
            id0: String::new(),
            service_session_id: String::new(),
            service_urls: Vec::new(),
        }
    }

    fn packed_map(appearance: &WireAppearance, outbound: f32) -> Vec<(String, Osd)> {
        let Osd::Map(entries) = pack_appearance(appearance, outbound) else {
            panic!("the pack answers a map");
        };
        entries
    }

    fn array_len(entries: &[(String, Osd)], key: &str) -> usize {
        let Some((_, Osd::Array(items))) = entries.iter().find(|(name, _)| name == key) else {
            panic!("the {key} member is missing or is not an array");
        };
        items.len()
    }

    #[test]
    fn the_default_texture_is_the_pins_literal() {
        // AppearanceManager.DEFAULT_AVATAR_TEXTURE, the same sixteen bytes
        // the client and scene crates carry beside their ports.
        assert_eq!(
            DEFAULT_AVATAR_TEXTURE.to_string(),
            "c228d1cf-4b5d-4ba8-84f4-899a0796aa97"
        );
    }

    #[test]
    fn the_random_circuit_code_stays_under_the_pins_half_range() {
        // (uint)Random.Shared.Next() answers [0, 2^31): the high bit stays
        // clear across draws.
        for _ in 0..64 {
            assert!(random_circuit_code() < 0x8000_0000);
        }
    }

    #[test]
    fn the_viewer_getter_prefixes_the_channel_without_a_space() {
        // AgentCircuitData.Viewer (138–149): the old-style text with a
        // space goes as stored; the new-style bare version takes the
        // channel prefix.
        let mut circuit = circuit_with(15);
        assert_eq!(circuit.packed_viewer(), "login 7.2.0");
        circuit.viewer = "Firestorm 7.2.0".to_string();
        assert_eq!(circuit.packed_viewer(), "Firestorm 7.2.0");
    }

    #[test]
    fn the_wrbls8_tail_takes_every_slot_past_sixteen() {
        // AvatarAppearance.Pack (811–823): at 0.8 and above with more than
        // sixteen slots, the tail past sixteen packs as `wrbls8`, the main
        // array stops at sixteen, and the count never runs past the slots.
        let mut stored = AvatarAppearance::default();
        while stored.wearables.len() < 17 {
            stored
                .wearables
                .push(crate::avatar::WearableLayers::default());
        }
        let appearance = WireAppearance::from_stored(&stored);
        let entries = packed_map(&appearance, 0.8);
        assert_eq!(array_len(&entries, "wrbls8"), 1);
        assert_eq!(array_len(&entries, "wearables"), 16);
        // The key order the pack writes: serial, height, aphz, wrbls8,
        // wearables, te8, visualparams, attachments.
        let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "serial",
                "height",
                "aphz",
                "wrbls8",
                "wearables",
                "te8",
                "visualparams",
                "attachments"
            ]
        );
        // Below 0.8 the tail has no counterpart and the count caps at
        // sixteen (806–809, 822–823).
        let entries = packed_map(&appearance, 0.7);
        assert!(!entries.iter().any(|(key, _)| key == "wrbls8"));
        assert_eq!(array_len(&entries, "wearables"), 16);
        let entries = packed_map(&appearance, 0.5);
        assert_eq!(array_len(&entries, "wearables"), 15);
    }

    #[test]
    fn the_canonicalizer_guesses_the_three_shapes() {
        // CanonicalizeResults (706–743): the bare texts answer before any
        // parse, a byte-order mark goes with the reader that dropped it, and
        // everything else keeps the empty member map when it does not parse
        // as an object.
        assert!(canonicalize(b"true").success);
        assert!(canonicalize(b"TRUE").success);
        assert!(!canonicalize(b"false").success);
        assert!(canonicalize(b"\xef\xbb\xbffalse").result.is_empty());
        let canon = canonicalize(b"{\"success\":false,\"reason\":\"no\"}");
        assert!(canon.success);
        assert_eq!(
            canon.result.get("reason").and_then(Value::as_str),
            Some("no")
        );
        assert!(canonicalize(b"not json at all").success);
        assert!(canonicalize(b"not json at all").result.is_empty());
    }

    #[test]
    fn the_set_service_urls_merge_keeps_the_pins_order() {
        // SetServiceURLs (1096–1151): the stored keys with a slash on the
        // circuit's copy only, the SRV_ overrides in place or appended, the
        // gatekeeper account-side, and the write-back's test.
        let stored = vec![
            ("GridURI".to_string(), "http://grid.example".to_string()),
            (
                "MapTileURI".to_string(),
                "http://tiles.example/".to_string(),
            ),
        ];
        let keys = vec![
            ("Other".to_string(), "x".to_string()),
            ("SRV_GridURI".to_string(), "http://new.example".to_string()),
            ("SRV_FriendURI".to_string(), String::new()),
        ];
        let merged = set_service_urls(Some(&stored), &keys, "http://gate.example");
        assert_eq!(
            merged.circuit,
            vec![
                ("GridURI".to_string(), "http://new.example/".to_string()),
                (
                    "MapTileURI".to_string(),
                    "http://tiles.example/".to_string()
                ),
                ("FriendURI".to_string(), "/".to_string()),
            ]
        );
        assert_eq!(
            merged.account,
            vec![
                ("GridURI".to_string(), "http://new.example/".to_string()),
                (
                    "MapTileURI".to_string(),
                    "http://tiles.example/".to_string()
                ),
                ("FriendURI".to_string(), "/".to_string()),
                (
                    "GatekeeperURI".to_string(),
                    "http://gate.example".to_string()
                ),
            ]
        );
        assert!(merged.write_back);
        // The null answer (1099–1100) returns before the SRV_ branch.
        let none = set_service_urls(None, &keys, "http://gate.example");
        assert!(none.circuit.is_empty());
        assert!(none.account.is_empty());
        assert!(!none.write_back);
    }
}
