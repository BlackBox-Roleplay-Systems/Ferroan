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
// Also cited, under its own notice (MPL-2.0):
//   Source/OpenSim.Server.GridServer/GridHttpServerFactory.cs,
//   Source/OpenSim.Services.AvatarService/AppearanceService.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework.Servers/MainServer.cs
//   Source/OpenSim.Server.GridServer/GridHttpServerFactory.cs
//   Source/OpenSim.Server.Handlers/Profiles/UserProfilesConnector.cs
//   Source/OpenSim.Services.UserProfilesService/UserProfilesService.cs
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs
//   Source/OpenSim.Services.UserAccountService/UserAccountService.cs
//   Source/OpenSim.Services.AvatarService/AppearanceService.cs
//   Source/OpenSim.Services.InventoryService/LibraryService.cs
//   Source/OpenSim.Services.LLLoginService/LLLoginService.cs
//   Source/OpenSim.Server.Handlers/Login/LLLoginServiceInConnector.cs
//   Source/OpenSim.Services.GridService/HypergridLinker.cs
//   Source/OpenSim.Server.Handlers/Grid/GridInfoServerInConnector.cs
//   plus 2 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The grid-services process. This build listens for the asset, user-account,
//! user-alias, authentication, authorization, avatar, agent-preferences,
//! user-profiles, estate, Experience, friends, inventory, grid and mute-list
//! routes whose ini sections are present, and serves each on the port its
//! `[ServiceList]` entry names (Q821). The pin opens one `BaseHttpServer` per
//! distinct port (`MainServer.GetHttpServer`, `MainServer.cs` 375-400) and
//! hands every connector the server its entry names, so a route is on one
//! listener's table and no other's; this build does the same, with one
//! `Router` and one root dispatch per port. An entry with no port, an entry on
//! port 0, and `[Network] port` itself are the one listener
//! `GridHttpServerFactory` opens first, and every listener binds the one
//! `[Network] bind_ip_address`.
//!
//! `[Network] ConsolePort` names the listener the remote console is wired to,
//! and `0` or its absence is `[Network] port` (`GridHttpServerFactory.cs`
//! 124-127). `[Network] https_main` and `https_listener` refuse the start: this
//! build serves HTTP only. The start logs one line per listener naming its
//! address, port and routes, and warns when one listener that is not on
//! loopback serves both a connector the shipped ini names on
//! `${Const|PublicPort}` and one it names on `${Const|PrivatePort}`.
//!
//! A connector the list does not name serves no route. Its section still opens
//! the store the services that read it in this process need: the pin's
//! `LLLoginService` loads the seven services the login seam requires from their
//! own sections and not through their connectors, so an ini that lists login on
//! the public port and leaves `[UserAccountService]` unlisted still logs in,
//! and simply serves no account route. An ini with no connector list at all
//! keeps serving every section it has, on `[Network] port`, which is what this
//! build did before Q821 and what the live harness's ini does.
//!
//! The login connector gates the same way — listed in `[ServiceList]` or
//! `[Startup] ServiceConnectors`, or, with no list, when `[LoginService]` is
//! present — and the process mounts the native login service there (P1.13g1,
//! Q36g1) over the seven services the seam requires: account, auth, grid
//! user, grid, presence, avatar and inventory. It refuses the startup rather
//! than serve half a login when the ini names a module other than the pin's,
//! omits any of the seven sections, or names a `FriendsService` or
//! `LibraryService` key the grid cannot serve; the pin's Robust survives each
//! of those and starts with login absent or faulting, a difference
//! `docs/found/Q36a.md` records. It no longer refuses a root-path neighbour
//! (`UserProfilesService` or `GridInfoService`): the pin's one server answers
//! `/` by content type over one table shared by every connector, and
//! `ferroan_services::root` owns that path for all of them (Q816, which
//! closes what D-Q34f-the-profiles-and-grid-info-root-pair-is-refused
//! recorded). One table per listener since Q821, so the profiles and grid-info
//! methods join the root only where their own entries put them.
//! `docs/found/Q36g2.md` records the harness wiring a run with the Rust login
//! needs around the mount.
//!
//! Configuration is loaded the way `GridServerConfigSource` loads it.
//! `--inimaster` defaults to `OpenSim.Server.GridServer.ini` in the working
//! directory. Repeat `--inifile` for extra files. `--inidirectory` defaults
//! to `config` and is skipped when that directory is absent.
//!
//! An asset database must already be a Tranquillity AssetStore: SQLite version
//! 6, MySQL version 10, or PostgreSQL version 9. A user-account database must
//! already be at UserAccount version 4. An authentication database must
//! already be an AuthStore: SQLite version 2, MySQL version 4, or PostgreSQL
//! version 3. A grid-user database must already be a GridUserStore: SQLite
//! version 1, MySQL version 2, or PostgreSQL version 2. An agent preferences
//! database must already be AgentPrefs: SQLite version 2, MySQL version 1, or
//! PostgreSQL version 1. A friends database must already be a FriendsStore:
//! SQLite version 2, MySQL version 4, or PostgreSQL version 3. A mute-list
//! database must already be a MuteListStore: SQLite version 1, MySQL version 1,
//! or PostgreSQL version 2. An inventory database must already be an inventory
//! store: XInventoryStore SQLite version 3, InventoryStore MySQL version 8, or
//! InventoryStore PostgreSQL version 11. An offline IM database must already be
//! an IM_Store: SQLite version 1, MySQL version 5, or PostgreSQL version 3.
//! This program does not
//! create or migrate those files. User aliases need a table the pin does not
//! ship for SQLite; the process refuses to start that section until the table
//! exists. Authorization does not open a database. The estate, Experience,
//! inventory and offline IM connectors are served only when listed in
//! `[ServiceList]` or
//! `[Startup] ServiceConnectors` (or, with no list, when their section is
//! present). The shipped grid ini comments the first two out and lists the
//! inventory one on the port `[Network]` itself uses, so it serves
//! `POST /xinventory`; an ini that drops that line does not, and an ini with no
//! list at all serves all three from their sections. An estate database must
//! already be an EstateStore: SQLite version 13, MySQL version 38, or
//! PostgreSQL version 16. An Experience database must be MySQL Experience
//! version 4, the only Experience store the pin has. A grid service regions
//! database must already be a Tranquillity regions store, and the pin has
//! three: Null, MySQL version 11 and PostgreSQL, with no SQLite one. This
//! build's grid opener serves the Null and MySQL ones and refuses a
//! `StorageProvider` naming the PostgreSQL regions store the services crate
//! already ships, which the pin's `GridServiceBase` loads like any other
//! `IRegionData` plugin, so the start refuses and the process exits with it.
//! The Groups V2 connector serves `POST /groups` and is selected the way the
//! estate and Experience connectors are; it opens a SQLite `os_groups_Store`
//! (version 2) and the grid-user store its `[GridUserService]` section names.
//! It serves the nine reads and the eleven writes (Q33e); the change notifier
//! the pin's `[Groups] SecretKey` selects is P1.10f.
//!
//! The hypergrid connector (P1.14f1, Q37f1) serves `POST /hg-groups` beside it
//! over the same `[Groups]` section and the same stores, and is a second entry
//! in `[ServiceList]` rather than a key of the first: `HGGroupsServiceRobustConnector`
//! names its own module and reads `[Startup]`/`[Hypergrid]`/`[Groups] HomeURI`
//! plus the `OfflineIMService` and `UserAccountService` plugins the invitations
//! and the universal identifiers need. `POSTGROUP` and `ADDNOTICE` are the only
//! two methods `ControlPlaneAccess.Authorize` gates, so they are refused 403
//! from an address that is not a trusted control-plane host, and the other six
//! are reached by any grid that holds the group's `AccessToken`. The entry is a
//! row of the plan's service table like any other, so nothing is refused for its
//! naming a port of its own and it is served on the listener that name gives,
//! `[Network] port` when it names none: `GridServer.HG.ini.example` puts
//! `HGGroupsServiceConnector` on `${Const|PublicPort}` (162), where the Groups V2
//! line (140) and `[Network] port` (168) are `${Const|PrivatePort}`, so the two
//! connectors answer on two listeners and not one.
//!
//! The three map image connectors (Q30) are rows of the same table: each is
//! served on the listener its own entry names, `MapImageHttp::open` reads the
//! `[MapImageService]` section's keys, the shard gate and the grid check for
//! the port it is given, and the grid handle the grid block stashes is passed
//! on when the section and the `GridService` key both ask for it. A map
//! listener answers the paths no other route claimed with the pin's dispatch
//! tail rather than the unknown-path page the other listeners answer with, so
//! its router joins that listener as its fallback
//! (`docs/found/Q821.md`).
//!
//! The user profiles service (`ferroan_services::profiles`, Q34f) serves
//! `POST /` — the JSON-RPC route `UserProfilesConnector` registers its
//! eighteen names on — when its entry is listed and `[UserProfilesService]` is
//! present with `Enabled` true, the pin's own gate
//! (`UserProfilesConnector.cs` 71-75): a section that is not enabled registers
//! nothing and the route answers every method `-32600`, the pin's answer for an
//! empty handler table that `fixtures/profiles/trust.json` records. The store
//! must already be a
//! Tranquillity UserProfiles database (SQLite version 4, MySQL version 5, or
//! PostgreSQL version 6); this program does not create or migrate it. The
//! section's `UserAccountService` key names the account plugin the service
//! loads for the preference email lookups (`UserProfilesService.cs` 49-60),
//! over the `[UserAccountService]` section; a shape that leaves the pin
//! without one degrades to the settings-error refusal Q34e recorded. An ini
//! that selects `[GridInfoService]` beside it on the same port serves both on
//! the one root: the pin's one server answers the root path by content type,
//! and the merged router carries the JSON-RPC and the grid-info XML surfaces
//! there together (Q816).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::collections::HashMap;
use std::env;
use std::net::SocketAddr;
use std::process::ExitCode;

