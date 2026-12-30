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
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY EXPRESS OR
// IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE
// GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER
// IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR
// OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF
// ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Configuration adapted for Ferroan from
//   Source/OpenSim.Server.GridServer/AppData/GridServer.HG.ini.example
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The configuration text carries the repository's OpenSimulator BSD notice above.
// The second grid's process orchestration and store witnesses are new Ferroan code.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The harness's hypergrid grids (Q37a1a, Q37a1b): the `--hg` second grid
//! (`cargo xtask live run <scenario> grid --hg`) and the two grids
//! `cargo xtask live hg-pair` and `hg-cross` start for the baselines
//! ([`super::hg_pair`]). One run brings the grids up and down: for `--hg`,
//! the first grid unchanged plus an HG Robust templated from
//! `GridServer.HG.ini.example` the way [`super::robust_ini`] templates the
//! plain example, with its own SQLite stores, its own provisioned account
//! and one region of its own; for the pair, two HG grids from this one
//! template, each with its own slots, stores, account, region and run
//! subdirectory, and a MySQL region store that writes.
//!
//! The second grid carries no proxies, no captures, no metrics and no Rust
//! services; its Robust binds `127.0.0.1` directly, so nothing stands between
//! it and the port allocator's slots. Its region keeps the plain `Grid.ini`
//! path: the region-side hypergrid modules belong to later rows, and the
//! published `GridCommon.ini` its region reads resolves every service URI
//! through the region's own `[Const]` section, which points at the second
//! grid's Robust. A run without `--hg` starts none of this and costs exactly
//! what it cost before.
//!
//! What the run witnesses about the second grid, in [`start_second_grid`]:
//! the seven hypergrid connectors (and the two handler classes they load a
//! second time under their own config names) logged as loaded, the account
//! row in the account store, the region registered with this grid's grid
//! service, and the four store files in place. The hypergrid scenarios
//! themselves stay with later rows.

#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

use std::fs;
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

use crate::live;

/// The second grid's region name. The console query below quotes it: the
/// console parser keeps a double-quoted run as one parameter
/// (`CommandConsole.cs` 662-718), which `show region name` requires
/// (`GridService.cs` 976-990).
const HG_REGION_NAME: &str = "Ferroan HG";
/// The second grid's name and nick, for `[GridInfoService]` — what
/// `/get_grid_info` answers with.
const HG_GRID_NAME: &str = "Ferroan HG Grid";
const HG_GRID_NICK: &str = "ferroan-hg";
/// The second grid's region UUID. A valid v4, distinct from the first
/// grid's regions, and the needle the registration witness waits for: the
/// grid service learns it only when the region registers.
const HG_REGION_UUID: &str = "9f2c6a81-3d47-4e59-b862-1c7f0a95e2d4";
/// The second grid's estate owner, the account the run provisions on its
/// Robust. The region's `[Estates]` section names the same UUID.
const HG_ESTATE_OWNER: &str = "2a8e5c93-6b14-4f7d-9c05-8e3b62a1f947";
/// The second grid's region location, one tile east of the first grid's
/// neighbour. The grids are independent; the coordinates only keep the two
/// runs from reusing a location in a report.
const HG_X: u32 = 1002;
const HG_Y: u32 = 1000;
/// The provisioned account's name and address. The region's `[Estates]`
/// section already carries this name and address for the first grid; the
/// second grid's account matches them. `super::hg_pair` renders the pair's
/// grids from the same three literals: the region ini's `[Estates]` block is
/// shared by every hypergrid grid, so the account names are one set, while
/// each grid's account row stays its own — its own store, its own estate
/// owner UUID.
pub(super) const HG_ACCOUNT_FIRST: &str = "Test";
pub(super) const HG_ACCOUNT_LAST: &str = "User";
pub(super) const HG_ACCOUNT_EMAIL: &str = "test@example.invalid";
/// The cap the verification's whole-log read stops at — the same 32 MiB
/// `live.rs`'s `log_contains` and `read_evidence` apply to the harness's log
/// reads — which the read refuses past, under its own limit id.
#[cfg(target_os = "linux")]
pub(super) const HG_LOG_BYTES: u64 = 32 * 1024 * 1024;

/// The connectors the second grid's `[ServiceList]` adds for hypergrid, in
/// the example's order (154-160), with how many times each logs
/// `loaded successfully` in the Robust log. The loader logs the handler
/// class, not the config name (`GridServiceConnectorLoader.cs` 100-127), so
/// the two `@`-prefixed entries log under the class the first grid already
/// loads: `XInventoryInConnector` and `AssetServiceConnector` twice each.
#[cfg(target_os = "linux")]
const HG_CONNECTORS: [(&str, usize); 7] = [
    ("GatekeeperServiceInConnector loaded successfully", 1),
    ("UserAgentServerConnector loaded successfully", 1),
    ("HeloServiceInConnector loaded successfully", 1),
    ("HGFriendsServerConnector loaded successfully", 1),
    ("InstantMessageServerConnector loaded successfully", 1),
    ("XInventoryInConnector loaded successfully", 2),
    ("AssetServiceConnector loaded successfully", 2),
];

/// One hypergrid grid of the harness, the template's single source of
/// identity (Q37a1b): the `--hg` second grid and the two grids
/// `cargo xtask live hg-pair` and `hg-cross` start are all rendered from
/// this one shape, each with its own name, region, account, coordinates,
/// run subdirectory and region store. The identity constants above are the
/// second grid's; [`second_grid`] renders them, and the pair's partner grid
/// renders its own constants in `super::hg_pair`.
pub(super) struct HgGrid {
    /// What the run's report and witnesses call this grid.
    pub(super) label: &'static str,
    /// The run-root subdirectory this grid's ini, stores, logs and map tiles
    /// live under. The pair's two grids take `hg-a` and `hg-b`; the `--hg`
    /// second grid keeps `hg`.
    pub(super) subdirectory: &'static str,
    /// `[GridInfoService] gridname` — what `/get_grid_info` answers with.
    pub(super) grid_name: &'static str,
    /// `[GridInfoService] gridnick`.
    pub(super) grid_nick: &'static str,
    /// The region's name. The console queries quote it: the console parser
    /// keeps a double-quoted run as one parameter (`CommandConsole.cs`
    /// 662-718), which `show region name` requires (`GridService.cs`
    /// 976-990).
    pub(super) region_name: &'static str,
    /// The region's UUID: the needle the registration witness waits for, the
    /// grid service learning it only when the region registers.
    pub(super) region_uuid: &'static str,
    /// The estate owner: the account row's key and the region's
    /// `[Estates] DefaultEstateOwnerUUID`.
    pub(super) estate_owner: &'static str,
    /// The provisioned account's first name and last name.
    pub(super) account_first: &'static str,
    pub(super) account_last: &'static str,
    /// The provisioned account's address.
    pub(super) account_email: &'static str,
    /// The region's location, region coordinates.
    pub(super) x: u32,
    pub(super) y: u32,
}

/// The grid service's region store (Q37a1b). SQLite has no `IRegionData`, so
/// the `--hg` second grid keeps the Null provider and its region table in the
/// process; the hypergrid pair's two grids write MySQL, the pin's on-disk
/// region store, because the baseline records the hyperlink rows each side
/// keeps and a row only persists in a store that is one.
pub(super) enum HgRegionStore {
    /// `OpenSim.Data.Null.dll` — the region table lives in the Robust process.
    Null,
    /// `OpenSim.Data.MySQL.dll` over a connection string the run built for a
    /// database it created on the schema server and drops when the run ends.
    /// The database name is carried beside the string so the witnesses and
    /// the row reads name it without parsing the string back.
    Mysql {
        database: String,
        connection: String,
    },
}

