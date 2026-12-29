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
//   Addons/OpenSim.Addons.Groups/Service/HGGroupsService.cs
//   Addons/OpenSim.Addons.Groups/Hypergrid/HGGroupsServiceRobustConnector.cs
//   Addons/OpenSim.Addons.Groups/Hypergrid/GroupsServiceHGConnector.cs
//   Addons/OpenSim.Addons.Groups/GroupsExtendedData.cs 40-45, 56 and 71
//   Source/OpenSim.Framework/Util.cs 3928-4009 and 4484-4505
//   Source/OpenSim.Server.Handlers/Base/ControlPlaneAccess.cs 98-117
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The hypergrid groups service, its Robust connector and the client another
//! grid uses to reach them (P1.14f1, Q37f1).
//!
//! One set of rules, as the row says: [`GroupsService`] is the port of
//! `GroupsService` and nothing here replaces it. `HGGroupsService` *derives*
//! from it at the pin (`HGGroupsService.cs` 40), and this file adds to it the
//! same way — eight operations over the same store, each one a token check, a
//! call into the base service and, on two of them, a hypergrid conversion. The
//! base service's own reads and writes are reached through [`GroupsService`]
//! and never re-implemented, so a rule the base owns (`SendNotices`, the
//! ejection powers, the ban list) is answered once and here.
//!
//! `ffbe10d008` is the commit the row names for the origin checks, and it is
//! already on main: Q33f ported its `[Groups] SecretKey` gate
//! (`change_notice.rs`, `http.rs`). What it added to *this* class is the two
//! checks below, and both are cases of the oracle:
//!
//! * `SameLocation` (66-67), read by `CreateGroupProxy` at 88-95 — a group id
//!   that is already a proxy of a **different** grid is refused with "This
//!   group is already known at another location". Two spellings of one
//!   location are one location: the trailing slashes are stripped and the
//!   comparison ignores case, so `http://a.example/` and `HTTP://A.EXAMPLE`
//!   name the same grid.
//! * `NoticeIsFromOrigin` (62-63), read by `AddNotice` at 268-285 — a notice is
//!   stored only once the grid named in the proxy's `Location` answers
//!   `VERIFYNOTICE` for that notice id and that group id. The call sits inside
//!   the pin's `try`/`catch`, so a grid that cannot be reached, or that
//!   answers anything but true, is a refusal and not an error.
//!
//! # What another grid may do without a token
//!
//! The row asks what that is, and the answer is read off the code rather than
//! assumed. Five of the eight methods require a matching stored access token:
//! `GETGROUP`, `GETGROUPMEMBERS`, `GETGROUPROLES`, `GETROLEMEMBERS` and
//! `REMOVEAGENTFROMGROUP` (`VerifyToken` 368-383, and the inline test at
//! 152-169 for the removal). Three do not:
//!
//! * `POSTGROUP` and `ADDNOTICE` carry no token check at all. Each is gated
//!   instead by `ControlPlaneAccess.Authorize` (connector 138-141 and
//!   146-149), which refuses a request carrying the `X-SecondLife-Shard` script
//!   marker and then refuses any caller whose address is not in
//!   `[Security] ControlPlaneTrustedHosts` — loopback always trusted
//!   (`ControlPlaneAccess.cs` 133-143). A trusted control-plane host can
//!   therefore create a proxy for any group id on this grid.
//! * `VERIFYNOTICE` (connector 150-151) needs no token and no host gate: any
//!   caller that can reach the port learns whether a notice id belongs to a
//!   group. That is the question the origin check itself depends on, so the
//!   pin leaves it open and this port leaves it open.
//!
//! `docs/found/Q37f1.md` records this list and the one gap it leaves: the
//! shipped `GridServer.HG.ini.example` names the connector on
//! `${Const|PublicPort}`, and this build serves a connector on its own port
//! only when `[ServiceList]` does (`connector::selected`), so the two-grid
//! scenario P1.14f2 needs a trusted-host policy this row does not invent.
//!
//! # Bounds
//!
//! Everything that arrives from another grid is bounded before it is used.
//! `groups.hg-request-bytes` caps the `POST /hg-groups` body, as
//! `groups.request-bytes` caps `POST /groups`; the rows each read answers are
//! capped by `groups.reply-rows` through [`GroupsService`]'s reads; and the
//! reply this crate reads *back* from another grid is capped at 1 MiB under
//! `http.response-bytes`, the same allowance the region's groups client takes.
//! The stored fields need no bound of their own: every one of them comes out of
//! the request body, which the body bound already caps, the argument
//! `docs/limits/groups.request-bytes.md` makes for `POST /groups`.

use std::collections::BTreeMap;
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::connect_info::ConnectInfo;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use ferroan_http::control_plane::ControlPlaneAccess;
use ferroan_http::{
    Field, FieldMap, FormOptions, build_xml_response, parse_query_string, post_form_with_client,
};
use uuid::Uuid;

use super::http;
use super::model::{self, GroupData, InvitationData, MembershipData};
use super::service::{GroupRecord, GroupsService, MemberRecord, RoleMemberRecord, RoleRecord};
use super::wire;
use crate::account::{Account, AccountService};
use crate::offlineim::{OfflineImService, StoredMessage};

/// `groups.hg-request-bytes`: the whole `POST /hg-groups` body. The pin reads
/// it with a `StreamReader` and no cap (connector 116-118), as it reads
/// `POST /groups`; the same 1 MiB is the allowance the grids that call this one
/// give a reply (`http.response-bytes`).
pub const REQUEST_BYTES: usize = 1024 * 1024;

/// The reply allowance this crate's client gives another grid's answer, the
/// region's groups client's (`ferroan-region/src/groups.rs` 335). Reported
/// under `http.response-bytes`, which is the bound that enforces it.
pub const REPLY_BYTES: usize = 1024 * 1024;

/// The client's deadline, `SynchronousRestFormsRequester.MakeRequest`'s own and
/// the region's groups client's.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// The path the connector is registered on (connector 106-107).
pub const PATH: &str = "/hg-groups";

/// `ScriptRequestEndPoint.MarkerHeader` (`ScriptRequestEndPoint.cs` 40): the
/// header whose presence alone `ControlPlaneAccess.Authorize` refuses, before
/// it looks at the address at all (98-105).
const MARKER_HEADER: &str = "X-SecondLife-Shard";

/// `OpenMetaverse.InstantMessageDialog.GroupInvitation`: 3, measured on the
/// pin's own `OpenMetaverse.dll`.
const DIALOG_GROUP_INVITATION: u8 = 3;

/// `msg.binaryBucket = new byte[20]` (331): twenty zero bytes.
const BINARY_BUCKET: [u8; 20] = [0u8; 20];

/// The content type of every reply this file sends, for the reason `http.rs`'s
/// `CONTENT_TYPE` gives: `HGGroupsServicePostHandler` does not override
/// `ContentType`, so `BaseHttpServer.cs` 729's stands.
const CONTENT_TYPE: &str = "application/xml";

/// An exception the connector's `catch` (162-165) turns into the failure
/// document. A store refusal is [`super::service::GroupsError`], which the base
/// service reports as `false`; this is the pin's *throw*, and the two answers
/// are different documents.
#[derive(Debug, thiserror::Error)]
pub enum HgError {
    #[error(transparent)]
    Groups(#[from] super::service::GroupsError),
    /// `m_Database.RetrieveGroup`, `StoreGroup` and `StoreMember` throw on a
    /// store refusal (HGGroupsService.cs 88, 115, 145), and the base service's
    /// own callers answer that as `false` while this class lets it reach the
    /// handler's catch (162-165). The two answers are different documents, so
    /// the store's error is its own variant and not a [`GroupsError`].
    #[error(transparent)]
    Store(#[from] super::store::StoreError),
    /// `new UUID(text)`, `byte.Parse` and `bool.Parse` all throw on text
    /// they cannot read (connector 183, 211, 240, 265, 301, 335, 373, 379,
    /// 383, 387, 388, 409 and 410), and the catch answers the failure
    /// document. There is no `int.Parse` in the connector.
    #[error("the request carried a value that does not parse")]
    Parse,
    /// A store or a service this connector did not open refused.
    #[error("{0}")]
    Service(String),
}

/// Whether the origin grid confirms a notice it is asked about
/// (`HGGroupsService.NoticeIsFromOrigin`, 62-63). A `dyn` seam because the
/// default implementation is the HTTP client below and the test's is a
/// recording stub, and the pin assigns the property the same way.
pub trait NoticeOrigin: Send + Sync {
    /// `location` is the proxy's stored `Location`, the grid the notice must
    /// come from. An error is the pin's `catch`: it logs, and treats the
    /// notice as unconfirmed.
    ///
    /// One lifetime for both borrows, because the default implementation builds
    /// its connector from `location` inside the future and the future therefore
    /// outlives `&self` only as long as it outlives both.
    fn verify_notice<'a>(
        &'a self,
        location: &'a str,
        notice_id: Uuid,
        group_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<bool, HgError>> + Send + 'a>>;
}

/// The pin's default (62-63): ask the origin grid's own `VERIFYNOTICE`. The
/// connector is built per call from the stored location, so this carries no
/// state of its own.
#[derive(Debug, Clone, Copy)]
pub struct HttpNoticeOrigin;

impl NoticeOrigin for HttpNoticeOrigin {
    fn verify_notice<'a>(
        &'a self,
        location: &'a str,
        notice_id: Uuid,
        group_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<bool, HgError>> + Send + 'a>> {
        Box::pin(async move {
            // A call that threw answers `false`, which is the pin's `null`: the
            // notice is then not known to be from this grid and the refusal
            // stands (`HGGroupsService.cs` 268-284).
            GroupsServiceHGConnector::new(location)
                .verify_notice(notice_id, group_id)
                .await
        })
    }
}

// ---------------------------------------------------------------- the strings

/// `SameLocation` (66-67): both texts with their trailing slashes stripped,
/// compared ignoring case. `TrimEnd('/')` removes *every* trailing slash, and
/// `(a ?? "")` makes a null an empty text, so a `Location` the store answers as
/// absent is the empty text and matches only another empty text.
///
/// The comparer is `StringComparison.OrdinalIgnoreCase`: over twenty location
/// pairs it is wider than [`str::eq_ignore_ascii_case`] on eight, and wider
/// only where it accepts, so this port refuses where the pin would not.
fn same_location(a: &str, b: &str) -> bool {
    a.trim_end_matches('/')
        .eq_ignore_ascii_case(b.trim_end_matches('/'))
}

/// `new Uri(text)` and its `Authority` (`HGGroupsService.cs` 76-83 and 108),
/// measured on the pin's own runtime over the spellings the oracle records:
/// the text is trimmed, the scheme is matched ignoring case, the authority is
/// what follows `://` up to the first `/`, `?` or `#` with the user
/// information dropped, an IPv6 literal kept in brackets, and a port the scheme
/// already has dropped (`http://a:80/` and `https://a:443/` answer `a`,
/// `http://a:8002/` answers `a:8002`, `http://a:0/` answers `a:0`).
///
/// `None` is the pin's `UriFormatException`, which `CreateGroupProxy` catches
/// and turns into "Bad location for group proxy". A text with a scheme but no
/// `://` is *not* an exception at the pin: it is an opaque URI whose
/// `Authority` is the empty string (`new Uri("origin.example:8002/")` answers
/// `''`), and that is kept, because the group name it produces — `"<name> @ "`
/// — is what the pin stores and what the replay compares.
fn uri_authority(text: &str) -> Option<String> {
    let text = text.trim();
    let Some(split) = text.find("://") else {
        // `scheme:opaque` — an absolute URI with no authority.
        let head = text.split(['/', '?', '#']).next().unwrap_or_default();
        return match head.split_once(':') {
            Some((scheme, _)) if is_scheme(scheme) => Some(String::new()),
            _ => None,
        };
    };
    let scheme = &text[..split];
    if !is_scheme(scheme) {
        return None;
    }
    let authority = text[split + 3..]
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    // The last `@` before the path starts the user information, which
    // `Authority` drops.
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let (host, port) = split_port(authority)?;
    if host.is_empty() {
        return None;
    }
    let host = host.to_lowercase();
    match port {
        None => Some(host),
        Some(port) if default_port(scheme) == Some(port) => Some(host),
        Some(port) => Some(format!("{host}:{port}")),
    }
}

/// The host and the port of an authority, `None` for a port that is not a
/// number. A bracketed IPv6 literal keeps its colons, so only a colon after the
/// closing bracket separates the port.
fn split_port(authority: &str) -> Option<(&str, Option<u16>)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let close = rest.find(']')?;
        let head = 1 + close + 1; // the `]` and the `[`
        let tail = &authority[head..];
        return match tail.strip_prefix(':') {
            Some(port) => Some((&authority[..head], Some(port.parse().ok()?))),
            None => Some((&authority[..head], None)),
        };
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => Some((host, Some(port.parse().ok()?))),
        None => Some((authority, None)),
    }
}

