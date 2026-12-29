// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in source code must reproduce the above copyright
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
//   Source/OpenSim.Services.Connectors/Hypergrid/GatekeeperServiceConnector.cs (49, 73-159, 218-347)
//   Source/OpenSim.Framework/WebUtil.cs (211-222, 278-302; read, not copied)
//   Source/OpenSim.Framework.Servers/BaseOpenSimServer.cs (72-73, 103-105; read, not copied)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The gatekeeper connector's outbound half (Q37a2a): the two XML-RPC calls
//! `GatekeeperServiceConnector` makes to a **remote** grid, and the reply reads
//! they make. [`super::gatekeeper`] is the other half of the same class — the
//! two methods this grid answers on `/` when `[GatekeeperService]` is
//! configured.
//!
//! [`link_region`] posts `link_region` to a region's `ServerURI` and reads the
//! seven `out` parameters back (`GatekeeperServiceConnector.cs` 73–159);
//! [`get_hyperlink_region`] posts `get_region` to a gatekeeper and rebuilds a
//! [`GridRegion`] from the reply (218–347). [`super::hypergrid_linker`] is the
//! first's caller (`HypergridLinker.cs` 201 and 363). Nothing calls the second
//! yet: at the pin its live callers are the region's own hypergrid modules,
//! `HGLureModule.cs` 232 and `HGEntityTransferModule.cs` 217 and 604, and the
//! login service's teleport-destination read of it (`LLLoginService.cs` 939)
//! sits inside the commented-out `FindForeignRegion` at 916–945.
//!
//! # The pin's quirks, reproduced rather than repaired
//!
//! * **`return true` sits outside `if (success)`** (158). A remote grid that
//!   answers `result` false makes [`link_region`] return `linked: true`, with
//!   the seven defaults and an empty `reason` — the caller's own
//!   `regionID.IsZero()` test (`HypergridLinker.cs` 204 and 366) is what
//!   catches it, and in the `RegionURI` form the warning it logs carries that
//!   empty reason.
//! * **`(Hashtable)response.Value` is outside the try** (115, 257). A reply
//!   whose value is not a struct throws `InvalidCastException` into the
//!   connector's caller instead of landing in either catch, so
//!   [`ConnectorError::NotATable`] is a refusal neither contact reason ever
//!   becomes.
//! * **A throw aborts the rest of the reads.** Every member read inside the
//!   `try` (120–148, 262–332) is in one block, so a bad `handle` at 128 leaves
//!   `region_image`, `external_name`, `size_x` and `size_y` at their defaults
//!   rather than read, and the call answers the parse reason.
//! * **A failed `TryParse` writes its zero.** `Int32.TryParse`'s documented
//!   contract sets its out parameter to zero when the conversion fails, so a
//!   bad `size_x` at 143 resets the 256 default from 80 to 0 rather than
//!   leaving it standing. [`try_parse_i32`] answers the zero for the same
//!   reason. `Boolean.TryParse` and `UUID.TryParse` write the value their
//!   caller's local already held (120 and 75 initialise `success` to false and
//!   `regionID` to the zero UUID), so for those two the write is not observable
//!   and [`dotnet_bool_parse`]'s false and [`crate::dotnet::parse_uuid`]'s
//!   None both leave the default.
//! * **The message precedence runs before the success branch** (265–270), so
//!   the null-region answer carries a message and the reply's own `message`
//!   member outranks both defaults.
//! * **`internal_port` fixes the address** (320–326): `new
//!   IPEndPoint(IPAddress.Parse("0.0.0.0"), p)` keeps the port and discards the
//!   address, which is why [`GridRegion`] carries a port and not an endpoint.
//!
//! # Three departures, each recorded
//!
//! * **The reply is bounded at [`HYPERGRID_REPLY_CAP`], 64 KiB**, where the
//!   pin's client allows `MaxResponseContentBufferSize = 250 * 1024 * 1024`
//!   (`WebUtil.cs` 298). These replies are a handful of members; the largest
//!   `fixtures/hg-baseline/baselines.json` carries is 807 bytes. A refusal
//!   answers the contact failure the pin's own buffer overflow would — .NET
//!   throws inside `XmlRpcRequest.Send`, and 101–106 catches that — reported
//!   under `hypergrid.reply-bytes`.
//! * **TLS verification stays on.** `BaseOpenSimServer.cs` 72–73 defaults
//!   `NoVerifyCertChain` and `NoVerifyCertHostname` to `true` and 103–105 reads
//!   both from the startup config, so the pin's Robust accepts any certificate
//!   and any hostname on every outbound HTTPS call it makes through `WebUtil`,
//!   the hypergrid connector included. Ferroan's reqwest clients verify.
//!   Nothing downstream depends on the pin's default — it is the server's own
//!   trust of a remote grid it initiates — so the port does not carry it; the
//!   departure is recorded beside the redirect hole in `docs/tranquillity-bugs/`.
//! * **Redirects are followed at the pin's ten, but the method is not
//!   downgraded.** `WebUtil.cs` 213–214 sets `AllowAutoRedirect` with
//!   `MaxAutomaticRedirections = 10` on the shared handler, and
//!   [`connector_http`] reproduces the ten. .NET's `HttpClient` re-issues a
//!   301 or 302 from a POST as a GET with no body; reqwest's policy re-sends
//!   the method and the body. No recording carries a redirect, so the
//!   difference is witnessed by no capture and is called out here rather than
//!   reconciled.
//!
//! That a remote grid can redirect this server to an address inside its own
//! network follows from the first of those two and goes into
//! `docs/tranquillity-bugs/` and the item's open points; Ferroan keeps the
//! pin's behaviour there until the maintainer decides otherwise.
//!
//! # Not ported
//!
//! `GetMapImage` (161–216) downloads the remote map tile, decodes it with
//! SkiaSharp, re-encodes it as a JPEG and stores it as an asset, which needs an
//! `IAssetService` the grid service does not hold. The arm the pin answers when
//! it has none — `m_AssetService == null` (163–167) — is [`map_image`], and
//! [`HG_MAP_IMAGE`] is the placeholder UUID it returns. `[GridService]
//! AssetService` empty, the default, is that arm.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use ferroan_diag::{self, Kind};
use ferroan_http::{ReplyBody, XmlValue, parse_response, serialize_call};
use uuid::Uuid;