use axum::Router;
use ferroan_config::GridLoad;
use ferroan_services::bakes::Bakes;
use ferroan_services::library::Library;
use ferroan_services::login::{LLLoginService, PIN_MODULE, ServiceStores};
use ferroan_services::root::RootDispatch;
use ferroan_services::{
    AccountHttp, AgentPreferencesHttp, AliasHttp, AppearanceHttp, AssetHttp, AuthHttp, AvatarHttp,
    EstateHttp, ExperienceHttp, FriendsHttp, GridHttp, GridUserHttp, GroupsHttp, HgGroupsHttp,
    InventoryHttp, LoginHttp, LoginSetup, MapImageHttp, MuteListHttp, OfflineImHttp, PresenceHttp,
    ProfilesHttp, authorization_router, listen_address, network_port, open_authorization,
};

use ferroan_robust::plan::Plan;
use ferroan_robust::status::{self, StatusRoutes};
use ferroan_services::grid::{GridService, SystemClock};
use ferroan_services::regions::RegionStore;
use tokio::net::TcpListener;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ferroan-robust: {error}");
            ExitCode::from(1)
        }
    }
}

/// One listener: the routers merged onto it, the `/` table its connectors
/// registered on, and — for a listener that serves a map image connector — the
/// router answering the paths nobody else claimed. The pin's one server holds
/// one handler table (`BaseHttpServer.cs` 659-693), so a connector's `/`
/// methods join the table of the port its entry names and of no other.
#[derive(Default)]
struct Listener {
    /// The connectors' routers, in the order they were opened.
    routers: Vec<Router>,
    root: RootDispatch,
    /// The map image dispatch of the three connectors' entries, when this
    /// listener serves one. It answers the port's unmatched paths itself, so
    /// it joins the listener as that listener's fallback and not as one of
    /// `routers`: axum keeps one fallback per router, and the mount's
    /// unknown-path page would replace it.
    map_fallback: Option<Router>,
}