/// RFC 3986's scheme production, which is what `System.Uri` accepts before the
/// `:`: a letter, then letters, digits, `+`, `-` or `.`.
fn is_scheme(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

/// The port a scheme is registered with, the only ones `System.Uri` drops from
/// an authority. Anything else keeps the port it was given.
fn default_port(scheme: &str) -> Option<u16> {
    match scheme.to_lowercase().as_str() {
        "http" => Some(80),
        "https" => Some(443),
        "ftp" => Some(21),
        "ssh" => Some(22),
        "telnet" => Some(23),
        "smtp" => Some(25),
        _ => None,
    }
}

/// `Util.ParseUniversalUserIdentifier(value, out uuid, out url, out first, out
/// last, out secret)` (`Util.cs` 3928-4009), with the five `out` values this
/// file reads. The lengths the C# tests are **UTF-16 code units**, so the text
/// is decoded to units before it is measured and sliced; a name outside the BMP
/// is one unit pair to `Length` and one character to `chars()`.
///
/// `uuid` is the one of the five this crate did not read until Q762.
/// `ForeignImporter.ConvertGroupMembersData` (`ForeignImporter.cs` 40-57, the
/// parse at 52) calls the same C# for every member row's `AgentID` and keeps
/// only that output, and the region narrows a principal through it in
/// `crates/ferroan-region/src/groups.rs`'s `member_agent_id`. The two callers
/// read different halves, which is why the 3965-3972 branch below went
/// unwitnessed until Q762 needed the id: this file's own caller reads the name
/// and the url and never the uuid, so a wrong uuid there changed nothing it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UniversalUserIdentifier {
    pub uuid: Uuid,
    pub url: String,
    pub first: String,
    pub last: String,
    pub secret: String,
}

impl UniversalUserIdentifier {
    fn empty() -> Self {
        Self {
            uuid: Uuid::nil(),
            url: String::new(),
            first: String::new(),
            last: String::new(),
            secret: String::new(),
        }
    }
}

pub fn parse_universal_user_identifier(value: &str) -> UniversalUserIdentifier {
    let mut out = UniversalUserIdentifier::empty();
    // `secret = string.Empty;` runs before every test below, so a failure
    // leaves it empty and the id-bearing `out` values whatever they were.
    let units: Vec<u16> = value.encode_utf16().collect();

    // 3932-3938: a bare id, dashed or not, is the whole text. The pin's other
    // half of this branch, `value == null`, has no Rust spelling: a `&str` is
    // never null, so the branch tests the length alone and what the pin answers
    // a null identifier is not measured here.
    if units.len() == 36 {
        out.uuid = model::omv_uuid_parsed(value).unwrap_or(Uuid::nil());
        return out;
    }
    // 3940-3947: too short to be an id and a separator, so nothing is read;
    // the pin's `uuid = UUID.Zero` at 3945 is the nil this answers.
    if units.len() < 38 {
        return out;
    }
    let head = String::from_utf16_lossy(&units[..36]);
    // 3949-3955: `UUID.TryParse` of the head; on failure nothing is read.
    // The pin leaves `out uuid` to whatever `UUID.TryParse` put there, which
    // is the DLL's answer and not the pin's — the `Zero` assignment at 3945
    // belongs to the shorter branch above — so this port answers the nil of
    // `UniversalUserIdentifier::empty`.
    let Some(uuid) = model::omv_uuid_parsed(&head) else {
        return out;
    };
    out.uuid = uuid;

    // 3957-3972: at most three `;` from index 36 (3957-3963), and at least
    // two are needed (3965-3972).
    let mut separators = [0usize; 3];
    let mut count = 0usize;
    for (index, unit) in units.iter().enumerate().skip(36) {
        if count == separators.len() {
            break;
        }
        if *unit == u16::from(b';') {
            separators[count] = index;
            count += 1;
        }
    }
    if count < 2 {
        // 3965-3972 clears the three texts **and** writes `uuid = UUID.Zero`,
        // so a text with a readable head and fewer than two separators answers
        // the nil and not the head. Q762 found this while porting the (366)'s
        // narrowing, which reads `uuid` and so could not inherit the head;
        // `ConvertGroupMembersData` (40-57, the parse at 52) takes the nil and
        // keeps the row, so a member stored under such a text appears with a
        // zero id rather than with the id its head carries. This file's own
        // caller reads no uuid.
        out.uuid = Uuid::nil();
        return out;
    }

    // 3974-3984: the url is between the first two separators, trimmed and
    // lower-cased (3974-3976). A text that ends at the second separator
    // leaves the name empty while the uuid and the url keep their values
    // (3978-3984).
    out.url = String::from_utf16_lossy(&units[separators[0] + 1..separators[1]])
        .trim()
        .to_lowercase();
    let mut index = separators[1] + 1;
    if index >= units.len() {
        return out;
    }

    // 3985-3995: with three separators the name stops at the third and the
    // secret is what follows it.
    let name = if count == 2 {
        String::from_utf16_lossy(&units[index..])
    } else {
        let name = String::from_utf16_lossy(&units[index..separators[2]]);
        index = separators[2] + 1;
        if index < units.len() {
            out.secret = String::from_utf16_lossy(&units[index..]);
        }
        name
    };

    // 3997-4008: `Split(' ', RemoveEmptyEntries)`, so runs of spaces and a
    // leading or trailing one answer nothing, and the first two parts are the
    // name.
    let parts: Vec<&str> = name.split(' ').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() {
        return out;
    }
    out.first = parts[0].to_string();
    out.last = parts
        .get(1)
        .map_or_else(String::new, |last| (*last).to_string());
    out
}

/// `Util.UniversalIdentifier(id, firstName, lastName, homeURI)` (`Util.cs`
/// 4484-4500): the home URI with its trailing slash, then the name. A last
/// name carrying an `@` is the split case — `CalcUniversalIdentifier` gets the
/// first name's two dot-separated halves joined with a space — which is how a
/// hypergrid visitor's `first.last@grid.example` survives a round trip through
/// a grid whose account store holds the two halves apart.
fn universal_identifier(id: Uuid, first: &str, last: &str, home_uri: &str) -> String {
    let mut agents = home_uri.to_string();
    if !agents.ends_with('/') {
        agents.push('/');
    }
    if last.contains('@') {
        // `SplitDotArray` with no empty-entry removal, so `a..b` is three
        // parts and takes the other branch.
        let parts: Vec<&str> = first.split('.').collect();
        if parts.len() == 2 {
            return calc_universal_identifier(
                id,
                &agents,
                &format!("{} {}", parts[0].trim(), parts[1].trim()),
            );
        }
    }
    calc_universal_identifier(id, &agents, &format!("{} {}", first.trim(), last.trim()))
}

/// `Util.CalcUniversalIdentifier` (4502-4505).
fn calc_universal_identifier(id: Uuid, agents_uri: &str, name: &str) -> String {
    format!("{id};{agents_uri};{name}")
}

/// A .NET `string.Length` is UTF-16 code units, so `Length == 36` is the test
/// for "an id and nothing else" and not for "thirty-six characters".
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `bool.ToString()` (connector 193, 391, 414).
fn csharp_bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

// ------------------------------------------------------------------ the service

/// `HGGroupsService` (`HGGroupsService.cs` 40-384) over [`GroupsService`].
///
/// The four constructor arguments are the pin's four: the config it passes to
/// the base as `string.Empty` (49) is the one [`GroupsService`] already
/// opened, the offline IM service stores the invitation's instant message, the
/// user account service answers the two universal-identifier conversions, and
/// the home URI is the one the connector's config pass read and appended a
/// slash to (54-56).
pub struct HgGroupsService {
    service: Arc<GroupsService>,
    offline_im: Arc<OfflineImService>,
    accounts: Arc<AccountService>,
    home_uri: String,
    origin: Arc<dyn NoticeOrigin>,
}