use super::gatekeeper::REGION_SIZE;
use super::wire::{GridRegion, server_uri_setter};

/// `WebUtil.GetNewGlobalHttpClient(10000)` at 98 and 240: the pin's fixed
/// deadline on both calls, whose `Timeout` is
/// `TimeSpan.FromMilliseconds(timeout)` (`WebUtil.cs` 297). It covers the body
/// read and not only the headers, so a remote grid that answers headers and
/// then holds the connection open ends at the deadline with nothing left
/// running. The handler's `ConnectTimeout` of 120 s (`WebUtil.cs` 216) never
/// fires first, so it has no bound of its own here.
pub const HYPERGRID_CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// `docs/LIMITS.md`'s `hypergrid.reply-bytes`: 64 KiB, against the pin's 250
/// MiB. The bound is on what one call buffers, and every member a reply carries
/// is bounded by it.
pub const HYPERGRID_REPLY_CAP: usize = 64 * 1024;

/// `WebUtil.cs` 214's `MaxAutomaticRedirections`, reproduced at
/// [`connector_http`]. The pin's own value and not a Ferroan bound, so it
/// carries no limit id; the hole it opens is recorded in
/// `docs/tranquillity-bugs/`.
pub const HYPERGRID_REDIRECTS: usize = 10;

/// `m_HGMapImage = new UUID("00000000-0000-1111-9999-000000000013")` (49), the
/// map tile placeholder [`map_image`] answers.
pub const HG_MAP_IMAGE: &str = "00000000-0000-1111-9999-000000000013";

/// The method `link_region` names (93).
pub const LINK_REGION_METHOD: &str = "link_region";

/// The method `get_region` names (235).
pub const GET_REGION_METHOD: &str = "get_region";

/// The four fixed texts the pin's own catches and defaults write, verbatim.
pub const CONTACT_FAILED_LINK: &str = "Error contacting remote server";
pub const CONTACT_FAILED_GET: &str = "Error contacting grid.";
pub const PARSE_FAILED_LINK: &str = "Error parsing return arguments";
pub const PARSE_FAILED_GET: &str = "Error parsing response from grid.";