/// The `--hg` second grid's descriptor: the identity constants above, the
/// `hg` subdirectory and the Null region store, exactly as Q37a1a rendered
/// them before the pair (Q37a1b) parameterized this template.
pub(super) fn second_grid() -> HgGrid {
    HgGrid {
        label: "second grid",
        subdirectory: "hg",
        grid_name: HG_GRID_NAME,
        grid_nick: HG_GRID_NICK,
        region_name: HG_REGION_NAME,
        region_uuid: HG_REGION_UUID,
        estate_owner: HG_ESTATE_OWNER,
        account_first: HG_ACCOUNT_FIRST,
        account_last: HG_ACCOUNT_LAST,
        account_email: HG_ACCOUNT_EMAIL,
        x: HG_X,
        y: HG_Y,
    }
}

/// The second grid's Robust ini, following `GridServer.HG.ini.example`'s
/// section order and key names the way [`super::robust_ini`] follows the
/// plain example: the sections the harness needs, the example's keys inside
/// them, SQLite stores instead of the example's MySQL, literal loopback
/// ports instead of `${Const|}` references, and the commented-out keys the
/// example leaves off (voice, OpenID, groups V2, experiences, estate data,
/// SRV map entries) left off here too.
///
/// Three deviations, each for a reason the pin gives:
///
/// * `[Startup] logfile` sends this grid's Serilog file under the run root.
///   Both Robust processes run from the same publish directory, and the
///   dated file sink is shared (`Program.cs` 100-102 and 178;
///   `OpenSimLoggingBuilderExtensions.cs` 55-86); without the key the two
///   grids would roll one file.
/// * `[Hypergrid]` sets `HomeURI` and `GatekeeperURI`, which the example
///   leaves commented. Every hypergrid constructor resolves them: the
///   gatekeeper throws without a resolvable URI (`GatekeeperService.cs`
///   114-125), `GridInfo` throws without one (`GridInfo.cs` 376-404), and
///   `HGAssetService` throws without a `HomeURI` (`HGAssetService.cs`
///   77-81). A loopback test grid resolves its own public address.
/// * `[GridService] MapTileDirectory` is an absolute path under the run
///   root. `HypergridLinker` creates the directory it names, defaulting to
///   `maptiles` beside the process (`HypergridLinker.cs` 91-115) — the
///   shared publish directory, not this run's tree.
///
/// The example's `[GatekeeperService] AuthenticationService` key is inert —
/// nothing reads it (`GatekeeperService.cs` 98-104) — and stays out.
#[allow(clippy::too_many_arguments)]
fn hg_robust_ini(
    bind: Ipv4Addr,
    public_port: u16,
    private_port: u16,
    database: &str,
    library: &str,
    assets: &str,
    maptiles: &str,
    grid: &HgGrid,
    store: &HgRegionStore,
) -> Result<String, String> {
    super::plain(database, "database path")?;
    super::plain(library, "library path")?;
    super::plain(assets, "asset set path")?;
    super::plain(maptiles, "map tile directory")?;
    if public_port == 0 || private_port == 0 || public_port == private_port {
        return Err("the second grid's Robust needs two different ports".to_string());
    }
    // Auth and assets each open a connection and keep it, as on the first
    // grid: sharing one file with the account store makes the next login
    // fail with "database is locked".
    let asset_db = format!("{database}.assets");
    let auth_db = format!("{database}.auth");
    let sqlite =
        |path: &str| format!("Data Source={path};Version=3;Journal Mode=Wal;BusyTimeout=15000;");
    let accounts = sqlite(database);
    let asset_store = sqlite(&asset_db);
    let auth_store = sqlite(&auth_db);
    // The separator stays as written: live runs are Linux, and this emitter
    // is tested on Windows too, where `Path` would emit a backslash.
    let logfile = match database.rfind(['/', '\\']) {
        Some(index) => format!("{}OpenSim.Server.GridServer.log", &database[..=index]),
        None => "OpenSim.Server.GridServer.log".to_string(),
    };
    super::plain(&logfile, "log file path")?;
    let home_uri = format!("http://{bind}:{public_port}");
    // The region store, per Q37a1b: the `--hg` second grid keeps the Null
    // provider, and the hypergrid pair's two grids write MySQL, because the
    // baseline records the hyperlink rows each side keeps and a row only
    // persists in a store that is one. The realm stays the pin's default
    // `regions` (GridServiceBase.cs 43, 65), so no `Realm` key is written.
    let (store_comment, store_provider, store_connection) = match store {
        HgRegionStore::Null => (
            "    ;; SQLite has no IRegionData. Null keeps the region table in this process.\n",
            "OpenSim.Data.Null.dll",
            String::new(),
        ),
        HgRegionStore::Mysql { connection, .. } => {
            // A MySQL connection string always carries `;`, which
            // [`super::plain`] refuses; what an ini value must not carry is
            // a quote or a break, which would end the quoted value early.
            if connection.is_empty() || connection.contains(['"', '\n', '\r']) {
                return Err(
                    "the region store connection is empty or contains a quote or break".to_string(),
                );
            }
            (
                "    ;; The pair's grids write their hyperlink rows (Q37a1b): SQLite has no IRegionData, and MySQL is the pin's on-disk region store. The realm stays the default `regions` (GridServiceBase.cs 43, 65).\n",
                "OpenSim.Data.MySQL.dll",
                format!("    ConnectionString = \"{connection}\"\n"),
            )
        }
    };
    // The inline format args below capture these by name.
    let grid_name = grid.grid_name;
    let grid_nick = grid.grid_nick;
    Ok(format!(
        r#"[Const]
    BaseHostname = "{bind}"
    BaseURL = "http://{bind}"
    PublicPort = "{public_port}"
    PrivatePort = "{private_port}"

[Startup]
    RegistryLocation = "."
    ConsoleHistoryFileEnabled = false
    EnableRobustSelfsignedCertSupport = false
    NoVerifyCertChain = true
    NoVerifyCertHostname = true
    ;; Both Robust processes run from the publish directory; the dated Serilog
    ;; file is shared, so this grid's log goes under the run root instead
    ;; (Program.cs 178, OpenSimLoggingBuilderExtensions.cs 55-86).
    logfile = "{logfile}"

[ServiceList]
    AssetServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:AssetServiceConnector"
    InventoryInConnector = "{private_port}/OpenSim.Server.Handlers.dll:XInventoryInConnector"
    GridServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:GridServiceConnector"
    GridInfoServerInConnector = "{public_port}/OpenSim.Server.Handlers.dll:GridInfoServerInConnector"
    AuthenticationServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:AuthenticationServiceConnector"
    AvatarServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:AvatarServiceConnector"
    LLLoginServiceInConnector = "{public_port}/OpenSim.Server.Handlers.dll:LLLoginServiceInConnector"
    PresenceServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:PresenceServiceConnector"
    UserAccountServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:UserAccountServiceConnector"
    GridUserServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:GridUserServiceConnector"
    AgentPreferencesServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:AgentPreferencesServiceConnector"
    FriendsServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:FriendsServiceConnector"
    MapAddServiceConnector = "{private_port}/OpenSim.Server.Handlers.dll:MapAddServiceConnector"
    MapGetServiceConnector = "{public_port}/OpenSim.Server.Handlers.dll:MapGetServiceConnector"
    MuteListConnector = "{private_port}/OpenSim.Server.Handlers.dll:MuteListServiceConnector"
    ;; Additions for Hypergrid, in the example's order (154-160). The two
    ;; @-prefixed entries load a handler class the first entries already
    ;; load, under their own config names.
    GatekeeperServiceInConnector = "{public_port}/OpenSim.Server.Handlers.dll:GatekeeperServiceInConnector"
    UserAgentServerConnector = "{public_port}/OpenSim.Server.Handlers.dll:UserAgentServerConnector"
    HeloServiceInConnector = "{public_port}/OpenSim.Server.Handlers.dll:HeloServiceInConnector"
    HGFriendsServerConnector = "{public_port}/OpenSim.Server.Handlers.dll:HGFriendsServerConnector"
    InstantMessageServerConnector = "{public_port}/OpenSim.Server.Handlers.dll:InstantMessageServerConnector"
    HGInventoryServiceConnector = "HGInventoryService@{public_port}/OpenSim.Server.Handlers.dll:XInventoryInConnector"
    HGAssetServiceConnector = "HGAssetService@{public_port}/OpenSim.Server.Handlers.dll:AssetServiceConnector"

[Network]
    port = {private_port}
    bind_ip_address = "{bind}"

[Hypergrid]
    ;; The example leaves both commented (230, 237). The hypergrid
    ;; constructors resolve them and throw without a resolvable URI:
    ;; GatekeeperService.cs 114-125, GridInfo.cs 376-404, HGAssetService.cs
    ;; 77-81. A loopback test grid resolves its own public address.
    HomeURI = "{home_uri}"
    GatekeeperURI = "{home_uri}"

[DatabaseService]
    StorageProvider = "OpenSim.Data.SQLite.dll"
    ConnectionString = "{accounts}"

[AssetService]
    LocalServiceModule = "OpenSim.Services.AssetService.dll:AssetService"
    StorageProvider = "OpenSim.Data.SQLite.dll"
    ConnectionString = "{asset_store}"
    DefaultAssetLoader = "OpenSim.Framework.AssetLoader.Filesystem.dll"
    AssetLoaderArgs = "{assets}"

[InventoryService]
    LocalServiceModule = "OpenSim.Services.InventoryService.dll:XInventoryService"
    AllowDelete = true

[GridService]
    LocalServiceModule = "OpenSim.Services.GridService.dll:GridService"
{store_comment}    StorageProvider = "{store_provider}"
{store_connection}    ;; Needed to display non-default map tile images for linked regions
    ;; (example 404). HypergridLinker creates the directory it names and
    ;; defaults to one beside the process (HypergridLinker.cs 91-115), so it
    ;; stays under this run's tree, not the shared publish directory.
    AssetService = "OpenSim.Services.AssetService.dll:AssetService"
    MapTileDirectory = "{maptiles}"
    ;; Allow Hyperlinks to be created at the console (example 434).
    HypergridLinker = true

[AuthenticationService]
    LocalServiceModule = "OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService"
    StorageProvider = "OpenSim.Data.SQLite.dll"
    ConnectionString = "{auth_store}"

[UserAccountService]
    LocalServiceModule = "OpenSim.Services.UserAccountService.dll:UserAccountService"
    AuthenticationService = "OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService"
    PresenceService = "OpenSim.Services.PresenceService.dll:PresenceService"
    GridService = "OpenSim.Services.GridService.dll:GridService"
    InventoryService = "OpenSim.Services.InventoryService.dll:XInventoryService"
    AvatarService = "OpenSim.Services.AvatarService.dll:AvatarService"
    GridUserService = "OpenSim.Services.UserAccountService.dll:GridUserService"
    CreateDefaultAvatarEntries = true

[GridUserService]
    LocalServiceModule = "OpenSim.Services.UserAccountService.dll:GridUserService"

[AgentPreferencesService]
    LocalServiceModule = "OpenSim.Services.UserAccountService.dll:AgentPreferencesService"

[PresenceService]
    LocalServiceModule = "OpenSim.Services.PresenceService.dll:PresenceService"
    ;; SQLite has no IPresenceData. Null keeps sessions in this process.
    StorageProvider = "OpenSim.Data.Null.dll"

[AvatarService]
    LocalServiceModule = "OpenSim.Services.AvatarService.dll:AvatarService"

[FriendsService]
    LocalServiceModule = "OpenSim.Services.FriendsService.dll:FriendsService"

[LibraryService]
    LibraryName = "OpenSim Library"
    DefaultLibrary = "{library}"

[LoginService]
    LocalServiceModule = "OpenSim.Services.LLLoginService.dll:LLLoginService"
    UserAccountService = "OpenSim.Services.UserAccountService.dll:UserAccountService"
    GridUserService = "OpenSim.Services.UserAccountService.dll:GridUserService"
    AuthenticationService = "OpenSim.Services.AuthenticationService.dll:PasswordAuthenticationService"
    InventoryService = "OpenSim.Services.InventoryService.dll:XInventoryService"
    AvatarService = "OpenSim.Services.AvatarService.dll:AvatarService"
    PresenceService = "OpenSim.Services.PresenceService.dll:PresenceService"
    GridService = "OpenSim.Services.GridService.dll:GridService"
    SimulationService = "OpenSim.Services.Connectors.dll:SimulationServiceConnector"
    LibraryService = "OpenSim.Services.InventoryService.dll:LibraryService"
    FriendsService = "OpenSim.Services.FriendsService.dll:FriendsService"
    ;; for hypergrid (example 660-663)
    UserAgentService = "OpenSim.Services.HypergridService.dll:UserAgentService"
    HGInventoryServicePlugin = "HGInventoryService@OpenSim.Services.HypergridService.dll:HGSuitcaseInventoryService"
    WelcomeMessage = "Welcome, Avatar!"
    AllowRemoteSetLoginLevel = "false"
    AllowLoginFallbackToAnyRegion = false

[MapImageService]
    LocalServiceModule = "OpenSim.Services.MapImageService.dll:MapImageService"

[GridInfoService]
    login = http://{bind}:{public_port}/
    gridname = "{grid_name}"
    gridnick = "{grid_nick}"

[GatekeeperService]
    LocalServiceModule = "OpenSim.Services.HypergridService.dll:GatekeeperService"
    ;; for the service (example 838-844). The example's AuthenticationService
    ;; key here is inert: nothing reads it (GatekeeperService.cs 98-104).
    UserAccountService = "OpenSim.Services.UserAccountService.dll:UserAccountService"
    UserAgentService = "OpenSim.Services.HypergridService.dll:UserAgentService"
    PresenceService = "OpenSim.Services.PresenceService.dll:PresenceService"
    GridUserService = "OpenSim.Services.UserAccountService.dll:GridUserService"
    GridService = "OpenSim.Services.GridService.dll:GridService"
    SimulationService = "OpenSim.Services.Connectors.dll:SimulationServiceConnector"
    ;; Does this grid allow incoming links to any region in it? (example 860)
    AllowTeleportsToAnyRegion = true

[UserAgentService]
    LocalServiceModule = "OpenSim.Services.HypergridService.dll:UserAgentService"
    ;; for the service (example 882-887). GridService, GridUserService and
    ;; GatekeeperService are mandatory (UserAgentService.cs 120-131).
    GridUserService = "OpenSim.Services.UserAccountService.dll:GridUserService"
    GridService = "OpenSim.Services.GridService.dll:GridService"
    GatekeeperService = "OpenSim.Services.HypergridService.dll:GatekeeperService"
    PresenceService = "OpenSim.Services.PresenceService.dll:PresenceService"
    FriendsService = "OpenSim.Services.FriendsService.dll:FriendsService"
    UserAccountService = "OpenSim.Services.UserAccountService.dll:UserAccountService"

[HGInventoryService]
    ;; For the InventoryServiceInConnector (example 988-1003). AuthType None:
    ;; the suitcase is public-facing on a loopback test grid.
    LocalServiceModule = "OpenSim.Services.HypergridService.dll:HGSuitcaseInventoryService"
    UserAccountsService = "OpenSim.Services.UserAccountService.dll:UserAccountService"
    AvatarService = "OpenSim.Services.AvatarService.dll:AvatarService"
    AuthType = None

[HGAssetService]
    ;; The interface that local users get when they are in other grids
    ;; (example 1013-1027). AuthType None, as above.
    LocalServiceModule = "OpenSim.Services.HypergridService.dll:HGAssetService"
    UserAccountsService = "OpenSim.Services.UserAccountService.dll:UserAccountService"
    AuthType = None

[HGFriendsService]
    LocalServiceModule = "OpenSim.Services.HypergridService.dll:HGFriendsService"
    UserAgentService = "OpenSim.Services.HypergridService.dll:UserAgentService"
    FriendsService = "OpenSim.Services.FriendsService.dll:FriendsService"
    UserAccountService = "OpenSim.Services.UserAccountService.dll:UserAccountService"
    GridService = "OpenSim.Services.GridService.dll:GridService"
    PresenceService = "OpenSim.Services.PresenceService.dll:PresenceService"

[HGInstantMessageService]
    LocalServiceModule = "OpenSim.Services.HypergridService.dll:HGInstantMessageService"
    GridService = "OpenSim.Services.GridService.dll:GridService"
    PresenceService = "OpenSim.Services.PresenceService.dll:PresenceService"
    UserAgentService = "OpenSim.Services.HypergridService.dll:UserAgentService"
    ;; This should always be true in the Robust config (example 1056-1057)
    InGatekeeper = True

[MuteListService]
    LocalServiceModule = "OpenSim.Services.MuteListService.dll:MuteListService"
"#,
    ))
}