/// Every listener this process opens, in the order [`Plan`] gives them:
/// `[Network] port` first, then each port a connector's entry names, and the
/// console's.
#[derive(Default)]
struct Listeners {
    order: Vec<u16>,
    by_port: HashMap<u16, Listener>,
}

impl Listeners {
    /// One listener per port the plan opens, empty and in the plan's order.
    fn new(plan: &Plan) -> Self {
        Self {
            order: plan.ports.clone(),
            by_port: plan
                .ports
                .iter()
                .map(|port| (*port, Listener::default()))
                .collect(),
        }
    }

    /// The listener for `port`, opening it when a connector's entry names a
    /// port the list has not opened yet.
    fn listener(&mut self, port: u16) -> &mut Listener {
        if !self.by_port.contains_key(&port) {
            self.order.push(port);
        }
        self.by_port.entry(port).or_default()
    }

    /// Merge one connector's router onto the listener its entry names.
    fn merge(&mut self, port: u16, router: Router) {
        self.listener(port).routers.push(router);
    }

    /// The map image router answering `port`'s unmatched paths — the pin's
    /// dispatch tail — as this listener's fallback. One port serving two of
    /// the three connectors' entries opens one router for both, so a listener
    /// takes this once.
    fn map_fallback(&mut self, port: u16, router: Router) {
        self.listener(port).map_fallback = Some(router);
    }

    /// One `/` arm on `port`'s table. The arms are applied in the order this
    /// binary registers them — login's two names and its LLSD arm, then the
    /// profiles connector's registry, then grid info's, then the gatekeeper's
    /// pair — and the XML-RPC table's rule is the pin's indexer, so a name two
    /// connectors register is answered by the later one. That is not the pin's
    /// `[ServiceList]` order, which registers grid info before login: its entry
    /// is line 114 of the shipped list and login's 119. No two connectors this
    /// build serves register one XML-RPC name — `get_grid_info` beside
    /// `login_to_simulator` and `set_login_level`, the gatekeeper's
    /// `link_region` and `get_region` beside them, the profiles connector's
    /// names living in the JSON-RPC arm — so the two orders answer the same
    /// today.
    fn arm(&mut self, port: u16, arm: impl FnOnce(RootDispatch) -> RootDispatch) {
        let listener = self.listener(port);
        let current = std::mem::take(&mut listener.root);
        listener.root = arm(current);
    }

    /// The ports, `[Network] port` first.
    fn ports(&self) -> &[u16] {
        &self.order
    }
}