/// `"The teleport destination could not be found."` (270), with the pin's own
/// comment beside it: probably the destination grid is old and does not send
/// `message`, and the most common problem is that the region is unavailable.
pub const NO_DESTINATION: &str = "The teleport destination could not be found.";

/// The connector's future, the shape [`GatekeeperSender::send`] returns.
pub type ConnectorFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Why a send could not answer. Both variants land in the one catch the pin's
/// two contact paths make (101–106, 243–248), because .NET's `HttpClient`
/// throws its own `InvalidOperationException` when a reply passes
/// `MaxResponseContentBufferSize` and that throw is inside the same `try`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SendFailure {
    /// The send timed out at [`HYPERGRID_CALL_TIMEOUT`], the transport failed,
    /// the status was outside 2xx, or the reply could not be parsed.
    #[error("the send could not be completed")]
    Transport,
    /// The reply was past [`HYPERGRID_REPLY_CAP`], reported under
    /// `hypergrid.reply-bytes`.
    #[error("the reply is past the bound")]
    ReplyLimit,
}

/// The refusals the connector does not catch, because the pin does not.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConnectorError {
    /// `(Hashtable)response.Value` at 115 and 257 threw
    /// `InvalidCastException`: the reply's value is not a struct. `found` is
    /// the CLR type name the deserializer gives it, which is what .NET's cast
    /// message quotes.
    #[error("the reply's value is a {found}, not a table")]
    NotATable { found: String },
    /// The reply could not be parsed at all, which at the pin is the throw
    /// `XmlRpcRequest.Send` makes inside the same `try` (101–106, 243–248).
    /// `found` is the reader's own text.
    #[error("the reply could not be read: {found}")]
    Unreadable { found: String },
}

/// The transport [`link_region`] and [`get_hyperlink_region`] go through.
///
/// The caller holds this rather than a `reqwest::Client` so a test can record
/// the requests the two make instead of making them, the way
/// [`crate::login::god_kill::GodKillSender`] carries the god-kill: the URL is a
/// remote grid's `ServerURI` out of a database row, so no unit test can point
/// it at anything real. [`send`] stays the only production implementation and
/// the blanket impl below is the only other.
pub trait GatekeeperSender: Send + Sync {
    /// One POST of `body` to `url`, answering the reply's bytes.
    fn send<'a>(
        &'a self,
        url: &'a str,
        body: &'a [u8],
    ) -> ConnectorFuture<'a, Result<Vec<u8>, SendFailure>>;
}

impl GatekeeperSender for reqwest::Client {
    fn send<'a>(
        &'a self,
        url: &'a str,
        body: &'a [u8],
    ) -> ConnectorFuture<'a, Result<Vec<u8>, SendFailure>> {
        Box::pin(send(self, url, body))
    }
}

/// The client both calls go through: the pin's shared handler's redirect rule
/// (`WebUtil.cs` 213–214) and nothing else.
///
/// `AutomaticDecompression = None` (215) and `UseCookies = false` (218) are
/// reqwest's defaults already, and the pin's `ExpectContinue` (300) is not set,
/// so none of the three needs saying. The per-call deadline is on the request
/// rather than the client because the pin builds a client per call (98, 240)
/// and reqwest's client-level timeout would outlive it. The certificate
/// verification the pin turns off by default is not turned off here; see the
/// module doc.
pub fn connector_http() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(HYPERGRID_REDIRECTS))
        .build()
}