/// One hypergrid grid's two processes and the report lines that witness them.
#[cfg(target_os = "linux")]
pub(super) struct HgGridProcs {
    pub(super) robust: super::Proc,
    pub(super) region: super::Proc,
    pub(super) witness: String,
}

/// Start the `--hg` second grid (Q37a1a): the template rendered with the
/// second grid's identity, its `hg` subdirectory and the Null region store —
/// exactly as Q37a1a rendered them before the hypergrid pair (Q37a1b)
/// parameterized this module. See [`start_hg_grid`] for the flow.
#[cfg(target_os = "linux")]
pub(super) fn start_second_grid(
    root: &Path,
    publish: &Path,
    source: &Path,
    ports: &[u16],
    password: &str,
    passwords: &[String],
) -> Result<HgGridProcs, String> {
    start_hg_grid(
        root,
        publish,
        source,
        ports,
        password,
        passwords,
        &second_grid(),
        &HgRegionStore::Null,
    )
}

/// Start one hypergrid grid: its HG Robust, its provisioned account, its
/// region, and the witnesses that say all three came up as configured. A
/// failure anywhere stops what started and fails the run; the processes
/// belong to this function until it returns, so a `?` on the way drops
/// them.
///
/// `ports` are the three slots the run allocated for this grid — HG Robust
/// public, HG Robust private, region — in that order. `grid` is the identity
/// the template renders (Q37a1b) and `store` the grid service's region store.
///
/// The order follows the dependencies the pin gives: the connectors load
/// before the console prompt (`GridServerRuntime.Initialize`), `create user`
/// needs the account connector loaded (`UserAccountService.cs` 117-119),
/// and the region registers once it is up. The account is provisioned
/// before the region because the region's `[Estates]` section names the
/// same UUID.
#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
pub(super) fn start_hg_grid(
    root: &Path,
    publish: &Path,
    source: &Path,
    ports: &[u16],
    password: &str,
    passwords: &[String],
    grid: &HgGrid,
    store: &HgRegionStore,
) -> Result<HgGridProcs, String> {
    let &[public_port, private_port, region_port] = ports else {
        return Err("a hypergrid grid needs three ports".to_string());
    };
    let mut robust = start_hg_robust(
        root,
        source,
        public_port,
        private_port,
        passwords,
        grid,
        store,
    )?;
    super::provision_account(
        &mut robust,
        None,
        None,
        // The second grid serves no Rust inventory service (Q37a1a), so the
        // skeleton stays on its Robust's private port.
        None,
        private_port,
        super::AccountSeed {
            first: grid.account_first,
            last: grid.account_last,
            password,
            email: grid.account_email,
            uuid: grid.estate_owner,
        },
        passwords,
    )?;
    let region = start_hg_region(
        root,
        publish,
        source,
        password,
        [public_port, private_port, region_port],
        passwords,
        grid,
    )?;
    let witness = verify_hg_grid(
        &mut robust,
        [public_port, private_port, region_port],
        root,
        passwords,
        grid,
        store,
    )?;
    Ok(HgGridProcs {
        robust,
        region,
        witness,
    })
}

