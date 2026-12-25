// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The grid-services process. This build listens for the asset, user-account,
//! user-alias, authentication, authorization, avatar, agent-preferences,
//! user-profiles, estate, Experience, friends, inventory, grid and mute-list
//! routes whose ini sections are present. It also serves the configured XBakes
//! connector on this listener. When the appearance connector is selected, the
//! viewer bake read is served on the connector's public port. A port of 0, or
//! `[Network] port`, shares this listener. Any other port is its own
//! listener, and `GET /texture` is not mounted here.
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
//! recorded).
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
//! are reached by any grid that holds the group's `AccessToken`. An entry that
//! names a port of its own is refused at the start, as the estate and Experience
//! entries are: this build opens one listener, and `GridServer.HG.ini.example`
//! puts `HGGroupsServiceConnector` on `${Const|PublicPort}` (162), where the
//! Groups V2 line (140) and `[Network] port` (168) are `${Const|PrivatePort}`.
//!
//! The user profiles service (`ferroan_services::profiles`, Q34f) serves
//! `POST /` — the JSON-RPC route `UserProfilesConnector` registers its
//! eighteen names on — when `[UserProfilesService]` is present and `Enabled`
//! is true, the pin's own gate (`UserProfilesConnector.cs` 71-75): a section
//! that is not enabled registers nothing and the route answers every method
//! `-32600`, the pin's answer for an empty handler table that
//! `fixtures/profiles/trust.json` records. The store must already be a
//! Tranquillity UserProfiles database (SQLite version 4, MySQL version 5, or
//! PostgreSQL version 6); this program does not create or migrate it. The
//! section's `UserAccountService` key names the account plugin the service
//! loads for the preference email lookups (`UserProfilesService.cs` 49-60),
//! over the `[UserAccountService]` section; a shape that leaves the pin
//! without one degrades to the settings-error refusal Q34e recorded. An ini
//! that selects `[GridInfoService]` beside it serves both on the one root:
//! the pin's one server answers the root path by content type, and the merged
//! router carries the JSON-RPC and the grid-info XML surfaces there together
//! (Q816).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::env;
use std::net::SocketAddr;
use std::process::ExitCode;

use axum::Router;
use ferroan_config::GridLoad;
use ferroan_services::bakes::Bakes;
use ferroan_services::library::Library;
use ferroan_services::login::{LLLoginService, PIN_MODULE, ServiceStores};
use ferroan_services::{
    AccountHttp, AgentPreferencesHttp, AliasHttp, AppearanceHttp, AssetHttp, AuthHttp, AvatarHttp,
    EstateHttp, ExperienceHttp, FriendsHttp, GridHttp, GridUserHttp, GroupsHttp, HgGroupsHttp,
    InventoryHttp, LoginHttp, LoginSetup, MuteListHttp, OfflineImHttp, PresenceHttp, ProfilesHttp,
    authorization_router, listen_address, network_port, open_authorization, root::RootDispatch,
};

