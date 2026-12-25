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
//   Source/OpenSim.Services.HypergridService/GatekeeperService.cs
//   Source/OpenSim.Server.Handlers/Hypergrid/HypergridHandlers.cs
//   Source/OpenSim.Server.Handlers/Hypergrid/GatekeeperServerConnector.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The gatekeeper's server half (Q37a2a): the two methods `ferroan-robust`
//! answers on `/` when `[GatekeeperService]` is configured, and the service
//! behind them.
//!
//! `GatekeeperServerConnector.cs` 56–61 loads the service from the
//! `[GatekeeperService]` `LocalServiceModule` entry and throws without it
//! (64–65), and 89–90 register the pair —
//! `AddXmlRPCHandler("link_region", hghandlers.LinkRegionRequest, false)` and
//! the same for `"get_region"` — into the one dictionary every connector
//! writes, which [`crate::root::RootTable`] is. This module carries
//! `GatekeeperService`'s constructor (78–213), `LinkLocalRegion` (234–282) and
//! `GetHyperlinkRegion` (284–324), and `HypergridHandlers.LinkRegionRequest`
//! (111–145), `GetRegion` (147–158) and `GetRegionCore` (160–200) over them.
//!
//! Three departures, each recorded:
//!
//! * **The DNS resolution the constructor makes is not made.** The pin builds
//!   `m_gatekeeperHost = new OSHHTPHost(externalName, true)` and throws
//!   `"GatekeeperURI is invalid"` when the host does not resolve (119–124).
//!   Ferroan parses and decides, as [`ferroan_config::grid_info`] already does
//!   for the same constructor, so a URI that parses starts here and a URI that
//!   does not still throws.
//! * **The trust authenticator is inert.** `HypergridHandlers.Refused` (82–94)
//!   refuses a caller only with `AuthType = TrustedGridAuthentication`
//!   configured, and `TrustedHypergridHooks.Classify` (117, 151) is the
//!   trusted-hypergrid classification the row records as inert until HG1a. No
//!   `Refusal()` (96–104) case therefore exists here, and none can.
//! * **The section list is the gatekeeper's own.** `GatekeeperService` reads
//!   `GatekeeperURI` and `GatekeeperURIAlias` over
//!   `["Const, Startup", "Hypergrid", "GatekeeperService"]` (121, 133), which
//!   is not `GridInfo`'s `["Const", "Startup", "Hypergrid"]`; the two reads are
//!   independent at the pin and stay independent here. `"Const, Startup"` is
//!   one string no parsed ini holds, as `open.rs` records for the same quirk.
//!
//! The arrival side — `LoginAgent` (327) with the foreign-verify egress check
//! at 647 and the `[Hypergrid] AllowPrivateGrids` list it reads — is Q37b1's.

use std::sync::{Arc, Mutex};

use ferroan_config::Config;
use ferroan_config::grid_info::{HostUri, Parsed};
use ferroan_http::XmlValue;
use uuid::Uuid;

use crate::dotnet::{parse_uuid, parse_uuid_ctor};
use crate::regions::RegionStore;
use crate::root::{RootCall, RootTable, RootXmlRpcMethod};

use super::open::parse_bool;
use super::service::{GridClock, GridService, GridServiceError};
use super::wire::{GridRegion, uints_to_long};

/// `Constants.RegionSize`: the size every default in `LinkLocalRegion` (234)
/// carries before a region is found, the size the reply names when it is, and
/// the size [`super::gatekeeper_connector::RemoteLink`]'s `size_x` and `size_y`
/// start at before a remote grid answers (`GatekeeperServiceConnector.cs`
/// 80–81). One constant for both halves, because the pin reads the same one.
pub(crate) const REGION_SIZE: i32 = 256;

/// `string[] sections = new string[] { "Const, Startup", "Hypergrid",
/// "GatekeeperService" }` (`GatekeeperService.cs` 114), read again at 128 for
/// the alias list.
const GATEKEEPER_SECTIONS: [&str; 3] = ["Const, Startup", "Hypergrid", "GatekeeperService"];