/// One hypergrid grid's HG Robust: the templated ini under the run root, the
/// process from the publish directory, the prompt, both listeners, and the
/// connector log. The ini carries no password; the account password goes
/// through the console only, as on the first grid.
///
/// `source` is the Tranquillity tree this grid runs from — the pin's for the
/// pair's grid a, the cross leg's for grid b when the run is the cross
/// revision (Q37a1c). The GridServer executable and the two inventory lists
/// the ini names all come from that tree, so the cross run's grids share
/// none of them; the pair's two grids run from the pin's tree and share them.
#[cfg(target_os = "linux")]
fn start_hg_robust(
    root: &Path,
    source: &Path,
    public_port: u16,
    private_port: u16,
    passwords: &[String],
    grid: &HgGrid,
    store: &HgRegionStore,
) -> Result<super::Proc, String> {
    let binary = live::tree_grid_server_binary(source);
    if !binary.is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    let hg_dir = root.join(grid.subdirectory);
    fs::create_dir_all(&hg_dir)
        .map_err(|error| format!("could not create {}: {error}", hg_dir.display()))?;
    let database = hg_dir.join("robust.db");
    let library = live::tree_inventory_library(source);
    let assets = live::tree_asset_set(source);
    if !library.is_file() {
        return Err(format!("missing {}", library.display()));
    }
    if !assets.is_file() {
        return Err(format!("missing {}", assets.display()));
    }
    let maptiles = hg_dir.join("maptiles");
    let ini = hg_robust_ini(
        super::ADVERTISED,
        public_port,
        private_port,
        database.to_str().ok_or("database path is not utf-8")?,
        library.to_str().ok_or("library path is not utf-8")?,
        assets.to_str().ok_or("asset set path is not utf-8")?,
        maptiles.to_str().ok_or("map tile path is not utf-8")?,
        grid,
        store,
    )?;
    let ini_path = hg_dir.join("robust.ini");
    live::write_secret(&ini_path, &ini)?;
    let empty = hg_dir.join("robust-empty");
    fs::create_dir_all(&empty)
        .map_err(|error| format!("could not create {}: {error}", empty.display()))?;
    let log = hg_dir.join("robust.log");
    println!(
        "live: {} HG Robust on {}:{public_port} (private {private_port})",
        grid.label,
        super::ADVERTISED
    );
    let ini_arg = ini_path.to_str().ok_or("robust ini path is not utf-8")?;
    let empty_arg = empty.to_str().ok_or("robust config path is not utf-8")?;
    let mut proc = super::spawn_proc(
        &binary,
        &[
            "--inimaster",
            ini_arg,
            "--inidirectory",
            empty_arg,
            "--console",
            "basic",
        ],
        binary.parent().unwrap_or(Path::new(".")),
        &log,
        true,
    )?;
    super::wait_log(
        &mut proc.child,
        &log,
        super::PROMPT,
        live::START_TIMEOUT,
        passwords,
    )?;
    live::require_listen(proc.listen_pid, super::ADVERTISED, public_port)?;
    live::require_listen(proc.listen_pid, super::ADVERTISED, private_port)?;
    verify_hg_connectors(&log, passwords)?;
    Ok(proc)
}