fn run() -> Result<(), String> {
    let load = arguments()?;
    let resolved = load.load().map_err(|error| error.to_string())?;
    let settings =
        ferroan_log::Settings::from_config("ferroan-robust", &resolved.config, None, None)
            .map_err(|error| error.to_string())?;
    let log_guard = ferroan_log::install(&settings).map_err(|error| error.to_string())?;
    for warning in &resolved.warnings {
        let missing = &warning.value;
        tracing::warn!("ferroan-robust: include not found: {missing}");
    }
    let port = network_port(&resolved.config).map_err(|error| error.to_string())?;
    let listen = listen_address(&resolved.config).map_err(|error| error.to_string())?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    runtime.block_on(async move {
        let config = &resolved.config;
        // The listener plan: one walk of `connector::SERVICES` through the one
        // shared `selected`, so every connector's listener and section comes
        // from the same rule, and `tests/service_ports.rs` replays the shipped
        // ini through this call and not through a copy of it.
        let plan = ferroan_robust::plan::plan(config)?;
        let assets = plan.port("AssetService");
        let accounts = plan.port("UserAccountService");
        let aliases = plan.port("UserAliasService");
        let auth = plan.port("AuthenticationService");
        let authorization = plan.port("AuthorizationService");
        let avatars = plan.port("AvatarService");
        // The two connectors the services crate opens further than the plan
        // does — the baked-texture cache reads its section's keys, and the
        // appearance read needs the avatar and asset handles — so `main` asks
        // each of them for its own route. Both go through the same
        // `connector::selected` the plan walked, so the two agree by
        // construction and the listener the plan opens is the one they name.
        let bakes = Bakes::configured(config, port).map_err(|error| error.to_string())?;
        let appearance = AppearanceHttp::selected(config, port).map_err(|error| error.to_string())?;
        // The sections whose stores open for reads this process makes directly,
        // whether or not the list names a connector for them: the account
        // plugins (`[UserAccountService]` loads its inventory and avatar
        // plugins from its own keys, `UserAccountService.cs` 76-82) and the
        // appearance read (whose modules come from the avatar and asset
        // sections, `AppearanceService.cs` 70-76 and 91-99). The plan's ports
        // gate the routes; these gate the opens, so a section the list leaves
        // out mounts no route and still opens for what the process reads from
        // it directly, the rule the friends gate below asks of its section.
        let has_avatar_section = config.section_names().any(|name| name == "AvatarService");
        let has_asset_section = config.section_names().any(|name| name == "AssetService");
        let has_inventory_section = config
            .section_names()
            .any(|name| name == "InventoryService");
        if appearance.is_some() && (!has_avatar_section || !has_asset_section) {
            return Err(
                "AppearanceService requires AvatarService and AssetService".to_string(),
            );
        }
        let griduser = plan.port("GridUserService");
        let grid = plan.port("GridService");
        // `GatekeeperServiceInConnector`'s own gate, which lives with the
        // wiring so `tests/gatekeeper_registration.rs` drives it (Q37a2a). The
        // plan has no row for the connector, so the gate is the section alone.
        let gatekeeper = ferroan_robust::gatekeeper_wiring::gatekeeper_enabled(config);
        let presence = plan.port("PresenceService");
        let agentprefs = plan.port("AgentPreferencesService");
        let profiles = plan.port("UserProfilesService");
        let friends = plan.port("FriendsService");
        let inventory = plan.port("InventoryService");
        let mutelist = plan.port("MuteListService");
        let offlineim = plan.port("OfflineIMService");
        let estates = plan.port("EstateService");
        let experiences = plan.port("ExperienceService");
        let groups = plan.port("GroupsService");
        let hg_groups = plan.port("HgGroupsService");
        let login = plan.port("LoginService");
        let grid_info = plan.port("GridInfoService");
        let helo = plan.port("HeloService");
        // The three map image connectors (Q30), read through the same plan the
        // rest of the block walks. The shipped ini carries the add and get
        // entries at `GridServer.ini.example` 125 and 126; the mount block
        // below opens one router per distinct listener their entries name, and
        // two of them can name one.
        let map_add = plan.port("MapAddService");
        let map_remove = plan.port("MapRemoveService");
        let map_get = plan.port("MapGetService");
        let mut map_mounts: Vec<u16> = Vec::new();
        for candidate in [map_add, map_remove, map_get].into_iter().flatten() {
            if !map_mounts.contains(&candidate) {
                map_mounts.push(candidate);
            }
        }
        let mut listeners = Listeners::new(&plan);
        if plan
            .selections
            .iter()
            .all(|(_, selection)| selection.port().is_none())
        {
            return Err(
                "no AssetService, UserAccountService, UserAliasService, AuthenticationService, AuthorizationService, AvatarService, AppearanceService, BakedTextureService, PresenceService, AgentPreferencesService, UserProfilesService, EstateDataRobustConnector, ExperienceServiceConnector, GroupsServiceRobustConnector, HGGroupsServiceRobustConnector, GridUserService, GridService, FriendsService, InventoryService, MuteListService, MapImageService or LoginService section, and no offline IM connector"
                    .to_string(),
            );
        }
        // The native login service (P1.13g1, Q36g1) reads its services
        // through the same configured instances the router blocks below
        // serve — `PresenceHttp`'s seat: in-process login and the HTTP
        // handler use the same configured service — so the login branch
        // opens them once and stashes them for the blocks to take, and the
        // blocks open their own when login is not selected. The account
        // block does the same for the avatar and inventory handles when
        // `[UserAccountService]` names them as plugins and login did not
        // open them (Q813b).
        let mut shared_account = None;
        let mut shared_auth = None;
        let mut shared_grid_user = None;
        let mut shared_grid = None;
        let mut shared_mapimage_grid = None;
        // The grid service the gatekeeper answers over, handed down by the grid
        // block below when the grid connector is selected (Q37a2a).
        let mut gatekeeper_grid: Option<
            std::sync::Arc<GridService<dyn RegionStore, SystemClock>>,
        > = None;
        let mut shared_presence = None;
        let mut shared_avatar = None;
        let mut shared_inventory = None;
        let mut shared_friends = None;
        if let Some(login_port) = login {
            // The connector's reads first (P1.13a, Q36a), then the pin's own
            // constructor reads in the pin's order (`startup::open`, whose
            // welcome download sits where 174-193 puts it), then the build's
            // rules for a section this build serves: the module it serves,
            // the seven sections the seam requires and the two optional keys.
            // A configuration Ferroan cannot serve refuses the startup here,
            // naming what is missing, rather than serving half a login.
            let setup = LoginSetup::open(config).map_err(|error| error.to_string())?;
            if setup.module != PIN_MODULE {
                return Err(setup.refusal());
            }
            let client = std::sync::Arc::new(reqwest::Client::new());
            let startup =
                ferroan_services::login::startup::open(config, &client)
                    .await
                    .map_err(|error| error.to_string())?;
            let required = [
                ("UserAccountService", "account"),
                ("AuthenticationService", "auth"),
                ("GridUserService", "grid user"),
                ("GridService", "grid"),
                ("PresenceService", "presence"),
                ("AvatarService", "avatar"),
                ("InventoryService", "inventory"),
            ];
            let missing: Vec<&str> = required
                .iter()
                .filter(|(section, _)| !config.section_names().any(|name| name == *section))
                .map(|(section, _)| *section)
                .collect();
            if !missing.is_empty() {
                return Err(format!(
                    "the login section requires the {} service sections; missing: {}",
                    required
                        .iter()
                        .map(|(_, name)| *name)
                        .collect::<Vec<_>>()
                        .join(", "),
                    missing.join(", ")
                ));
            }
            // The seam reads the friends store from the section and not from
            // the route, so this gate asks whether the grid carries the
            // section and not whether a connector is mounted on it. An ini
            // whose list does not name the friends connector mounts no route
            // and still opens the section, which is the rule every other
            // connector follows, and the login branch opens the store itself
            // where it stashes it for the router block. Reading the mount here
            // instead would refuse a grid that carries the section, and would
            // say so in words that name a section the ini has.
            if !startup.friends_service.trim().is_empty()
                && !config
                    .section_names()
                    .any(|name| name == "FriendsService")
            {
                return Err(
                    "the login section names a friends service and the grid carries no [FriendsService] section"
                        .to_string(),
                );
            }
            // The library the reply's sections read: `[LibraryService]`'s
            // two keys with the pin's own defaults
            // (`LibraryService.cs` 87-94), opened the way the region's caps
            // fetch opens it. A key the section names and a library that
            // will not open refuses the startup: the pin's null library
            // answers the LLSD login with `Internal Error` on every account
            // (TB350), and this build does not serve half a login.
            let library = if startup.library_service.trim().is_empty() {
                None
            } else {
                let name = config
                    .get("LibraryService", "LibraryName")
                    .unwrap_or("OpenSim Library")
                    .to_owned();
                let location = config
                    .get("LibraryService", "DefaultLibrary")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::path::PathBuf::from("inventory/Libraries.xml"));
                let library = Library::open(&location, &name).map_err(|error| {
                    format!(
                        "the login section names a library service and the library at {} cannot be opened: {error}",
                        location.display()
                    )
                })?;
                Some(library)
            };
            // The two services `[UserAccountService]` loads as plugins open
            // before the account service, and their handles go in as parameters:
            // the account service holds the `Arc` the routers below dispatch
            // through, so one store keeps one pool (Q813b).
            let avatar = AvatarHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            let inventory = InventoryHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            let account = AccountHttp::open_with(
                config,
                Some(inventory.service()),
                Some(avatar.service()),
            )
            .await
            .map_err(|error| error.to_string())?;
            let auth = AuthHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            let grid_user = GridUserHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            let grid = GridHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            let presence = PresenceHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            let friends_service = if startup.friends_service.trim().is_empty() {
                None
            } else {
                Some(
                    FriendsHttp::open(config)
                        .await
                        .map_err(|error| error.to_string())?,
                )
            };
            let stores = std::sync::Arc::new(ServiceStores::new(
                account.clone(),
                auth.clone(),
                grid_user.clone(),
                grid.clone(),
                presence.clone(),
                avatar.clone(),
                inventory.clone(),
                friends_service.clone(),
            ));
            // One client backs both senders: it implements
            // `god_kill::GodKillSender` and `launch::LaunchSender` alike, and
            // the clone shares the connection pool.
            let login_service = LLLoginService::new(
                startup,
                stores,
                client.clone(),
                client,
                library,
            );
            // The pin's constructor registers the three console commands
            // (`LLLoginService.cs` 289–293 calls `RegisterCommands`,
            // 1174–1190) with no suppression gate; the mount registers
            // them on this process's remote console the way the grid block
            // below registers its six, and the wiring lives in
            // `console_wiring` so `tests/console_login_registration.rs`
            // drives it.
            let login_service = std::sync::Arc::new(login_service);
            ferroan_robust::console_wiring::register_login_console_commands(
                &log_guard,
                login_service.clone(),
            );
            // `LLLoginServiceInConnector.cs` 111–113's three registrations,
            // into the table of the listener its entry names.
            let login_http = LoginHttp::new(login_service, setup.proxy);
            let table = login_http.root_table();
            let llsd = login_http.root_llsd();
            listeners.arm(login_port, |root| root.with_xml_rpc(table));
            listeners.arm(login_port, |root| root.with_llsd(llsd));
            tracing::info!("ferroan-robust: login service on {listen}:{login_port}");
            shared_account = Some(account);
            shared_auth = Some(auth);
            shared_grid_user = Some(grid_user);
            shared_grid = Some(grid);
            shared_presence = Some(presence);
            shared_avatar = Some(avatar);
            shared_inventory = Some(inventory);
            shared_friends = friends_service;
        }
        let mut pools = status::Pools::default();
        let mut opened_assets = None;
        let mut opened_avatars = None;
        // The store opens for the route the list names, and also for the reads
        // this process makes directly: the appearance read resolves its asset
        // module from the section whatever `[ServiceList]` names
        // (`AppearanceService.cs` 70-76 and 91-99), and the early check above
        // has refused an appearance selection without the section. The route is
        // merged only where the list names a listener.
        if assets.is_some() || appearance.is_some() {
            let http = AssetHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.asset(http.clone());
            opened_assets = Some(http.clone());
            if let Some(mount) = assets {
                listeners.merge(mount, http.into_router());
                tracing::info!("ferroan-robust: asset service on {listen}:{mount}");
            }
        }
        if let Some(mount) = accounts {
            let http = match shared_account.take() {
                Some(http) => http,
                // Login is not selected, so nothing has opened these two yet.
                // `[UserAccountService]` may name either as a plugin and a store
                // is opened once per process, so each service is opened here when
                // its own section exists and its handle handed over; the blocks
                // below take the same handle instead of opening a second pool.
                // The gate is the section and not the list: the pin loads these
                // two plugins from the account section's own keys whatever
                // `[ServiceList]` names (`UserAccountService.cs` 76-82), so a
                // list that leaves the connector out still gets its store, and
                // the route follows the list from the blocks below. `open_with`
                // drops a handle the ini does not name, which is the pin's null
                // plugin field.
                None => {
                    let avatar = if has_avatar_section {
                        Some(
                            AvatarHttp::open(config)
                                .await
                                .map_err(|error| error.to_string())?,
                        )
                    } else {
                        None
                    };
                    let inventory_http = if has_inventory_section {
                        Some(
                            InventoryHttp::open(config)
                                .await
                                .map_err(|error| error.to_string())?,
                        )
                    } else {
                        None
                    };
                    let opened = AccountHttp::open_with(
                        config,
                        inventory_http.as_ref().map(InventoryHttp::service),
                        avatar.as_ref().map(AvatarHttp::service),
                    )
                    .await
                    .map_err(|error| error.to_string())?;
                    shared_avatar = avatar;
                    shared_inventory = inventory_http;
                    opened
                }
            };
            pools = pools.account(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: user account service on {listen}:{mount}");
        }
        if let Some(mount) = aliases {
            let http = AliasHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.alias(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: user alias service on {listen}:{mount}");
        }
        if let Some(mount) = auth {
            let http = match shared_auth.take() {
                Some(http) => http,
                None => AuthHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.auth(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: authentication service on {listen}:{mount}");
        }
        if let Some(mount) = authorization {
            open_authorization(config).map_err(|error| error.to_string())?;
            listeners.merge(mount, authorization_router());
            tracing::info!("ferroan-robust: authorization service on {listen}:{mount}");
        }
        // As the asset store above: the store opens for the route the list
        // names, and also for the appearance read and for the handle login or
        // the account plugins already opened, which is taken rather than opened
        // a second time. The route is merged only where the list names a
        // listener.
        if avatars.is_some() || appearance.is_some() || shared_avatar.is_some() {
            let http = match shared_avatar.take() {
                Some(http) => http,
                None => AvatarHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.avatar(http.clone());
            opened_avatars = Some(http.clone());
            if let Some(mount) = avatars {
                listeners.merge(mount, http.into_router());
                tracing::info!("ferroan-robust: avatar service on {listen}:{mount}");
            }
        }
        // `public_port` is set only when the connector names a port other than
        // `[Network] port`, which is the listener the viewer fetches the bake
        // from and the one the shipped list puts this connector on (139). That
        // listener alone serves `GET /texture`, because a route is on the table
        // of the port its entry names. The appearance tests bind both ports and
        // fetch the bake on the advertised one.
        if let Some(route) = appearance {
            let avatars = opened_avatars.ok_or("AppearanceService requires AvatarService")?;
            let assets = opened_assets.ok_or("AppearanceService requires AssetService")?;
            let http = AppearanceHttp::open(config, &route.section, &avatars, assets)
                .await
                .map_err(|error| error.to_string())?;
            let bake_port = route.public_port.unwrap_or(port);
            listeners.merge(bake_port, http.into_router());
            tracing::info!("ferroan-robust: viewer bake read on {listen}:{bake_port}");
        }
        if let Some(route) = bakes {
            listeners.merge(route.port, route.cache.clone().into_router());
            let cache = route.cache;
            log_guard.register_console_command(&["delete", "bakes"], Bakes::DELETE_HELP,
                move |args| cache.delete(args).to_owned());
            tracing::info!("ferroan-robust: baked-texture cache on {listen}:{}", route.port);
        }
        if let Some(mount) = presence {
            let http = match shared_presence.take() {
                Some(http) => http,
                None => PresenceHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.presence(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: presence service on {listen}:{mount}");
        }
        if let Some(mount) = griduser {
            let http = match shared_grid_user.take() {
                Some(http) => http,
                None => GridUserHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.griduser(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: grid user service on {listen}:{mount}");
        }
        if let Some(mount) = grid {
            let http = match shared_grid.take() {
                Some(http) => http,
                None => GridHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            // The map image connectors' grid check (Q30): the pin's
            // `MapAddServerConnector` loads its own `GridService` from the
            // plugin path; this build serves it in-process, so the handle
            // this block opens is stashed for the map image block below to
            // take.
            shared_mapimage_grid = Some(http.service().clone());
            // The gatekeeper answers over this service, so its seat below takes
            // it from here rather than opening a second one (Q37a2a).
            gatekeeper_grid = Some(http.service().clone());
            // The six console commands the pin's `GridService` constructor
            // registers when console commands are not suppressed
            // (`GridService.cs` 92–135), on this process's remote console.
            // The wiring — gate, loop and closure — lives in
            // `register_grid_console_commands` so the crate's tests drive
            // both arms of the gate; a row the pin's handler would throw on
            // is logged and answered as the rows written before it
            // (`grid/console.rs`, D242).
            ferroan_robust::console_wiring::register_grid_console_commands(
                &log_guard,
                http.service().clone(),
                &tokio::runtime::Handle::current(),
            );
            // The four the pin's `HypergridLinker` constructor registers
            // (`HypergridLinker.cs` 116–131), which sits outside the six's
            // suppression gate (`GridService.cs` 140 against 92–135) and behind
            // the linker's own gate, so this reads `linker()` and registers
            // nothing when the gate is closed. The console the four share holds
            // the pin's auto mapping statics (50–52), so `link-mapping` moves
            // the coordinate a later `link-region` links at.
            ferroan_robust::console_wiring::register_hypergrid_console_commands(
                &log_guard,
                http.service().clone(),
                &tokio::runtime::Handle::current(),
            );
            pools = pools.grid(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: grid service on {listen}:{mount}");
        }
        for mount in map_mounts {
            // The map image connectors (Q30), each on the listener the plan
            // gives its entry. `open` reads the section's `LocalServiceModule`,
            // the shard gate and the grid check for the port it is given,
            // taking a clone of the grid handle the block above stashed — a
            // clone because two entries can name one listener and each open
            // asks for the handle. The router answers its port's unmatched
            // paths itself, so it joins the listener as that listener's
            // fallback and not as one of the merged routers: axum keeps one
            // fallback per router, and the mount's unknown-path page would
            // replace it (`status::mount_root_and_status_with_fallback`).
            let http = MapImageHttp::open(config, mount, shared_mapimage_grid.clone())
                .await
                .map_err(|error| error.to_string())?;
            listeners.map_fallback(mount, http.into_router());
            tracing::info!("ferroan-robust: map image service on {listen}:{mount}");
        }
        if let Some(mount) = agentprefs {
            let http = AgentPreferencesHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.agentprefs(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: agent preferences service on {listen}:{mount}");
        }
        if let Some(mount) = profiles {
            // `UserProfilesConnector`'s seat: the section's `Enabled` gate,
            // the plugin load and the eighteen `POST /` registrations
            // (Q34f). A disabled section registers nothing and answers every
            // method `-32600`, the pin's own answer the trust recording
            // carries.
            let http = ProfilesHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.profiles(http.clone());
            // The eighteen names join the root's JSON-RPC arm on the listener
            // this connector's entry names, and the route is no longer the
            // connector's own: `/` has one owner per server
            // (`BaseHttpServer.cs` 659-693). The registry is a clone of the
            // connector's, so it keeps the service and its pool alive while
            // the router serves, as `pools` does beside it (Q34f).
            listeners.arm(mount, |root| {
                root.with_json_rpc(http.root_json_registry())
            });
            tracing::info!("ferroan-robust: user profiles service on {listen}:{mount}");
        }
        if let Some(mount) = friends {
            let http = match shared_friends.take() {
                Some(http) => http,
                None => FriendsHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.friends(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: friends service on {listen}:{mount}");
        }
        if let Some(mount) = inventory {
            let http = match shared_inventory.take() {
                Some(http) => http,
                None => InventoryHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.inventory(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: inventory service on {listen}:{mount}");
        }
        if let Some(mount) = mutelist {
            let http = MuteListHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.mutelist(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: mute list service on {listen}:{mount}");
        }
        if let Some(mount) = offlineim {
            let http = OfflineImHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.offlineim(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: offline IM service on {listen}:{mount}");
        }
        if let Some(mount) = estates {
            let http = EstateHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.estate(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: estate service on {listen}:{mount}");
        }
        if let Some(mount) = experiences {
            let http = ExperienceHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.experience(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: experience service on {listen}:{mount}");
        }
        if let Some(mount) = groups {
            let http = GroupsHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.groups(http.clone());
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: groups service on {listen}:{mount}");
        }
        // The hypergrid connector (Q37f1), after the one above it because
        // `GridServer.HG.ini.example` lists it after it (140, 162). It is not
        // added to `pools`: that readout carries one used/max pair per
        // connector, and the four pools this one opens — the groups store, the
        // grid user store, the offline IM service the invitation is stored
        // with and the account store the universal identifiers are read from —
        // are each a row of the connector that owns them when that connector is
        // listed beside this one, so the readout already counts them and a
        // second pair over the same file would read as a second pool. What it
        // leaves unread when an owning connector is not listed beside this one
        // is in `docs/found/Q37f1.md`.
        if let Some(mount) = hg_groups {
            let http = HgGroupsHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            listeners.merge(mount, http.into_router());
            tracing::info!("ferroan-robust: hypergrid groups service on {listen}:{mount}");
        }
        if let Some(mount) = grid_info {
            // `GridInfoServerInConnector.cs` 51's registration. Its three
            // simple-stream routes join this listener's status router below;
            // only the root method joins the merged table. The pin registers
            // that method before the login connector's two names, its entry
            // being line 114 of the shipped `[ServiceList]` and login's 119,
            // while this binary registers login's first; the two orders differ
            // only where one name is shared, and `get_grid_info` is not one of
            // login's.
            let table = status::grid_info_root_table(config);
            listeners.arm(mount, |root| root.with_xml_rpc(table));
        }
        if gatekeeper {
            // `GatekeeperServerConnector.cs` 89-90's two registrations, into
            // the table of the listener `[Network] port` opens. The plan has no
            // row for the connector, so no entry names a listener for it, and
            // the default listener keeps the seat the one root table held
            // before the plan (Q821). The pin's `[ServiceList]` lists the
            // connector after the grid info and the login connectors (122, 127
            // and 154), so the arm is last of the three; no other connector
            // names either method, so the table's later-registration rule is
            // not exercised here.
            //
            // The pin's gatekeeper loads `GridService` as a plugin of its own
            // (`GatekeeperService.cs` 100 and 145) and can serve with the grid
            // connector unselected, so the service is opened here over the same
            // store when the block above did not run, and the opener's own
            // refusal is the answer when `[GridService]` names no module this
            // build serves.
            let service = match gatekeeper_grid.take() {
                Some(service) => service,
                None => GridHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?
                    .service()
                    .clone(),
            };
            if let Some(table) = ferroan_robust::gatekeeper_wiring::gatekeeper_root(config, service)?
            {
                listeners.arm(port, |root| root.with_xml_rpc(table));
                tracing::info!("ferroan-robust: gatekeeper answers link_region and get_region on the root");
            }
        }
        // `[Network] ConsolePort` of 0 wires the console to the
        // `DefaultServer`, the listener `[Network] port` opens; any other value
        // is a listener `MainServer.GetHttpServer` creates and starts for it and
        // that no connector names (`GridHttpServerFactory.cs` 124-127,
        // `MainServer.cs` 375-400). The plan opened it either way.
        let console = log_guard.console_router();
        let console_mounted = console.is_some();
        if let Some(router) = console {
            listeners.merge(plan.console_port, router);
        }
        let meters = std::sync::Arc::new(status::RobustMeters::new(pools));
        ferroan_diag::set_context("ferroan-robust", "");
        ferroan_diag::set_configuration(&format!("server=ferroan-robust listen={listen}:{port}"));
        ferroan_diag::set_snapshot({
            let meters = std::sync::Arc::clone(&meters);
            std::sync::Arc::new(move || meters.diag_lines())
        });
        let metrics = status::metrics_listen(config)?;
        // One connection budget for the whole process, shared by every listener
        // below, so the cap is on what this process holds open rather than on
        // what one port holds open. A region behind a proxy or a NAT arrives on
        // one address, and the per-address cap is what stops one of them from
        // taking the total.
        let budget = ferroan_http::ConnectionBudget::new(ferroan_http::Limits::pin());
        // Every listener is bound before any of them serves, the way the
        // factory creates every server and then starts them all
        // (`GridHttpServerFactory.cs` 86-115): a port already in use refuses
        // the startup with no listener serving.
        let mut bound = Vec::new();
        for mount in listeners.ports().to_vec() {
            let taken = listeners.by_port.remove(&mount).unwrap_or_default();
            let mut router = taken
                .routers
                .into_iter()
                .fold(Router::new(), |merged, router| merged.merge(router));
            let routes = StatusRoutes {
                grid_info: grid_info == Some(mount),
                helo: helo == Some(mount),
            };
            // The root dispatch and the status routes are mounted last,
            // together: `/` has one owner per listener, and every service
            // router above has already been merged, so nothing here can
            // collide with a connector's own path. The map image router,
            // when this listener serves one, joins as the mount's fallback:
            // it answers the port's unmatched paths itself, and a fallback
            // already on a router is replaced by the next one set.
            router = match taken.map_fallback {
                Some(fallback) => status::mount_root_and_status_with_fallback(
                    router,
                    config,
                    taken.root,
                    routes,
                    fallback,
                ),
                None => status::mount_root_and_status(router, config, taken.root, routes),
            };
            router = status::with_request_counts(router, meters.clone());
            let listener = TcpListener::bind((listen, mount))
                .await
                .map_err(|error| error.to_string())?;
            // One line per listener: the address it binds, the port, and the
            // routes on it — the connectors whose entry names this port, and the
            // remote console when `ConsolePort` wires it here. Listeners serving
            // no map image connector answer a path they serve no route for with
            // the pin's unknown-path answer, which the mount above put on it;
            // the map listeners answer with their dispatch's own tail instead
            // (`Listener::map_fallback`).
            let console_here = console_mounted && plan.console_port == mount;
            let mut served = plan.on(mount);
            if console_here {
                served.push("console");
            }
            if served.is_empty() {
                tracing::info!("ferroan-robust: listener on {listen}:{mount}, no routes");
            } else {
                tracing::info!(
                    "ferroan-robust: listener on {listen}:{mount}, routes: {}",
                    served.join(", ")
                );
            }
            // The shipped ini keeps a public connector and a private one on two
            // ports, and leaves the console on `[Network] port`. An ini that
            // puts both on one listener — a connector's entry, or `ConsolePort`
            // wiring the console here — leaves the private routes wherever that
            // listener binds, so say so when it is not loopback.
            if !listen.is_loopback() && plan.mixed(mount, console_here) {
                tracing::warn!(
                    "ferroan-robust: listener on {listen}:{mount} serves public and private surfaces together: {}",
                    served.join(", ")
                );
            }
            bound.push(axum_serve(
                listener,
                router,
                std::sync::Arc::clone(&budget),
                format!("listener {listen}:{mount}"),
            ));
        }
        let mut serving = tokio::task::JoinSet::new();
        for job in bound {
            serving.spawn(job);
        }
        if let Some(address) = metrics {
            let listener = TcpListener::bind(address)
                .await
                .map_err(|error| error.to_string())?;
            serving.spawn(axum_serve(
                listener,
                status::metrics_router(meters),
                std::sync::Arc::clone(&budget),
                "metrics".to_owned(),
            ));
        }
        while let Some(joined) = serving.join_next().await {
            match joined {
                Ok(result) => result.map_err(|error| error.to_string())?,
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(())
    })
}

async fn axum_serve(
    listener: TcpListener,
    router: axum::Router,
    budget: std::sync::Arc<ferroan_http::ConnectionBudget>,
    route: String,
) -> Result<(), String> {
    // The served routes read the caller's address — the profiles wire layer's
    // trust gate extracts the peer the pin's server records for every request
    // (`BaseHttpServer.cs`), and the hypergrid handler reads the extension the
    // composition puts there — so every listener serves with the `ConnectInfo`
    // extension, the composition `child_drive`'s serve uses. A router that
    // extracts nothing ignores the extension. The wire-layer replays carry it
    // as `MockConnectInfo`, which only the extractor falls back to; a route
    // that reads the extension itself has to insert it.
    //
    // The listener is the one from `ferroan_http::serve`: it admits each
    // connection against the process-wide budget and serves it under the
    // pin's four silence budgets, ending a connection that stops answering with
    // a bare close and no status line, the way `ContextTimeoutManager` does.
    // `TCP_NODELAY` is set on every accepted socket there too, so this
    // listener does not need `accepted_nodelay` in front of it.
    axum::serve(
        ferroan_http::served(budget, route, listener),
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .map_err(|error| error.to_string())
}

fn arguments() -> Result<GridLoad, String> {
    let mut ini_master = None;
    let mut ini_files = Vec::new();
    let mut ini_directory = Some("config".to_string());
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "usage: ferroan-robust [--inimaster FILE] [--inifile FILE] [--inidirectory DIR]"
                );
                std::process::exit(0);
            }
            "--inimaster" => ini_master = Some(next_value(&mut args, "--inimaster")?),
            "--inifile" => ini_files.push(next_value(&mut args, "--inifile")?),
            "--inidirectory" => {
                ini_directory = Some(next_value(&mut args, "--inidirectory")?);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(GridLoad {
        config_dir: env::current_dir().map_err(|error| error.to_string())?,
        ini_master,
        ini_files,
        ini_directory,
        environment: env::vars().collect(),
    })
}

fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .filter(|value| !value.starts_with("--"))
        .ok_or_else(|| format!("{flag} needs a value"))
}