/// `Util.GetConfigVarFromSections` (`Util.cs` 2154–2174) over the three
/// sections: a present section answers its key — an empty value included, which
/// overwrites what an earlier section found — and an absent section or key
/// leaves the value standing, so the last present section wins.
fn from_sections<'a>(config: &'a Config, key: &str) -> Option<&'a str> {
    GATEKEEPER_SECTIONS
        .iter()
        .filter_map(|section| config.get(section, key))
        .next_back()
}

/// The three throws `GatekeeperService`'s constructor makes (95–96, 106–107,
/// 123). The text is the pin's own.
#[derive(Debug, thiserror::Error)]
pub enum GatekeeperError {
    #[error("No section GatekeeperService in config file")]
    NoSection,
    #[error("Incomplete specifications, Gatekeeper Service cannot function.")]
    Incomplete,
    #[error("GatekeeperURI is invalid")]
    InvalidGatekeeperUri,
    /// `GetBoolean` on a key whose value is not `true` or `false`, which the
    /// pin throws `ArgumentException` for; the probed acceptance is
    /// `open.rs`'s `parse_bool`.
    #[error("grid configuration: {0}")]
    Config(String),
    /// A store refusal on a lookup the pin does not catch, which reaches the
    /// handler's catch as the pin's database exception does.
    #[error(transparent)]
    Store(#[from] GridServiceError),
}

/// `LinkLocalRegion`'s eight `out` parameters (234), as one value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalLink {
    /// `regionID`: the zero UUID until a region is found.
    pub region_id: Uuid,
    /// `regionHandle`: zero until a region is found, then the row's
    /// `regionHandle` cell, which `RegionInfo2RegionData` (`GridService.cs`
    /// 755) writes from the row's own two position values.
    pub handle: u64,
    /// `sizeX` and `sizeY`: 256 until a region is found.
    pub size_x: i32,
    pub size_y: i32,
    /// `externalName`: the gatekeeper URL, plus a space and the name when the
    /// name is not empty (240).
    pub external_name: String,
    /// `imageURL`: empty until a region is found (241).
    pub region_image: String,
    /// `success` (234's return).
    pub success: bool,
    /// `reason`: set on the two refusals and by the caller's own checks; the
    /// reply document never carries it (`HypergridHandlers.cs` 132–139).
    pub reason: String,
}

impl LocalLink {
    /// The eight assignments the method makes before it looks anything up
    /// (236–242).
    fn defaults(gatekeeper_url: &str, region_name: &str) -> Self {
        Self {
            region_id: Uuid::nil(),
            handle: 0,
            size_x: REGION_SIZE,
            size_y: REGION_SIZE,
            external_name: if !region_name.is_empty() {
                format!("{gatekeeper_url} {region_name}")
            } else {
                gatekeeper_url.to_owned()
            },
            region_image: String::new(),
            success: false,
            reason: String::new(),
        }
    }
}

/// `GatekeeperService` (78–213) over the grid service this process already
/// opened. The pin's fields are `static` and shared by every instance, the
/// first instance setting them; one process holds one grid service and one
/// gatekeeper, so the configuration lives on the value and the one piece of
/// mutable state — `m_DefaultGatewayRegion`, which `LinkLocalRegion` assigns at
/// 253 — sits behind a mutex in the same shape.
pub struct Gatekeeper<D: RegionStore + ?Sized, C: GridClock> {
    /// `m_ScopeID` (109–110): `UUID.TryParse` with the zero UUID's text as the
    /// default, so a value that does not parse leaves the zero UUID.
    scope: Uuid,
    /// `m_AllowTeleportsToAnyRegion` (112), true when the key is absent.
    allow_teleports_to_any_region: bool,
    /// `m_gatekeeperURL` (125): `m_gatekeeperHost.URIwEndSlash`.
    gatekeeper_url: String,
    /// `m_DefaultGatewayRegion` (73): null until a default-region link names
    /// one, and the whole answer of `GetHyperlinkRegion` while teleports to any
    /// region are off.
    default_gateway_region: Mutex<Option<GridRegion>>,
    /// `m_GridService` (145), loaded from the `[GatekeeperService]`
    /// `GridService` key.
    grid: Arc<GridService<D, C>>,
}