/// The hypergrid connectors loaded, in the Robust log the process writes its
/// console to. The prompt means the connector pass finished
/// (`GridServerRuntime.Initialize` loads them before the console runs), so
/// the counts are final, not a snapshot of a pass in flight. A connector
/// whose constructor threw logs `Failed to load` and Robust carries on
/// (`ServerUtils.LoadPlugin` turns the exception into null); the absence
/// check is what turns that silence into a failure.
#[cfg(target_os = "linux")]
fn verify_hg_connectors(log: &Path, passwords: &[String]) -> Result<(), String> {
    let text = hg_log_text(log)?;
    for (needle, at_least) in HG_CONNECTORS {
        let found = text.matches(needle).count();
        if found < at_least {
            return Err(format!(
                "the second grid's Robust logged {needle:?} {found} time(s), expected at least {at_least}\n{}",
                super::tail(log, passwords)
            ));
        }
    }
    if text.contains("[SERVER]: Failed to load") {
        return Err(format!(
            "the second grid's Robust failed to load a connector\n{}",
            super::tail(log, passwords)
        ));
    }
    Ok(())
}

/// The whole log, bounded before the read allocates: the capped reader in
/// [`hg_log_bytes`] takes at most `HG_LOG_BYTES + 1` bytes and refuses past
/// the bound under its own id, the way `avatar_live.rs` bounds the avatar
/// service's log reads. The connector lines are Information-level and reach
/// the console sink, whose threshold is Information without a `[Logging]`
/// section (`OpenSimConsoleLoggerProvider.cs` 44 and 78-85).
#[cfg(target_os = "linux")]
fn hg_log_text(log: &Path) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&hg_log_bytes(log, HG_LOG_BYTES)?).into_owned())
}

/// The bounded read itself, with the limit a parameter so the refusal is
/// testable against a small file the way `avatar_live.rs`'s is. A missing
/// log reads as empty: `start_hg_robust` waits for this log's console
/// prompt before the verification reads it, so that arm is defensive.
#[cfg(any(target_os = "linux", test))]
fn hg_log_bytes(log: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = match fs::File::open(log) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("could not read {}: {error}", log.display())),
    };
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", log.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!(
            "{} exceeds {} ({limit} bytes)",
            log.display(),
            ferroan_diag::LIVE_HG_LOG_BYTES
        ));
    }
    Ok(bytes)
}

/// One hypergrid grid's region: one C# region in its own working directory,
/// on the plain `Grid.ini` path. The region's `[Const]` section points
/// straight at this grid's Robust — the proxy fields carry the Robust ports
/// because no proxy stands in front of a hypergrid grid — so the published
/// `GridCommon.ini` resolves every service URI against it with no rewrite.
#[cfg(target_os = "linux")]
fn start_hg_region(
    root: &Path,
    publish: &Path,
    source: &Path,
    password: &str,
    [public_port, private_port, region_port]: [u16; 3],
    passwords: &[String],
    grid: &HgGrid,
) -> Result<super::Proc, String> {
    println!(
        "live: {} region {} on {}:{region_port}",
        grid.label,
        grid.region_name,
        super::ADVERTISED
    );
    let spec = super::RegionStart {
        ferroan: false,
        login_only: false,
        name: grid.region_name,
        uuid: grid.region_uuid,
        x: grid.x,
        y: grid.y,
        http_bind: super::ADVERTISED,
        udp_bind: super::ADVERTISED,
        advertised: super::ADVERTISED,
        http_port: region_port,
        public_proxy: public_port,
        private_proxy: private_port,
        capture: None,
        asset_uri: None,
        account_uri: None,
        auth_uri: None,
        grid_uri: None,
        griduser_uri: None,
        agentprefs_uri: None,
        profiles_uri: None,
        presence_uri: None,
        avatar_uri: None,
        inventory_uri: None,
        metrics_port: None,
        // The second grid carries no selection, which is what it carried
        // before Q153a. The combination that would make this arm wrong -
        // `--physics` with `--hg` on a grid run - is refused at parse time by
        // `live_args.rs`'s `enforce_flags`, so no run reaches a region built
        // here with a selection the second grid cannot carry. Passing the
        // selection through instead is a later row's: the hypergrid scenarios
        // belong to them (docs/LIVE.md's Grid mode section).
        physics: crate::live_args::Physics::Shipped,
        store: super::RegionStore::Standard,
        parcel_seed: None,
        groups_uri: None,
        patch_materials: false,
        viewer_cache: false,
        objects_culling: false,
        probe_parts: false,
        sit_store: false,
        // Q895: a set is installed into the first grid's home region only; the
        // second grid's region carries none, the way it carries no physics
        // selection.
        scripted: None,
        physics_course: false,
        teleport_probe: None,
        remote_console: false,
        estate_owner: grid.estate_owner,
    };
    super::start_region(
        &root.join(format!("{}-region", grid.subdirectory)),
        publish,
        source,
        password,
        &spec,
        passwords,
        false,
    )
}