impl HgGroupsService {
    pub(crate) fn new(
        service: Arc<GroupsService>,
        offline_im: Arc<OfflineImService>,
        accounts: Arc<AccountService>,
        home_uri: &str,
        origin: Arc<dyn NoticeOrigin>,
    ) -> Self {
        let mut home = home_uri.to_string();
        if !home.ends_with('/') {
            home.push('/');
        }
        Self {
            service,
            offline_im,
            accounts,
            home_uri: home,
            origin,
        }
    }

    /// The base service, for the rows the oracle also reads back.
    pub fn service(&self) -> &GroupsService {
        &self.service
    }

    /// The home URI the conversions render against, trailing slash included.
    pub fn home_uri(&self) -> &str {
        &self.home_uri
    }

    /// `CreateGroupProxy` (72-148): the answer and the `out reason`.
    ///
    /// The order of the tests is the pin's and it is not a natural one. A bad
    /// location is caught first, because `uri.Authority` is read at 102 to
    /// build the name. Then an existing group whose `Location` names a
    /// *different* grid is refused — that is `ffbe10d008`'s takeover check —
    /// while an existing group of this same grid, or one with no location at
    /// all, is kept and only given a membership. A group that does not exist
    /// yet is stored as a proxy with `FounderID`, `OwnerRoleID` and
    /// `InsigniaID` all zero, an empty charter, and every flag off; if the
    /// store refuses it the answer is `false` with an **empty** reason, because
    /// the pin's `if (!m_Database.StoreGroup(grec)) return false;` (115-116)
    /// returns before anything writes one.
    ///
    /// Then the group must be a proxy: an existing group with no `Location` is
    /// refused "Cannot add proxy membership to non-proxy group" (119-123).
    ///
    /// The membership row stores the `AgentID` text **raw**, not the parsed id
    /// (136): a hypergrid visitor's row is keyed by the universal identifier
    /// the caller sent, which is what `RemoveAgentFromGroup` later looks up and
    /// what `GetGroupMembers` converts back. `StoreMember`'s answer is ignored
    /// (145), as the pin's is.
    pub async fn create_group_proxy(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        access_token: &str,
        group_id: Uuid,
        service_location: &str,
        name: &str,
    ) -> Result<(bool, String), HgError> {
        let mut reason = String::new();
        let authority = match uri_authority(service_location) {
            Some(authority) => authority,
            None => {
                reason = "Bad location for group proxy".to_string();
                return Ok((false, reason));
            }
        };

        let record = match self.service.store().retrieve_group(group_id).await? {
            Some(data) => {
                let location = data.data.get("Location").map(String::as_str).unwrap_or("");
                if !location.is_empty() && !same_location(location, service_location) {
                    tracing::warn!(
                        "[Groups.HGGroupsService]: refused a proxy for group {group_id} at \
                         {service_location}: it is already the proxy of {location}"
                    );
                    reason = "This group is already known at another location".to_string();
                    return Ok((false, reason));
                }
                data
            }
            None => {
                let data = GroupData {
                    group_id,
                    data: BTreeMap::from([
                        ("Name".to_string(), format!("{name} @ {authority}")),
                        ("Location".to_string(), service_location.to_string()),
                        ("Charter".to_string(), String::new()),
                        ("InsigniaID".to_string(), Uuid::nil().to_string()),
                        ("FounderID".to_string(), Uuid::nil().to_string()),
                        ("MembershipFee".to_string(), "0".to_string()),
                        ("OpenEnrollment".to_string(), "0".to_string()),
                        ("ShowInList".to_string(), "0".to_string()),
                        ("AllowPublish".to_string(), "0".to_string()),
                        ("MaturePublish".to_string(), "0".to_string()),
                        ("OwnerRoleID".to_string(), Uuid::nil().to_string()),
                    ]),
                };
                if !self.service.store().store_group(&data).await? {
                    return Ok((false, reason));
                }
                data
            }
        };

        // 119: `grec.Data["Location"].Length == 0`. The indexer would throw on a
        // key the row does not hold, and no row this function can reach lacks
        // one: a store read answers every declared column of the table
        // (`store.rs`'s `data_map`, which `Location` and `Name` both are), and
        // the row built above sets both. The empty answer below is therefore the
        // pin's own, and the same goes for the `Name` read at 131 and the stored
        // `AccessToken` in `remove_agent_from_group`.
        let location = record
            .data
            .get("Location")
            .map(String::as_str)
            .unwrap_or("");
        if location.is_empty() {
            reason = "Cannot add proxy membership to non-proxy group".to_string();
            return Ok((false, reason));
        }

        let identifier = parse_universal_user_identifier(requesting_agent_id);
        let from_name = format!(
            "{}.{}@{}",
            identifier.first, identifier.last, identifier.url
        );
        let group_name = record.data.get("Name").map(String::as_str).unwrap_or("");
        let invited = model::omv_uuid_ctor(agent_id).map_err(|_| {
            tracing::debug!("[Groups.RobustHGConnector]: an id in the request is not a UUID");
            HgError::Parse
        })?;
        self.invite_to_group(&from_name, group_id, invited, group_name)
            .await?;

        let membership = MembershipData {
            group_id,
            principal_id: agent_id.to_string(),
            data: BTreeMap::from([
                ("SelectedRoleID".to_string(), Uuid::nil().to_string()),
                ("Contribution".to_string(), "0".to_string()),
                ("ListInProfile".to_string(), "1".to_string()),
                ("AcceptNotices".to_string(), "1".to_string()),
                ("AccessToken".to_string(), access_token.to_string()),
            ]),
        };
        // The pin ignores the answer (145), and so does this.
        self.service.store().store_member(&membership).await?;
        Ok((true, reason))
    }

    /// `RemoveAgentFromGroup` (150-171), the four-argument hypergrid form: the
    /// stored `AccessToken` must match a non-empty token, and then the base
    /// three-argument removal runs with its own permission tests. The connector
    /// calls the service with the same agent text twice (215), so the
    /// requesting agent and the member are one and the same here.
    pub async fn remove_agent_from_group(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
        token: &str,
    ) -> Result<bool, HgError> {
        // check the token
        let membership = self
            .service
            .store()
            .retrieve_member(group_id, agent_id)
            .await?;
        let Some(membership) = membership else {
            tracing::debug!("[Groups.HGGroupsService]: membership not found for {agent_id}");
            return Ok(false);
        };
        let stored = membership
            .data
            .get("AccessToken")
            .map(String::as_str)
            .unwrap_or("");
        if !token.is_empty() && token == stored {
            return Ok(self
                .service
                .remove_agent_from_group(requesting_agent_id, agent_id, group_id)
                .await?);
        }
        tracing::debug!(
            "[Groups.HGGroupsService]: access token for {agent_id} did not match the stored one"
        );
        Ok(false)
    }

    /// `GetGroupRecord` (173-189): the token first, then the base read by id or
    /// by name — the zero id is the name's key — and then
    /// [`fill_founder_uui`](Self::fill_founder_uui), which is the only place
    /// `FounderUUI` is ever assigned. `GroupsService`'s own record leaves it
    /// empty (`service.rs` 353), so a read that does not come through here
    /// answers the empty string.
    pub async fn get_group_record(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        group_name: &str,
        token: &str,
    ) -> Result<Option<GroupRecord>, HgError> {
        // check the token
        if !self
            .verify_token(group_id, requesting_agent_id, token)
            .await?
        {
            return Ok(None);
        }
        let mut record = if group_id.is_nil() {
            self.service.group_by_name(group_name).await?
        } else {
            self.service.group_by_id(group_id).await?
        };
        if let Some(found) = record.as_mut() {
            self.fill_founder_uui(found).await?;
        }
        Ok(record)
    }

    /// `GetGroupMembers` (191-210): the token, the base read, then the
    /// conversion. A member whose stored `AgentID` is exactly thirty-six UTF-16
    /// units is a bare id, and if the account store knows that principal the id
    /// becomes a universal identifier rendered against this grid's home URI.
    /// Anything else — a universal identifier already, an id with a tail, an id
    /// the account store does not know — is left as stored. `AccessToken` is
    /// never assigned by the base read, so every member answers an empty one
    /// (`service.rs` 152-166).
    pub async fn get_group_members(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        token: &str,
    ) -> Result<Vec<MemberRecord>, HgError> {
        if !self
            .verify_token(group_id, requesting_agent_id, token)
            .await?
        {
            return Ok(Vec::new());
        }
        let mut members = self
            .service
            .group_members(requesting_agent_id, group_id)
            .await?;
        for member in &mut members {
            let agent_id = std::mem::take(&mut member.agent_id);
            if let Some(rendered) = self.render_identifier(&agent_id).await? {
                member.agent_id = rendered;
            } else {
                member.agent_id = agent_id;
            }
        }
        Ok(members)
    }

    /// `GetGroupRoles` (212-218): the token, then the base read with no
    /// conversion. A role carries no principal, so there is nothing to render
    /// as a universal identifier.
    pub async fn get_group_roles(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        token: &str,
    ) -> Result<Vec<RoleRecord>, HgError> {
        if !self
            .verify_token(group_id, requesting_agent_id, token)
            .await?
        {
            return Ok(Vec::new());
        }
        Ok(self.service.group_roles(group_id).await?)
    }

    /// `GetGroupRoleMembers` (220-239): as [`get_group_members`], over
    /// `MemberID` instead of `AgentID`. `RoleMemberRecord.member_id` is a
    /// `String` at the pin too (`GroupsExtendedData.cs` 71), so the same
    /// thirty-six-unit test applies.
    pub async fn get_group_role_members(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        token: &str,
    ) -> Result<Vec<RoleMemberRecord>, HgError> {
        if !self
            .verify_token(group_id, requesting_agent_id, token)
            .await?
        {
            return Ok(Vec::new());
        }
        let mut members = self
            .service
            .group_role_members(requesting_agent_id, group_id)
            .await?;
        for member in &mut members {
            let member_id = std::mem::take(&mut member.member_id);
            if let Some(rendered) = self.render_identifier(&member_id).await? {
                member.member_id = rendered;
            } else {
                member.member_id = member_id;
            }
        }
        Ok(members)
    }