/// The production send: the request posted as XML-RPC, the reply bounded while
/// it streams and the status checked before the body is read, the way
/// `EnsureSuccessStatusCode` does inside `XmlRpcRequest.Send`.
pub async fn send(http: &reqwest::Client, url: &str, body: &[u8]) -> Result<Vec<u8>, SendFailure> {
    let response = match http
        .post(url)
        .timeout(HYPERGRID_CALL_TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "text/xml")
        .body(body.to_vec())
        .send()
        .await
    {
        Ok(response) => response,
        // 101–106 and 243–248: the pin logs the exception text at debug and
        // carries no URL into it, and reqwest's `Display` does, so the URL is
        // dropped here as `without_url` does for the login's sends.
        Err(error) => {
            tracing::debug!(
                "[GATEKEEPER SERVICE CONNECTOR]: Exception {}",
                error.without_url()
            );
            return Err(SendFailure::Transport);
        }
    };
    if !response.status().is_success() {
        // `Send` throws on a non-success status inside the same `try`, so the
        // pin answers its contact failure here too. The pin logs no exception
        // line on that path, so this line is the port's own diagnostic after
        // it and carries the URL the pin's failure log does not.
        tracing::debug!(
            "[GATEKEEPER SERVICE CONNECTOR]: Exception the gatekeeper at {url} answered status {}",
            response.status().as_u16()
        );
        return Err(SendFailure::Transport);
    }
    let mut bytes = Vec::new();
    let mut response = response;
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) => {
                tracing::debug!(
                    "[GATEKEEPER SERVICE CONNECTOR]: Exception {}",
                    error.without_url()
                );
                return Err(SendFailure::Transport);
            }
        };
        let next = bytes.len().saturating_add(chunk.len());
        if next > HYPERGRID_REPLY_CAP {
            refuse_reply_limit(next as u64);
            return Err(SendFailure::ReplyLimit);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// The bound report, so a refusal leaves a readout under its own id.
fn refuse_reply_limit(observed: u64) {
    ferroan_diag::refuse(
        ferroan_diag::HYPERGRID_REPLY_BYTES,
        Kind::Hard,
        HYPERGRID_REPLY_CAP as u64,
        observed,
        "hypergrid connector",
    );
}

/// The `link_region` parameter table (83–84): one struct with one member,
/// `region_name`, the region's own name as the linker wrote it.
///
/// The pin's is a live `Hashtable`, whose enumeration order .NET randomizes per
/// process, and its writer is not source at the pin — `xmlrpc.dll` ships as a
/// prebuilt library under `Library/`. The captured bodies cannot tell an order
/// apart, because each carries this one member; the writer writes them in
/// ordinal order, which is the rule the reply side's captures record.
///
/// `None` is the pin's null and not an absent member: 84 assigns
/// `info.RegionName` whatever it holds, and `fixtures/grid/linker.json` records
/// the two spellings the writer gives it — `<value />` for the null the
/// preferred `link-region` form leaves (steps 13 and 19) and `<string />` for
/// the empty string the deprecated form and every link-file section pass (the
/// sixteen bodies behind them). Collapsing the null to the empty string, as
/// this used to, writes the second spelling for both and leaves eighteen of the
/// capture's twenty-three bodies differing in that one member (Q37a2b's finding
/// 4).
pub fn link_region_params(region_name: Option<&str>) -> Vec<XmlValue> {
    vec![XmlValue::struct_of(vec![(
        "region_name".to_owned(),
        match region_name {
            Some(name) => XmlValue::Text(name.to_owned()),
            None => XmlValue::Nil,
        },
    )])]
}

/// The `get_region` parameter table (220–227): `region_uuid` always, and
/// `agent_id` with `agent_home_uri` only when the agent is not the zero UUID,
/// the URI sent only when it is not null. The pin's order in the initializer is
/// the one written here; the hashtable's own enumeration order is not the
/// writer's, as [`link_region_params`] records.
pub fn get_region_params(
    region_id: Uuid,
    agent_id: Uuid,
    agent_home_uri: Option<&str>,
) -> Vec<XmlValue> {
    let mut members = vec![(
        "region_uuid".to_owned(),
        XmlValue::Text(region_id.to_string()),
    )];
    if !agent_id.is_nil() {
        members.push(("agent_id".to_owned(), XmlValue::Text(agent_id.to_string())));
        if let Some(uri) = agent_home_uri {
            members.push(("agent_home_uri".to_owned(), XmlValue::Text(uri.to_owned())));
        }
    }
    vec![XmlValue::struct_of(members)]
}

/// The seven `out` parameters of `LinkRegion` (73), as one value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteLink {
    /// `regionID`, the zero UUID until a successful reply replaces it (75).
    pub region_id: Uuid,
    /// `realHandle`, the origin's coordinates, which the linker stores as
    /// `RegionSecret` (`HypergridLinker.cs` 234).
    pub handle: u64,
    /// `externalName`, the name the remote grid gives the region (78).
    pub external_name: String,
    /// `imageURL`, the remote map tile's URL (76).
    pub image_url: String,
    /// `reason`, the pin's own failure text or the empty string (79).
    pub reason: String,
    /// `sizeX`, `(int)Constants.RegionSize` until a reply replaces it (80).
    pub size_x: i32,
    /// `sizeY`, as `size_x` (81).
    pub size_y: i32,
}