impl<D: RegionStore + ?Sized, C: GridClock> Gatekeeper<D, C> {
    /// The constructor (78–213), over the grid service the process opened.
    ///
    /// The two mandatory keys are `GridService` and `PresenceService` (105,
    /// 106–107); the pin loads both through `ServerUtils.LoadPlugin` (144–146)
    /// and Ferroan does not load plugins, so the `PresenceService` key is read
    /// and required and nothing is loaded for it. The three services the row
    /// names — GridService, PresenceService and SimulationService — are the
    /// same load, and `SimulationService` is optional at the pin (148–149).
    pub fn open(config: &Config, grid: Arc<GridService<D, C>>) -> Result<Self, GatekeeperError> {
        if !config
            .section_names()
            .any(|name| name == "GatekeeperService")
        {
            return Err(GatekeeperError::NoSection);
        }
        let section = "GatekeeperService";
        let text = |key: &str| config.get(section, key).unwrap_or("").to_owned();
        if text("GridService").is_empty() || text("PresenceService").is_empty() {
            return Err(GatekeeperError::Incomplete);
        }

        // `UUID.TryParse(scope, out m_ScopeID)` (110) leaves the `out` at the
        // zero UUID when the value does not parse, and its grammar is
        // [`crate::dotnet::parse_uuid`]'s — the pin's measured rule, not Rust's
        // `Uuid::parse_str`, which refuses a space-padded value the pin
        // resolves and accepts a brace or URN form the pin refuses.
        let scope = parse_uuid(&text("ScopeID")).unwrap_or_else(Uuid::nil);
        let allow_teleports_to_any_region = match config.get(section, "AllowTeleportsToAnyRegion") {
            Some(value) => parse_bool(section, "AllowTeleportsToAnyRegion", value)
                .map_err(|error| GatekeeperError::Config(error.to_string()))?,
            None => true,
        };

        // 114–125: the external name over the three sections, then
        // `[GatekeeperService] ExternalName` when it is empty, then the host
        // parse and its `URIwEndSlash`.
        let mut external_name = from_sections(config, "GatekeeperURI")
            .unwrap_or("")
            .to_owned();
        if external_name.is_empty() {
            external_name = text("ExternalName");
        }
        let gatekeeper_url = match HostUri::parse(&external_name) {
            Parsed::Valid(host) => format!("{}/", host.uri()),
            // `IsResolvedHost` is false for an invalid host and for one DNS
            // does not answer; Ferroan parses and decides, so only the invalid
            // case throws here.
            Parsed::Empty | Parsed::Invalid => return Err(GatekeeperError::InvalidGatekeeperUri),
        };

        Ok(Self {
            scope,
            allow_teleports_to_any_region,
            gatekeeper_url,
            default_gateway_region: Mutex::new(None),
            grid,
        })
    }

    /// `m_gatekeeperURL` (125), which the two refusals and the alias check read.
    pub fn gatekeeper_url(&self) -> &str {
        &self.gatekeeper_url
    }