    /// `AddNotice` (241-288): the proxy must exist, must be remote, must not
    /// already carry this notice id, and the origin grid must confirm it sent
    /// it. Only then does the base `_AddNotice` write, with **no** permission
    /// test — the hypergrid path has no requesting member to test powers
    /// against, and `ffbe10d008`'s answer to that is the origin check above.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_notice(
        &self,
        _requesting_agent_id: &str,
        group_id: Uuid,
        notice_id: Uuid,
        from_name: &str,
        subject: &str,
        message: &str,
        has_attachment: bool,
        attachment_type: u8,
        attachment_name: &str,
        attachment_item_id: Uuid,
        attachment_owner_id: &str,
    ) -> Result<bool, HgError> {
        // check that the group proxy exists
        let record = self.service.group_by_id(group_id).await?;
        let Some(record) = record else {
            tracing::debug!(
                "[Groups.HGGroupsService]: attempt at adding notice to non-existent group proxy"
            );
            return Ok(false);
        };

        // check that the group is remote
        if record.service_location.is_empty() {
            tracing::debug!(
                "[Groups.HGGroupsService]: attempt at adding notice to local (non-proxy) group"
            );
            return Ok(false);
        }

        // check that there isn't already a notice with the same ID
        if self.service.notice(notice_id).await?.is_some() {
            tracing::debug!(
                "[Groups.HGGroupsService]: a notice with the same ID already exists at {}",
                record.service_location
            );
            return Ok(false);
        }

        // The notice must come from the group's own grid: anyone can call
        // this, and the call carries no proof.
        let from_origin = match self
            .origin
            .verify_notice(&record.service_location, notice_id, group_id)
            .await
        {
            Ok(from_origin) => from_origin,
            Err(error) => {
                tracing::debug!(
                    "[Groups.HGGroupsService]: could not ask {} about notice {notice_id}: {error}",
                    record.service_location
                );
                false
            }
        };
        if !from_origin {
            tracing::warn!(
                "[Groups.HGGroupsService]: refused notice {notice_id} for group {group_id}: {} \
                 did not confirm sending it",
                record.service_location
            );
            return Ok(false);
        }

        // ok, we're good!
        Ok(self
            .service
            .add_notice_unchecked(
                group_id,
                notice_id,
                from_name,
                subject,
                message,
                has_attachment,
                attachment_type,
                attachment_name,
                attachment_item_id,
                attachment_owner_id,
            )
            .await?)
    }

    /// `VerifyNotice` (290-301): the notice must exist and belong to this
    /// group. `GetGroupNotice(string.Empty, noticeID)` is the base read with no
    /// requesting agent and runs no permission test, so this is the whole rule
    /// — which is why the connector leaves the method ungated.
    pub async fn verify_notice(&self, notice_id: Uuid, group_id: Uuid) -> Result<bool, HgError> {
        let Some(notice) = self.service.notice(notice_id).await? else {
            return Ok(false);
        };
        Ok(notice.group_id == group_id)
    }

    /// `InviteToGroup` (305-337): a fresh random invite id, the invite row, and
    /// then one instant message from the group to the invitee. The pin's `Todo`
    /// at 307 is still a `Todo` at the pin: there is no security check and no
    /// notification beyond the message, and this port adds neither.
    ///
    /// [`add_agent_to_group_invite`](Self::add_agent_to_group_invite) is the
    /// private three-argument form below, not the base five-argument
    /// `AddAgentToGroupInvite`: it checks neither the ban list nor any power,
    /// and that is the pin's shape — the invite is a proxy membership the
    /// origin grid already made, and the ban list is this grid's own.
    ///
    /// `StoreMessage`'s answer is ignored (334), as the pin's is; a throw from
    /// it propagates to the connector's `catch`.
    async fn invite_to_group(
        &self,
        from_name: &str,
        group_id: Uuid,
        invited_agent_id: Uuid,
        group_name: &str,
    ) -> Result<(), HgError> {
        // Todo: Security check, probably also want to send some kind of notification
        let invite_id = Uuid::new_v4();

        if self
            .add_agent_to_group_invite(invite_id, group_id, &invited_agent_id.to_string())
            .await?
        {
            let message = StoredMessage {
                im_session_id: invite_id,
                from_agent_id: group_id,
                from_agent_name: from_name.to_string(),
                to_agent_id: invited_agent_id,
                dialog: DIALOG_GROUP_INVITATION,
                from_group: true,
                message: format!("Please confirm your acceptance to join group {group_name}."),
                offline: 0,
                position: (0.0, 0.0, 0.0),
                binary_bucket: BINARY_BUCKET.to_vec(),
                parent_estate_id: 0,
                region_id: Uuid::nil(),
                timestamp: 0,
            };
            self.offline_im
                .store_message(&message)
                .await
                .map_err(|error| HgError::Service(error.to_string()))?;
        }
        Ok(())
    }

    /// `AddAgentToGroupInvite` (339-359), the private hypergrid form: a member
    /// is not invited, a pending invitation of the same avatar is withdrawn
    /// first, and the new row carries the zero role and an empty `Data`.
    async fn add_agent_to_group_invite(
        &self,
        invite_id: Uuid,
        group_id: Uuid,
        agent_id: &str,
    ) -> Result<bool, HgError> {
        // Check whether the invitee is already a member of the group
        if self
            .service
            .store()
            .retrieve_member(group_id, agent_id)
            .await?
            .is_some()
        {
            return Ok(false);
        }

        // Check whether there are pending invitations and delete them
        if let Some(invite) = self
            .service
            .store()
            .retrieve_invitation_of(group_id, agent_id)
            .await?
        {
            self.service.store().delete_invite(invite.invite_id).await?;
        }

        let invite = InvitationData {
            invite_id,
            group_id,
            role_id: Uuid::nil(),
            principal_id: agent_id.to_string(),
            data: BTreeMap::new(),
        };
        Ok(self.service.store().store_invitation(&invite).await?)
    }

    /// `FillFounderUUI` (361-366): the founder's universal identifier, when the
    /// account store knows the founder. An unknown founder leaves the field as
    /// it came — empty, because `GroupsService` never assigns it.
    async fn fill_founder_uui(&self, record: &mut GroupRecord) -> Result<(), HgError> {
        if let Some(rendered) = self
            .render_identifier(&record.founder_id.to_string())
            .await?
        {
            record.founder_uui = rendered;
        }
        Ok(())
    }

    /// `VerifyToken` (368-383): the membership must exist and carry this exact
    /// non-empty token. The two debug lines are the pin's and they are the only
    /// signal a wrong token leaves.
    async fn verify_token(
        &self,
        group_id: Uuid,
        agent_id: &str,
        token: &str,
    ) -> Result<bool, HgError> {
        // check the token
        let membership = self
            .service
            .store()
            .retrieve_member(group_id, agent_id)
            .await?;
        if let Some(membership) = membership {
            let stored = membership
                .data
                .get("AccessToken")
                .map(String::as_str)
                .unwrap_or("");
            if !token.is_empty() && token == stored {
                return Ok(true);
            }
            tracing::debug!(
                "[Groups.HGGroupsService]: access token for {agent_id} did not match the stored one"
            );
        } else {
            tracing::debug!("[Groups.HGGroupsService]: membership not found for {agent_id}");
        }
        Ok(false)
    }

    /// The two conversions' shared half: a stored id of exactly thirty-six
    /// UTF-16 units is a bare UUID, `new UUID` of it constructs, and
    /// `GetUserAccount(UUID.Zero, id)` answers the account or null. `None` is
    /// the pin's "leave the text as it is": not thirty-six units, an id the
    /// constructor refuses, or no account.
    async fn render_identifier(&self, text: &str) -> Result<Option<String>, HgError> {
        if utf16_len(text) != 36 {
            return Ok(None);
        }
        let Ok(id) = model::omv_uuid_ctor(text) else {
            return Ok(None);
        };
        // `m_UserAccounts.GetUserAccount(UUID.Zero, id)`: the nil scope is the
        // pin's unscoped principal lookup, so a visitor's row on another grid
        // is found by the id alone.
        let account: Option<Account> = self
            .accounts
            .get_by_principal(Uuid::nil(), id)
            .await
            .map_err(|error| HgError::Service(error.to_string()))?;
        Ok(account.map(|account| {
            universal_identifier(
                account.principal_id,
                &account.first_name,
                &account.last_name,
                &self.home_uri,
            )
        }))
    }
}

// ------------------------------------------------------------------ the connector

#[derive(Clone)]
pub struct HgGroupsHttp {
    inner: Arc<Inner>,
}

struct Inner {
    service: Arc<HgGroupsService>,
    access: ControlPlaneAccess,
    /// The two pools the open path opened beside the groups service — the
    /// offline IM store and the account store — neither of which hands its pool
    /// back. [`GroupsService::close`] holds the other two.
    closers: Vec<ferroan_db::PoolCloser>,
}

impl HgGroupsHttp {
    pub(crate) fn new(
        service: Arc<HgGroupsService>,
        access: ControlPlaneAccess,
        closers: Vec<ferroan_db::PoolCloser>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                service,
                access,
                closers,
            }),
        }
    }

    /// Close every pool the open path opened: the two [`GroupsService`] holds
    /// and the two it holds beside it. A test that opens a temporary database
    /// leaves no handle behind, which Windows removal needs (docs/TESTING.md);
    /// closing a pool twice is harmless.
    pub async fn close(&self) {
        self.inner.service.service().close().await;
        for closer in &self.inner.closers {
            closer.clone().close().await;
        }
    }

    pub fn into_router(self) -> Router {
        Router::new()
            .route(PATH, axum::routing::post(post_hg_groups))
            .with_state(self)
    }
}

/// What a dispatch answered. `Refused` is `ControlPlaneAccess.Authorize`'s 403
/// with an empty body, which is a different response shape from the failure
/// document and so cannot travel as an `Err`.
enum Reply {
    Document(FieldMap),
    Refused,
    Thrown(HgError),
}

/// A handler's own answer: the document, or the throw the handler's `catch`
/// (162-165) turns into the failure document.
type Handled = Result<FieldMap, HgError>;

