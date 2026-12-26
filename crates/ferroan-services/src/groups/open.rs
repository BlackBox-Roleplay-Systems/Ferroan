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
// Copyright (c) 2026 Ferroan contributors
//
// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/Service/GroupsServiceBase.cs 36-94
//   Addons/OpenSim.Addons.Groups/Hypergrid/HGGroupsServiceRobustConnector.cs
//     49-95 (the connector Q37f1 opens: the HomeURI chain, the two LoadPlugin
//     keys and the ControlPlaneAccess the handler is built with)
//   Addons/OpenSim.Addons.Groups/Local/GroupsServiceLocalConnectorModule.cs
//     64-88 (the Init and Initialise Q747's local open follows)
//   Addons/OpenSim.Addons.Groups/Remote/GroupsServiceRobustConnector.cs
//     49-80 and 84-111 (the key gate's config half and the change-notifier
//     factory Q33f ports; the gate itself is in http.rs)
//   Addons/OpenSim.Addons.Groups/GroupsChangeNotice.cs 217-221 (ServersOf)
//   Source/OpenSim.Framework/Util.cs 2154-2174 (GetConfigVarFromSections)
//   Source/OpenSim.Services.GridService/GridService.cs 845-870 (GetOnlineRegions)
//   Source/OpenSim.Services.Interfaces/IGridService.cs 150-161 (the ServerURI
//     getter the list answers)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Which ini turns `POST /groups` on, the two pools it opens, the change
//! notifier `[Groups] SecretKey` selects (P1.10f, Q33f), the standalone
//! region's local service over the same two pools (Q747), and the hypergrid
//! connector's own ini pass — the `HomeURI` chain, the two `LoadPlugin` keys and
//! the `ControlPlaneAccess` its handler is built with (P1.14f1, Q37f1).

use std::sync::Arc;

use ferroan_config::Config;
use ferroan_db::{Backend, Pool, PoolCloser};
use ferroan_http::control_plane::ControlPlaneAccess;

use super::backend::GroupsStoreBackend;
use super::hg::{HgGroupsHttp, HgGroupsService, HttpNoticeOrigin, NoticeOrigin};
use super::http::GroupsHttp;
use super::model::DEFAULT_REALM;
use super::service::{GroupsError, GroupsService};
use crate::account::{AccountError, AccountPlugins, AccountService, AccountStore, SystemClock};
use crate::connector::{self, Selection};
use crate::griduser::{GridUserStore, StoreError as GridUserStoreError};
use crate::offlineim::OfflineImService;

/// The ini section the connector reads.
pub const SECTION: &str = "Groups";

/// The connector Robust lists in `[ServiceList]` or `[Startup] ServiceConnectors`.
pub const CONNECTOR: &str = "OpenSim.Addons.Groups.dll:GroupsServiceRobustConnector";

/// The connector Robust lists for the hypergrid groups service, and the one
/// `GridServer.HG.ini.example` names under `[ServiceList]`
/// (`HGGroupsServiceRobustConnector.cs` 49-95, Q37f1). It is a second connector
/// over the same `[Groups]` section, and a grid that serves both lists both
/// gets both routes, each on the listener its own entry names:
/// `GridServer.HG.ini.example` names them on two (140 the private one, 162 the
/// public one).
pub const HG_CONNECTOR: &str = "OpenSim.Addons.Groups.dll:HGGroupsServiceRobustConnector";

/// The `[GridUserService] Realm` default (`GroupsServiceBase.cs` 42).
const USER_REALM: &str = "GridUser";

/// The `[Startup]` section of the `HomeURI` chain (`HGGroupsServiceRobustConnector.cs`
/// 63-64), which reads `[Startup]`, then `[Hypergrid]`, then `[Groups]`.
const STARTUP_SECTION: &str = "Startup";
const HYPERGRID_SECTION: &str = "Hypergrid";

/// The names `[Groups] OfflineIMService` and `[Groups] UserAccountService` carry
/// in `GridServer.HG.ini.example` (1069-1070), and the bare class names the pin's
/// `LoadPlugin` accepts for the same two interfaces.
const OFFLINE_IM_SERVED: &[&str] = &[
    "OfflineIMService",
    "OpenSim.Addons.OfflineIM.dll",
    "OpenSim.Addons.OfflineIM.dll:OfflineIMService",
];
const USER_ACCOUNT_SERVED: &[&str] = &[
    "UserAccountService",
    "OpenSim.Services.UserAccountService.dll",
    "OpenSim.Services.UserAccountService.dll:UserAccountService",
];