    /// `LinkLocalRegion` (234–282).
    ///
    /// The two branches are the pin's: with teleports to any region off or with
    /// an empty name, the first default hypergrid region, and a refusal naming
    /// the grid setup when there is none; otherwise the local region by name,
    /// and a refusal naming it when there is none. The found region's four
    /// values are then copied out and the image URL built from its server URI.
    pub async fn link_local_region(&self, region_name: &str) -> Result<LocalLink, GatekeeperError> {
        let mut link = LocalLink::defaults(&self.gatekeeper_url, region_name);

        let region = if !self.allow_teleports_to_any_region || region_name.is_empty() {
            // 246–259: `GetDefaultHypergridRegions` answers an empty list
            // rather than null, so `defs is not null` is always true and the
            // branch that matters is the count.
            let defaults = self.grid.get_default_hypergrid_regions(self.scope).await?;
            match defaults.first() {
                Some(region) => {
                    let region = region.clone();
                    // 252: the gateway region every later `get_region` answers
                    // while teleports to any region are off.
                    *self
                        .default_gateway_region
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(region.clone());
                    region
                }
                None => {
                    link.reason =
                        "Grid setup problem. Try specifying a particular region here.".to_owned();
                    return Ok(link);
                }
            }
        } else {
            // 261–270.
            match self
                .grid
                .get_local_region_by_name(self.scope, region_name)
                .await?
            {
                Some(region) => region,
                None => {
                    link.reason = "Region not found".to_owned();
                    return Ok(link);
                }
            }
        };

        link.region_id = region.region_id;
        // The pin reads `region.RegionHandle`, the `regionHandle` cell the
        // row's own writer (`GridService.cs` 755) computed from these two
        // position values; `GridRegion` carries no handle field, so the same
        // arithmetic is made here and the two agree for every row either path
        // stores.
        link.handle = uints_to_long(region.region_loc_x, region.region_loc_y);
        link.size_x = region.region_size_x;
        link.size_y = region.region_size_y;

        // 277–279: `"regionImage" + id` after the server URI, the id's dashes
        // cut. `Uuid::simple` answers the lowercase dashes-cut hex the pin's
        // replace produces, and the pin applies no case change, so the capital
        // `I` the literal carries survives into the fixture's URL.
        link.region_image = format!(
            "{}index.php?method=regionImage{}",
            region.server_uri_text(),
            region.region_id.simple()
        );
        link.success = true;
        Ok(link)
    }

    /// `GetHyperlinkRegion` (284–324): the region and the message, the pair the
    /// handler turns into its two reply documents. The two agent values are the
    /// pin's other two parameters, which reach only its three debug records.
    ///
    /// The `!AllowTeleportsToAnyRegion` branch answers `m_DefaultGatewayRegion`
    /// and the record at 293–295 reads three of its fields, so a gatekeeper
    /// configured that way answers the null reference exception the pin answers
    /// until a default-region link has named one. That is recorded, not
    /// reproduced as a crash: Ferroan answers the fault the pin's handler catch
    /// would.
    pub async fn get_hyperlink_region(
        &self,
        region_id: Uuid,
        agent_id: Uuid,
        agent_home_uri: Option<&str>,
    ) -> Result<(Option<GridRegion>, Option<String>), GatekeeperError> {
        // `agentHomeURI is null ? "" : " @ " + agentHomeURI`, the tail all three
        // records append.
        let tail = match agent_home_uri {
            Some(home) => format!(" @ {home}"),
            None => String::new(),
        };
        if !self.allow_teleports_to_any_region {
            let gateway = self
                .default_gateway_region
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            let Some(gateway) = gateway else {
                return Err(GatekeeperError::Config(
                    "NullReferenceException at GatekeeperService.cs 293".to_owned(),
                ));
            };
            tracing::debug!(
                "[GATEKEEPER SERVICE]: Returning gateway region {} {} @ {} to user {}{tail} as \
                 teleporting to arbitrary regions is not allowed.",
                gateway.region_name.as_deref().unwrap_or(""),
                gateway.region_id,
                gateway.server_uri_text(),
                agent_id
            );
            return Ok((
                Some(gateway),
                Some("Teleporting to the default region.".to_owned()),
            ));
        }

        // 303: the lookup is under the gatekeeper's own scope, as the pin's is.
        match self.grid.get_region_by_uuid(self.scope, region_id).await? {
            Some(region) => {
                tracing::debug!(
                    "[GATEKEEPER SERVICE]: Returning region {} {} @ {} to user {}{tail}.",
                    region.region_name.as_deref().unwrap_or(""),
                    region.region_id,
                    region.server_uri_text(),
                    agent_id
                );
                Ok((Some(region), None))
            }
            None => {
                tracing::debug!(
                    "[GATEKEEPER SERVICE]: Could not find region with ID {region_id} as requested \
                     by user {agent_id}{tail}.  Returning null."
                );
                Ok((
                    None,
                    Some("The teleport destination could not be found.".to_owned()),
                ))
            }
        }
    }
}