/// `HGGroupsServicePostHandler.ProcessRequest` (113-168). The shape is
/// `http.rs`'s and the differences are the three this handler has of its own:
/// the body bound is its own id, the gate is `ControlPlaneAccess` and runs per
/// method rather than once per request, and a refusal of the gate is a 403 with
/// an **empty** body rather than a document, because `Authorize` has already
/// set `RawBuffer` to nothing (105, 115) and the handler returns
/// `Array.Empty<byte>()` (140, 148).
async fn post_hg_groups(
    State(http): State<HgGroupsHttp>,
    request: axum::extract::Request,
) -> axum::response::Response {
    // The two things `Authorize` reads, taken before the body consumes the
    // request. `request.RemoteIPEndPoint` is the address the request arrived
    // from (`IOSHttpRequest.cs` 53, `OSHttpRequest.cs` 168-171, read by
    // `Authorize` at 103, 109 and 113), and the `ConnectInfo` extension is
    // where this port carries it; a router mounted without one has no address
    // to check against, and refusing is the only answer that is not a guess —
    // the reading `ferroan-region/src/remote_admin.rs` 2039-2051 makes, re-pointed
    // by P5.76a2 (Q694b), whose `AdminServices` doc grew twelve lines above it.
    let headers = request.headers().clone();
    let Some(ConnectInfo(remote)) = request.extensions().get::<ConnectInfo<SocketAddr>>() else {
        tracing::error!(
            "[CONTROL PLANE ACCESS]: Refusing POST /hg-groups: the request carried no remote \
             address"
        );
        return forbidden();
    };
    let caller = remote.ip();

    // 116-120: the whole body, trimmed. The pin reads it with a `StreamReader`
    // and no cap; `REQUEST_BYTES` is this port's, under its own id.
    let bytes = match axum::body::to_bytes(request.into_body(), REQUEST_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            ferroan_diag::refuse(
                ferroan_diag::GROUPS_HG_REQUEST_BYTES,
                ferroan_diag::Kind::Hard,
                REQUEST_BYTES as u64,
                (REQUEST_BYTES + 1) as u64,
                "hg-groups",
            );
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        }
    };
    // `StreamReader` drops a UTF-8 byte order mark.
    let text = String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes));
    let reply = match parse_query_string(text.trim()) {
        Ok(mut fields) => {
            // 129-130: no `METHOD` is the failure document, and it is answered
            // before the gate, so an ungated method and a gated one both see it.
            if !fields.contains_key("METHOD") {
                http::failure()
            } else {
                let method = fields
                    .shift_remove("METHOD")
                    .map(|value| http::form_text(&value))
                    .unwrap_or_default();
                tracing::debug!("[Groups.RobustHGConnector]: {method}");
                match dispatch(&http.inner, &method, &fields, &headers, caller).await {
                    Reply::Document(fields) => build_xml_response(&fields)
                        .map(String::into_bytes)
                        .unwrap_or_else(|_| http::failure()),
                    Reply::Refused => return forbidden(),
                    Reply::Thrown(error) => {
                        // 164: `LogError(e, "[Groups.RobustHGConnector]: Exception {0} ",
                        // e.Message)`, and then `FailureResult()` at 167.
                        tracing::error!("[Groups.RobustHGConnector]: Exception {error} ");
                        http::failure()
                    }
                }
            }
        }
        // `ServerUtils.ParseQueryString` threw, which the catch (162-165) turns
        // into the failure document.
        Err(_) => http::failure(),
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, CONTENT_TYPE)],
        reply,
    )
        .into_response()
}

/// `ControlPlaneAccess.Authorize` (98-117): the script marker is refused before
/// the address is looked at, and then the caller must be a trusted control-plane
/// host. Both refusals are a 403 with an empty body, which is what
/// `httpResponse.RawBuffer = Array.Empty<byte>()` (105, 115) leaves and what the
/// handler then returns (140, 148).
async fn authorize(access: &ControlPlaneAccess, headers: &HeaderMap, caller: IpAddr) -> bool {
    // 100-107: `ScriptRequestEndPoint.MarkerHeader`.
    if headers.contains_key(MARKER_HEADER) {
        tracing::warn!(
            "[CONTROL PLANE ACCESS]: Refusing POST /hg-groups from {caller}: script HTTP marker \
             is not allowed on control-plane endpoints"
        );
        return false;
    }
    // 109-116: loopback is always trusted (`IsTrustedAddress` 133-143).
    if access.allows(caller).await {
        return true;
    }
    tracing::warn!(
        "[CONTROL PLANE ACCESS]: Refusing POST /hg-groups from {caller}: source address is not in \
         ControlPlaneTrustedHosts"
    );
    false
}

/// A gate refusal: 403 with the content type every reply here carries and an
/// empty body, which is what `Authorize` leaves on the response (104-105,
/// 114-115).
fn forbidden() -> axum::response::Response {
    (
        StatusCode::FORBIDDEN,
        [(header::CONTENT_TYPE, CONTENT_TYPE)],
        Vec::new(),
    )
        .into_response()
}

/// The method switch (136-160). `POSTGROUP` and `ADDNOTICE` are the two the gate
/// runs on (139, 147), and the only two; the other five reach their handler
/// straight away. A method it does not name falls out of the switch to the debug
/// line at 160 and answers the failure document, as `POST /groups` answers one.
async fn dispatch(
    inner: &Inner,
    method: &str,
    request: &FieldMap,
    headers: &HeaderMap,
    caller: IpAddr,
) -> Reply {
    let service = &inner.service;
    let reply = match method {
        "POSTGROUP" => {
            if !authorize(&inner.access, headers, caller).await {
                return Reply::Refused;
            }
            handle_add_group_proxy(service, request).await
        }
        "REMOVEAGENTFROMGROUP" => handle_remove_agent_from_group(service, request).await,
        "GETGROUP" => handle_get_group(service, request).await,
        "ADDNOTICE" => {
            if !authorize(&inner.access, headers, caller).await {
                return Reply::Refused;
            }
            handle_add_notice(service, request).await
        }
        "VERIFYNOTICE" => handle_verify_notice(service, request).await,
        "GETGROUPMEMBERS" => handle_get_group_members(service, request).await,
        "GETGROUPROLES" => handle_get_group_roles(service, request).await,
        "GETROLEMEMBERS" => handle_get_role_members(service, request).await,
        _ => {
            tracing::debug!("[Groups.RobustHGConnector]: unknown method request: {method}");
            Err(HgError::Parse)
        }
    };
    match reply {
        Ok(fields) => Reply::Document(fields),
        Err(error) => Reply::Thrown(error),
    }
}

/// `HandleAddGroupProxy` (170-200). `REASON` is inserted before `RESULT`, so
/// the document carries it first, and a refusal carries the reason the service
/// gave — which is empty when the store refused the group row, the pin's own
/// answer at 116.
async fn handle_add_group_proxy(service: &Arc<HgGroupsService>, request: &FieldMap) -> Handled {
    if !all_present(
        request,
        &[
            "RequestingAgentID",
            "GroupID",
            "AgentID",
            "AccessToken",
            "Location",
        ],
    ) {
        return Ok(http::null_result("Bad network data"));
    }
    let (success, reason) = service
        .create_group_proxy(
            &text(request, "RequestingAgentID"),
            &text(request, "AgentID"),
            &text(request, "AccessToken"),
            id(request, "GroupID")?,
            &text(request, "Location"),
            &request.get("Name").map(http::form_text).unwrap_or_default(),
        )
        .await?;
    Ok(FieldMap::from_iter([
        ("REASON".to_string(), Field::Str(reason)),
        (
            "RESULT".to_string(),
            Field::Str(csharp_bool_text(success).to_string()),
        ),
    ]))
}

/// `HandleRemoveAgentFromGroup` (202-223). The success answer is the lowercase
/// `"true"` (218), not `True.ToString()` as every other method here answers,
/// and the failure is `NullResult(result, "Internal error")`.
async fn handle_remove_agent_from_group(
    service: &Arc<HgGroupsService>,
    request: &FieldMap,
) -> Handled {
    if !all_present(request, &["AccessToken", "AgentID", "GroupID"]) {
        return Ok(http::null_result("Bad network data"));
    }
    let group_id = id(request, "GroupID")?;
    let agent_id = text(request, "AgentID");
    let token = text(request, "AccessToken");

    if !service
        .remove_agent_from_group(&agent_id, &agent_id, group_id, &token)
        .await?
    {
        return Ok(http::null_result("Internal error"));
    }
    Ok(FieldMap::from_iter([(
        "RESULT".to_string(),
        Field::Str("true".to_string()),
    )]))
}

/// `HandleGetGroup` (225-255). `GroupID` and `Name` are both optional; a zero
/// or absent `GroupID` reads by name, which is what the client does when it
/// knows only the name.
async fn handle_get_group(service: &Arc<HgGroupsService>, request: &FieldMap) -> Handled {
    if !all_present(request, &["RequestingAgentID", "AccessToken"]) {
        return Ok(http::null_result("Bad network data"));
    }
    let group_id = match request.get("GroupID") {
        Some(field) => id_field(field)?,
        None => Uuid::nil(),
    };
    match service
        .get_group_record(
            &text(request, "RequestingAgentID"),
            group_id,
            &request.get("Name").map(http::form_text).unwrap_or_default(),
            &text(request, "AccessToken"),
        )
        .await?
    {
        Some(record) => Ok(FieldMap::from_iter([(
            "RESULT".to_string(),
            Field::Map(wire::group_record(&record)),
        )])),
        None => Ok(http::null_result("Group not found")),
    }
}

/// `HandleGetGroupMembers` (257-291). The empty answer is `NullResult(result,
/// "No members")` for all three list handlers, roles included — the pin's
/// string at 308 says "No members" for a group with no roles, and this port
/// keeps it.
async fn handle_get_group_members(service: &Arc<HgGroupsService>, request: &FieldMap) -> Handled {
    let Some((requesting, group_id, token)) = list_keys(request)? else {
        return Ok(http::null_result("Bad network data"));
    };
    let members = service
        .get_group_members(&requesting, group_id, &token)
        .await?;
    if members.is_empty() {
        return Ok(http::null_result("No members"));
    }
    let records: Vec<FieldMap> = members.iter().map(wire::members_record).collect();
    Ok(FieldMap::from_iter([(
        "RESULT".to_string(),
        Field::Map(http::numbered("m-", records)),
    )]))
}