/// What the run reports about one hypergrid grid: the region registered with
/// its grid service, the stores in place, the account row in the account
/// store, and — for the pair's MySQL region store (Q37a1b) — the region's own
/// row in it.
///
/// The registration query is the grid service's own `show region name`
/// (`GridService.cs` 109-113, 976-990), which prints the region's ID row.
/// The name is quoted because the console parser keeps a quoted run as one
/// parameter. The UUID needle is the witness: the grid service learns it
/// only through the region's registration, so its presence in this log means
/// the region is registered — the query only forces the display.
#[cfg(target_os = "linux")]
fn verify_hg_grid(
    robust: &mut super::Proc,
    [public_port, private_port, region_port]: [u16; 3],
    root: &Path,
    passwords: &[String],
    grid: &HgGrid,
    store: &HgRegionStore,
) -> Result<String, String> {
    let stdin = robust
        .stdin
        .as_mut()
        .ok_or("a hypergrid grid's Robust was started without a console")?;
    use std::io::Write;
    let command = format!("show region name \"{}\"\n", grid.region_name);
    stdin
        .write_all(command.as_bytes())
        .map_err(|error| format!("could not write the show region command: {error}"))?;
    stdin
        .flush()
        .map_err(|error| format!("could not write the show region command: {error}"))?;
    super::wait_log(
        &mut robust.child,
        &robust.log,
        grid.region_uuid,
        Duration::from_secs(60),
        passwords,
    )
    .map_err(|error| {
        format!(
            "the {}'s region did not register with its grid service: {error}",
            grid.label
        )
    })?;
    verify_hg_stores(root, grid)?;
    let store_note = match store {
        HgRegionStore::Null => String::new(),
        HgRegionStore::Mysql { database, .. } => {
            verify_mysql_region_row(grid, database, &robust.log, passwords)?;
            format!("; region store MySQL {database} holds the region's row")
        }
    };
    Ok(format!(
        "{label}: HG Robust on {advertised}:{public_port} (private {private_port}); region {region_name} on {advertised}:{region_port} registered with its grid service\n\
         {label}: account {account_first} {account_last} {estate_owner} in robust.db; stores robust.db, robust.db.assets, robust.db.auth and region OpenSim.db in place{store_note}",
        label = grid.label,
        advertised = super::ADVERTISED,
        region_name = grid.region_name,
        account_first = grid.account_first,
        account_last = grid.account_last,
        estate_owner = grid.estate_owner,
    ))
}

/// The region's own row in the pair grid's MySQL region store: the
/// registration above wrote it through the pin's `IRegionData`, and the
/// hyperlink rows the baseline records are written the same way
/// (`HypergridLinker.AddHyperlinkRegion`, `HypergridLinker.cs` 493-500). The
/// count answers `1` or `0`; anything else is the query's own error text and
/// fails the run.
#[cfg(target_os = "linux")]
fn verify_mysql_region_row(
    grid: &HgGrid,
    database: &str,
    log: &Path,
    passwords: &[String],
) -> Result<(), String> {
    // The UUID is one of this module's own constants, a valid v4 the tests
    // pin; it carries no quote or break for the statement to carry.
    let sql = format!(
        "SELECT COUNT(*) FROM regions WHERE uuid = '{}';",
        grid.region_uuid
    );
    let count = crate::form_compare::docker_mysql_query(database, &sql)
        .map_err(|error| format!("could not read the {} region store: {error}", grid.label))?;
    if count.trim() != "1" {
        return Err(format!(
            "the {}'s region row is not in its MySQL region store (count {:?})\n{}",
            grid.label,
            count.trim(),
            super::tail(log, passwords)
        ));
    }
    Ok(())
}

/// The four store files the run must leave behind: the grid's three SQLite
/// stores beside its ini, and its region's store in its own working
/// directory. The pair's grids keep these three SQLite stores — accounts,
/// assets and authentication — and write their region store to MySQL instead
/// of a file (`verify_mysql_region_row` witnesses it).
#[cfg(target_os = "linux")]
fn verify_hg_stores(root: &Path, grid: &HgGrid) -> Result<(), String> {
    let hg_dir = root.join(grid.subdirectory);
    for name in ["robust.db", "robust.db.assets", "robust.db.auth"] {
        let path = hg_dir.join(name);
        if !path.is_file() {
            return Err(format!(
                "the {}'s store {} is missing",
                grid.label,
                path.display()
            ));
        }
    }
    let region_db = root
        .join(format!("{}-region", grid.subdirectory))
        .join("OpenSim.db");
    if !region_db.is_file() {
        return Err(format!(
            "the {}'s region store {} is missing",
            grid.label,
            region_db.display()
        ));
    }
    verify_hg_account(&hg_dir.join("robust.db"), grid)
}