impl RemoteLink {
    /// The defaults 75–81 assign before the send.
    fn defaults() -> Self {
        Self {
            region_id: Uuid::nil(),
            handle: 0,
            external_name: String::new(),
            image_url: String::new(),
            reason: String::new(),
            size_x: REGION_SIZE,
            size_y: REGION_SIZE,
        }
    }
}

/// What [`link_region`] answered: its bool and its seven outs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkReport {
    /// The pin's bool. **True does not mean the link worked** — 156's
    /// `return true` is outside `if (success)`, so a remote grid that answers
    /// `result` false still answers true here.
    pub linked: bool,
    /// The seven outs as they stand when it answers.
    pub link: RemoteLink,
}

/// `LinkRegion` (73–159): post `link_region` to `server_uri` with `region_name`
/// as its one member, and read the reply into the seven outs.
///
/// `region_name` is `None` for the pin's null, which goes out as `<value />`
/// rather than as an empty `<string />`; [`link_region_params`] names the two
/// captures.
pub async fn link_region(
    sender: &dyn GatekeeperSender,
    server_uri: &str,
    region_name: Option<&str>,
) -> Result<LinkReport, ConnectorError> {
    let mut link = RemoteLink::defaults();
    tracing::debug!("[GATEKEEPER SERVICE CONNECTOR]: Linking to {server_uri}");
    let body = serialize_call(LINK_REGION_METHOD, &link_region_params(region_name));
    let reply = match sender.send(server_uri, &body).await {
        Ok(reply) => reply,
        Err(failure) => {
            // 101–106: the contact failure, with the defaults standing.
            tracing::debug!("[GATEKEEPER SERVICE CONNECTOR]: Exception {failure}");
            link.reason = CONTACT_FAILED_LINK.to_owned();
            return Ok(LinkReport {
                linked: false,
                link,
            });
        }
    };
    let members = match read_reply(&reply) {
        Reply::Fault(message) => {
            // 108–113: the fault's own text is the reason.
            tracing::error!(
                "[GATEKEEPER SERVICE CONNECTOR]: remote call returned an error: {message}"
            );
            link.reason = message;
            return Ok(LinkReport {
                linked: false,
                link,
            });
        }
        Reply::Table(members) => members,
        Reply::NotATable(found) => return Err(ConnectorError::NotATable { found }),
        Reply::Unreadable(found) => {
            tracing::debug!(
                "[GATEKEEPER SERVICE CONNECTOR]: Exception the reply could not be read ({found})"
            );
            link.reason = CONTACT_FAILED_LINK.to_owned();
            return Ok(LinkReport {
                linked: false,
                link,
            });
        }
    };
    // 118–150: one block, so a throw abandons the reads after it.
    match read_link_table(&members, &mut link) {
        Ok(()) => {}
        Err(found) => {
            // The pin logs `e.StackTrace` here (154), which Rust has no
            // equivalent of; the reason it writes into `reason` is what the
            // caller sees and what this logs in its place.
            tracing::error!(
                "[GATEKEEPER SERVICE CONNECTOR]: Got exception while parsing hyperlink response \
                 while casting a member ({found})"
            );
            link.reason = PARSE_FAILED_LINK.to_owned();
            return Ok(LinkReport {
                linked: false,
                link,
            });
        }
    }
    // 156: outside `if (success)`, so a false `result` still answers true.
    Ok(LinkReport { linked: true, link })
}