/// `HandleGetGroupRoles` (293-325).
async fn handle_get_group_roles(service: &Arc<HgGroupsService>, request: &FieldMap) -> Handled {
    let Some((requesting, group_id, token)) = list_keys(request)? else {
        return Ok(http::null_result("Bad network data"));
    };
    let roles = service
        .get_group_roles(&requesting, group_id, &token)
        .await?;
    if roles.is_empty() {
        return Ok(http::null_result("No members"));
    }
    let records: Vec<FieldMap> = roles.iter().map(wire::roles_record).collect();
    Ok(FieldMap::from_iter([(
        "RESULT".to_string(),
        Field::Map(http::numbered("r-", records)),
    )]))
}

/// `HandleGetRoleMembers` (327-359).
async fn handle_get_role_members(service: &Arc<HgGroupsService>, request: &FieldMap) -> Handled {
    let Some((requesting, group_id, token)) = list_keys(request)? else {
        return Ok(http::null_result("Bad network data"));
    };
    let members = service
        .get_group_role_members(&requesting, group_id, &token)
        .await?;
    if members.is_empty() {
        return Ok(http::null_result("No members"));
    }
    let records: Vec<FieldMap> = members.iter().map(wire::role_members_record).collect();
    Ok(FieldMap::from_iter([(
        "RESULT".to_string(),
        Field::Map(http::numbered("rm-", records)),
    )]))
}

/// `HandleAddNotice` (361-398). The reply carries `RESULT` and nothing else —
/// no `REASON`, unlike `POSTGROUP` — and the pin's own bug at 381 is kept:
/// `attName` is read out of the `AttachmentType` key when `AttachmentName` is
/// the key that is present, so a notice with an attachment stores the type text
/// as its name. `docs/tranquillity-bugs/` records it.
async fn handle_add_notice(service: &Arc<HgGroupsService>, request: &FieldMap) -> Handled {
    if !all_present(
        request,
        &[
            "RequestingAgentID",
            "GroupID",
            "NoticeID",
            "FromName",
            "Subject",
            "Message",
            "HasAttachment",
        ],
    ) {
        return Ok(http::null_result("Bad network data"));
    }
    // `bool.Parse` (373), read through `csharp_bool`: "true" or "false" in any
    // case, trimmed of NUL and every whitespace character at both ends.
    let has_attachment = csharp_bool(&text(request, "HasAttachment"))?;

    let attachment_type = match request.get("AttachmentType") {
        Some(field) => csharp_u8(field)?,
        None => 0,
    };
    // 381: the pin reads `AttachmentType` into `attName` behind a guard on
    // `AttachmentName`, so a request that carries the name without the type
    // throws a `KeyNotFoundException` out of the guard's own branch, which the
    // handler's catch (162-165) logs and its fall-through (167) answers as the
    // failure document. The port raises that answer through the same seam as
    // every other parse refusal in this handler rather than storing an empty
    // name: the two are different documents, and TB425 records the defect
    // behind the guard.
    let attachment_name = match request.get("AttachmentName") {
        Some(_) => http::form_text(request.get("AttachmentType").ok_or(HgError::Parse)?),
        None => String::new(),
    };
    let attachment_item_id = match request.get("AttachmentItemID") {
        Some(field) => id_field(field)?,
        None => Uuid::nil(),
    };

    let success = service
        .add_notice(
            &text(request, "RequestingAgentID"),
            id(request, "GroupID")?,
            id(request, "NoticeID")?,
            &text(request, "FromName"),
            &text(request, "Subject"),
            &text(request, "Message"),
            has_attachment,
            attachment_type,
            &attachment_name,
            attachment_item_id,
            &request
                .get("AttachmentOwnerID")
                .map(http::form_text)
                .unwrap_or_default(),
        )
        .await?;
    Ok(FieldMap::from_iter([(
        "RESULT".to_string(),
        Field::Str(csharp_bool_text(success).to_string()),
    )]))
}

/// `HandleVerifyNotice` (400-421). `NoticeID` and `GroupID`, and `RESULT` is
/// the boolean text with no reason beside it.
async fn handle_verify_notice(service: &Arc<HgGroupsService>, request: &FieldMap) -> Handled {
    if !all_present(request, &["NoticeID", "GroupID"]) {
        return Ok(http::null_result("Bad network data"));
    }
    let success = service
        .verify_notice(id(request, "NoticeID")?, id(request, "GroupID")?)
        .await?;
    Ok(FieldMap::from_iter([(
        "RESULT".to_string(),
        Field::Str(csharp_bool_text(success).to_string()),
    )]))
}

// --------------------------------------------------------------------- the client

/// `GroupsServiceHGConnector` (`GroupsServiceHGConnector.cs`): the calls a
/// region makes to a group's **own** grid, which is the other direction from
/// [`HgGroupsService`] and from the same file family. Every method posts a form
/// to `<serverURI>hg-groups` with `METHOD` last, and the reply is read as the
/// pin reads it: a `null` answer is no answer, a `RESULT` of `NULL` is nothing,
/// and a `RESULT` that is not the shape its reader casts it to is the cast that
/// throws.
///
/// The reply is bounded before it is parsed, at [`REPLY_BYTES`], under
/// `http.response-bytes`. The pin's `SynchronousRestFormsRequester` does not
/// cap it; `docs/limits/http.response-bytes.md` records that shape.
#[derive(Clone)]
pub struct GroupsServiceHGConnector {
    http: reqwest::Client,
    endpoint: String,
}

impl GroupsServiceHGConnector {
    /// The constructor's `m_ServerURI`: the URI with the trailing slash the
    /// connector appends, so the endpoint is `<uri>hg-groups` (44-51).
    pub fn new(server_uri: &str) -> Self {
        let mut uri = server_uri.to_string();
        if !uri.ends_with('/') {
            uri.push('/');
        }
        Self {
            // A builder failure is a TLS-initialisation failure, and the
            // default client is a client; neither is input from another grid.
            http: reqwest::Client::builder().build().unwrap_or_default(),
            endpoint: format!("{uri}hg-groups"),
        }
    }

    /// The endpoint this connector posts to.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// `MakeRequest` (261-286): the parsed reply, or nothing when the call
    /// threw or the answer was empty.
    ///
    /// The pin's `try` (266-276) wraps the HTTP call and `ParseXmlResponse`
    /// sits outside it (283), but the two routes do not answer differently.
    /// The `string` overload (`ServerUtils.cs` 509-526) carries a `try` of its
    /// own and answers an **empty dictionary** for text that is not XML or that
    /// holds no `ServerResponse` element, so an unparseable reply reaches the
    /// reader's `ContainsKey` test and is answered `false` — which connector
    /// form 21, `verify notice a reply that is not XML`, records. A transport
    /// failure and that empty dictionary are two routes to the same answer, and
    /// [`post_form_with_client`] folds them into one error, which every method
    /// below takes as the pin's `null`, as `ferroan-region`'s groups client
    /// already does for the same shape (`ferroan-region/src/groups.rs`
    /// 376-386). Telling them apart is visible only to a caller of *this* crate
    /// that could have done so, and P1.14f2 is the first.
    async fn make_request(&self, fields: &FieldMap) -> Option<FieldMap> {
        let Ok(reply) = post_form_with_client(
            &self.http,
            &self.endpoint,
            fields,
            FormOptions::checked(CALL_TIMEOUT, REPLY_BYTES),
        )
        .await
        else {
            tracing::debug!("[Groups.HGConnector]: the call threw or the reply was empty");
            return None;
        };
        // `string.IsNullOrEmpty(reply)`.
        (!reply.is_empty()).then_some(reply)
    }

    /// `CreateProxy` (53-80), the POSTGROUP call `HGGroupsService` makes to the
    /// grid a proxy names. The reason is read only in the refusal branch, where
    /// the pin reads `ret["REASON"]`.
    pub async fn create_proxy(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        access_token: &str,
        group_id: Uuid,
        location: &str,
        name: &str,
    ) -> Result<(bool, String), HgError> {
        let group = group_id.to_string();
        let fields = FieldMap::from_iter([
            (
                "RequestingAgentID".to_string(),
                Field::Str(requesting_agent_id.to_string()),
            ),
            ("AgentID".to_string(), Field::Str(agent_id.to_string())),
            (
                "AccessToken".to_string(),
                Field::Str(access_token.to_string()),
            ),
            ("GroupID".to_string(), Field::Str(group)),
            ("Location".to_string(), Field::Str(location.to_string())),
            ("Name".to_string(), Field::Str(name.to_string())),
            ("METHOD".to_string(), Field::Str("POSTGROUP".to_string())),
        ]);
        let Some(reply) = self.make_request(&fields).await else {
            return Ok((false, String::new()));
        };
        let Some(result) = reply.get("RESULT") else {
            return Ok((false, String::new()));
        };
        if !is_true(result) {
            // `reason = ret["REASON"].ToString()`. The indexer throws on a
            // missing key, and every reply the pinned `POSTGROUP` handler
            // writes carries one: the service branch sets `REASON` at 192
            // before `RESULT` at 193, and a refusal goes through `NullResult`
            // (431-435), which sets `RESULT` first and the reason beside it.
            // So this is the shape a reply from a server that is not the pin
            // would take — `HandleAddNotice` (391) and `HandleVerifyNotice`
            // (414) answer `RESULT` alone, and a `CreateProxy` aimed at one of
            // those throws here rather than refusing.
            let reason = reply
                .get("REASON")
                .map(http::form_text)
                .ok_or(HgError::Parse)?;
            return Ok((false, reason));
        }
        Ok((true, String::new()))
    }

    /// `RemoveAgentFromGroup` (82-89), the REMOVEAGENTFROMGROUP call. The pin
    /// sends no `RequestingAgentID` and discards the answer, so this does too:
    /// the `Ok` is only "the call was made", and the token is sanitised.
    pub async fn remove_agent_from_group(&self, agent_id: &str, group_id: Uuid, token: &str) {
        let group = group_id.to_string();
        let fields = FieldMap::from_iter([
            ("AgentID".to_string(), Field::Str(agent_id.to_string())),
            ("GroupID".to_string(), Field::Str(group)),
            ("AccessToken".to_string(), Field::Str(wire::sanitize(token))),
            (
                "METHOD".to_string(),
                Field::Str("REMOVEAGENTFROMGROUP".to_string()),
            ),
        ]);
        self.make_request(&fields).await;
    }

