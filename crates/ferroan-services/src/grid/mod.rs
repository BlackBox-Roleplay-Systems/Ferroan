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
//   Source/OpenSim.Server.Handlers/Grid/GridServerPostHandler.cs
//   Source/OpenSim.Services.GridService/GridService.cs
//   Source/OpenSim.Services.Interfaces/IGridService.cs (GridRegion)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The grid service: registration, deregistration, the id lookups, the name
//! lookups, the region lists, the flags, the extra features and `POST /grid`,
//! over the regions store.
//!
//! `GridService` follows `GridService.cs` for the operations the ported rows
//! name; the store underneath is Q29a's [`crate::regions`]. `GridRegion`
//! keeps the dictionary constructor's failure shapes and the `sizeY`
//! else-branch bug (TB303) as the pin's wire answers them. The handler
//! answers the two reply documents and every method as 200
//! `application/xml`.
//!
//! The name lookups parse their `NAME` with [`RegionUri`], which is the pin's
//! `RegionURI.cs` over `Uri.CheckHostName` and the three address helpers
//! ([`host_name`]). A host-bearing URI is resolved, asked of [`HypergridLinker`]
//! whether its host is this grid's, and linked across when
//! `[GridService] AllowHypergridMapSearch` is on; with the linker off, or the
//! search off, it answers as C# answers a non-local host (docs/DECISIONS.md).
//! The region lists, the flags and the extra features (Q29e) follow
//! `GridService.cs` 726–900, `SetExtraServiceURLs` 144–233 and
//! `GetExtraFeatures` 1149; the console commands (902–1148) live in
//! [`console`], which `ferroan-robust` registers on its remote console.

mod console;
mod gatekeeper;
mod gatekeeper_connector;
mod host_name;
mod http;
mod hypergrid_console;
mod hypergrid_linker;
mod open;
mod region_uri;
mod service;
mod wire;

pub use console::{COMMANDS, Command, ConsoleCommand, run as run_console_command};
pub use gatekeeper::{
    Gatekeeper, GatekeeperError, LocalLink, gatekeeper_root_table, get_region_reply,
    link_region_reply,
};
pub use gatekeeper_connector::{
    CONTACT_FAILED_GET, CONTACT_FAILED_LINK, ConnectorError, ConnectorFuture, GET_REGION_METHOD,
    GatekeeperSender, HG_MAP_IMAGE, HYPERGRID_CALL_TIMEOUT, HYPERGRID_REDIRECTS,
    HYPERGRID_REPLY_CAP, HyperlinkRegion, LINK_REGION_METHOD, LinkReport, NO_DESTINATION,
    PARSE_FAILED_GET, PARSE_FAILED_LINK, RemoteLink, SendFailure, connector_http,
    get_hyperlink_region, get_region_params, link_region, link_region_params, map_image, send,
};
pub use host_name::{HostNameType, check_host_name};
pub use http::{GridHttp, dispatch};
pub use hypergrid_console::{
    COMMANDS as HYPERGRID_COMMANDS, Command as HypergridCommand,
    ConsoleCommand as HypergridConsoleCommand, HypergridConsole, LINKFILE_BYTES, LINKFILE_ENTRIES,
    LINKFILE_SECONDS, LinkFileError,
};
pub use hypergrid_linker::{
    DEFAULT_MAP_TILE_DIRECTORY, HYPERLINK_FLAGS, HypergridLinker, LinkError, LinkerSettings,
};
pub use open::{DEFAULT_REALM, GridError, extra_features};
pub use region_uri::{
    DNS_TIMEOUT, DnsFuture, DnsResolver, FLAG_HAS_COORDS, FLAG_HAS_HOST, FLAG_HAS_REGION_NAME,
    FLAG_HAS_RESOLVED_HOST, FLAG_HAS_USER_NAME, FLAG_HAS_USER_PASS, FLAG_IS_LOCAL_GRID, RegionUri,
    RegionUriFault, SystemDns, build_hg_region_uri,
};
pub use service::{
    GridClock, GridService, GridSettings, MAXIMUM_NAME_BYTES, MAXIMUM_RANGE_AREA,
    MAXIMUM_REGION_SIZE, MAXIMUM_SEARCH_RESULTS, RegisterOutcome, SystemClock,
};
pub use wire::{
    FAILURE_XML, GridRegion, GridRegionError, escape_for_like, failure_xml, region_document,
    region_flags_to_string, regions_document,
};

#[cfg(test)]
mod tests;