/// `LinkRegionRequest` (111–145): the reply's seven members, in the order the
/// pin's `Hashtable` holds them — which no observer can rely on, since
/// `XmlRpcResponseSerializer` writes a struct in ordinal key order and the
/// fixture carries that order. `reason` is not among them (132–139).
pub fn link_region_reply(link: &LocalLink) -> XmlValue {
    XmlValue::struct_of(vec![
        // `success.ToString()` is `Boolean.ToString`, which answers the
        // capitalised pair; `GetRegionCore` writes the lowercase pair and the
        // two are not the same.
        ("result".to_owned(), XmlValue::Text(bool_text(link.success))),
        (
            "uuid".to_owned(),
            XmlValue::Text(link.region_id.to_string()),
        ),
        ("handle".to_owned(), XmlValue::Text(link.handle.to_string())),
        ("size_x".to_owned(), XmlValue::Text(link.size_x.to_string())),
        ("size_y".to_owned(), XmlValue::Text(link.size_y.to_string())),
        (
            "region_image".to_owned(),
            XmlValue::Text(link.region_image.clone()),
        ),
        (
            "external_name".to_owned(),
            XmlValue::Text(link.external_name.clone()),
        ),
    ])
}

/// `GetRegionCore` (160–200): `result` first and lowercase, the ten members
/// when a region was answered, and `message` last only when there is one.
pub fn get_region_reply(region: Option<&GridRegion>, message: Option<&str>) -> XmlValue {
    let mut members = Vec::with_capacity(12);
    match region {
        None => members.push(("result".to_owned(), XmlValue::Text("false".to_owned()))),
        Some(region) => {
            members.push(("result".to_owned(), XmlValue::Text("true".to_owned())));
            members.push((
                "uuid".to_owned(),
                XmlValue::Text(region.region_id.to_string()),
            ));
            members.push((
                "x".to_owned(),
                XmlValue::Text(region.region_loc_x.to_string()),
            ));
            members.push((
                "y".to_owned(),
                XmlValue::Text(region.region_loc_y.to_string()),
            ));
            members.push((
                "size_x".to_owned(),
                XmlValue::Text(region.region_size_x.to_string()),
            ));
            members.push((
                "size_y".to_owned(),
                XmlValue::Text(region.region_size_y.to_string()),
            ));
            members.push((
                "region_name".to_owned(),
                text_or_nil(region.region_name.as_deref()),
            ));
            members.push((
                "hostname".to_owned(),
                text_or_nil(region.external_host_name.as_deref()),
            ));
            members.push((
                "http_port".to_owned(),
                XmlValue::Text(region.http_port.to_string()),
            ));
            // 194: `regInfo.InternalEndPoint.Port`, which the pin's null
            // endpoint throws on; `from_row` leaves it null only when the row
            // carries no `serverPort` cell.
            members.push((
                "internal_port".to_owned(),
                match region.internal_end_point_port {
                    Some(port) => XmlValue::Text(port.to_string()),
                    None => XmlValue::Nil,
                },
            ));
            members.push((
                "server_uri".to_owned(),
                text_or_nil(region.server_uri.as_deref()),
            ));
        }
    }
    if let Some(message) = message {
        members.push(("message".to_owned(), XmlValue::Text(message.to_owned())));
    }
    XmlValue::struct_of(members)
}

/// `C# null` into a `Hashtable` member: the serializer writes it as the null
/// `<value />`, which is what `XmlValue::Nil` writes.
fn text_or_nil(text: Option<&str>) -> XmlValue {
    match text {
        Some(text) => XmlValue::Text(text.to_owned()),
        None => XmlValue::Nil,
    }
}

/// `Boolean.ToString()` (234's `success.ToString()` at 133).
fn bool_text(value: bool) -> String {
    if value {
        "True".to_owned()
    } else {
        "False".to_owned()
    }
}

/// The one param the two handlers read: `(Hashtable)request.Params[0]`, which
/// throws when the call carried no param or a param that is not a struct. No
/// fixture records either throw, so the text names the throw rather than
/// reproducing .NET's message.
const NOT_A_STRUCT: &str = "System.ArgumentException: the parameter is not a struct";