    /// `GetGroupRecord` (91-117), the GETGROUP call, by id or by name. No call
    /// is made when both selectors are empty, which is the pin's own early
    /// return, and a zero id or an empty name is left out of the form rather
    /// than sent empty. A `RESULT` of `NULL` is no record; anything that is not
    /// a map is the cast at 116 that throws.
    pub async fn get_group_record(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        group_name: &str,
        token: &str,
    ) -> Result<Option<GroupRecord>, HgError> {
        if group_id.is_nil() && group_name.is_empty() {
            return Ok(None);
        }
        let mut fields: Vec<(String, Field)> = Vec::new();
        if !group_id.is_nil() {
            fields.push(("GroupID".to_string(), Field::Str(group_id.to_string())));
        }
        if !group_name.is_empty() {
            fields.push(("Name".to_string(), Field::Str(wire::sanitize(group_name))));
        }
        fields.push((
            "RequestingAgentID".to_string(),
            Field::Str(requesting_agent_id.to_string()),
        ));
        fields.push(("AccessToken".to_string(), Field::Str(wire::sanitize(token))));
        fields.push(("METHOD".to_string(), Field::Str("GETGROUP".to_string())));
        let Some(reply) = self.make_request(&FieldMap::from_iter(fields)).await else {
            return Ok(None);
        };
        let Some(result) = reply.get("RESULT") else {
            return Ok(None);
        };
        if matches!(result, Field::Str(text) if text == "NULL") {
            return Ok(None);
        }
        let Field::Map(record) = result else {
            return Err(HgError::Parse);
        };
        Ok(Some(
            wire::group_record_of(record).map_err(|_| HgError::Parse)?,
        ))
    }

    /// `GetGroupMembers` (119-144), the GETGROUPMEMBERS call. The pin walks
    /// `RESULT.Values` with no key filter, so the numbered `m-` prefix the
    /// handler writes is not matched on; a row that is not a map is the cast at
    /// 139 that throws.
    pub async fn get_group_members(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        token: &str,
    ) -> Result<Vec<MemberRecord>, HgError> {
        self.list_call(
            "GETGROUPMEMBERS",
            requesting_agent_id,
            group_id,
            token,
            wire::members_record_of,
        )
        .await
    }

    /// `GetGroupRoles` (146-171), the GETGROUPROLES call.
    pub async fn get_group_roles(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        token: &str,
    ) -> Result<Vec<RoleRecord>, HgError> {
        self.list_call(
            "GETGROUPROLES",
            requesting_agent_id,
            group_id,
            token,
            wire::roles_record_of,
        )
        .await
    }

    /// `GetGroupRoleMembers` (173-199), the GETROLEMEMBERS call.
    pub async fn get_group_role_members(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        token: &str,
    ) -> Result<Vec<RoleMemberRecord>, HgError> {
        self.list_call(
            "GETROLEMEMBERS",
            requesting_agent_id,
            group_id,
            token,
            wire::role_members_record_of,
        )
        .await
    }

    /// The three list calls, which differ only in the method they post and the
    /// reader each row goes through. The form order is `GroupID`,
    /// `RequestingAgentID`, `AccessToken`, `METHOD` (123-127, 150-154,
    /// 177-181) — not the order `CreateProxy` uses.
    async fn list_call<T>(
        &self,
        method: &str,
        requesting_agent_id: &str,
        group_id: Uuid,
        token: &str,
        read: fn(&FieldMap) -> Result<T, wire::ReadError>,
    ) -> Result<Vec<T>, HgError> {
        let group = group_id.to_string();
        let fields = FieldMap::from_iter([
            ("GroupID".to_string(), Field::Str(group)),
            (
                "RequestingAgentID".to_string(),
                Field::Str(requesting_agent_id.to_string()),
            ),
            ("AccessToken".to_string(), Field::Str(wire::sanitize(token))),
            ("METHOD".to_string(), Field::Str(method.to_string())),
        ]);
        let Some(reply) = self.make_request(&fields).await else {
            return Ok(Vec::new());
        };
        let Some(result) = reply.get("RESULT") else {
            return Ok(Vec::new());
        };
        if matches!(result, Field::Str(text) if text == "NULL") {
            return Ok(Vec::new());
        }
        let Field::Map(rows) = result else {
            return Err(HgError::Parse);
        };
        let mut records = Vec::new();
        for (_, value) in rows {
            let Field::Map(fields) = value else {
                return Err(HgError::Parse);
            };
            records.push(read(fields).map_err(|_| HgError::Parse)?);
        }
        Ok(records)
    }

    /// `AddNotice` (201-232), the ADDNOTICE call. The four attachment keys are
    /// sent only when the notice has one, and `RequestingAgentID` is added after
    /// them (218) rather than first, so the form order is the pin's and not
    /// `CreateProxy`'s. `HasAttachment` is `bool.ToString()`, in title case.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_notice(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        notice_id: Uuid,
        from_name: &str,
        subject: &str,
        message: &str,
        has_attachment: bool,
        attachment_type: u8,
        attachment_name: &str,
        attachment_item_id: Uuid,
        attachment_owner_id: &str,
    ) -> Result<bool, HgError> {
        let group = group_id.to_string();
        let notice = notice_id.to_string();
        let item = attachment_item_id.to_string();
        let mut fields: Vec<(String, Field)> = vec![
            ("GroupID".to_string(), Field::Str(group)),
            ("NoticeID".to_string(), Field::Str(notice)),
            (
                "FromName".to_string(),
                Field::Str(wire::sanitize(from_name)),
            ),
            ("Subject".to_string(), Field::Str(wire::sanitize(subject))),
            ("Message".to_string(), Field::Str(wire::sanitize(message))),
            (
                "HasAttachment".to_string(),
                Field::Str(csharp_bool_text(has_attachment).to_string()),
            ),
        ];
        if has_attachment {
            fields.push((
                "AttachmentType".to_string(),
                Field::Str(attachment_type.to_string()),
            ));
            fields.push((
                "AttachmentName".to_string(),
                Field::Str(attachment_name.to_string()),
            ));
            fields.push(("AttachmentItemID".to_string(), Field::Str(item)));
            fields.push((
                "AttachmentOwnerID".to_string(),
                Field::Str(attachment_owner_id.to_string()),
            ));
        }
        fields.push((
            "RequestingAgentID".to_string(),
            Field::Str(requesting_agent_id.to_string()),
        ));
        fields.push(("METHOD".to_string(), Field::Str("ADDNOTICE".to_string())));
        let Some(reply) = self.make_request(&FieldMap::from_iter(fields)).await else {
            return Ok(false);
        };
        Ok(reply.get("RESULT").is_some_and(is_true))
    }

    /// `VerifyNotice` (234-251), the VERIFYNOTICE call — the question
    /// [`NoticeOrigin`] asks. The pin returns a `bool`, so a `null` answer is
    /// `false` and not a `None`: the notice is then not known to be from the
    /// grid asked, which is the refusal [`HgGroupsService::add_notice`] gives.
    pub async fn verify_notice(&self, notice_id: Uuid, group_id: Uuid) -> Result<bool, HgError> {
        let group = group_id.to_string();
        let notice = notice_id.to_string();
        let fields = FieldMap::from_iter([
            ("NoticeID".to_string(), Field::Str(notice)),
            ("GroupID".to_string(), Field::Str(group)),
            ("METHOD".to_string(), Field::Str("VERIFYNOTICE".to_string())),
        ]);
        let Some(reply) = self.make_request(&fields).await else {
            return Ok(false);
        };
        Ok(reply.get("RESULT").is_some_and(is_true))
    }
}

/// `ret["RESULT"].ToString().ToLower() != "true"` (72, 228, 247): the one test
/// the four boolean replies share. `ParseXmlResponse` gives a text element a
/// [`Field::Str`], and a `bool` element the pin's own handler never writes but a
/// `.ToString()` of which is `"True"`; every other variant's `.ToString()` is
/// its type name or its number, and is not "true".
fn is_true(field: &Field) -> bool {
    match field {
        Field::Bool(value) => *value,
        Field::Str(text) => text.to_lowercase() == "true",
        _ => false,
    }
}

// ----------------------------------------------------------------- small readers

/// `request.ContainsKey(key)` for every key a handler tests.
fn all_present(request: &FieldMap, keys: &[&str]) -> bool {
    keys.iter().all(|key| request.contains_key(*key))
}

/// The three keys the list handlers share — the guard at (connector
/// 261-262, 297-298 and 331-332) and the reads below it (265-267, 301-303
/// and 335-337) — or `None` for the `NullResult(result, "Bad network data")`
/// branch.
fn list_keys(request: &FieldMap) -> Result<Option<(String, Uuid, String)>, HgError> {
    if !all_present(request, &["RequestingAgentID", "GroupID", "AccessToken"]) {
        return Ok(None);
    }
    Ok(Some((
        text(request, "RequestingAgentID"),
        id(request, "GroupID")?,
        text(request, "AccessToken"),
    )))
}

/// `request[key].ToString()`.
fn text(request: &FieldMap, key: &str) -> String {
    request.get(key).map_or_else(String::new, http::form_text)
}

/// `new UUID(request[key].ToString())` (connector 183, 211, 240, 265, 301,
/// 335, 383, 387, 388, 409 and 410): the constructor's acceptance, which
/// [`model::omv_uuid_ctor`] gives and which is wider than `UUID.TryParse` — a
/// leading id with any tail constructs, so a hypergrid-spelled `AgentID`
/// reaches the membership row raw.
fn id(request: &FieldMap, key: &str) -> Result<Uuid, HgError> {
    match request.get(key) {
        Some(field) => id_field(field),
        None => Err(HgError::Parse),
    }
}

fn id_field(field: &Field) -> Result<Uuid, HgError> {
    model::omv_uuid_ctor(&http::form_text(field)).map_err(|_| {
        tracing::debug!("[Groups.RobustHGConnector]: an id in the request is not a UUID");
        HgError::Parse
    })
}