use ferroan_robust::status;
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
        let assets = config.section_names().any(|name| name == "AssetService");
        let accounts = config
            .section_names()
            .any(|name| name == "UserAccountService");
        let aliases = config
            .section_names()
            .any(|name| name == "UserAliasService");
        let auth = config
            .section_names()
            .any(|name| name == "AuthenticationService");
        let authorization = config
            .section_names()
            .any(|name| name == "AuthorizationService");
        let avatars = config.section_names().any(|name| name == "AvatarService");
        let bakes = Bakes::configured(config, port).map_err(|e| e.to_string())?;
        let griduser = config.section_names().any(|name| name == "GridUserService");
        let grid = config.section_names().any(|name| name == "GridService");
        // `GatekeeperServiceInConnector`'s own gate, which lives with the
        // wiring so `tests/gatekeeper_registration.rs` drives it (Q37a2a).
        let gatekeeper = ferroan_robust::gatekeeper_wiring::gatekeeper_enabled(config);
        let presence = config.section_names().any(|name| name == "PresenceService");
        let appearance = AppearanceHttp::selected(config, port).map_err(|error| error.to_string())?;
        if appearance.is_some() && (!avatars || !assets) {
            return Err(
                "AppearanceService requires AvatarService and AssetService".to_string(),
            );
        }
        let agentprefs = config
            .section_names()
            .any(|name| name == "AgentPreferencesService");
        let profiles = config
            .section_names()
            .any(|name| name == "UserProfilesService");
        let friends = config
            .section_names()
            .any(|name| name == "FriendsService");
        let inventory =
            InventoryHttp::selected(config, port).map_err(|error| error.to_string())?;
        let mutelist = config
            .section_names()
            .any(|name| name == "MuteListService");
        let offlineim = OfflineImHttp::selected(config);
        let estates = EstateHttp::selected(config, port).map_err(|error| error.to_string())?;
        let experiences =
            ExperienceHttp::selected(config, port).map_err(|error| error.to_string())?;
        let groups = GroupsHttp::selected(config, port).map_err(|error| error.to_string())?;
        let hg_groups = HgGroupsHttp::selected(config, port).map_err(|error| error.to_string())?;
        let login = LoginSetup::selected(config, port).map_err(|error| error.to_string())?;
        if !presence
            && !assets
            && !accounts
            && !aliases
            && !auth
            && !authorization
            && !griduser
            && !grid
            && !avatars
            && !agentprefs
            && !profiles
            && !friends
            && !inventory
            && !mutelist
            && !offlineim
            && !estates
            && !experiences
            && !groups
            && !hg_groups
            && !login
            && bakes.is_none()
            && appearance.is_none()
        {
            return Err(
                "no AssetService, UserAccountService, UserAliasService, AuthenticationService, AuthorizationService, AvatarService, AppearanceService, BakedTextureService, PresenceService, AgentPreferencesService, UserProfilesService, EstateDataRobustConnector, ExperienceServiceConnector, GroupsServiceRobustConnector, HGGroupsServiceRobustConnector, GridUserService, GridService, FriendsService, InventoryService, MuteListService or LoginService section, and no offline IM connector"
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
        // The grid service the gatekeeper answers over, handed down by the grid
        // block below when the grid connector is selected (Q37a2a).
        let mut gatekeeper_grid: Option<
            std::sync::Arc<GridService<dyn RegionStore, SystemClock>>,
        > = None;
        let mut shared_presence = None;
        let mut shared_avatar = None;
        let mut shared_inventory = None;
        let mut shared_friends = None;
        // The one owner of `/`: `BaseHttpServer`'s root switch
        // (`BaseHttpServer.cs` 659-693) over the tables the selected
        // connectors register, so no section pair is refused for sharing the
        // path (Q816, beside D-Q34f). Each block below adds its own arm; the
        // XML-RPC table's rule is the pin's indexer, so a name two connectors
        // register is answered by the later one. The pin's `[ServiceList]`
        // orders the three root registrars grid info (122), login (127) and the
        // gatekeeper (154); the blocks below run login first, and no two of the
        // three share a method name, so the difference is not observable.
        let mut root = RootDispatch::new();
        if login {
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
            if !startup.friends_service.trim().is_empty() && !friends {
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
            // into the one table and the one LLSD default.
            let login_http = LoginHttp::new(login_service, setup.proxy);
            root = root
                .with_xml_rpc(login_http.root_table())
                .with_llsd(login_http.root_llsd());
            tracing::info!("ferroan-robust: login service on {listen}:{port}");
            shared_account = Some(account);
            shared_auth = Some(auth);
            shared_grid_user = Some(grid_user);
            shared_grid = Some(grid);
            shared_presence = Some(presence);
            shared_avatar = Some(avatar);
            shared_inventory = Some(inventory);
            shared_friends = friends_service;
        }
        let mut router = Router::new();
        let mut pools = status::Pools::default();
        let mut opened_assets = None;
        let mut opened_avatars = None;
        if assets {
            let http = AssetHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.asset(http.clone());
            opened_assets = Some(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: asset service on {listen}:{port}");
        }
        if accounts {
            let http = match shared_account.take() {
                Some(http) => http,
                // Login is not selected, so nothing has opened these two yet.
                // `[UserAccountService]` may name either as a plugin and a store
                // is opened once per process, so each service is opened here when
                // its own section exists and its handle handed over; the blocks
                // below take the same handle instead of opening a second pool.
                // `open_with` drops a handle the ini does not name, which is the
                // pin's null plugin field.
                None => {
                    let avatar = if avatars {
                        Some(
                            AvatarHttp::open(config)
                                .await
                                .map_err(|error| error.to_string())?,
                        )
                    } else {
                        None
                    };
                    let inventory_http = if inventory {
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
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: user account service on {listen}:{port}");
        }
        if aliases {
            let http = AliasHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.alias(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: user alias service on {listen}:{port}");
        }
        if auth {
            let http = match shared_auth.take() {
                Some(http) => http,
                None => AuthHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.auth(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: authentication service on {listen}:{port}");
        }
        if authorization {
            open_authorization(config).map_err(|error| error.to_string())?;
            router = router.merge(authorization_router());
            tracing::info!("ferroan-robust: authorization service on {listen}:{port}");
        }
        if avatars {
            let http = match shared_avatar.take() {
                Some(http) => http,
                None => AvatarHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.avatar(http.clone());
            opened_avatars = Some(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: avatar service on {listen}:{port}");
        }
        // `public_port` is set only when the connector names a port other than
        // 0 and other than `[Network] port` (`MainServer.GetHttpServer`).
        // That listener alone serves `GET /texture`. The appearance tests bind
        // both ports and fetch the bake on the advertised one.
        let mut texture_serve = None;
        if let Some(route) = appearance {
            let avatars = opened_avatars.ok_or("AppearanceService requires AvatarService")?;
            let assets = opened_assets.ok_or("AppearanceService requires AssetService")?;
            let http = AppearanceHttp::open(config, &route.section, &avatars, assets)
                .await
                .map_err(|error| error.to_string())?;
            let bake_port = match route.public_port {
                Some(public_port) => {
                    texture_serve = Some((public_port, http.into_router()));
                    public_port
                }
                None => {
                    router = router.merge(http.into_router());
                    port
                }
            };
            tracing::info!("ferroan-robust: viewer bake read on {listen}:{bake_port}");
        }
        if let Some(cache) = bakes {
            router = router.merge(cache.clone().into_router());
            log_guard.register_console_command(&["delete", "bakes"], Bakes::DELETE_HELP,
                move |args| cache.delete(args).to_owned());
            tracing::info!("ferroan-robust: baked-texture cache on {listen}:{port}");
        }
        if presence {
            let http = match shared_presence.take() {
                Some(http) => http,
                None => PresenceHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.presence(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: presence service on {listen}:{port}");
        }
        if griduser {
            let http = match shared_grid_user.take() {
                Some(http) => http,
                None => GridUserHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.griduser(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: grid user service on {listen}:{port}");
        }
        if grid {
            let http = match shared_grid.take() {
                Some(http) => http,
                None => GridHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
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
            pools = pools.grid(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: grid service on {listen}:{port}");
        }
        if agentprefs {
            let http = AgentPreferencesHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.agentprefs(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: agent preferences service on {listen}:{port}");
        }
        if profiles {
            // `UserProfilesConnector`'s seat: the section's `Enabled` gate,
            // the plugin load and the eighteen `POST /` registrations
            // (Q34f). A disabled section registers nothing and answers every
            // method `-32600`, the pin's own answer the trust recording
            // carries.
            let http = ProfilesHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.profiles(http.clone());
            // The eighteen names join the root's JSON-RPC arm, and the route
            // is no longer the connector's own: `/` has one owner
            // (`BaseHttpServer.cs` 659-693). The registry is a clone of the
            // connector's, so it keeps the service and its pool alive while
            // the router serves, as `pools` does beside it (Q34f).
            root = root.with_json_rpc(http.root_json_registry());
            tracing::info!("ferroan-robust: user profiles service on {listen}:{port}");
        }
        if friends {
            let http = match shared_friends.take() {
                Some(http) => http,
                None => FriendsHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.friends(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: friends service on {listen}:{port}");
        }
        if inventory {
            let http = match shared_inventory.take() {
                Some(http) => http,
                None => InventoryHttp::open(config)
                    .await
                    .map_err(|error| error.to_string())?,
            };
            pools = pools.inventory(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: inventory service on {listen}:{port}");
        }
        if mutelist {
            let http = MuteListHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.mutelist(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: mute list service on {listen}:{port}");
        }
        if offlineim {
            let http = OfflineImHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.offlineim(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: offline IM service on {listen}:{port}");
        }
        if estates {
            let http = EstateHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.estate(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: estate service on {listen}:{port}");
        }
        if experiences {
            let http = ExperienceHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.experience(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: experience service on {listen}:{port}");
        }
        if groups {
            let http = GroupsHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            pools = pools.groups(http.clone());
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: groups service on {listen}:{port}");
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
        if hg_groups {
            let http = HgGroupsHttp::open(config)
                .await
                .map_err(|error| error.to_string())?;
            router = router.merge(http.into_router());
            tracing::info!("ferroan-robust: hypergrid groups service on {listen}:{port}");
        }
        if status::grid_info_enabled(config) {
            // `GridInfoServerInConnector.cs` 51's registration. Its three
            // simple-stream routes stay on `status_router`; only the root
            // method joins the merged table, and the pin's `[ServiceList]`
            // order puts it after the login connector's two names.
            root = root.with_xml_rpc(status::grid_info_root_table(config));
        }
        if gatekeeper {
            // `GatekeeperServerConnector.cs` 89-90's two registrations, into
            // the one table. The pin's `[ServiceList]` lists the connector after
            // the grid info and the login connectors (122, 127 and 154), so the
            // arm is last of the three; no other connector names either method,
            // so the table's later-registration rule is not exercised here.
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
                root = root.with_xml_rpc(table);
                tracing::info!("ferroan-robust: gatekeeper answers link_region and get_region on the root");
            }
        }
        if let Some(console) = log_guard.console_router() {
            router = router.merge(console);
        }
        // The root dispatch and the status routes are mounted last, together:
        // `/` has one owner, and every service router above has already been
        // merged, so nothing here can collide with a connector's own path.
        router = status::mount_root_and_status(router, config, root);
        let meters = std::sync::Arc::new(status::RobustMeters::new(pools));
        ferroan_diag::set_context("ferroan-robust", "");
        ferroan_diag::set_configuration(&format!("server=ferroan-robust listen={listen}:{port}"));
        ferroan_diag::set_snapshot({
            let meters = std::sync::Arc::clone(&meters);
            std::sync::Arc::new(move || meters.diag_lines())
        });
        router = status::with_request_counts(router, meters.clone());
        let metrics = status::metrics_listen(config)?;
        let listener = TcpListener::bind((listen, port))
            .await
            .map_err(|error| error.to_string())?;
        let texture_job = match texture_serve {
            Some((public_port, texture_router)) => {
                let texture_listener = TcpListener::bind((listen, public_port))
                    .await
                    .map_err(|error| error.to_string())?;
                Some(axum_serve(texture_listener, texture_router))
            }
            None => None,
        };
        let metrics_job = match metrics {
            Some(address) => {
                let metrics_listener = TcpListener::bind(address)
                    .await
                    .map_err(|error| error.to_string())?;
                Some(axum_serve(metrics_listener, status::metrics_router(meters)))
            }
            None => None,
        };
        let service = axum_serve(listener, router);
        match (metrics_job, texture_job) {
            (Some(scrape), Some(texture)) => tokio::try_join!(service, scrape, texture).map(|_| ()),
            (Some(scrape), None) => tokio::try_join!(service, scrape).map(|_| ()),
            (None, Some(texture)) => tokio::try_join!(service, texture).map(|_| ()),
            (None, None) => service.await,
        }
    })
}

async fn axum_serve(listener: TcpListener, router: axum::Router) -> Result<(), String> {
    // The served routes read the caller's address — the profiles wire layer's
    // trust gate extracts the peer the pin's server records for every request
    // (`BaseHttpServer.cs`), and the hypergrid handler reads the extension the
    // composition puts there — so every listener serves with the `ConnectInfo`
    // extension, the composition `child_drive`'s serve uses. A router that
    // extracts nothing ignores the extension. The wire-layer replays carry it
    // as `MockConnectInfo`, which only the extractor falls back to; a route
    // that reads the extension itself has to insert it.
    axum::serve(
        ferroan_http::accepted_nodelay(listener),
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