/// The seven reads 120–148 make, in the pin's order. An `Err` is a cast the
/// pin's `try` catches, and it abandons the reads after it.
fn read_link_table(members: &[(String, XmlValue)], link: &mut RemoteLink) -> Result<(), String> {
    if !bool_member(members, "result")? {
        // 122: nothing inside the `if (success)` block runs, and the defaults
        // stand.
        return Ok(());
    }
    if let Some(text) = string_member(members, "uuid")? {
        // 124: `UUID.TryParse` leaves the zero standing on a failure, which is
        // what `regionID` already holds. The grammar is
        // [`crate::dotnet::parse_uuid`]'s, the pin's measured rule and not
        // Rust's `Uuid::parse_str`.
        if let Some(id) = crate::dotnet::parse_uuid(&text) {
            link.region_id = id;
        }
    }
    if let Some(text) = string_member(members, "handle")? {
        // 126–130: `Convert.ToUInt64` throws on a text that is not a plain
        // non-negative integer, and the throw is what 151–156 catches.
        link.handle = try_parse_u64(&text).ok_or_else(|| "handle".to_owned())?;
    }
    if let Some(text) = string_member(members, "region_image")? {
        link.image_url = text;
    }
    if let Some(text) = string_member(members, "external_name")? {
        link.external_name = text;
    }
    if let Some(text) = string_member(members, "size_x")? {
        link.size_x = try_parse_i32(&text);
    }
    if let Some(text) = string_member(members, "size_y")? {
        link.size_y = try_parse_i32(&text);
    }
    Ok(())
}

/// What [`get_hyperlink_region`] answered: the region or null, and the `out
/// message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HyperlinkRegion {
    /// The [`GridRegion`] 274–332 builds, or `None` on the four paths that
    /// answer null (247, 254, 343, 346).
    pub region: Option<GridRegion>,
    /// The `out message`: the reply's own member when it carries one, `None`
    /// when the lookup succeeded and the pin's teleport text when it did not
    /// (265–270).
    pub message: Option<String>,
}

/// `GetHyperlinkRegion` (218–347): post `get_region` to `server_uri` and
/// rebuild a [`GridRegion`] from the reply.
pub async fn get_hyperlink_region(
    sender: &dyn GatekeeperSender,
    server_uri: &str,
    region_id: Uuid,
    agent_id: Uuid,
    agent_home_uri: Option<&str>,
) -> Result<HyperlinkRegion, ConnectorError> {
    tracing::debug!("[GATEKEEPER SERVICE CONNECTOR]: contacting {server_uri}");
    let body = serialize_call(
        GET_REGION_METHOD,
        &get_region_params(region_id, agent_id, agent_home_uri),
    );
    let reply = match sender.send(server_uri, &body).await {
        Ok(reply) => reply,
        Err(failure) => {
            tracing::debug!("[GATEKEEPER SERVICE CONNECTOR]: Exception {failure}");
            return Ok(HyperlinkRegion {
                region: None,
                message: Some(CONTACT_FAILED_GET.to_owned()),
            });
        }
    };
    let members = match read_reply(&reply) {
        Reply::Fault(message) => {
            tracing::error!(
                "[GATEKEEPER SERVICE CONNECTOR]: remote call returned an error: {message}"
            );
            return Ok(HyperlinkRegion {
                region: None,
                message: Some(CONTACT_FAILED_GET.to_owned()),
            });
        }
        Reply::Table(members) => members,
        Reply::NotATable(found) => return Err(ConnectorError::NotATable { found }),
        Reply::Unreadable(found) => {
            tracing::debug!(
                "[GATEKEEPER SERVICE CONNECTOR]: Exception the reply could not be read ({found})"
            );
            return Ok(HyperlinkRegion {
                region: None,
                message: Some(CONTACT_FAILED_GET.to_owned()),
            });
        }
    };
    // 262–270: the `result` read and the message precedence, both before the
    // success branch, and both inside the one `try` whose catch at 339–344
    // overwrites the message with the parse text.
    let success = match bool_member(&members, "result") {
        Ok(success) => success,
        Err(found) => return parse_failure(found),
    };
    let message = match string_member(&members, "message") {
        Ok(Some(text)) => Some(text),
        Ok(None) if success => None,
        Ok(None) => Some(NO_DESTINATION.to_owned()),
        Err(found) => return parse_failure(found),
    };
    if !success {
        // 346: the region is null and the message stands as the precedence
        // chose. The ten reads below never run, so a member that would have
        // thrown is not read and does not.
        return Ok(HyperlinkRegion {
            region: None,
            message,
        });
    }
    // 272–332: `new GridRegion()` and the ten reads onto it, in the pin's
    // order, one `try` block.
    let mut region = GridRegion::blank();
    if let Err(found) = read_hyperlink_region(&members, &mut region) {
        return parse_failure(found);
    }
    Ok(HyperlinkRegion {
        region: Some(region),
        message,
    })
}