/// `bool.Parse(request["HasAttachment"].ToString())` (connector 373), over
/// [`crate::dotnet::parse_bool`] — the rule this module's local connector
/// already reads the same call with (`http.rs` 1139, whose own doc names the
/// six `bool.Parse` sites). The two `Parse` calls do not share an edge rule:
/// `bool.Parse` trims NUL and every whitespace character from both ends in any
/// interleaving, so `"\0True"`, `"True \0"`, U+00A0, U+0085 and U+3000 padding
/// all answer, while `str::trim` plus `to_lowercase` refused every NUL-padded
/// spelling; the byte below is the one that refuses U+00A0.
fn csharp_bool(value: &str) -> Result<bool, HgError> {
    crate::dotnet::parse_bool(value).ok_or(HgError::Parse)
}

/// `byte.Parse(request["AttachmentType"].ToString())` (connector 379), over
/// [`crate::dotnet::parse_u8`], the same rule `http.rs` 1167 reads this field
/// with: 0-255 and a throw past it, over the *integer* edges — a trailing NUL
/// answers and a leading one does not, and only the six integer whitespace
/// characters trim at either end.
fn csharp_u8(field: &Field) -> Result<u8, HgError> {
    crate::dotnet::parse_u8(&http::form_text(field)).ok_or(HgError::Parse)
}

#[cfg(test)]
mod tests {
    use super::{Field, csharp_bool, csharp_u8, parse_universal_user_identifier, same_location};
    use uuid::Uuid;

    /// One case rule over one comparison. `SameLocation` (`HGGroupsService.cs`
    /// 66-67) is `string.Equals((a ?? "").TrimEnd('/'), (b ?? "").TrimEnd('/'),
    /// StringComparison.OrdinalIgnoreCase)`, and the port answers it with the
    /// ASCII fold this crate already uses where the pin compares that way
    /// (`service.rs` 2239-2241 for `GroupsService.SamePrincipal` 383, and its
    /// `id_key` at 439 and 1706).
    ///
    /// The `pin` column is what a scratch probe measured under .NET 10.0.15 (SDK
    /// 10.0.114) running 66-67's own expression over twenty location pairs;
    /// [the found record](../../../../docs/found/Q37f1.md) carries the table, and
    /// [D-Q37f1](../../../../docs/decisions/D-Q37f1-the-group-location-pair-folds-ascii-where-the-pin-reads-ordinal-ignore-case.md)
    /// is the entry that keeps the fold and records why the comparer is not
    /// reproduced. The port answers as the comparer does
    /// on twelve of the twenty and is narrower on the other eight, which are the
    /// pairs whose two hosts differ only in the case of a non-ASCII letter. The
    /// loop asserts the port's own answer per row and the direction across all
    /// twenty, so a rule restored to Unicode `to_lowercase` turns it red on
    /// (U+00DF, U+1E9E) and (U+FB01, "fi"), which that rule merges and the
    /// comparer refuses, and one widened past the pin turns it red on the eight.
    ///
    /// The ASCII half is pinned twice over: the first row is the fixture's own
    /// step 9, which sends `http://WEST.example:8002` for a group stored at
    /// `http://west.example:8002/` and which the pin answers `RESULT` `true`, so
    /// `sqlite_hg_groups_http_matches_pin10` replays it against the real handler.
    #[test]
    fn the_location_case_rule_is_narrower_than_the_pins_comparer() {
        // (a, b, the pin's answer, the port's answer)
        for (a, b, pin, port) in [
            // The twelve the two rules agree on.
            (
                "http://west.example:8002/",
                "HTTP://WEST.EXAMPLE:8002",
                true,
                true,
            ),
            ("http://a.example//", "http://A.example", true, true),
            ("", "/", true, true),
            ("http://a.example", "http://a.example", true, true),
            ("http://k.example/", "http://K.example", true, true),
            (
                "http://\u{00df}.example/",
                "http://\u{1e9e}.example",
                false,
                false,
            ),
            ("http://\u{0131}.example/", "http://I.example", false, false),
            ("http://\u{017f}.example/", "http://s.example", false, false),
            (
                "http://\u{fb01}.example/",
                "http://fi.example",
                false,
                false,
            ),
            ("http://\u{0130}.example/", "http://i.example", false, false),
            (
                "http://i\u{0307}.example/",
                "http://I.example",
                false,
                false,
            ),
            ("http://Ａ.example/", "http://a.example", false, false),
            // The eight the port refuses where the comparer accepts.
            (
                "http://\u{00e5}.example/",
                "http://\u{00c5}.example",
                true,
                false,
            ),
            (
                "http://\u{00e9}.example/",
                "http://\u{00c9}.example",
                true,
                false,
            ),
            (
                "http://\u{00f6}.example/",
                "http://\u{00d6}.example",
                true,
                false,
            ),
            (
                "http://\u{00fc}.example/",
                "http://\u{00dc}.example",
                true,
                false,
            ),
            (
                "http://\u{03c3}.example/",
                "http://\u{03a3}.example",
                true,
                false,
            ),
            (
                "http://\u{03c2}.example/",
                "http://\u{03c3}.example",
                true,
                false,
            ),
            (
                "http://\u{03c9}.example/",
                "http://\u{03a9}.example",
                true,
                false,
            ),
            (
                "http://\u{0430}.example/",
                "http://\u{0410}.example",
                true,
                false,
            ),
        ] {
            assert_eq!(
                same_location(a, b),
                port,
                "the port does not answer {a:?} vs {b:?} as recorded"
            );
            // The direction the takeover refusal turns on: what this rule
            // accepts, the pin accepts too, so a divergence can only refuse.
            assert!(
                !port || pin,
                "{a:?} vs {b:?} is accepted here where the pin refuses it"
            );
        }
    }

    /// The two `Parse` calls the hypergrid notice handler makes (connector 373
    /// and 379) take .NET's own edge rules and not `str::trim`'s. The local
    /// connector reads the same two calls over the same two helpers
    /// (`http.rs` 1139 and 1167), so the two connectors must not part over one
    /// field. Every face below is one `crate::dotnet` doc's probed answer under
    /// .NET 10.0.15: a boolean trims NUL and whitespace from both ends in any
    /// interleaving, and a byte takes the integer edges, where a trailing NUL
    /// answers and a leading one does not.
    #[test]
    fn the_notice_two_parses_take_the_pins_two_edge_rules() {
        // `bool.Parse`: NUL and whitespace at both ends, in any interleaving.
        assert_eq!(csharp_bool("\0True").ok(), Some(true));
        assert_eq!(csharp_bool("True \0").ok(), Some(true));
        assert_eq!(csharp_bool("\u{a0}False\u{a0}").ok(), Some(false));
        // A control that is neither, an interior separator, and no word at all.
        assert_eq!(csharp_bool("False\u{1}").ok(), None);
        assert_eq!(csharp_bool("True False").ok(), None);
        assert_eq!(csharp_bool("").ok(), None);

        // `byte.Parse`: the integer edges, so the NUL answers at one end only.
        let field = |value: &str| Field::Str(value.to_string());
        assert_eq!(csharp_u8(&field("7\0")).ok(), Some(7));
        assert_eq!(csharp_u8(&field(" 7 ")).ok(), Some(7));
        assert_eq!(csharp_u8(&field("-0")).ok(), Some(0));
        assert_eq!(csharp_u8(&field("\0\x37")).ok(), None);
        assert_eq!(csharp_u8(&field("7\0 ")).ok(), None);
        assert_eq!(csharp_u8(&field("\u{a0}7")).ok(), None);
        assert_eq!(csharp_u8(&field("256")).ok(), None);
    }

    /// The five `out` values of `Util.ParseUniversalUserIdentifier`
    /// (`Util.cs` 3928-4009) over the texts a member row's `AgentID` can hold.
    ///
    /// Q762 (row P5.24b) reads `uuid` for the (366)'s narrowing, and the case
    /// that made it read one is `one_separator`: a valid 36-unit head with a
    /// single `;` after it. The C# clears `uuid` to `UUID.Zero` at 3970 on that
    /// branch, so the row keeps its place in the list — `ConvertGroupMembersData`
    /// (`ForeignImporter.cs` 40-57, the parse at 52) never drops one — and
    /// answers a zero id, not the head. This port kept the head until Q762, when
    /// its only caller read the name and the url and never the id.
    ///
    /// The lengths are UTF-16 code units, which is why `compact` answers the nil
    /// and not the id: 32 units is neither 36 nor 38 or more, so 3940-3947 fires.
    #[test]
    fn the_universal_identifier_reads_the_pins_five_outputs() {
        const DASHED: &str = "00000000-0000-4000-8000-00000000000a";
        let dashed = DASHED.parse::<Uuid>().expect("a dashed uuid parses");
        let head = Uuid::nil();

        // 3932-3939: a bare 36-unit id is the whole text.
        assert_eq!(parse_universal_user_identifier(DASHED).uuid, dashed);
        // 3940-3947: shorter than 38 units reads nothing, so a compact 32-unit
        // id and a 37-unit text both answer the nil.
        assert_eq!(
            parse_universal_user_identifier("0000000000004000800000000000000a").uuid,
            head
        );
        assert_eq!(
            parse_universal_user_identifier(&format!("{DASHED}x")).uuid,
            head
        );
        assert_eq!(parse_universal_user_identifier("").uuid, head);
        assert_eq!(parse_universal_user_identifier("nope").uuid, head);

        // 3949-3955: a head that is not an id answers the nil whatever follows.
        assert_eq!(
            parse_universal_user_identifier("zzzzzzzz-zzzz-4000-8000-00000000000a;u;A B").uuid,
            head
        );

        // 3965-3972: a readable head and fewer than two separators.
        assert_eq!(
            parse_universal_user_identifier(&format!("{DASHED};Resident")).uuid,
            head
        );

        // 3974-4008: the whole identifier. The url is trimmed and lower-cased
        // (3976), the name splits on spaces with the empty entries removed
        // (3997-4002), and a third separator carries the secret (3985-3995).
        let full =
            parse_universal_user_identifier(&format!("{DASHED}; Grid.example/ ;Ada  Lovelace"));
        assert_eq!(full.uuid, dashed);
        assert_eq!(full.url, "grid.example/");
        assert_eq!(full.first, "Ada");
        assert_eq!(full.last, "Lovelace");
        assert_eq!(full.secret, "");
        let secret = parse_universal_user_identifier(&format!("{DASHED};u;Ada Lovelace;s3cret"));
        assert_eq!(secret.uuid, dashed);
        assert_eq!(secret.secret, "s3cret");
    }
}