/// The account row the console `create user` wrote: the name and address the
/// region's `[Estates]` section names, under the UUID it names. The row is
/// read with the same SQLite driver the harness already uses for the
/// neighbour's terrain seed.
#[cfg(target_os = "linux")]
fn verify_hg_account(database: &Path, grid: &HgGrid) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start the account check runtime: {error}"))?;
    runtime.block_on(async {
        use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};
        let mut conn =
            SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(database))
                .await
                .map_err(|error| {
                    format!("could not open the {}'s account store: {error}", grid.label)
                })?;
        let row = sqlx::query(
            "SELECT FirstName, LastName, Email FROM UserAccounts WHERE PrincipalID = ?",
        )
        .bind(grid.estate_owner)
        .fetch_optional(&mut conn)
        .await
        .map_err(|error| format!("could not read the {}'s account store: {error}", grid.label))?;
        let Some(row) = row else {
            return Err(format!(
                "the {}'s store has no account row for {}",
                grid.label, grid.estate_owner
            ));
        };
        // The fallible accessor: a database row is outside input, so an
        // absent or undecodable column answers as an error, the way every
        // other step in this function does, instead of panicking the run.
        let first: String = row
            .try_get("FirstName")
            .map_err(|error| format!("could not read the account row's FirstName: {error}"))?;
        let last: String = row
            .try_get("LastName")
            .map_err(|error| format!("could not read the account row's LastName: {error}"))?;
        let email: Option<String> = row
            .try_get("Email")
            .map_err(|error| format!("could not read the account row's Email: {error}"))?;
        conn.close().await.map_err(|error| {
            format!(
                "could not close the {}'s account store: {error}",
                grid.label
            )
        })?;
        if first != grid.account_first
            || last != grid.account_last
            || email.as_deref() != Some(grid.account_email)
        {
            return Err(format!(
                "the {}'s account row is {first} {last} {:?}",
                grid.label,
                email.as_deref()
            ));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The descriptor the emitter tests render: the second grid's identity
    /// and store, with the test run's paths.
    fn test_grid() -> HgGrid {
        second_grid()
    }

    /// Render the emitter with test values: a distinct loopback address and
    /// ports, and slash-separated paths the way the first grid's emitter
    /// tests pass them on Windows.
    fn rendered() -> String {
        rendered_with(&HgRegionStore::Null)
    }

    /// [`rendered`] against one region store.
    fn rendered_with(store: &HgRegionStore) -> String {
        hg_robust_ini(
            Ipv4Addr::new(127, 0, 0, 5),
            8102,
            8103,
            "q37a1a-run/hg/robust.db",
            "q37a1a-run/Libraries.xml",
            "q37a1a-run/assets/AssetSets.xml",
            "q37a1a-run/hg/maptiles",
            &test_grid(),
            store,
        )
        .unwrap()
    }

    #[test]
    fn the_second_grid_ini_carries_the_keys_the_pin_reads() {
        let ini = rendered();
        // The two URIs every hypergrid constructor resolves, and the linker
        // key that constructs GridInfo at all.
        for needle in [
            "[Hypergrid]\n",
            "    HomeURI = \"http://127.0.0.5:8102\"\n",
            "    GatekeeperURI = \"http://127.0.0.5:8102\"\n",
            "    HypergridLinker = true\n",
            "    MapTileDirectory = \"q37a1a-run/hg/maptiles\"\n",
            "    AssetService = \"OpenSim.Services.AssetService.dll:AssetService\"\n",
        ] {
            assert!(ini.contains(needle), "missing {needle:?}");
        }
        // The gatekeeper's mandatory keys and the user agent's, which throw
        // without them (GatekeeperService.cs 105-106, UserAgentService.cs
        // 120-131).
        for needle in [
            "[GatekeeperService]\n    LocalServiceModule = \"OpenSim.Services.HypergridService.dll:GatekeeperService\"\n",
            "    AllowTeleportsToAnyRegion = true\n",
            "[UserAgentService]\n    LocalServiceModule = \"OpenSim.Services.HypergridService.dll:UserAgentService\"\n",
            "    GatekeeperService = \"OpenSim.Services.HypergridService.dll:GatekeeperService\"\n",
        ] {
            assert!(ini.contains(needle), "missing {needle:?}");
        }
        // The two public-facing services' auth shape and the instant
        // message gate.
        for needle in [
            "[HGInventoryService]\n",
            "[HGAssetService]\n",
            "    UserAccountsService = \"OpenSim.Services.UserAccountService.dll:UserAccountService\"\n",
            "    AuthType = None\n",
            "    InGatekeeper = True\n",
        ] {
            assert!(ini.contains(needle), "missing {needle:?}");
        }
        assert_eq!(ini.matches("    AuthType = None\n").count(), 2);
        // The login service's hypergrid pair, and the grid identity.
        for needle in [
            "    UserAgentService = \"OpenSim.Services.HypergridService.dll:UserAgentService\"\n",
            "    HGInventoryServicePlugin = \"HGInventoryService@OpenSim.Services.HypergridService.dll:HGSuitcaseInventoryService\"\n",
            "    gridname = \"Ferroan HG Grid\"\n",
            "    gridnick = \"ferroan-hg\"\n",
        ] {
            assert!(ini.contains(needle), "missing {needle:?}");
        }
        // The Serilog redirection this run needs beside the first grid's.
        assert!(ini.contains("    logfile = \"q37a1a-run/hg/OpenSim.Server.GridServer.log\"\n"));
        // The SQLite stores, each on its own file.
        assert!(ini.contains("Data Source=q37a1a-run/hg/robust.db;"));
        assert!(ini.contains("Data Source=q37a1a-run/hg/robust.db.assets;"));
        assert!(ini.contains("Data Source=q37a1a-run/hg/robust.db.auth;"));
    }

    #[test]
    fn the_second_grid_service_list_carries_every_connector() {
        let ini = rendered();
        let list = ini
            .split("[ServiceList]\n")
            .nth(1)
            .expect("the service list section")
            .split('\n')
            .take_while(|line| !line.starts_with('['))
            .collect::<Vec<_>>()
            .join("\n");
        let entries: Vec<&str> = list
            .lines()
            .filter(|line| line.contains(" = \""))
            .map(|line| line.split(" = ").next().expect("key").trim())
            .collect();
        // The example's base list plus its seven hypergrid additions, in the
        // example's order: nothing extra, nothing dropped.
        assert_eq!(
            entries,
            [
                "AssetServiceConnector",
                "InventoryInConnector",
                "GridServiceConnector",
                "GridInfoServerInConnector",
                "AuthenticationServiceConnector",
                "AvatarServiceConnector",
                "LLLoginServiceInConnector",
                "PresenceServiceConnector",
                "UserAccountServiceConnector",
                "GridUserServiceConnector",
                "AgentPreferencesServiceConnector",
                "FriendsServiceConnector",
                "MapAddServiceConnector",
                "MapGetServiceConnector",
                "MuteListConnector",
                "GatekeeperServiceInConnector",
                "UserAgentServerConnector",
                "HeloServiceInConnector",
                "HGFriendsServerConnector",
                "InstantMessageServerConnector",
                "HGInventoryServiceConnector",
                "HGAssetServiceConnector",
            ]
        );
        // The two @-prefixed entries name their config sections, which is
        // what makes the loader log them under the handler class a second
        // time (GridServiceConnectorLoader.cs 74-92).
        assert!(list.contains("HGInventoryService@8102/"));
        assert!(list.contains("HGAssetService@8102/"));
    }

    #[test]
    fn the_second_grid_ports_stay_inside_the_run_base() {
        let ini = rendered();
        let allowed = [8102u16, 8103];
        assert!(
            crate::ports::ports_outside(&ini, &allowed).is_empty(),
            "{ini}"
        );
    }

    #[test]
    fn the_second_grid_ini_refuses_what_it_cannot_write() {
        let base = (
            Ipv4Addr::new(127, 0, 0, 5),
            8102u16,
            8103u16,
            "run/hg/robust.db",
            "run/Libraries.xml",
            "run/assets/AssetSets.xml",
            "run/hg/maptiles",
        );
        // Zero or equal ports.
        let (bind, public, private, database, library, assets, maptiles) = base;
        let grid = test_grid();
        let null = HgRegionStore::Null;
        assert!(
            hg_robust_ini(
                bind, 0, private, database, library, assets, maptiles, &grid, &null
            )
            .is_err()
        );
        assert!(
            hg_robust_ini(
                bind, public, 0, database, library, assets, maptiles, &grid, &null
            )
            .is_err()
        );
        assert!(
            hg_robust_ini(
                bind, public, public, database, library, assets, maptiles, &grid, &null
            )
            .is_err()
        );
        // A quote or a break in any interpolated value.
        assert!(
            hg_robust_ini(
                bind, public, private, "ru\nb.db", library, assets, maptiles, &grid, &null
            )
            .is_err()
        );
        assert!(
            hg_robust_ini(
                bind, public, private, database, library, assets, "", &grid, &null
            )
            .is_err()
        );
        assert!(
            hg_robust_ini(
                bind, public, private, database, library, assets, "ru\nb", &grid, &null
            )
            .is_err()
        );
        // The MySQL connection string is interpolated like every other value
        // (Q37a1b): a quote or a break in it is refused the same way.
        let mysql = |connection: &str| {
            hg_robust_ini(
                bind,
                public,
                private,
                database,
                library,
                assets,
                maptiles,
                &grid,
                &HgRegionStore::Mysql {
                    database: "run-db".to_string(),
                    connection: connection.to_string(),
                },
            )
        };
        assert!(mysql("Server=127.0.0.1;Password=a\"b;").is_err());
        assert!(mysql("Server=127.0.0.1;\nPassword=x;").is_err());
        assert!(mysql("Server=127.0.0.1;Password=x;").is_ok());
    }

    /// Q37a1b: the pair's grids render the MySQL region store, and the Null
    /// store's shape stays exactly as Q37a1a rendered it — the two stores are
    /// the only difference the pair makes to the second grid's config.
    #[test]
    fn the_pair_grids_render_the_mysql_region_store() {
        let mysql = rendered_with(&HgRegionStore::Mysql {
            database: "q37a1b_a_4242".to_string(),
            connection: "Server=127.0.0.1;Port=13306;Database=q37a1b_a_4242;User ID=ferroan;Password=ferroan;SslMode=None;Pooling=false".to_string(),
        });
        for needle in [
            "    StorageProvider = \"OpenSim.Data.MySQL.dll\"\n",
            "    ConnectionString = \"Server=127.0.0.1;Port=13306;Database=q37a1b_a_4242;User ID=ferroan;Password=ferroan;SslMode=None;Pooling=false\"\n",
        ] {
            assert!(mysql.contains(needle), "missing {needle:?}");
        }
        // The realm stays the pin's default, so no Realm key is written, and
        // the region store's Null shape is gone from this render. The
        // presence service keeps its own Null provider in both variants —
        // SQLite has no IPresenceData either — so only the region store's
        // comment is checked for absence here.
        assert!(!mysql.contains("Realm"));
        assert!(!mysql.contains("SQLite has no IRegionData. Null keeps"));
        // Everything else is the Null render's: the pair changes the store
        // and nothing around it. Both renders go through the same strip of
        // the store's own lines — its comment, its provider line and the
        // MySQL render's connection string — and must come out equal line
        // for line. The strip is scoped to the section that carries them,
        // because `[PresenceService]` has a `StorageProvider` line of its own
        // that stays Null in both renders: stripping every provider line in
        // the file would let a provider changed outside `[GridService]` pass
        // as "everything else is the Null render's", which is the one
        // regression this comparison exists to catch.
        let null = rendered();
        let strip_store = |text: &str| -> String {
            let mut section = String::new();
            text.lines()
                .filter(|line| {
                    if line.starts_with('[') && line.trim_end().ends_with(']') {
                        section.clear();
                        section.push_str(line.trim_end());
                    }
                    let store_line = line.starts_with("    ;; SQLite has no IRegionData")
                        || line.starts_with("    ;; The pair's grids write")
                        || line.starts_with(
                            "    ConnectionString = \"Server=127.0.0.1;Port=13306;Database=q37a1b",
                        );
                    let region_provider = section == "[GridService]"
                        && line.contains("StorageProvider = \"OpenSim.Data.");
                    !(store_line || region_provider)
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(strip_store(&mysql), strip_store(&null));
        // The grid's own identity renders from its descriptor: the partner
        // grid's name and nick, not the second grid's.
        let mut partner = test_grid();
        partner.grid_name = "Ferroan HG Partner Grid";
        partner.grid_nick = "ferroan-hg-partner";
        let ini = hg_robust_ini(
            Ipv4Addr::new(127, 0, 0, 5),
            8102,
            8103,
            "q37a1b-run/hg-b/robust.db",
            "q37a1a-run/Libraries.xml",
            "q37a1a-run/assets/AssetSets.xml",
            "q37a1b-run/hg-b/maptiles",
            &partner,
            &HgRegionStore::Null,
        )
        .unwrap();
        assert!(ini.contains("    gridname = \"Ferroan HG Partner Grid\"\n"));
        assert!(ini.contains("    gridnick = \"ferroan-hg-partner\"\n"));
        assert!(!ini.contains("Ferroan HG Grid"));
    }

    #[test]
    fn the_second_grid_uuids_are_valid_v4() {
        // The region UUID is the registration needle and the estate owner
        // UUID the account row's key; both go into the C# server as UUIDs.
        for value in [HG_REGION_UUID, HG_ESTATE_OWNER] {
            let uuid = uuid::Uuid::parse_str(value)
                .unwrap_or_else(|error| panic!("{value} does not parse: {error}"));
            assert_eq!(uuid.get_version_num(), 4, "{value} is not v4");
            // The variant bits: RFC 4122 sets the high two bits of the
            // ninth byte to 10.
            assert_eq!(uuid.as_bytes()[8] & 0xC0, 0x80, "{value} is not RFC 4122");
        }
        assert_ne!(HG_REGION_UUID, live::REGION_UUID);
        assert_ne!(HG_ESTATE_OWNER, live::ESTATE_OWNER);
    }

    #[test]
    fn the_second_grid_log_read_refuses_past_its_bound() {
        // The bound reports under its own id, the way `avatar_live.rs`'s
        // does: a small limit against a small file proves the refusal, and
        // the in-cap read returns the file's own bytes.
        let dir = ferroan_testkit::TempDir::new("ferroan-hg-log");
        let path = dir.path().join("robust.log");
        fs::write(&path, b"12345").unwrap();
        let error = hg_log_bytes(&path, 4).unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_HG_LOG_BYTES),
            "the refusal does not name the limit id: {error}"
        );
        let bytes = hg_log_bytes(&path, 8).unwrap();
        assert_eq!(bytes, b"12345");
    }

    /// Seeds four stores — the run's provisioned account, a mismatch, an
    /// absent row and an invalid-UTF-8 blob where the check reads a String —
    /// and requires the check to answer each one: accept, refuse as a
    /// mismatch, refuse as absent, and refuse as a decode error rather than
    /// panic. The setup runtime ends before the check builds its own, so no
    /// runtime nests inside another.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_second_grid_account_check_answers_what_the_store_holds() {
        let dir = ferroan_testkit::TempDir::new("ferroan-hg-account");
        let matching = dir.path().join("matching.db");
        let mismatch = dir.path().join("mismatch.db");
        let empty = dir.path().join("empty.db");
        let blob_first = dir.path().join("blob.db");

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            async fn seed(path: &std::path::Path, insert: &str) {
                use sqlx::{Connection, Executor, SqliteConnection, sqlite::SqliteConnectOptions};
                // The store does not exist yet: sqlx's default refuses to
                // create one, and the harness's other sites connect to files
                // the C# side or a fixture copy already made.
                let mut conn = SqliteConnection::connect_with(
                    &SqliteConnectOptions::new()
                        .filename(path)
                        .create_if_missing(true),
                )
                .await
                .unwrap();
                // The pin's read names these three columns; the table carries
                // no NOT NULL, so the undecodable case has a way in.
                conn.execute(
                    "CREATE TABLE UserAccounts (PrincipalID TEXT PRIMARY KEY, FirstName TEXT, LastName TEXT, Email TEXT)",
                )
                .await
                .unwrap();
                if !insert.is_empty() {
                    conn.execute(insert).await.unwrap();
                }
                conn.close().await.unwrap();
            }
            seed(
                &matching,
                &format!(
                    "INSERT INTO UserAccounts (PrincipalID, FirstName, LastName, Email) VALUES ('{HG_ESTATE_OWNER}', '{HG_ACCOUNT_FIRST}', '{HG_ACCOUNT_LAST}', '{HG_ACCOUNT_EMAIL}')"
                ),
            )
            .await;
            seed(
                &mismatch,
                &format!(
                    "INSERT INTO UserAccounts (PrincipalID, FirstName, LastName, Email) VALUES ('{HG_ESTATE_OWNER}', '{HG_ACCOUNT_FIRST}', '{HG_ACCOUNT_LAST}', 'other@example.invalid')"
                ),
            )
            .await;
            seed(&empty, "").await;
            // X'DE89' is a blob, and a TEXT-affinity column keeps blobs as
            // blobs, so the check reads a non-UTF-8 value where it reads a
            // String — the decode refusal sqlx-sqlite actually reaches (its
            // NULL decodes to an empty string rather than erroring).
            seed(
                &blob_first,
                &format!(
                    "INSERT INTO UserAccounts (PrincipalID, FirstName, LastName, Email) VALUES ('{HG_ESTATE_OWNER}', X'DE89', '{HG_ACCOUNT_LAST}', '{HG_ACCOUNT_EMAIL}')"
                ),
            )
            .await;
        });
        drop(runtime);

        let grid = second_grid();
        verify_hg_account(&matching, &grid).unwrap();

        let error = verify_hg_account(&mismatch, &grid).unwrap_err();
        assert!(error.contains("account row is"), "{error}");

        let error = verify_hg_account(&empty, &grid).unwrap_err();
        assert!(error.contains("no account row"), "{error}");

        // The blob answers as the decode refusal the fallible accessor
        // returns; the panicking `row.get` would fail this test instead.
        let error = verify_hg_account(&blob_first, &grid).unwrap_err();
        assert!(error.contains("FirstName"), "{error}");
    }
}