/// The catch at 339–344: the log the pin makes with `e.StackTrace`, which Rust
/// has no equivalent of, and the message it overwrites the precedence with.
fn parse_failure(found: String) -> Result<HyperlinkRegion, ConnectorError> {
    tracing::error!(
        "[GATEKEEPER SERVICE CONNECTOR]: Got exception while parsing hyperlink response \
         while casting a member ({found})"
    );
    Ok(HyperlinkRegion {
        region: None,
        message: Some(PARSE_FAILED_GET.to_owned()),
    })
}

/// The ten reads 276–332 make onto `region`, in the pin's order. An `Err` is
/// a cast the pin's `try` catches, and it abandons the reads after it.
fn read_hyperlink_region(
    members: &[(String, XmlValue)],
    region: &mut GridRegion,
) -> Result<(), String> {
    if let Some(text) = string_member(members, "uuid")? {
        // 276: `UUID.TryParse` leaves the zero standing on a failure, under
        // [`crate::dotnet::parse_uuid`]'s grammar — the pin's measured rule
        // and not Rust's `Uuid::parse_str`.
        if let Some(id) = crate::dotnet::parse_uuid(&text) {
            region.region_id = id;
        }
    }
    if let Some(text) = string_member(members, "x")? {
        region.region_loc_x = try_parse_i32(&text);
    }
    if let Some(text) = string_member(members, "y")? {
        region.region_loc_y = try_parse_i32(&text);
    }
    if let Some(text) = string_member(members, "size_x")? {
        region.region_size_x = try_parse_i32(&text);
    }
    if let Some(text) = string_member(members, "size_y")? {
        region.region_size_y = try_parse_i32(&text);
    }
    if let Some(text) = string_member(members, "region_name")? {
        region.region_name = Some(text);
    }
    if let Some(text) = string_member(members, "hostname")? {
        region.external_host_name = Some(text);
    }
    if let Some(text) = string_member(members, "http_port")? {
        // 313–319: `UInt32.TryParse`, so the value is unsigned and takes the
        // probed sign rule: a leading `+` parses, and a negative non-zero
        // magnitude and an overflow fail it into the zero.
        region.http_port = try_parse_u32(&text);
    }
    if let Some(text) = string_member(members, "internal_port")? {
        // 320–326: `Int32.TryParse` into an `IPEndPoint` whose address is
        // fixed at `0.0.0.0`, so only the port survives.
        region.internal_end_point_port = Some(try_parse_i32(&text));
    }
    if let Some(text) = string_member(members, "server_uri")? {
        // 328–332: the property setter appends the slash.
        region.server_uri = Some(server_uri_setter(Some(&text)));
    }
    Ok(())
}

/// `m_HGMapImage` (49), the map tile a linked region's `TerrainImage` carries
/// when the connector has no asset service (163–167).
pub fn map_image() -> Uuid {
    // A parse of the literal above rather than a `from_u128`, so the constant
    // stays the spelling the pin writes. The workspace denies `unwrap` outside
    // tests, and a silent nil fallback would store the map tile under the id of
    // no region; the constant is a literal this module holds, so the error arm
    // is unreachable and answers the nil the out default carries.
    match Uuid::parse_str(HG_MAP_IMAGE) {
        Ok(id) => id,
        Err(_) => Uuid::nil(),
    }
}

/// The reply's shape, as the connector's two reads tell it apart.
enum Reply {
    /// A fault, which `IsFault` (107, 251) answers before the cast.
    Fault(String),
    /// The value the reply carries, which the cast at 115 and 257 requires to
    /// be a table. The members keep the wire order; every read below looks a
    /// name up, so the order is not observable.
    Table(Vec<(String, XmlValue)>),
    /// A value that is not a table: the `InvalidCastException` the cast throws,
    /// which propagates because the pin's cast sits outside its `try`.
    NotATable(String),
    /// An unparseable reply: the throw `XmlRpcRequest.Send` makes, which the
    /// contact catch at 101–106 and 243–248 takes.
    Unreadable(String),
}