/// The request's `region_name` member, `(string)requestData["region_name"]`
/// with the null made empty (124–126).
fn request_region_name(call: &RootCall) -> Result<String, String> {
    let request = request_struct(call)?;
    match request.member("region_name") {
        None => Ok(String::new()),
        Some(XmlValue::Text(text)) => Ok(text.clone()),
        Some(XmlValue::Nil) => Ok(String::new()),
        Some(_) => Err(NOT_A_STRUCT.to_owned()),
    }
}

/// The four members `GetRegionCore` reads (164–173).
struct GetRegionRequest {
    region_uuid: Uuid,
    agent_id: Uuid,
    agent_home_uri: Option<String>,
}

fn request_struct(call: &RootCall) -> Result<&XmlValue, String> {
    match call.params.first() {
        Some(XmlValue::Struct(_)) => Ok(&call.params[0]),
        _ => Err(NOT_A_STRUCT.to_owned()),
    }
}

fn request_get_region(call: &RootCall) -> Result<GetRegionRequest, String> {
    let request = request_struct(call)?;
    // 164–166: `UUID.TryParse` leaves the zero UUID on a value that does not
    // parse, and a missing member is the same as a null one. The grammar is
    // [`crate::dotnet::parse_uuid`]'s, the pin's measured rule and not Rust's
    // `Uuid::parse_str`.
    let region_uuid = match request.member("region_uuid") {
        Some(XmlValue::Text(text)) => parse_uuid(text).unwrap_or_else(Uuid::nil),
        _ => Uuid::nil(),
    };
    // 168–173: `agent_id` is `UUID.Parse`, which throws on a value that does
    // not parse, and is read only when the member is present; `agent_home_uri`
    // is read only when its member is present. `UUID.Parse` is the
    // constructor's grammar, [`crate::dotnet::parse_uuid_ctor`]'s: it skips
    // leading spaces, reads the 36- or 32-character body and ignores whatever
    // follows, where `TryParse` refuses a tail that is not spaces.
    let mut agent_id = Uuid::nil();
    if request.has("agent_id") {
        agent_id = match request.member("agent_id") {
            Some(XmlValue::Text(text)) => parse_uuid_ctor(text).ok_or_else(|| {
                "System.FormatException: agent_id is not a UUID".to_owned()
            })?,
            _ => Uuid::nil(),
        };
    }
    let agent_home_uri = match request.member("agent_home_uri") {
        Some(XmlValue::Text(text)) => Some(text.clone()),
        _ => None,
    };
    Ok(GetRegionRequest {
        region_uuid,
        agent_id,
        agent_home_uri,
    })
}

/// The pair `GatekeeperServerConnector.cs` 89–90 registers, as the entries the
/// merged root dispatch answers on `/`. Both registrations pass
/// `keepAlive: false`, which [`crate::root`] puts on every answer as the
/// `Connection: close` the fixture records.
pub fn gatekeeper_root_table<D: RegionStore + ?Sized + 'static, C: GridClock + 'static>(
    gatekeeper: Arc<Gatekeeper<D, C>>,
) -> RootTable {
    let mut table = RootTable::new();

    let link_region: RootXmlRpcMethod = Arc::new({
        let gatekeeper = Arc::clone(&gatekeeper);
        move |call: RootCall| {
            let gatekeeper = Arc::clone(&gatekeeper);
            Box::pin(async move {
                let region_name = request_region_name(&call)?;
                let link = gatekeeper
                    .link_local_region(&region_name)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(link_region_reply(&link))
            })
        }
    });
    table.insert("link_region", link_region);

    let get_region: RootXmlRpcMethod = Arc::new({
        let gatekeeper = Arc::clone(&gatekeeper);
        move |call: RootCall| {
            let gatekeeper = Arc::clone(&gatekeeper);
            Box::pin(async move {
                let request = request_get_region(&call)?;
                let (region, message) = gatekeeper
                    .get_hyperlink_region(
                        request.region_uuid,
                        request.agent_id,
                        request.agent_home_uri.as_deref(),
                    )
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(get_region_reply(region.as_ref(), message.as_deref()))
            })
        }
    });
    table.insert("get_region", get_region);

    table
}

#[cfg(test)]
mod tests;