/// Why the connector could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum GroupsOpenError {
    #[error("{0}")]
    Config(String),
    #[error(transparent)]
    Db(#[from] ferroan_db::DbError),
    #[error(transparent)]
    Store(#[from] GroupsError),
    #[error(transparent)]
    GridUser(#[from] GridUserStoreError),
    #[error(transparent)]
    Groups(#[from] super::store::StoreError),
    /// The `[Groups] OfflineIMService` this connector opens for its invitations.
    #[error(transparent)]
    OfflineIm(#[from] crate::offlineim::OfflineImError),
    /// The `[Groups] UserAccountService` the two universal-identifier
    /// conversions read.
    #[error(transparent)]
    Account(#[from] AccountError),
}

impl GroupsHttp {
    /// The listener this process serves the connector on, and the section it
    /// reads (see [`crate::connector::selected`]).
    pub fn selected(config: &Config, listen_port: u16) -> Result<Selection, GroupsOpenError> {
        connector::selected(config, SECTION, CONNECTOR, listen_port)
            .map_err(GroupsOpenError::Config)
    }

    pub async fn open(config: &Config) -> Result<Self, GroupsOpenError> {
        if !config.section_names().any(|name| name == SECTION) {
            return Err(GroupsOpenError::Config(format!(
                "No section {SECTION} in config file"
            )));
        }
        connector::require_http(config).map_err(GroupsOpenError::Config)?;
        connector::require_no_auth(config, SECTION).map_err(GroupsOpenError::Config)?;
        let secret_key = connector::nonempty(config, SECTION, "SecretKey")
            .unwrap_or("")
            .to_string();

        let service = open_service(config).await?;

        // `Initialise` 78-80: the notifier the key selects, built beside the
        // service it tells of changes.
        let (notifier, grid_closer) = change_notifier(config, &secret_key).await;
        Ok(Self::with_key(service, secret_key, notifier, grid_closer))
    }
}

impl HgGroupsHttp {
    /// The listener this process serves the hypergrid connector on, and the
    /// section it reads (see [`crate::connector::selected`]). `[Groups]` is the
    /// section [`GroupsHttp::selected`] reads and `HG_CONNECTOR` a different
    /// module name in the same list, so the two entries are separate and may
    /// name separate listeners: `GridServer.HG.ini.example` 162 names the
    /// hypergrid connector on `${Const|PublicPort}` where its Groups V2 line
    /// at 140 and `[Network] port` at 168 are on the private one.
    pub fn selected(config: &Config, listen_port: u16) -> Result<Selection, GroupsOpenError> {
        connector::selected(config, SECTION, HG_CONNECTOR, listen_port)
            .map_err(GroupsOpenError::Config)
    }

    /// `HGGroupsServiceRobustConnector`'s constructor (49-95): the `HomeURI`
    /// chain, the two plugin keys, then the service over the four pools they
    /// name — the group store, the grid user store, the offline IM store and
    /// the account store — and the `ControlPlaneAccess` its handler gates
    /// `POSTGROUP` and `ADDNOTICE` with (94). The origin is the pin's default,
    /// [`HttpNoticeOrigin`].
    pub async fn open(config: &Config) -> Result<Self, GroupsOpenError> {
        Self::open_with_origin(config, Arc::new(HttpNoticeOrigin)).await
    }

    /// [`HgGroupsHttp::open`] with the origin seam the pin's own property is
    /// (`HGGroupsService.cs` 58-63, "Replaced in tests"): the grid a notice's
    /// origin check asks. The pin assigns the property after construction and
    /// its oracle assigns a recording lambda there; this is the same seam, and
    /// [`crate::groups::NoticeOrigin`]'s own document names it as the test's.
    pub async fn open_with_origin(
        config: &Config,
        origin: Arc<dyn NoticeOrigin>,
    ) -> Result<Self, GroupsOpenError> {
        let home_uri = home_uri(config)?;
        if !config.section_names().any(|name| name == SECTION) {
            return Err(GroupsOpenError::Config(format!(
                "[Groups.RobustHGConnector]: {SECTION} section does not exist"
            )));
        }
        connector::require_http(config).map_err(GroupsOpenError::Config)?;
        connector::require_no_auth(config, SECTION).map_err(GroupsOpenError::Config)?;

        let (offline_im, im_closer) = open_offline_im(config).await?;
        // A refusal below here returns no `HgGroupsHttp`, so its `close` cannot
        // run for it and every pool already open is closed on the way out,
        // leaving no handle behind for the folder a test opened it in to be removed
        // from. `open_user_accounts` (314-364) closes its own pool at 344 and 360;
        // these close the handles the caller holds.
        let (accounts, account_closer) = match open_user_accounts(config).await {
            Ok(pair) => pair,
            Err(error) => {
                im_closer.close().await;
                return Err(error);
            }
        };
        let service = match open_service(config).await {
            Ok(service) => service,
            Err(error) => {
                im_closer.close().await;
                account_closer.close().await;
                return Err(error);
            }
        };
        let service = HgGroupsService::new(
            Arc::new(service),
            Arc::new(offline_im),
            Arc::new(accounts),
            &home_uri,
            origin,
        );
        // The trusted-host list is read last, as the pin reads it at
        // `HGGroupsServiceRobustConnector.cs` 94 beside the handler it builds
        // there, so a refusal of it arrives with all four pools already open.
        let access = match ControlPlaneAccess::from_config(config) {
            Ok(access) => access,
            Err(error) => {
                service.service().close().await;
                im_closer.close().await;
                account_closer.close().await;
                return Err(GroupsOpenError::Config(error.to_string()));
            }
        };
        Ok(Self::new(
            Arc::new(service),
            access,
            vec![im_closer, account_closer],
        ))
    }
}

/// `Util.GetConfigVarFromSections<string>(config, "HomeURI", ["Startup",
/// "Hypergrid", "Groups"], "")` (`HGGroupsServiceRobustConnector.cs` 63-64).
///
/// The chain does **not** stop at the first section that has the key. The loop
/// (`Util.cs` 2154-2174) walks all three and lets the last one overwrite what
/// came before, and `cnf.GetString(varname, val)` answers the stored value
/// whenever the key is present — an empty one included — so an empty
/// `[Groups] HomeURI` overwrites a `[Hypergrid] HomeURI` beside it and the
/// throw below answers. A section that is absent, or present without the key,
/// leaves the running value alone.
///
/// An empty result is the pin's throw (65-66) with its message, which names the
/// config section the connector reads rather than the literal `Groups`.
fn home_uri(config: &Config) -> Result<String, GroupsOpenError> {
    let mut home = String::new();
    for section in [STARTUP_SECTION, HYPERGRID_SECTION, SECTION] {
        if let Some(text) = config.get(section, "HomeURI") {
            home = text.to_string();
        }
    }
    if home.is_empty() {
        return Err(GroupsOpenError::Config(format!(
            "[Groups.RobustHGConnector]: please provide the HomeURI [Startup] or in section {SECTION}"
        )));
    }
    Ok(home)
}

/// `cnf.GetString(key, string.Empty)` then `ServerUtils.LoadPlugin<T>`
/// (72-90): the empty key is the pin's throw with its message, and a name this
/// build does not serve is the load that fails. `LoadPlugin` throws when the DLL
/// is not the interface named, so the connector's constructor throws either way
/// and Robust's start stops; the two answers are one here, and the message names
/// the key, as the pin's does.
fn served_module(config: &Config, key: &str, served: &[&str]) -> Result<(), GroupsOpenError> {
    let module = setting(config, SECTION, key, "");
    if module.is_empty() {
        return Err(GroupsOpenError::Config(format!(
            "[Groups.RobustHGConnector]: please provide {key} in section {SECTION}"
        )));
    }
    if !served.contains(&module.as_str()) {
        return Err(GroupsOpenError::Config(format!(
            "[Groups.RobustHGConnector]: could not load {module}"
        )));
    }
    Ok(())
}

/// `[Groups] OfflineIMService` (72-80), the service the group invitation is
/// stored with (`HGGroupsService.cs` 333-334). `OpenSim.Addons.OfflineIM.dll`
/// reads `[Messaging]` over `[DatabaseService]`, which is what
/// [`crate::offlineim::open_service`] does.
///
/// The closer comes back beside the service because the service does not hand
/// its pool back: [`HgGroupsHttp::close`] holds it and closes it there.
async fn open_offline_im(
    config: &Config,
) -> Result<(OfflineImService, PoolCloser), GroupsOpenError> {
    served_module(config, "OfflineIMService", OFFLINE_IM_SERVED)?;
    let service = crate::offlineim::open_service(config)
        .await
        .map_err(GroupsOpenError::OfflineIm)?;
    let closer = service.closer();
    Ok((service, closer))
}

/// `[Groups] UserAccountService` (82-90), the account store the two
/// universal-identifier conversions read. `OpenSim.Services.UserAccountService.dll`
/// reads `[UserAccountService]` over `[DatabaseService]`, the same two sections
/// [`crate::account::AccountHttp::open`] and `profiles/http.rs`'s account lookup
/// read, and an empty value there falls through to the next one as it does in
/// both of them. Only the SQLite store this build opens is served; MySQL and
/// PostgreSQL wait for P1.A1 (#59), and the refusal is
/// [`crate::account::AccountHttp::open`]'s own message.
async fn open_user_accounts(
    config: &Config,
) -> Result<(AccountService, PoolCloser), GroupsOpenError> {
    served_module(config, "UserAccountService", USER_ACCOUNT_SERVED)?;
    let provider = connector::nonempty(config, "UserAccountService", "StorageProvider")
        .or_else(|| connector::nonempty(config, "DatabaseService", "StorageProvider"))
        .ok_or(GroupsOpenError::Config(
            "No StorageProvider configured".to_string(),
        ))?;
    if !provider.contains("SQLite") {
        return Err(GroupsOpenError::Config(
            "this account service only opens a SQLite store; MySQL and PostgreSQL wait for \
             P1.A1 (#59)"
                .to_string(),
        ));
    }
    let connection = connector::nonempty(config, "UserAccountService", "ConnectionString")
        .or_else(|| connector::nonempty(config, "DatabaseService", "ConnectionString"))
        .ok_or(GroupsOpenError::Config(
            "No ConnectionString configured".to_string(),
        ))?;
    let realm =
        connector::nonempty(config, "UserAccountService", "Realm").unwrap_or("UserAccounts");
    let pool = Pool::open(Backend::Sqlite, connection, &["UserAccount"]).await?;
    // The handle is taken before the pool moves into the store, which does not
    // hand it back; [`HgGroupsHttp::close`] holds it.
    let closer = pool.closer();
    let store = match AccountStore::new(pool, realm) {
        Ok(store) => store,
        Err(error) => {
            closer.close().await;
            return Err(GroupsOpenError::from(AccountError::Store(error)));
        }
    };
    // The hypergrid service reads account rows to convert an id into a
    // universal identifier — its one call is `get_by_principal`
    // (`groups/hg.rs` 1070-1074) — and never creates one, so it holds no
    // plugins, as the profiles account lookup does. `CreateDefaultAvatarEntries`
    // is not read from here either: its only reader is `create_user`
    // (`account/service.rs` 330), which this path cannot reach.
    match AccountService::open(store, Arc::new(SystemClock), AccountPlugins::none()).await {
        Ok(service) => Ok((service, closer)),
        // `open` writes the god row before it answers, so a store that refuses
        // it has been opened already and its handle is closed here rather than
        // left to the pool's own drop.
        Err(error) => {
            closer.close().await;
            Err(GroupsOpenError::from(AccountError::Store(error)))
        }
    }
}

/// The service both connectors open: `GroupsServiceBase` 46-94 — `[Groups]`
/// overrides `[DatabaseService]`, and `[GridUserService]` then overrides what
/// `[Groups]` left. A key that is present wins, even when its value is empty,
/// as Nini's `GetString` does; only an absent key falls through. The two pools
/// open beside the service, and an empty `StorageProvider` is the pin's first
/// throw (74-75), carrying its message.
async fn open_service(config: &Config) -> Result<GroupsService, GroupsOpenError> {
    let ((provider, connection), (user_provider, user_connection)) = plugin_settings(config);
    let backend = groups_backend(&provider)?;
    let realm = setting(config, SECTION, "Realm", DEFAULT_REALM);
    let pool = Pool::open(backend, &connection, &["os_groups_Store"]).await?;
    let store = GroupsStoreBackend::open(pool, &realm)?;

    let user_backend = griduser_backend(&user_provider)?;
    let user_realm = setting(config, "GridUserService", "Realm", USER_REALM);
    let user_pool = Pool::open(user_backend, &user_connection, &["GridUserStore"]).await?;
    let griduser = GridUserStore::new(user_pool, &user_realm)?;

    // `GroupsService.cs` 150-165: the connector's constructor starts the
    // once-a-day retention pass, and this is the constructor both connectors
    // run, so the pass starts here and not in `GroupsService::new`, which a
    // test also calls.
    Ok(GroupsService::new(store, griduser).start_cleanup())
}

/// `GroupsServiceLocalConnectorModule.Init` (64-68): what a standalone region
/// constructs when its configuration names the local connector — the service
/// over the two pools the config names, with no HTTP checks, no secret key and
/// no change notifier, because the pin's local module has none of those. The
/// module's own gates (`Initialise` 72-88: the `[Groups]` section, `Enabled`,
/// the connector's name) belong to the caller — the region reads them in its
/// config pass, as the pin's `Initialise` reads them before it calls `Init`
/// at 84. A failure here is the pin's constructor throwing inside
/// `Initialise`, which the module loader does not catch
/// (`RegionModulesControllerPlugin.cs` 173-184): the region's start stops.
pub async fn open_local_service(config: &Config) -> Result<GroupsService, GroupsOpenError> {
    open_service(config).await
}

/// `ChangeNotifier` (`GroupsServiceRobustConnector.cs` 84-111): the notifier
/// telling the region servers of group changes, when a key is set; the
/// regions take the notices only with it, so an empty key answers `None`
/// without a line. The grid service it lists the region servers through is
/// `[Groups] GridService` or else `[GridService] LocalServiceModule`; with
/// neither, it warns and answers `None`, and so does a grid service that will
/// not open, warning with the name. The pin `LoadPlugin`s the named DLL and
/// constructs it with the whole config; Ferroan's one grid service opens from
/// the same config, and the name decides whether it is the service this
/// connector would tell (`docs/found/Q33f.md` records the mapping).
async fn change_notifier(
    config: &Config,
    secret_key: &str,
) -> (
    Option<std::sync::Arc<dyn super::change_notice::ChangeNotifier>>,
    Option<ferroan_db::PoolCloser>,
) {
    if secret_key.is_empty() {
        return (None, None);
    }
    let grid_dll = {
        let named = setting(config, SECTION, "GridService", "");
        if named.is_empty() {
            setting(config, "GridService", "LocalServiceModule", "")
        } else {
            named
        }
    };
    if grid_dll.is_empty() {
        tracing::warn!(
            "[Groups.RobustConnector]: no grid service to list the region servers: regions will not be told of group changes"
        );
        return (None, None);
    }
    // The pin `LoadPlugin`s the named DLL and answers null for one that is
    // not an `IGridService`; Ferroan's one grid service is the module
    // `GridHttp::open` already names, and any other name is the load that
    // fails.
    if !matches!(
        grid_dll.as_str(),
        "GridService"
            | "OpenSim.Services.GridService.dll"
            | "OpenSim.Services.GridService.dll:GridService"
    ) {
        tracing::warn!(
            "[Groups.RobustConnector]: could not load {grid_dll}: regions will not be told of group changes"
        );
        return (None, None);
    }
    match crate::grid::GridHttp::open(config).await {
        Err(_) => {
            tracing::warn!(
                "[Groups.RobustConnector]: could not load {grid_dll}: regions will not be told of group changes"
            );
            (None, None)
        }
        Ok(grid) => {
            tracing::info!("[Groups.RobustConnector]: telling the region servers of group changes");
            let closer = grid.closer();
            let service = grid.service().clone();
            let servers: super::change_notice::ServerLister = std::sync::Arc::new(move || {
                let service = service.clone();
                Box::pin(async move { online_region_servers(&service).await })
            });
            let notifier = super::change_notice::GroupsChangeNotifier::new(
                servers,
                secret_key,
                Some(super::change_notice::GroupsChangeNotifier::production_poster()),
                None,
            );
            (Some(notifier), closer)
        }
    }
}

/// `ServersOf` (`GroupsChangeNotice.cs` 217-221) over the port of
/// `GetOnlineRegions` (`GridService.cs` 845-870): the online region rows but
/// the hyperlinks, each mapped the way `RegionData2RegionInfo` maps it, and
/// the `ServerURI`s that are not empty. The pin also sorts more than one row
/// by distance from the request's `(0, 0)` and cuts the list at `maxCount`
/// (`int.MaxValue` here); neither moves the set this list feeds — the
/// notifier deduplicates the servers and posts to each at once — so neither
/// rides along (`docs/found/Q33f.md`).
async fn online_region_servers(
    service: &crate::grid::GridService<dyn crate::regions::RegionStore, crate::grid::SystemClock>,
) -> Result<Vec<String>, String> {
    use crate::regions::RegionFlag;
    let rows = service
        .store()
        .get_flagged(RegionFlag::RegionOnline, uuid::Uuid::nil())
        .await
        .map_err(|error| error.to_string())?;
    let mut servers = Vec::new();
    let mut mapped = 0;
    for row in &rows {
        // `Convert.ToInt32(r.Data["flags"])` (859): a null cell is 0 and a
        // text that is not an integer throws, which takes the whole listing
        // with it, as the pin's does.
        let flags = match row.data().get("flags").and_then(Option::as_deref) {
            None => 0,
            Some(text) => text
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("the flags cell is not an integer: {text:?}"))?,
        };
        if flags & RegionFlag::Hyperlink as i32 != 0 {
            continue;
        }
        let region = crate::grid::GridRegion::from_row(row).map_err(|error| error.to_string())?;
        mapped += 1;
        let uri = region.server_uri_text();
        if !uri.is_empty() {
            servers.push(uri);
        }
    }
    tracing::debug!("[GRID SERVICE]: online returned {mapped} regions");
    Ok(servers)
}

/// `GroupsServiceBase` 46-92: the two plugins' `StorageProvider` and
/// `ConnectionString`, the groups pair first. One function, and the one
/// `open_service` calls, so that the inheritance the test below reads is the
/// inheritance both opens use: a private function neither open calls is a
/// build error under this workspace's warnings as errors, so the pair cannot
/// be quietly re-derived from `[DatabaseService]` at the call site.
fn plugin_settings(config: &Config) -> ((String, String), (String, String)) {
    let groups = groups_settings(config);
    let users = grid_user_settings(config, (&groups.0, &groups.1));
    (groups, users)
}

/// `GroupsServiceBase` 51-69 for the groups plugin: `[DatabaseService]` first,
/// then `[Groups]` over it.
fn groups_settings(config: &Config) -> (String, String) {
    let provider = setting(config, "DatabaseService", "StorageProvider", "");
    let connection = setting(config, "DatabaseService", "ConnectionString", "");
    (
        setting(config, SECTION, "StorageProvider", &provider),
        setting(config, SECTION, "ConnectionString", &connection),
    )
}

/// `GroupsServiceBase` 84-90 for the grid-user plugin: `[GridUserService]` over
/// **the two values `[Groups]` resolved**, which is what the pin holds in
/// `dllName` and `connString` when it reaches that block. The pin's own comment
/// at 82 says the section "overrides [DatabaseService]", but the code overrides
/// what `[Groups]` left at 66-67, so a `[Groups] ConnectionString` or
/// `StorageProvider` with no `[GridUserService]` key of its own carries over to
/// the user store — the shipped `GridServer.ini.example` carries only
/// `LocalServiceModule` under `[GridUserService]`, and the pin therefore reads
/// grid users from the groups database and answers an empty `OnlineStatus` for
/// every member. `Realm` does **not** carry over: `usersRealm` keeps its own
/// `"GridUser"` default (45) and only `[GridUserService]` changes it (89).
fn grid_user_settings(config: &Config, groups: (&str, &str)) -> (String, String) {
    let (provider, connection) = groups;
    (
        setting(config, "GridUserService", "StorageProvider", provider),
        setting(config, "GridUserService", "ConnectionString", connection),
    )
}

/// One key's value, or `default` when the key is absent. An empty value is a
/// value, as Nini's `GetString(key, default)` answers it.
fn setting(config: &Config, section: &str, key: &str, default: &str) -> String {
    match config.get(section, key) {
        Some(value) => value.to_string(),
        None => default.to_string(),
    }
}

/// The provider names the plugin class, and the three stores are the ports of
/// the pin's three `IGroupsData` plugins: this maps each name to the engine
/// its store opens, and an unknown provider is a configuration mistake that
/// names what the service opens, as `griduser_backend` does. The mapping is
/// the name only — each store's own `new` refuses a pool of another engine.
/// An empty provider is the pin's first throw (`GroupsServiceBase.cs` 74-75),
/// and both opens carry its message; `griduser_backend` keeps its narrowing,
/// because the pin's users-module throw (93-94) is a load that failed and not
/// an empty check.
fn groups_backend(provider: &str) -> Result<Backend, GroupsOpenError> {
    if provider.is_empty() {
        return Err(GroupsOpenError::Config(
            "No StorageProvider configured".to_string(),
        ));
    }
    if provider.contains("SQLite") {
        Ok(Backend::Sqlite)
    } else if provider.contains("MySQL") {
        Ok(Backend::Mysql)
    } else if provider.contains("PGSQL") || provider.contains("Postgres") {
        Ok(Backend::Postgres)
    } else {
        Err(GroupsOpenError::Config(
            "this groups service opens SQLite, MySQL and PostgreSQL stores".to_string(),
        ))
    }
}

fn griduser_backend(provider: &str) -> Result<Backend, GroupsOpenError> {
    if provider.contains("SQLite") {
        Ok(Backend::Sqlite)
    } else if provider.contains("MySQL") {
        Ok(Backend::Mysql)
    } else if provider.contains("PGSQL") || provider.contains("Postgres") {
        Ok(Backend::Postgres)
    } else {
        Err(GroupsOpenError::Config(
            "this grid user service opens SQLite, MySQL and PostgreSQL stores".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regions::{RegionData, RegionFlag, RegionFuture, RegionStore};
    use std::path::PathBuf;
    use uuid::Uuid;

    /// `[Groups]` overrides `[DatabaseService]`, and a `[GridUserService]` key
    /// of its own overrides what `[Groups]` left (`GroupsServiceBase.cs`
    /// 46-90).
    #[test]
    fn the_two_plugins_take_their_own_sections() {
        let config = Config::parse(
            "[DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=from-database-service\n\
             [Groups]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=from-groups\nRealm=myrealm\n\
             [GridUserService]\nConnectionString=from-griduser\n",
        )
        .expect("config");
        let ((provider, connection), (user_provider, user_connection)) = plugin_settings(&config);
        assert!(provider.contains("SQLite"));
        assert_eq!(connection, "from-groups");
        assert!(user_provider.contains("SQLite"));
        assert_eq!(user_connection, "from-griduser");
        assert_eq!(setting(&config, SECTION, "Realm", DEFAULT_REALM), "myrealm");
        assert_eq!(
            setting(&config, "GridUserService", "Realm", USER_REALM),
            USER_REALM
        );
    }

    /// A `[GridUserService]` with no key of its own takes the two values
    /// `[Groups]` resolved, not `[DatabaseService]`'s — the inheritance the
    /// pin's comment at 82 does not describe and its code at 87-88 does
    /// (`GroupsServiceBase.cs` 66-67 then 84-90). Reading the user store from
    /// `[DatabaseService]` here would open a database with no grid users in it,
    /// so every member's `OnlineStatus` would answer empty where the pin reads
    /// the groups database and answers `Online`, `unknown` or a date, and the
    /// `GETGROUPMEMBERS` bytes would differ.
    ///
    /// The first case is the shipped `GridServer.ini.example`'s shape, whose
    /// `[GridUserService]` carries only `LocalServiceModule`. Both tests read
    /// `plugin_settings`, the one function `open` calls, so the inheritance is
    /// pinned where the connector takes it and not only in the helper.
    #[test]
    fn the_grid_user_store_inherits_the_groups_settings() {
        let config = Config::parse(
            "[DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=URI=file:database-service.db\n\
             [Groups]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=URI=file:groups.db\nRealm=myrealm\n\
             [GridUserService]\nLocalServiceModule=OpenSim.GridUserServer.dll\n",
        )
        .expect("config");
        let ((_provider, connection), (user_provider, user_connection)) = plugin_settings(&config);
        assert_eq!(connection, "URI=file:groups.db");
        assert!(user_provider.contains("SQLite"));
        assert_eq!(user_connection, "URI=file:groups.db");
        // The realm does not inherit: `[Groups] Realm` is the groups store's.
        assert_eq!(setting(&config, SECTION, "Realm", DEFAULT_REALM), "myrealm");
        assert_eq!(
            setting(&config, "GridUserService", "Realm", USER_REALM),
            USER_REALM
        );

        // With no `[Groups]` section at all, the inheritance is
        // `[DatabaseService]`'s own values, which is what the pin resolves to
        // when `groupsConfig` is null (63-69).
        let config = Config::parse(
            "[DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
             ConnectionString=URI=file:database-service.db\n\
             [Groups]\nStorageProvider=OpenSim.Data.SQLite.dll\n",
        )
        .expect("config");
        let ((_provider, connection), (user_provider, user_connection)) = plugin_settings(&config);
        assert_eq!(connection, "URI=file:database-service.db");
        assert_eq!(user_connection, "URI=file:database-service.db");
        assert!(user_provider.contains("SQLite"));

        // An empty `[Groups]` value is a value, so it carries over as empty and
        // does not fall back to `[DatabaseService]`'s.
        let config = Config::parse(
            "[DatabaseService]\nConnectionString=URI=file:database-service.db\n\
             [Groups]\nConnectionString=\n",
        )
        .expect("config");
        let ((_provider, connection), (_user_provider, user_connection)) = plugin_settings(&config);
        assert_eq!(connection, "");
        assert_eq!(user_connection, "");
    }

    /// A migrated pair of stores in a temp directory, the way
    /// `tests/groups_service.rs` seals them.
    struct Stores {
        dir: ferroan_testkit::TempDir,
        groups_db: PathBuf,
        user_db: PathBuf,
    }

    fn sealed_stores(name: &str) -> Stores {
        let dir = ferroan_testkit::TempDir::new(name);
        let groups_db = dir.path().join("os_groups_Store.db");
        let user_db = dir.path().join("GridUserStore.db");
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/db/sqlite");
        std::fs::copy(fixtures.join("os_groups_Store.db"), &groups_db)
            .expect("copy groups fixture");
        std::fs::copy(fixtures.join("GridUserStore.db"), &user_db).expect("copy grid user fixture");
        Stores {
            dir,
            groups_db,
            user_db,
        }
    }

    fn config_for(stores: &Stores, secret_key: Option<&str>) -> Config {
        let mut config = Config::default();
        config.set("Groups", "StorageProvider", "OpenSim.Data.SQLite.dll");
        config.set(
            "Groups",
            "ConnectionString",
            &format!("Data Source={};Version=3;", stores.groups_db.display()),
        );
        config.set("Groups", "Realm", "os_groups");
        config.set(
            "GridUserService",
            "StorageProvider",
            "OpenSim.Data.SQLite.dll",
        );
        config.set(
            "GridUserService",
            "ConnectionString",
            &format!("Data Source={};Version=3;", stores.user_db.display()),
        );
        if let Some(key) = secret_key {
            config.set("Groups", "SecretKey", key);
        }
        config
    }

    /// The key gate is ported (Q33f): a configured key no longer refuses to
    /// start, and the connector opens carrying the key the gate at 143-149
    /// compares. With no grid service named the connector opens without a
    /// notifier — the pin's 100-105 warns and serves — and an absent and an
    /// empty key both open, which is what the pin's `m_secretKey.Length > 0`
    /// guard does.
    #[tokio::test]
    async fn a_key_opens_the_connector_and_selects_no_notifier_without_a_grid_service() {
        let stores = sealed_stores("ferroan-groups-key");
        let http = GroupsHttp::open(&config_for(&stores, Some("0123456789abcdef")))
            .await
            .expect("a key opens the connector");
        assert_eq!(http.secret_key(), "0123456789abcdef");
        assert!(http.notifier().is_none(), "no grid service is named");
        http.close().await;
        stores.dir.assert_removed();

        for (name, key) in [
            ("ferroan-groups-nokey", None),
            ("ferroan-groups-emptykey", Some("")),
        ] {
            let stores = sealed_stores(name);
            let http = GroupsHttp::open(&config_for(&stores, key))
                .await
                .expect("no key opens");
            assert!(http.secret_key().is_empty());
            assert!(http.notifier().is_none());
            http.close().await;
            stores.dir.assert_removed();
        }
    }

    /// A key that names the grid service this build serves builds the
    /// notifier (connector 107-110); a key naming any other module is the
    /// load that fails, and the connector opens without a notifier
    /// (101-105's sibling).
    #[tokio::test]
    async fn a_key_with_a_grid_service_builds_the_notifier() {
        let stores = sealed_stores("ferroan-groups-grid");
        let mut config = config_for(&stores, Some("the groups key"));
        config.set(
            "GridService",
            "LocalServiceModule",
            "OpenSim.Services.GridService.dll",
        );
        config.set("GridService", "StorageProvider", "OpenSim.Data.Null.dll");
        // The `"!static"` connection string keeps the Null provider's own map
        // (`grid/open.rs` 108-115): without it the open installs the
        // process-wide instance, and `regions/tests.rs` asserts a local
        // provider has none, its tests running in this same binary.
        config.set("GridService", "ConnectionString", "!static");
        let http = GroupsHttp::open(&config)
            .await
            .expect("the connector opens");
        assert!(http.notifier().is_some(), "the notifier the key selects");
        http.close().await;
        stores.dir.assert_removed();

        let stores = sealed_stores("ferroan-groups-foreign");
        let mut config = config_for(&stores, Some("the groups key"));
        config.set(
            "Groups",
            "GridService",
            "SomeOther.GridService.dll:GridService",
        );
        let http = GroupsHttp::open(&config)
            .await
            .expect("the connector opens without a notifier");
        assert!(
            http.notifier().is_none(),
            "a foreign grid service is the load that fails"
        );
        http.close().await;
        stores.dir.assert_removed();
    }

    /// A region store for the server-listing test: it keeps rows in storage
    /// order and `get_flagged` masks the flag bits the way the private
    /// `Get(int regionFlags, UUID scopeID)` does (`MySQLRegionData.cs` 403).
    /// The listing calls nothing else, and `unlisted` says so if that ever
    /// changes. `NullRegionData` is not the fixture here: a local instance's
    /// `get_flagged` reads the process instance (`NullRegionData.cs`
    /// 286-289), so a test that installed one would change what every other
    /// test in the binary sees — including the `NoNullInstance` assertion in
    /// `regions/tests.rs`.
    #[derive(Default)]
    struct Listed {
        rows: std::sync::Mutex<Vec<std::sync::Arc<RegionData>>>,
    }

    impl Listed {
        fn put(&self, row: std::sync::Arc<RegionData>) {
            self.rows
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(row);
        }
    }

    /// The error the store's unused methods answer when called: the server
    /// listing reads the flag rows and nothing else, so a call to any other
    /// method is a test bug, and the error surfaces through the `expect`.
    fn unlisted<T: Send + 'static>() -> RegionFuture<'static, T> {
        Box::pin(std::future::ready(Err(
            crate::regions::RegionStoreError::Row,
        )))
    }

    impl RegionStore for Listed {
        fn store(&self, data: std::sync::Arc<RegionData>) -> RegionFuture<'_, bool> {
            self.put(data);
            Box::pin(std::future::ready(Ok(true)))
        }

        fn get_by_id(
            &self,
            _region_id: Uuid,
            _scope: Uuid,
        ) -> RegionFuture<'_, Option<std::sync::Arc<RegionData>>> {
            unlisted()
        }

        fn get_by_name<'a>(
            &'a self,
            _pattern: &'a str,
            _scope: Uuid,
        ) -> RegionFuture<'a, Option<Vec<std::sync::Arc<RegionData>>>> {
            unlisted()
        }

        fn get_specific<'a>(
            &'a self,
            _name: &'a str,
            _scope: Uuid,
        ) -> RegionFuture<'a, Option<std::sync::Arc<RegionData>>> {
            unlisted()
        }

        fn get_at(
            &self,
            _pos_x: i32,
            _pos_y: i32,
            _scope: Uuid,
        ) -> RegionFuture<'_, Option<std::sync::Arc<RegionData>>> {
            unlisted()
        }

        fn get_range(
            &self,
            _start_x: i32,
            _start_y: i32,
            _end_x: i32,
            _end_y: i32,
            _scope: Uuid,
        ) -> RegionFuture<'_, Vec<std::sync::Arc<RegionData>>> {
            unlisted()
        }

        fn delete(&self, _region_id: Uuid) -> RegionFuture<'_, bool> {
            unlisted()
        }

        fn get_flagged(
            &self,
            flag: RegionFlag,
            _scope: Uuid,
        ) -> RegionFuture<'_, Vec<std::sync::Arc<RegionData>>> {
            let rows = self
                .rows
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            Box::pin(async move {
                Ok(rows
                    .into_iter()
                    .filter(|row| {
                        let bits = row
                            .data()
                            .get("flags")
                            .and_then(Option::as_deref)
                            .and_then(|text| text.trim().parse::<i32>().ok())
                            .unwrap_or(0);
                        bits & flag as i32 != 0
                    })
                    .collect())
            })
        }
    }

    /// `ServersOf` (GroupsChangeNotice.cs 217-221) over the port of
    /// `GetOnlineRegions` (GridService.cs 845-870): the hyperlinks stay out
    /// (859-861), the offline rows never reach the list, a stored URI answers
    /// as the `ServerURI` setter leaves it, and an empty cell answers the
    /// generated form the getter builds when the stored value is empty.
    #[tokio::test]
    async fn the_server_list_carries_the_online_regions_not_the_hyperlinks() {
        use crate::grid::{GridService, GridSettings, SystemClock};
        use std::collections::BTreeMap;

        let listed = std::sync::Arc::new(Listed::default());
        let store: std::sync::Arc<dyn RegionStore> = listed.clone();
        let service = GridService::<dyn RegionStore, SystemClock>::new(
            store,
            std::sync::Arc::new(SystemClock),
            GridSettings::default(),
            Vec::new(),
        );
        let row = |last: u8, flags: &str, uri: Option<Option<&str>>| {
            let mut data = BTreeMap::new();
            data.insert("flags".to_string(), Some(flags.to_string()));
            data.insert("serverURI".to_string(), uri.flatten().map(str::to_string));
            let mut bytes = [0u8; 16];
            bytes[15] = last;
            RegionData::new(
                Uuid::from_bytes(bytes),
                Uuid::nil(),
                format!("Region {last}"),
                1024,
                1024,
                256,
                256,
                data,
            )
        };
        // Online with a stored URI; online but a hyperlink; online with an
        // empty cell; offline.
        listed.put(std::sync::Arc::new(row(
            1,
            "4",
            Some(Some("http://sim-a.example:9000")),
        )));
        listed.put(std::sync::Arc::new(row(
            2,
            "516",
            Some(Some("http://sim-h.example:9001")),
        )));
        listed.put(std::sync::Arc::new(row(3, "4", Some(None))));
        listed.put(std::sync::Arc::new(row(
            4,
            "0",
            Some(Some("http://sim-o.example:9002")),
        )));

        let mut servers = online_region_servers(&service).await.expect("the list");
        servers.sort();
        // The setter appends the `/` the pin's stores keep, and the empty
        // cell answers the generated form: no `serverIP` cell reads as
        // 127.0.0.1 (`GridRegion::from_cells` 235-238) and no
        // `serverHttpPort` cell as port 0, which the getter leaves off.
        assert_eq!(
            servers,
            vec![
                "http://127.0.0.1/".to_string(),
                "http://sim-a.example:9000/".to_string()
            ]
        );
    }

    /// An empty value is a value: Nini's `GetString(key, default)` answers the
    /// default only for an absent key, so an empty `Realm` does not fall back.
    #[test]
    fn an_empty_value_does_not_fall_back() {
        let config = Config::parse("[Groups]\nRealm=\n").expect("config");
        assert_eq!(setting(&config, SECTION, "Realm", DEFAULT_REALM), "");
        let config = Config::parse("[Groups]\nOther=1\n").expect("config");
        assert_eq!(
            setting(&config, SECTION, "Realm", DEFAULT_REALM),
            DEFAULT_REALM
        );
    }

    #[test]
    fn the_three_provider_names_map_to_their_engines() {
        assert_eq!(
            groups_backend("OpenSim.Data.SQLite.dll").ok(),
            Some(Backend::Sqlite)
        );
        assert_eq!(
            groups_backend("OpenSim.Data.MySQL.dll").ok(),
            Some(Backend::Mysql)
        );
        assert_eq!(
            groups_backend("OpenSim.Data.PGSQL.dll").ok(),
            Some(Backend::Postgres)
        );
        assert!(groups_backend("OpenSim.Data.InMemory.dll").is_err());
        assert!(griduser_backend("OpenSim.Data.PGSQL.dll").is_ok());
        assert!(griduser_backend("OpenSim.Data.InMemory.dll").is_err());
    }

    /// `GroupsServiceBase.cs` 74-75: an empty `StorageProvider` is the pin's
    /// first throw, and both opens carry its message — the region's start
    /// stops with it (Q747). The users-module throw (93-94) is a load that
    /// failed and not an empty check, so `griduser_backend` keeps its own
    /// narrowing message for the empty name.
    #[test]
    fn an_empty_provider_carries_the_pins_message() {
        let error = groups_backend("").expect_err("empty is the pin's throw");
        assert!(
            matches!(&error, GroupsOpenError::Config(message) if message == "No StorageProvider configured"),
            "{error}"
        );
        assert!(matches!(
            griduser_backend(""),
            Err(GroupsOpenError::Config(_))
        ));
    }

    /// Seeds the membership seed's East group into a copied store. The SQLite
    /// fixture carries the pin's schema and no rows — the oracle and the live
    /// phase seed before they read — so a test that reads a row has to seed
    /// it. The insert is the seed's own (`fixtures/group-memberships/seed.sql`
    /// 3-4), with the ids the service's row read requires explicit.
    async fn seed_east_group(path: &std::path::Path) {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(path)
                    .create_if_missing(false),
            )
            .await
            .expect("the seed pool opens");
        sqlx::query(
            "INSERT INTO os_groups_groups(GroupID,Name,InsigniaID,FounderID,OwnerRoleID) \
             VALUES ('00000000-0000-0000-0000-00000000000a','East', \
             '00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000002', \
             '00000000-0000-0000-0000-000000000020')",
        )
        .execute(&pool)
        .await
        .expect("the seed insert lands");
        ferroan_db::close_sqlx_pool(&pool).await;
    }

    /// `open_local_service` (Q747): the standalone connector's construction
    /// over the same two pools `GroupsHttp::open` takes — no section gate, no
    /// HTTP checks, no notifier — and `close` leaves no handle behind, which
    /// Windows removal needs (docs/TESTING.md). The groups fixture holds the
    /// pin's schema and no rows, so the test seeds East and the read proves
    /// the row comes back through the service the connector holds.
    #[tokio::test]
    async fn the_local_service_opens_the_same_two_pools() {
        let stores = sealed_stores("ferroan-groups-local-service");
        seed_east_group(&stores.groups_db).await;
        let service = open_local_service(&config_for(&stores, None))
            .await
            .expect("the local service opens");
        let group = service
            .group_by_id(Uuid::from_u128(10))
            .await
            .expect("the seeded group reads")
            .expect("the seeded East group is present");
        assert_eq!(group.group_name, "East");
        service.close().await;
        stores.dir.assert_removed();
    }

    /// `Util.GetConfigVarFromSections`'s chain rule over `HomeURI`
    /// (`HGGroupsServiceRobustConnector.cs` 63-64 over `Util.cs` 2154-2174):
    /// all three sections are walked, a section that has the key replaces what
    /// came before it, and a section that is absent or present without the key
    /// leaves the running value alone. An empty value is a value, so the last
    /// section to carry the key wins even when it carries nothing and the chain
    /// then answers empty — the pin's throw at 65-66, whose message names
    /// `[Startup]` and the config section and leaves `[Hypergrid]` out of its
    /// own text.
    ///
    /// The accepted values are read off `home_uri` itself, because an opened
    /// connector does not expose the URI it was built with and the four pools
    /// behind `open_with_origin` are not the point of a chain rule. The two
    /// empty results are driven through the connector's real open in
    /// `tests/groups_service.rs`'s `the_connector_ini_pass_refuses_before_it_opens_a_pool`.
    #[test]
    fn the_home_uri_chain_takes_the_last_section_that_has_the_key() {
        /// The pin's throw message, written out rather than read from the
        /// product: a test that quotes `home_uri`'s own string cannot notice
        /// the message moving.
        const EMPTY_HOME: &str = "[Groups.RobustHGConnector]: please provide the HomeURI \
                                  [Startup] or in section Groups";
        let chain = |text: &str| {
            home_uri(&Config::parse(text).expect("config")).map_err(|error| error.to_string())
        };

        // `[Startup]` alone, and `[Hypergrid]` replacing it.
        assert_eq!(
            chain("[Startup]\nHomeURI=http://startup.example/\n"),
            Ok("http://startup.example/".to_string())
        );
        assert_eq!(
            chain(
                "[Startup]\nHomeURI=http://startup.example/\n\
                  [Hypergrid]\nHomeURI=http://hypergrid.example/\n"
            ),
            Ok("http://hypergrid.example/".to_string())
        );
        // A section that is absent, and one present without the key, leave the
        // running value alone: `[Groups]` is last of the three and holds only a
        // realm here.
        assert_eq!(
            chain(
                "[Hypergrid]\nHomeURI=http://hypergrid.example/\n\
                  [Groups]\nRealm=os_groups\n"
            ),
            Ok("http://hypergrid.example/".to_string())
        );
        // The last section wins even when what it carries is nothing, which is
        // the face a `[Startup]` URI alone cannot reach: an empty `[Groups]
        // HomeURI` overwrites both URIs beside it and the chain answers nothing.
        assert_eq!(
            chain(
                "[Startup]\nHomeURI=http://startup.example/\n\
                  [Hypergrid]\nHomeURI=http://hypergrid.example/\n\
                  [Groups]\nHomeURI=\n"
            ),
            Err(EMPTY_HOME.to_string())
        );
        assert_eq!(chain("[Startup]\nHomeURI=\n"), Err(EMPTY_HOME.to_string()));
        // No section carries the key at all.
        assert_eq!(
            chain("[Groups]\nRealm=os_groups\n"),
            Err(EMPTY_HOME.to_string())
        );
    }

    /// `open_service` is the production caller of the retention pass, and this
    /// is the only witness that reaches it. Every retention test in
    /// `groups/tests.rs` builds its service by hand and calls
    /// `start_cleanup_after` itself, so a pass that `open_service` never started
    /// would leave the whole suite green and `delete_old_notices` and
    /// `delete_old_invites` back with no caller but a test — the defect this
    /// item's second point exists to close. Both opens are read here, the
    /// connector's and the region's, each over its own temporary stores: the
    /// pin starts its timer in the constructor each of its connectors runs
    /// (`GroupsService.cs` 150-165), and Ferroan's one `open_service` stands in
    /// for that constructor.
    #[tokio::test]
    async fn both_opens_attach_the_retention_pass_and_close_stops_it() {
        let stores = sealed_stores("ferroan-groups-open-retention");
        let http = GroupsHttp::open(&config_for(&stores, None))
            .await
            .expect("the connector opens");
        assert!(
            http.service().retention_pass_attached(),
            "the connector's open attaches the pin's once-a-day pass"
        );
        assert!(
            !http.service().retention_pass_stopped(),
            "the pass reads as running before the close"
        );
        http.close().await;
        assert!(
            http.service().retention_pass_stopped(),
            "the connector's close stopped the pass its open attached"
        );
        stores.dir.assert_removed();

        let stores = sealed_stores("ferroan-groups-local-open-retention");
        let service = open_local_service(&config_for(&stores, None))
            .await
            .expect("the local service opens");
        assert!(
            service.retention_pass_attached(),
            "the region's open attaches the same pass"
        );
        assert!(!service.retention_pass_stopped());
        service.close().await;
        assert!(
            service.retention_pass_stopped(),
            "the region's close stopped the pass its open attached"
        );
        stores.dir.assert_removed();
    }
}