/// [`ferroan_http::parse_response`] and the fault rule it carries: a struct of
/// exactly two members, `faultCode` an integer and `faultString` a string, is
/// the pin's `IsFault` and not a parameter.
fn read_reply(bytes: &[u8]) -> Reply {
    match parse_response(bytes) {
        Ok(ReplyBody::Fault { message, .. }) => Reply::Fault(message),
        Ok(ReplyBody::Param(XmlValue::Struct(members))) => Reply::Table(
            members
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        ),
        Ok(ReplyBody::Param(value)) => Reply::NotATable(value.clr_type().to_owned()),
        Err(error) => Reply::Unreadable(error.to_string()),
    }
}

/// The read `(string)hash[name]` makes (126, 133, 137, 262–332). An absent key
/// and a `<nil/>` member are both the CLR null the pin's `!= null` tests see,
/// so both answer `None`; a string member answers its text; and a member of any
/// other type is the `InvalidCastException` the cast throws, which the Err
/// carries by the CLR type name .NET's message quotes.
fn string_member(members: &[(String, XmlValue)], name: &str) -> Result<Option<String>, String> {
    let Some(value) = members.iter().find(|(key, _)| key == name).map(|(_, v)| v) else {
        return Ok(None);
    };
    match value {
        XmlValue::Nil => Ok(None),
        XmlValue::Text(text) => Ok(Some(text.clone())),
        other => Err(other.clr_type().to_owned()),
    }
}

/// `Boolean.TryParse((string)hash[name], out success)` (121, 263). The cast
/// throws on a member that is not a string and a null reads as false, which is
/// what `Boolean.TryParse(null, …)` answers.
fn bool_member(members: &[(String, XmlValue)], name: &str) -> Result<bool, String> {
    match string_member(members, name)? {
        Some(text) => Ok(dotnet_bool_parse(&text)),
        None => Ok(false),
    }
}

/// `Boolean.TryParse`'s grammar, the probed boolean rule: NUL and every
/// `White_Space` character trimmed from both ends in any interleaving, the
/// words `true` and `false` in any case, and nothing else.
/// [`crate::dotnet::parse_bool`] carries it, the round-8 probe in
/// `docs/found/Q33d.md` measured it on the .NET 10 the pin ships, and Q693's
/// 22 December probe adds that the trim is `TryParse`'s own — `Nwc.XmlRpc`
/// 1.10.0.4 trims no string member. A failure answers the false the out
/// parameter carries, which is what the pin assigns.
fn dotnet_bool_parse(text: &str) -> bool {
    crate::dotnet::parse_bool(text).unwrap_or(false)
}

/// `Int32.TryParse` (143, 147, 281–299): the pin's probed integer grammar —
/// the six whitespaces U+0009 through U+000D and U+0020 at the head, a
/// trailing NUL after the digits and the trailing whitespace again, one
/// optional sign, ASCII digits and nothing else, in the i32 range — which
/// [`crate::dotnet::parse_i32`] carries and the pin's own
/// `PGSQLManager.CreateParameterValue` recorded for twenty spellings in
/// `fixtures/friends/dotnet-parse.json`, the round-8 probe in
/// `docs/found/Q33d.md` widening the refusal to every white-space character
/// outside the six. A failure answers the zero the out parameter carries,
/// which is what the pin assigns.
fn try_parse_i32(text: &str) -> i32 {
    crate::dotnet::parse_i32(text).unwrap_or(0)
}

/// `UInt32.TryParse` (316): [`try_parse_i32`]'s edges to the u32 range, with
/// the unsigned sign rule the probe records — a leading `+` answers, and a
/// leading `-` only on a value of zero — and a failure again answering the
/// zero the out parameter carries.
fn try_parse_u32(text: &str) -> u32 {
    crate::dotnet::parse_u32(text).unwrap_or(0)
}

/// `Convert.ToUInt64` (128), which throws instead of answering a zero: an `Err`
/// is the throw 151–156 catches. The edges are [`crate::dotnet::parse_u64`]'s,
/// the same probed rule to the u64 width.
fn try_parse_u64(text: &str) -> Option<u64> {
    crate::dotnet::parse_u64(text)
}

#[cfg(test)]
mod tests;
