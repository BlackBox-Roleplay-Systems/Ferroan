// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The production [`LoginStores`]: Ferroan's own services behind the login
//! seam, the mount's [`super::native::LLLoginService`] reading the account,
//! the token, the grid-user record, the regions, the presence sessions, the
//! avatar, the inventory and — when the grid configures one — the friends.
//!
//! The pin's sources, at
//! OpenSim-NGC/OpenSim-Tranquillity @
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`:
//!
//! - `Source/OpenSim.Services.LLLoginService/LLLoginService.cs` (442, 487,
//!   498, 509, 519, 539, 553, 635, 654, 660, 670, 734, 765, 820, 825, 883,
//!   902, 908, 1148, 1245): the reads the seam carries, each mapped to the
//!   Ferroan service the pin's connector would have reached over the wire.
//! - `Source/OpenSim.Services.LLLoginService/LLLoginResponse.cs` (417): the
//!   seed capability's `destination.ServerURI`, the getter
//!   [`RegionRow::resolved_server_uri`] mirrors.
//! - `Source/OpenSim.Services.Interfaces/IGridService.cs` (150–177,
//!   473–476) with `Source/OpenSim.Framework/Util.cs` (1835–1883): the
//!   `ServerURI` getter and `ExternalEndPoint`'s resolution, whose literal arm
//!   the row conversion below carries and whose host-name arm
//!   [`super::endpoint`] resolves when the login reads a row's endpoint.
//! - `Source/OpenSim.Services.LLLoginService/GridUserService.cs` (233–255):
//!   `LoggedIn`'s read-create-store-cache-answer, which Ferroan's
//!   grid-user service already is.
//!
//! Every answer the seam types as an option keeps the pin's meaning: `None`
//! is the pin's null — a null friends service (658), a null skeleton (539),
//! a null appearance (635) — and the services that answer lists answer
//! `Some`, the pin's own services building theirs and never answering null.
//! The pin's null-service guards at 551, 577 and 633 have no counterpart
//! here, the convention `docs/found/Q36c.md` records: the mount refuses the
//! startup when any of the seven required sections is missing, so a served
//! grid always holds them, and the friends service — the one guard the tail
//! really has — rides as an option the way the grid configures it.

use std::net::{IpAddr, SocketAddr};

use uuid::Uuid;

use crate::account::{Account, AccountHttp};
use crate::auth::AuthHttp;
use crate::avatar::{AvatarAppearance, AvatarHttp};
use crate::friends::{FriendInfo, FriendsHttp};
use crate::grid::{GridHttp, GridRegion};
use crate::griduser::{GridUserHttp, Vec3, parse_vector};
use crate::inventory::{FolderBase, FolderView, InventoryHttp, ItemBase, ItemView};
use crate::presence::{PresenceHttp, PresenceInfo};
use crate::storelog::{NO_PRINCIPAL, log_store_error};

use super::endpoint::EndpointResolver;
use super::god_kill::Session;
use super::native::{AccountRow, AuthToken, Failure, GridUserInfoRow, LoginStores, RegionRow};
use super::service::LoginFuture;

/// Bytes one of the login's three reply-carrying lists may hold — the
/// inventory skeleton (539), the friends fetch (660) and the gestures read
/// (670), each bounded on its own and the three not summed, the way the four
/// access-control texts are under [`super::startup::ACCESS_CONTROL_BYTE_CAP`].
/// The measurement is over the rows as Ferroan's types hold them;
/// `docs/limits/login.list-bytes.md` and `D-Q36g1` name it.
pub const LIST_BYTE_CAP: usize = 1024 * 1024;

/// The eight services behind the seam, the mount having refused the startup
/// when any of the first seven is missing.
pub struct ServiceStores {
    account: AccountHttp,
    auth: AuthHttp,
    grid_user: GridUserHttp,
    grid: GridHttp,
    presence: PresenceHttp,
    avatar: AvatarHttp,
    inventory: InventoryHttp,
    /// The friends service the `[LoginService]` section configures, `None`
    /// when it configures none — the pin's null `m_FriendsService`, whose
    /// guard at 658 the seam's `None` answer carries.
    friends: Option<FriendsHttp>,
    /// `Util.getEndPoint`'s resolver and its `dnscache` (Util.cs 1743,
    /// 1835–1883), which [`LoginStores::region_endpoint`] answers from. One
    /// per process, as the pin's static cache is one per process.
    endpoints: EndpointResolver,
}

impl ServiceStores {
    /// The mount's one construction: the seven services the login mount
    /// requires, the friends service the grid may or may not configure, and
    /// the endpoint resolver the mount configures nothing for — the pin's
    /// `dnscache` is a static with no key, so neither is this.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        account: AccountHttp,
        auth: AuthHttp,
        grid_user: GridUserHttp,
        grid: GridHttp,
        presence: PresenceHttp,
        avatar: AvatarHttp,
        inventory: InventoryHttp,
        friends: Option<FriendsHttp>,
    ) -> Self {
        Self {
            account,
            auth,
            grid_user,
            grid,
            presence,
            avatar,
            inventory,
            friends,
            endpoints: EndpointResolver::new(),
        }
    }
}

/// `UserAccount` as the row store reads it: the pin's loader always builds
/// the `ServiceURLs` dictionary (231, 248), so the row's option is always
/// `Some` here.
fn account_row(account: Account) -> AccountRow {
    AccountRow {
        principal_id: account.principal_id,
        scope_id: account.scope_id,
        user_level: account.user_level,
        first_name: account.first_name,
        last_name: account.last_name,
        service_urls: Some(account.service_urls),
    }
}

/// `GridRegion` as the login seam reads it: the raw URI the god-kill posts
/// to, the sizes and location the clamp reads, the resolved endpoint, the two
/// inputs the `ServerURI` getter's fallback reads, and the internal endpoint
/// port the `ExternalEndPoint` getter resolves the host name over.
fn region_row(region: &GridRegion) -> RegionRow {
    RegionRow {
        server_uri: region.server_uri.clone().unwrap_or_default(),
        region_id: region.region_id,
        region_name: region.region_name.clone().unwrap_or_default(),
        region_size_x: region.region_size_x,
        region_size_y: region.region_size_y,
        region_loc_x: region.region_loc_x,
        region_loc_y: region.region_loc_y,
        external_endpoint: endpoint_of(region),
        external_host_name: region.external_host_name.clone(),
        internal_end_point_port: region.internal_end_point_port,
        http_port: region.http_port,
    }
}

/// The pin's `ExternalEndPoint` (IGridService.cs 473–476) over
/// `Util.getEndPoint` (Util.cs 1835–1883): a blank host name answers null,
/// a literal address resolves beside the row's internal endpoint port — the
/// any-addresses answering null and a port the `IPEndPoint` constructor
/// refuses answering null the way the pin's catch does. This is the getter's
/// literal arm and the only part of it a row conversion can answer without
/// asking the runtime: a host name that is not a literal answers null here and
/// [`super::endpoint`] resolves it when the login reads the row's endpoint, so
/// a null from this function is the row that read is for.
///
/// The literal's own parse is Rust's `IpAddr` parse, stricter than the
/// runtime's `IPAddress.TryParse` (Util.cs 1844) at the exotic spellings it
/// accepts beyond the dotted quad — the leading-zero octet read octal, the
/// shorthand and hex forms, the bracketed and scope-id IPv6 — and keeping
/// that stricter parse rather than reproducing the runtime's quirks is D206,
/// the decision the sibling `client_ip_from_xff` parse records; the measured
/// accept-set difference at this site is `docs/found/Q36g1.md`'s bullet, and
/// the endpoint test carries the five classes' representatives.
///
/// A row with no internal endpoint port carries the pin's null internal
/// endpoint, whose `.Port` read the getter evaluates before `getEndPoint`
/// can answer — a throw into the pin's catch. Ferroan answers null and the
/// login proceeds with the region fields at their defaults;
/// `docs/found/Q36g1.md` records the corner, which no recording reaches.
///
/// The map image connector reads the same endpoint the same way
/// (`MapAddServerConnector.cs`'s `ExternalEndPoint.Address`), with one
/// difference in what a null means there: the pin's NRE lands in the
/// connector's catch and answers "Unexpected server error", so mapimage's
/// grid check maps every `None` to that verdict rather than proceeding the
/// way login does.
pub(crate) fn endpoint_of(region: &GridRegion) -> Option<SocketAddr> {
    let host = region.external_host_name.as_deref()?;
    if host.trim().is_empty() {
        return None;
    }
    let address: IpAddr = host.parse().ok()?;
    if address.is_unspecified() {
        return None;
    }
    let port = region.internal_end_point_port?;
    u16::try_from(port)
        .ok()
        .map(|port| SocketAddr::new(address, port))
}

/// `InventoryFolderBase` as the connector's `BuildFolder` builds it: the
/// view's six fields moved as they are.
fn folder_base(folder: FolderView) -> FolderBase {
    FolderBase {
        parent_id: folder.parent_id,
        kind: folder.kind,
        version: folder.version,
        name: folder.name,
        owner: folder.owner,
        id: folder.id,
    }
}

/// `InventoryItemBase` as the connector's `BuildItem` builds it: the view's
/// twenty-two fields moved as they are. The reply's gesture section reads
/// `ID` and `AssetID` and nothing else, but the row travels whole the way
/// the pin's list does. Public for Q929's two recorded-toggle legs, which drive
/// the real row mapping into the login list instead of restating it:
/// `crates/ferroan-services/src/inventory/tests.rs` over rows it seeds itself,
/// and `crates/ferroan-region/src/gesture_save.rs` over the rows the recorded
/// packets wrote into a real store.
pub fn item_base(item: ItemView) -> ItemBase {
    ItemBase {
        asset_id: item.asset_id,
        asset_type: item.asset_type,
        name: item.name,
        owner: item.owner,
        id: item.id,
        inv_type: item.inv_type,
        folder: item.folder,
        creator_id: item.creator_id,
        creator_data: item.creator_data,
        description: item.description,
        next_permissions: item.next_permissions,
        current_permissions: item.current_permissions,
        base_permissions: item.base_permissions,
        everyone_permissions: item.everyone_permissions,
        group_permissions: item.group_permissions,
        group_id: item.group_id,
        group_owned: item.group_owned,
        sale_price: item.sale_price,
        sale_type: item.sale_type,
        flags: item.flags,
        creation_date: item.creation_date,
        experience_id: item.experience_id,
    }
}

/// One folder row's bytes as Ferroan's types hold them: the three uuids at
/// 16 each, the `kind` and `version` integers at 2 each and the name's UTF-8
/// length.
fn folder_row_bytes(folder: &FolderBase) -> usize {
    16 * 3 + 2 + 2 + folder.name.len()
}

/// One friends row's bytes as Ferroan's types hold them: the principal uuid
/// at 16, the name's UTF-8 length and the two flag ints at 4.
fn friend_row_bytes(friend: &FriendInfo) -> usize {
    16 + friend.friend.len() + 4 + 4
}

/// One gesture row's bytes as Ferroan's types hold them: the six uuids at
/// 16 each, the ten integer fields at 4, the `group_owned` and `sale_type`
/// bytes at 1 each and the four strings at their lengths.
fn item_row_bytes(item: &ItemBase) -> usize {
    16 * 6
        + 4 * 10
        + 1
        + 1
        + item.name.len()
        + item.creator_id.len()
        + item.creator_data.len()
        + item.description.len()
}

/// The bound one list may carry, reported under `login.list-bytes` on its
/// own route when the list crosses it. The refusal answers through the
/// pin's catch at 691–696: both reads sit inside the pin's `try`, and a
/// store exception there takes the warning, the logout and the
/// `InternalError` path.
fn list_bytes(route: &'static str, bytes: usize) -> Result<(), Failure> {
    if bytes > LIST_BYTE_CAP {
        ferroan_diag::refuse(
            ferroan_diag::LOGIN_LIST_BYTES,
            ferroan_diag::Kind::Hard,
            LIST_BYTE_CAP as u64,
            bytes as u64,
            route,
        );
        return Err(Failure);
    }
    Ok(())
}

impl LoginStores for ServiceStores {
    /// `IUserAccountService.GetUserAccount(scopeID, firstName, lastName)`
    /// (442).
    fn user_account(
        &self,
        scope: Uuid,
        first: &str,
        last: &str,
    ) -> LoginFuture<'_, Result<Option<AccountRow>, Failure>> {
        let first = first.to_owned();
        let last = last.to_owned();
        Box::pin(async move {
            let account = self
                .account
                .service()
                .get_by_name(scope, &first, &last)
                .await
                .inspect_err(|error| log_store_error(error, "login", "user_account", NO_PRINCIPAL))
                .map_err(|_| Failure)?;
            Ok(account.map(account_row))
        })
    }

    /// `IAuthenticationService.Authenticate(principalID, passwd, 30, out
    /// realID)` (487). Ferroan's authentication runs no impersonation, so
    /// the pin's fourth argument carries `UUID.Zero` on every login this
    /// process can answer — `PasswordAuthenticationService.cs` 70 sets it
    /// and only the impersonation arm at 139 moves it, and the empty token
    /// the pin answers on failure rides through as the token, which the
    /// admission's own test at 489–495 refuses.
    fn authenticate(
        &self,
        principal: Uuid,
        passwd: &str,
        lifetime: i32,
    ) -> LoginFuture<'_, Result<AuthToken, Failure>> {
        let passwd = passwd.to_owned();
        Box::pin(async move {
            let token = self
                .auth
                .service()
                .authenticate(principal, &passwd, lifetime)
                .await
                // `principal` and not `passwd`: the line carries who asked,
                // never the secret they asked with.
                .inspect_err(|error| log_store_error(error, "login", "authenticate", principal))
                .map_err(|_| Failure)?;
            Ok(AuthToken {
                token,
                real_id: Uuid::nil(),
            })
        })
    }

    /// `IGridUserService.GetGridUserInfo(PrincipalIDstr)` (498). The record's
    /// two region ids are the wire's own text, which its `to_info`
    /// normalises to UUID text — the parse below never misses, and the nil
    /// answer beside it is the wire's zero.
    fn grid_user_info(
        &self,
        principal: &str,
    ) -> LoginFuture<'_, Result<Option<GridUserInfoRow>, Failure>> {
        let principal = principal.to_owned();
        Box::pin(async move {
            let info = self
                .grid_user
                .service()
                .get_info(&principal)
                .await
                .inspect_err(|error| log_store_error(error, "login", "grid_user_info", &principal))
                .map_err(|_| Failure)?;
            Ok(info.map(|info| GridUserInfoRow {
                online: info.online,
                last_region: Uuid::parse_str(&info.last_region).unwrap_or(Uuid::nil()),
                last_position: info.last_position,
                last_look: info.last_look,
                home_region: Uuid::parse_str(&info.home_region).unwrap_or(Uuid::nil()),
                home_position: info.home_position,
                home_look: info.home_look,
            }))
        })
    }

    /// `IGridUserService.LoggedOut(...)` (509, 519 and inside the sender at
    /// 1272–1273). Ferroan's grid-user service keys the record on the
    /// principal alone, so the pin's scope argument rides past it; the two
    /// vectors are the record's own text, which the wire's `to_info`
    /// normalises to a parseable form.
    fn logged_out(
        &self,
        principal: &str,
        _scope: Uuid,
        region: Uuid,
        position: &str,
        look: &str,
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        let principal = principal.to_owned();
        let position = position.to_owned();
        let look = look.to_owned();
        Box::pin(async move {
            self.grid_user
                .service()
                .logged_out(
                    &principal,
                    &region.to_string(),
                    parse_vector(&position).unwrap_or(Vec3::ZERO),
                    parse_vector(&look).unwrap_or(Vec3::ZERO),
                )
                .await
                .inspect_err(|error| log_store_error(error, "login", "logged_out", &principal))
                .map_err(|_| Failure)
        })
    }

    /// `IGridService.GetRegionByUUID(scopeID, regionID)` (1245).
    fn region_by_uuid(
        &self,
        scope: Uuid,
        region: Uuid,
    ) -> LoginFuture<'_, Result<Option<RegionRow>, Failure>> {
        Box::pin(async move {
            let region = self
                .grid
                .service()
                .get_region_by_uuid(scope, region)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "region_by_uuid", NO_PRINCIPAL)
                })
                .map_err(|_| Failure)?;
            Ok(region.as_ref().map(region_row))
        })
    }

    /// `IGridRegion.ExternalEndPoint` (IGridService.cs 473–476) over the row's
    /// host name and internal endpoint port: [`super::endpoint`]'s resolver,
    /// which is the pin's `Util.getEndPoint` with its 300-second cache and its
    /// two-second wait. A row that already carries an address never reaches
    /// here — [`region_row`] is the getter's literal arm — and a row whose host
    /// name is null answers the pin's null, which an empty name does too
    /// (Util.cs 1837–1838).
    fn region_endpoint(&self, row: &RegionRow) -> LoginFuture<'_, Option<SocketAddr>> {
        let host = row.external_host_name.clone().unwrap_or_default();
        let port = row.internal_end_point_port;
        Box::pin(async move { self.endpoints.endpoint(&host, port).await })
    }

    /// `IPresenceService.GetAgents(new[] { userID })` (1238). Ferroan's
    /// service answers the list it found and never null, so the seam's
    /// option is always `Some` here.
    fn presence_agents(
        &self,
        users: &[String],
    ) -> LoginFuture<'_, Result<Option<Vec<Session>>, Failure>> {
        let users = users.to_vec();
        Box::pin(async move {
            let sessions = self
                .presence
                .service()
                .get_agents(&users)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "presence_agents", NO_PRINCIPAL)
                })
                .map_err(|_| Failure)?;
            Ok(Some(
                sessions
                    .into_iter()
                    .map(|session: PresenceInfo| Session {
                        user_id: session.user_id,
                    })
                    .collect(),
            ))
        })
    }

    /// `IPresenceService.LogoutAgent(session)` (694), the exception path's
    /// cleanup.
    fn presence_logout(&self, session: Uuid) -> LoginFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            self.presence
                .service()
                .logout_agent(session)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "presence_logout", NO_PRINCIPAL)
                })
                .map_err(|_| Failure)
        })
    }

    /// The inventory service's state (524–533). The mount refuses the
    /// startup when the `[LoginService]` inventory section is missing, so a
    /// served grid always holds the service and the answer is constant.
    fn inventory_configured(&self) -> bool {
        true
    }

    /// `IInventoryService.GetInventorySkeleton(PrincipalIDstr)` (539). The
    /// `None` is the pin's null skeleton — a principal whose inventory the
    /// store holds no folders for — which Ferroan's service answers the same
    /// way. The list the service does answer is bounded under
    /// `login.list-bytes`, the reply carrying it whole.
    fn inventory_skeleton(
        &self,
        principal: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<FolderBase>>, Failure>> {
        Box::pin(async move {
            let folders = self
                .inventory
                .service()
                .get_inventory_skeleton(principal)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "inventory_skeleton", principal)
                })
                .map_err(|_| Failure)?;
            let Some(folders) = folders else {
                return Ok(None);
            };
            let rows: Vec<FolderBase> = folders.into_iter().map(folder_base).collect();
            let bytes = rows.iter().map(folder_row_bytes).sum();
            list_bytes("login skeleton", bytes)?;
            Ok(Some(rows))
        })
    }

    /// `IPresenceService.LoginAgent(PrincipalIDstr, session, secureSession)`
    /// (553).
    fn presence_login_agent(
        &self,
        principal: &str,
        session: Uuid,
        secure_session: Uuid,
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        let principal = principal.to_owned();
        Box::pin(async move {
            self.presence
                .service()
                .login_agent(&principal, session, secure_session)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "presence_login_agent", &principal)
                })
                .map_err(|_| Failure)
        })
    }

    /// `IGridService.GetRegionByName(scopeID, regionName)` (820): the `uri:`
    /// form's region-name lookup, which Ferroan's grid service parses and
    /// answers as the pin's does.
    fn region_by_name(
        &self,
        scope: Uuid,
        name: &str,
    ) -> LoginFuture<'_, Result<Option<RegionRow>, Failure>> {
        let name = name.to_owned();
        Box::pin(async move {
            let region = self
                .grid
                .service()
                .get_region_by_name(scope, &name)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "region_by_name", NO_PRINCIPAL)
                })
                .map_err(|_| Failure)?;
            Ok(region.as_ref().map(region_row))
        })
    }

    /// `IGridService.GetDefaultRegions(scopeID)` (734, 765, 825, 883).
    /// Ferroan's service builds the list and never answers null, so the
    /// seam's option is always `Some` here.
    ///
    /// The list carries no bound of the adapter's own, and owes none:
    /// `RegionStore`'s provided `get_default_regions` delegates to
    /// `get_flagged`, which every provider answers up to `regions.results`
    /// and reports a cut under, with each row separately bounded at 16 KiB by
    /// `regions.row-bytes`. A cut is not an error here, so the read cannot
    /// reach the `map_err` below as one: the seam answers the rows up to the
    /// ceiling. What the ceiling answers and why it is soft is in
    /// `D-Q823-region-list-reads-stop-at-the-ceiling`; the fallback and online
    /// reads below ride the same bound, and
    /// `D-Q36g1-the-login-list-reads-share-one-bound` still records why these
    /// three reads carry no limit id of their own.
    fn default_regions(
        &self,
        scope: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        Box::pin(async move {
            let regions = self
                .grid
                .service()
                .get_default_regions(scope)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "default_regions", NO_PRINCIPAL)
                })
                .map_err(|_| Failure)?;
            Ok(Some(regions.iter().map(region_row).collect()))
        })
    }

    /// `IGridService.GetFallbackRegions(scopeID, x, y)` (902). The list
    /// carries the store's `regions.results` bound as `default_regions`
    /// above records, under the pin's distance sort.
    fn fallback_regions(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
    ) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        Box::pin(async move {
            let regions = self
                .grid
                .service()
                .get_fallback_regions(scope, x, y)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "fallback_regions", NO_PRINCIPAL)
                })
                .map_err(|_| Failure)?;
            Ok(Some(regions.iter().map(region_row).collect()))
        })
    }

    /// `IGridService.GetOnlineRegions(scopeID, x, y, maxCount)` (908).
    /// The store's `regions.results` bound covers this list too, behind
    /// the pin's own `maxCount` cut, as `default_regions` records.
    fn online_regions(
        &self,
        scope: Uuid,
        x: i32,
        y: i32,
        max_count: i32,
    ) -> LoginFuture<'_, Result<Option<Vec<RegionRow>>, Failure>> {
        Box::pin(async move {
            let regions = self
                .grid
                .service()
                .get_online_regions(scope, x, y, max_count)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "online_regions", NO_PRINCIPAL)
                })
                .map_err(|_| Failure)?;
            Ok(Some(regions.iter().map(region_row).collect()))
        })
    }

    /// `IAvatarService.GetAppearance(account.PrincipalID)` (635). The `None`
    /// is the pin's null answer — the failed fetch `ToAvatarAppearance`
    /// answers on — which Ferroan's service answers the same way.
    fn avatar_appearance(
        &self,
        principal: Uuid,
    ) -> LoginFuture<'_, Result<Option<AvatarAppearance>, Failure>> {
        Box::pin(async move {
            self.avatar
                .service()
                .get_appearance(principal)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "avatar_appearance", principal)
                })
                .map_err(|_| Failure)
        })
    }

    /// `IUserAccountService.StoreUserAccount(account)` (1148), the write-back
    /// `SetServiceURLs` makes. The pin stores the account object it holds;
    /// the seam names the account and carries the merged URLs, so the
    /// adapter reads the account back, replaces its `ServiceURLs` and
    /// stores — a read-back that answers no account is the store failure
    /// the pin's exception path answers.
    fn store_user_account(
        &self,
        account: &AccountRow,
        service_urls: &[(String, String)],
    ) -> LoginFuture<'_, Result<bool, Failure>> {
        let scope = account.scope_id;
        let principal = account.principal_id;
        let service_urls: Vec<(String, String)> = service_urls.to_vec();
        Box::pin(async move {
            let Some(mut stored) = self
                .account
                .service()
                .get_by_principal(scope, principal)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "store_user_account", principal)
                })
                .map_err(|_| Failure)?
            else {
                return Err(Failure);
            };
            stored.service_urls = service_urls;
            self.account
                .service()
                .store_user(&stored)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "store_user_account", principal)
                })
                .map_err(|_| Failure)
        })
    }

    /// `IGridUserService.LoggedIn(PrincipalIDstr)` (654,
    /// GridUserService.cs 233–255): Ferroan's service is the pin's
    /// read-create-store-cache-answer already, and the row conversion is the
    /// one [`ServiceStores::grid_user_info`] runs.
    fn grid_user_logged_in(
        &self,
        principal: &str,
    ) -> LoginFuture<'_, Result<GridUserInfoRow, Failure>> {
        let principal = principal.to_owned();
        Box::pin(async move {
            let info = self
                .grid_user
                .service()
                .logged_in(&principal)
                .await
                .inspect_err(|error| {
                    log_store_error(error, "login", "grid_user_logged_in", &principal)
                })
                .map_err(|_| Failure)?;
            Ok(GridUserInfoRow {
                online: info.online,
                last_region: Uuid::parse_str(&info.last_region).unwrap_or(Uuid::nil()),
                last_position: info.last_position,
                last_look: info.last_look,
                home_region: Uuid::parse_str(&info.home_region).unwrap_or(Uuid::nil()),
                home_position: info.home_position,
                home_look: info.home_look,
            })
        })
    }

    /// `IFriendsService.GetFriends(account.PrincipalID)` (660). The grid
    /// configures no friends service: the seam's `None`, which the pin's
    /// guard at 658 answers with the empty array. The list the service does
    /// answer is bounded under `login.list-bytes`, `D-Q36g1` recording the
    /// departure.
    fn friends(
        &self,
        principal: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<FriendInfo>>, Failure>> {
        let Some(friends) = self.friends.clone() else {
            return Box::pin(std::future::ready(Ok(None)));
        };
        Box::pin(async move {
            let list = friends
                .service()
                .get_friends(principal)
                .await
                .inspect_err(|error| log_store_error(error, "login", "friends", principal))
                .map_err(|_| Failure)?;
            let bytes = list.iter().map(friend_row_bytes).sum();
            // Dominated by the store's own cumulative bound on every
            // reachable state: its per-row text counts the 36-byte principal
            // and the flag columns beside the friend name, where the row
            // measured here counts the 16-byte uuid, the name and eight flag
            // bytes, at the same 1 MiB. The refusal that arrives on this
            // route is therefore the store's, as `D-Q36g1` records and the
            // method battery's friends test names; the measurement stands
            // behind the store's bound as that decision's defense, and the
            // adapter's own unit test measures the route at the cap.
            list_bytes("login friends", bytes)?;
            Ok(Some(list))
        })
    }

    /// `IInventoryService.GetActiveGestures(account.PrincipalID)` (670). The
    /// pin has no null-service guard here, and the mount's startup rule
    /// guarantees the service; the list the service answers is bounded under
    /// `login.list-bytes`.
    fn active_gestures(
        &self,
        principal: Uuid,
    ) -> LoginFuture<'_, Result<Option<Vec<ItemBase>>, Failure>> {
        Box::pin(async move {
            let list = self
                .inventory
                .service()
                .get_active_gestures(principal)
                .await
                .inspect_err(|error| log_store_error(error, "login", "active_gestures", principal))
                .map_err(|_| Failure)?;
            let rows: Vec<ItemBase> = list.into_iter().map(item_base).collect();
            let bytes = rows.iter().map(item_row_bytes).sum();
            list_bytes("login gestures", bytes)?;
            Ok(Some(rows))
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    /// How many times a limit id has refused in this process, read from
    /// `ferroan_diag::metrics()` — the same shape as the launch tests' helper
    /// (`launch.rs`).
    fn limit_hits(id: &str) -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find(|line| {
                line.contains(&format!("limit=\"{id}\"")) && line.contains("action=\"refuse\"")
            })
            .and_then(|line| line.rsplit_once(' '))
            .and_then(|(_, count)| count.parse().ok())
            .unwrap_or(0)
    }

    /// The list-bound unit test and the three route batteries below share
    /// this mutex: libtest runs their bodies in parallel against one
    /// process-global diagnostics state, and these are the binary's only
    /// movers of the `login.list-bytes` counter — its single `refuse` site is
    /// `list_bytes` — so each holds the guard for its whole body. A refusal
    /// landing between another test's snapshot and its re-read would satisfy
    /// a delta that read never earned.
    static LIST_BOUND_SERIAL: std::sync::LazyLock<tokio::sync::Mutex<()>> =
        std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

    fn grid_region(host: Option<&str>, port: Option<i32>) -> GridRegion {
        GridRegion {
            region_id: Uuid::parse_str("00000000-0000-4000-8000-0000000000c2").unwrap(),
            scope_id: Uuid::nil(),
            region_loc_x: 1024,
            region_loc_y: 2048,
            region_size_x: 256,
            region_size_y: 512,
            region_name: Some("Default Region".to_string()),
            region_flags: None,
            external_host_name: host.map(|host| host.to_string()),
            internal_end_point_port: port,
            http_port: 0,
            server_uri: Some("http://192.0.2.20:9000/".to_string()),
            terrain_image: Uuid::nil(),
            parcel_image: Uuid::nil(),
            access: 0,
            maturity: 0,
            region_secret: None,
            estate_owner: Uuid::nil(),
            token: String::new(),
            viewer_local_address: None,
        }
    }

    fn uuid_of(tail: u128) -> Uuid {
        Uuid::from_u128(tail)
    }

    /// The pin's `Util.getEndPoint` over the registered host: the literal
    /// resolves beside the row's port, and every null the pin's own
    /// `getEndPoint` answers — the absent host, the blank host, the two
    /// any-addresses, the refused ports and the host name that is not a
    /// literal, whose DNS arm is `docs/found/Q36e.md`'s divergence — answers
    /// null here.
    ///
    /// The absent port is **not** one of those nulls, and the two answers
    /// differ: the getter evaluates `m_internalEndPoint.Port` before
    /// `getEndPoint` runs, a row whose map carries no `serverPort` leaves
    /// that field null, and the pin throws into the catch at 691–696 while
    /// Ferroan answers null and the login proceeds. `endpoint_of`'s own doc
    /// names the corner and `docs/found/Q36g1.md` records it.
    ///
    /// The accept-set difference at the literal's parse is asserted below by
    /// the five classes' representatives: each resolves an endpoint at the
    /// pin and answers `None` here, D206 keeping Rust's stricter parse, and
    /// the found doc's bullet carries the ninety-eight-text measurement.
    #[test]
    fn the_endpoint_resolves_the_literal_and_answers_the_pins_nulls() {
        let resolved = |host: &str, port: Option<i32>| endpoint_of(&grid_region(Some(host), port));
        assert_eq!(
            resolved("192.0.2.20", Some(9001)),
            Some("192.0.2.20:9001".parse().unwrap())
        );
        assert_eq!(resolved("::1", Some(80)), Some("[::1]:80".parse().unwrap()));
        assert_eq!(endpoint_of(&grid_region(None, Some(9001))), None);
        assert_eq!(resolved("   ", Some(9001)), None);
        assert_eq!(resolved("0.0.0.0", Some(9001)), None);
        assert_eq!(resolved("::", Some(9001)), None);
        assert_eq!(resolved("192.0.2.20", None), None);
        assert_eq!(resolved("192.0.2.20", Some(70000)), None);
        assert_eq!(resolved("192.0.2.20", Some(-1)), None);
        // The host name that is not a literal: this row conversion answers the
        // getter's literal arm alone, and the login's own resolver in
        // `endpoint.rs` resolves the name when it reads the row's endpoint.
        assert_eq!(resolved("region.example.com", Some(9001)), None);
        // The runtime's literal parse accepts five spellings beyond the
        // dotted quad that Rust's refuses, and the pin resolves each: the
        // leading-zero octet read octal (`010.1.1.1` answering `8.1.1.1`,
        // not `10.1.1.1`), the shorthand form (`10` answering `0.0.0.10`),
        // the hex octet, and the bracketed and scope-id IPv6. Measured on
        // .NET 10.0.15 against rustc 1.100.0; D206 keeps the stricter parse
        // and the found doc's bullet carries the full measurement, so a
        // later widening of this parse reddens the five.
        assert_eq!(resolved("010.1.1.1", Some(9001)), None);
        assert_eq!(resolved("10", Some(9001)), None);
        assert_eq!(resolved("0x7f.0.0.1", Some(9001)), None);
        assert_eq!(resolved("[::1]", Some(9001)), None);
        assert_eq!(resolved("fe80::1%eth0", Some(9001)), None);
    }

    /// The row conversion: the raw URI and the name the null cell leaves
    /// empty, the identity and the sizes and location the clamp reads, the
    /// four the endpoint and the `ServerURI` getter read — including the
    /// internal endpoint port the `ExternalEndPoint` getter resolves a host
    /// name over, which no recording reaches because no recorded row
    /// registers a name — and the getter's non-zero port arm no recording
    /// reaches.
    #[test]
    fn the_region_row_carries_the_raw_uri_and_the_getters_inputs() {
        let region = grid_region(Some("192.0.2.20"), Some(9001));
        let row = region_row(&region);
        assert_eq!(row.server_uri, "http://192.0.2.20:9000/");
        assert_eq!(
            row.region_id,
            Uuid::parse_str("00000000-0000-4000-8000-0000000000c2").unwrap()
        );
        assert_eq!(row.region_name, "Default Region");
        assert_eq!((row.region_size_x, row.region_size_y), (256, 512));
        assert_eq!((row.region_loc_x, row.region_loc_y), (1024, 2048));
        assert_eq!(
            row.external_endpoint,
            Some("192.0.2.20:9001".parse().unwrap())
        );
        assert_eq!(row.external_host_name.as_deref(), Some("192.0.2.20"));
        assert_eq!(row.internal_end_point_port, Some(9001));
        assert_eq!(row.http_port, 0);
        assert_eq!(row.resolved_server_uri(), "http://192.0.2.20:9000/");

        // The null cells: the raw URI empty and the name empty, the pin's
        // constructor defaults, and the bare row's getter answer.
        let mut bare = grid_region(None, None);
        bare.server_uri = None;
        bare.region_name = None;
        let row = region_row(&bare);
        assert_eq!(row.server_uri, "");
        assert_eq!(row.region_name, "");
        assert_eq!(row.internal_end_point_port, None);
        assert_eq!(row.resolved_server_uri(), "http:///");

        // The getter's non-zero port arm (IGridService.cs 158–159): a row
        // with no raw URI and a non-zero `HttpPort` resolves to the
        // generated `http://<host>:<port>/`. No recording reaches this arm:
        // the flow oracle's renderer emits the `http_port` key only when it
        // is non-zero (FlowOracle.cs 3852–3853) and no case configures one,
        // and the login oracle's two `HttpPort = 9000` rows carry the stored
        // URI the getter returns first (Program.cs 633 and 1209) — so the
        // arm is pinned from the getter's own source, the treatment the
        // absent-port corner's record uses for a corner no recording reaches.
        let mut with_port = grid_region(Some("region.example.com"), Some(9001));
        with_port.server_uri = None;
        with_port.http_port = 9000;
        let row = region_row(&with_port);
        assert_eq!(row.resolved_server_uri(), "http://region.example.com:9000/");
    }

    /// The account row: the five fields the admission reads and the URLs the
    /// pin's loader always builds, so the option is always `Some` here.
    #[test]
    fn the_account_row_carries_the_urls_the_pins_loader_builds() {
        let account = Account {
            first_name: "Fixture".to_string(),
            last_name: "Resident".to_string(),
            email: "fixture@example.com".to_string(),
            principal_id: uuid_of(0xaa),
            scope_id: uuid_of(0xbb),
            user_level: 0,
            user_flags: 4224,
            user_title: None,
            user_country: None,
            local_to_grid: true,
            service_urls: vec![("SRV_Foo".to_string(), "http://x/".to_string())],
            created: 0,
            display_name: None,
            name_changed: 0,
        };
        let row = account_row(account);
        assert_eq!(row.principal_id, uuid_of(0xaa));
        assert_eq!(row.scope_id, uuid_of(0xbb));
        assert_eq!(row.first_name, "Fixture");
        assert_eq!(row.last_name, "Resident");
        assert_eq!(
            row.service_urls,
            Some(vec![("SRV_Foo".to_string(), "http://x/".to_string())])
        );
        assert_eq!(row.name(), "Fixture Resident");
    }

    /// The folder row: the view's six fields moved as they are, the way the
    /// connector's `BuildFolder` builds the pin's object.
    #[test]
    fn the_folder_row_moves_the_views_six_fields() {
        let folder = FolderBase {
            parent_id: uuid_of(1),
            kind: 0,
            version: 2,
            name: "My Inventory".to_string(),
            owner: uuid_of(3),
            id: uuid_of(4),
        };
        let view = FolderView {
            parent_id: uuid_of(1),
            kind: 0,
            version: 2,
            name: "My Inventory".to_string(),
            owner: uuid_of(3),
            id: uuid_of(4),
        };
        assert_eq!(folder_base(view), folder);
    }

    /// The item row: the view's twenty-two fields moved as they are, each
    /// with a value no other field carries, so a swapped assignment reddens.
    #[test]
    fn the_item_row_moves_the_views_twenty_two_fields() {
        let view = ItemView {
            asset_id: uuid_of(0x21),
            asset_type: 21,
            name: "Gesture".to_string(),
            owner: uuid_of(0xaa),
            id: uuid_of(0x20),
            inv_type: 7,
            folder: uuid_of(0x10),
            creator_id: "CREATOR_ID".to_string(),
            creator_data: "CREATOR_DATA".to_string(),
            next_permissions: 0x11,
            current_permissions: 0x12,
            base_permissions: 0x13,
            everyone_permissions: 0x14,
            group_permissions: 0x15,
            group_id: uuid_of(0x16),
            group_owned: true,
            sale_price: 0x17,
            sale_type: 0x18,
            flags: 1,
            creation_date: 0x19,
            experience_id: uuid_of(0x1a),
            description: "DESCRIPTION".to_string(),
        };
        let item = item_base(view);
        assert_eq!(item.asset_id, uuid_of(0x21));
        assert_eq!(item.asset_type, 21);
        assert_eq!(item.name, "Gesture");
        assert_eq!(item.owner, uuid_of(0xaa));
        assert_eq!(item.id, uuid_of(0x20));
        assert_eq!(item.inv_type, 7);
        assert_eq!(item.folder, uuid_of(0x10));
        assert_eq!(item.creator_id, "CREATOR_ID");
        assert_eq!(item.creator_data, "CREATOR_DATA");
        assert_eq!(item.description, "DESCRIPTION");
        assert_eq!(item.next_permissions, 0x11);
        assert_eq!(item.current_permissions, 0x12);
        assert_eq!(item.base_permissions, 0x13);
        assert_eq!(item.everyone_permissions, 0x14);
        assert_eq!(item.group_permissions, 0x15);
        assert_eq!(item.group_id, uuid_of(0x16));
        assert!(item.group_owned);
        assert_eq!(item.sale_price, 0x17);
        assert_eq!(item.sale_type, 0x18);
        assert_eq!(item.flags, 1);
        assert_eq!(item.creation_date, 0x19);
        assert_eq!(item.experience_id, uuid_of(0x1a));
    }

    /// The bound's measurement: the friends row's 24 fixed bytes beside the
    /// name's length, the gesture row's 138 fixed bytes beside its four
    /// strings', the folder row's 52 fixed bytes beside the name's, and the
    /// refusal past the cap on the id's own report. Async and guarded because
    /// its three refusals move the counter the route batteries read.
    #[tokio::test]
    async fn the_list_bound_measures_the_rows_as_held_and_refuses_past_it() {
        let _guard = LIST_BOUND_SERIAL.lock().await;
        let friend = FriendInfo {
            principal_id: uuid_of(0xaa),
            friend: "abc".to_string(),
            my_flags: 5,
            their_flags: 3,
        };
        assert_eq!(friend_row_bytes(&friend), 16 + 3 + 4 + 4);

        let item = ItemBase {
            asset_id: uuid_of(0x21),
            asset_type: 21,
            name: "ab".to_string(),
            owner: uuid_of(0xaa),
            id: uuid_of(0x20),
            inv_type: 0,
            folder: uuid_of(0x10),
            creator_id: String::new(),
            creator_data: String::new(),
            description: String::new(),
            next_permissions: 0,
            current_permissions: 0,
            base_permissions: 0,
            everyone_permissions: 0,
            group_permissions: 0,
            group_id: uuid_of(0x16),
            group_owned: false,
            sale_price: 0,
            sale_type: 0,
            flags: 1,
            creation_date: 0,
            experience_id: uuid_of(0x1a),
        };
        // Six uuids at 16, ten integer fields at 4, the two single-byte
        // fields at 1 and the name's two bytes.
        assert_eq!(item_row_bytes(&item), 16 * 6 + 4 * 10 + 1 + 1 + 2);

        let folder = FolderBase {
            parent_id: uuid_of(0x31),
            kind: 1,
            version: 2,
            name: "abc".to_string(),
            owner: uuid_of(0xaa),
            id: uuid_of(0x30),
        };
        // Three uuids at 16, the two short integers at 2 each and the
        // name's three bytes.
        assert_eq!(folder_row_bytes(&folder), 16 * 3 + 2 + 2 + 3);

        assert!(list_bytes("login friends", LIST_BYTE_CAP).is_ok());
        assert!(list_bytes("login friends", LIST_BYTE_CAP + 1).is_err());
        assert!(list_bytes("login gestures", LIST_BYTE_CAP).is_ok());
        assert!(list_bytes("login gestures", usize::MAX).is_err());
        assert!(list_bytes("login skeleton", LIST_BYTE_CAP).is_ok());
        assert!(list_bytes("login skeleton", LIST_BYTE_CAP + 1).is_err());
    }

    /// The method battery: the seam methods driven on a `ServiceStores` over
    /// real stores, the way the mount opens them — fresh SQLite files whose
    /// schema `open_sqlite_file` creates (the committed fixtures carry the
    /// same schema and no rows), Null grid and presence data, and the friends
    /// service over its own store. Every test here reddens on a mutation in
    /// the method it drives: a dropped bound call, a mis-mapped field, a lost
    /// read-back. The five grid reads are the methods it does not drive.
    /// The three list reads cannot be driven in this binary at all: a Null
    /// provider's flag list reads the process-wide `Instance`, which no test
    /// here may install, and `tests/regions_null_bounds.rs` is the separate
    /// binary that does — it witnesses that the `regions.results` ceiling all
    /// three delegate to sits above every region the Null provider holds, so
    /// each answers whole and reports no cut, and
    /// `D-Q36g1-the-login-list-reads-share-one-bound` names the route. `region_by_uuid` and `region_by_name` are the pass-through
    /// `region.as_ref().map(region_row)` whose mapping the row test above
    /// holds field by field, `region_by_name`'s `uri:` parse being the grid
    /// service's own and replayed from the pin's recordings in
    /// `tests/grid_service.rs`. Every other method the seam carries is driven
    /// here over a real store, and the four the self-review named — the three
    /// presence passes, the avatar appearance and the grid-user logout — are
    /// driven by the tests below rather than left on the error shape alone.
    mod methods {
        use super::*;
        use crate::account::{
            AccountPlugins, AccountService, AccountStore, SystemClock as AccountSystemClock,
        };
        use crate::auth::hash::md5_text;
        use crate::auth::{AuthKind, AuthService, AuthStore};
        use crate::avatar::{AvatarService, AvatarStore};
        use crate::friends::{FriendsService, FriendsStore};
        use crate::grid::{GridService, GridSettings, SystemClock as GridSystemClock};
        use crate::griduser::{GridUserService, GridUserStore, SystemClock as GridUserSystemClock};
        use crate::inventory::{InventoryService, InventoryStore};
        use crate::regions::{NullRegionData, RegionStore};
        use ferroan_config::Config;
        use std::sync::Arc;

        /// One store file's pool, opened by name: the committed fixture's
        /// schema copied to the fresh temp path first, the way every store
        /// test in the crate opens, because the opener does not create a
        /// missing file. A second pool to a path is the inventory tests'
        /// second connection, for the rows one store's own write path will
        /// not carry — and the copy runs once, the first pool to create the
        /// file.
        async fn pool_for(
            dir: &ferroan_testkit::TempDir,
            file: &str,
            store: &str,
        ) -> ferroan_db::Pool {
            let path = dir.path().join(file);
            if !path.exists() {
                let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/db/sqlite")
                    .join(file);
                std::fs::copy(&source, &path).expect("copy the fixture");
            }
            ferroan_db::open_sqlite_file(&path, &[store])
                .await
                .expect("open sqlite")
        }

        async fn account_service(dir: &ferroan_testkit::TempDir) -> AccountService {
            let store = AccountStore::new(
                pool_for(dir, "UserAccount.db", "UserAccount").await,
                "UserAccounts",
            )
            .expect("account store");
            // The login adapter reads accounts and never creates one, so it
            // holds no plugins: `CreateUser` is not reachable from here.
            AccountService::open(store, Arc::new(AccountSystemClock), AccountPlugins::none())
                .await
                .expect("account service")
        }

        async fn auth_service(dir: &ferroan_testkit::TempDir) -> AuthService {
            let pool = pool_for(dir, "AuthStore.db", "AuthStore").await;
            AuthService::new(
                AuthStore::new(pool, "auth").expect("auth store"),
                AuthKind::Password,
            )
        }

        async fn avatar_service(dir: &ferroan_testkit::TempDir) -> AvatarService {
            AvatarService::new(
                AvatarStore::open(pool_for(dir, "Avatar.db", "Avatar").await)
                    .expect("avatar store"),
            )
        }

        async fn grid_user_service(
            dir: &ferroan_testkit::TempDir,
        ) -> GridUserService<GridUserStore, GridUserSystemClock> {
            let pool = pool_for(dir, "GridUserStore.db", "GridUserStore").await;
            GridUserService::new(
                GridUserStore::open(pool).expect("grid user store"),
                GridUserSystemClock,
            )
        }

        async fn friends_service(dir: &ferroan_testkit::TempDir) -> FriendsService {
            let pool = pool_for(dir, "FriendsStore.db", "FriendsStore").await;
            FriendsService::new(FriendsStore::new(pool, "Friends").expect("friends store"))
        }

        async fn inventory_service(dir: &ferroan_testkit::TempDir) -> InventoryService {
            let pool = pool_for(dir, "XInventoryStore.db", "XInventoryStore").await;
            InventoryService::new(
                Arc::new(InventoryStore::open(pool).expect("inventory store")),
                false,
            )
        }

        /// The eight handles a served login mounts over fresh stores, and the
        /// seeding handles beside them: second service instances over second
        /// pools to the same files, because the seam's handles are moved into
        /// `ServiceStores`. The folder guard is declared last so it drops
        /// last and the pools close before the folder goes.
        struct MethodHarness {
            stores: ServiceStores,
            account: AccountService,
            auth: AuthService,
            avatar: AvatarService,
            grid_user: GridUserService<GridUserStore, GridUserSystemClock>,
            friends: FriendsService,
            inventory: InventoryService,
            /// A raw connection to the inventory file, for the folder row the
            /// store's write path would cut.
            raw_inventory: sqlx::sqlite::SqlitePool,
            _dir: ferroan_testkit::TempDir,
        }

        impl MethodHarness {
            async fn new() -> Self {
                let dir = ferroan_testkit::TempDir::new("ferroan-login-methods");

                let account_handle = account_service(&dir).await;
                let account = account_service(&dir).await;
                let auth_handle = auth_service(&dir).await;
                let auth = auth_service(&dir).await;
                let grid_user_handle = grid_user_service(&dir).await;
                let grid_user = grid_user_service(&dir).await;
                let friends_handle = friends_service(&dir).await;
                let friends = friends_service(&dir).await;
                let avatar_handle = avatar_service(&dir).await;
                let avatar = avatar_service(&dir).await;
                let inventory_handle = inventory_service(&dir).await;
                let inventory = inventory_service(&dir).await;
                let raw_inventory = pool_for(&dir, "XInventoryStore.db", "XInventoryStore")
                    .await
                    .sqlite()
                    .cloned()
                    .expect("a sqlite pool");

                let grid_service = GridService::<dyn RegionStore, GridSystemClock>::new(
                    Arc::new(NullRegionData::local()),
                    Arc::new(GridSystemClock),
                    GridSettings::default(),
                    Vec::new(),
                );
                let presence_config = Config::parse(
                    "[PresenceService]\n\
                     LocalServiceModule = OpenSim.Services.PresenceService.dll:PresenceService\n\
                     StorageProvider = OpenSim.Data.Null.dll\n",
                )
                .expect("parse the presence config");
                let presence = PresenceHttp::open(&presence_config)
                    .await
                    .expect("open the presence service");

                let stores = ServiceStores::new(
                    AccountHttp::new(account_handle, false, false, false),
                    AuthHttp::new(auth_handle, false, false, false, false),
                    GridUserHttp::new(grid_user_handle, false),
                    GridHttp::new(Arc::new(grid_service), false),
                    presence,
                    AvatarHttp::new(avatar_handle, false),
                    InventoryHttp::new(inventory_handle, false),
                    Some(FriendsHttp::new(friends_handle, false)),
                );

                Self {
                    stores,
                    account,
                    auth,
                    avatar,
                    grid_user,
                    friends,
                    inventory,
                    raw_inventory,
                    _dir: dir,
                }
            }
        }

        /// The friends method answers the rows the service holds with their
        /// fields as held, and a list past any bound answers the seam's
        /// `Failure`: on this route the store's own stricter bound is the
        /// first to fire — its cumulative text measurement counts the
        /// 36-byte principal text the adapter's fixed 24 does not — and the
        /// login bound stands behind it as the second layer `D-Q36g1`
        /// records, the counter delta at the refusal witnessing the login
        /// bound's stillness while the store's refusal arrives.
        #[tokio::test]
        async fn the_friends_method_answers_the_rows_and_refuses_past_any_bound() {
            let _guard = LIST_BOUND_SERIAL.lock().await;
            let harness = MethodHarness::new().await;
            let principal = uuid_of(0x40);
            for (name, flags) in [("friend-a", 5), ("friend-b", 3)] {
                harness
                    .friends
                    .store_friend(&principal.to_string(), name, flags)
                    .await
                    .expect("store the friend");
            }
            let rows = harness
                .stores
                .friends(principal)
                .await
                .expect("the friends answer")
                .expect("the rows are some");
            assert_eq!(rows.len(), 2);
            for row in &rows {
                assert_eq!(row.principal_id, principal);
            }
            let names: Vec<&str> = rows.iter().map(|row| row.friend.as_str()).collect();
            assert!(names.contains(&"friend-a") && names.contains(&"friend-b"));
            let flags: Vec<i32> = rows.iter().map(|row| row.my_flags).collect();
            assert!(flags.contains(&5) && flags.contains(&3));

            // Two 600 KiB names: each row under the store's per-row text
            // bound and the pair past its cumulative one, so the read refuses
            // and the seam answers the failure.
            let crowded = uuid_of(0x41);
            let first = "x".repeat(600 * 1024);
            let second = "y".repeat(600 * 1024);
            harness
                .friends
                .store_friend(&crowded.to_string(), &first, 0)
                .await
                .expect("store the first");
            harness
                .friends
                .store_friend(&crowded.to_string(), &second, 0)
                .await
                .expect("store the second");
            let before = limit_hits(ferroan_diag::LOGIN_LIST_BYTES);
            assert!(harness.stores.friends(crowded).await.is_err());
            assert_eq!(
                limit_hits(ferroan_diag::LOGIN_LIST_BYTES),
                before,
                "the friends refusal is the store's, the login bound still as D-Q36g1 records"
            );
        }

        /// A gesture item whole: the store's filter reads `assetType` 21 and
        /// `flags` 1 — `GESTURE_ASSET_TYPE` and `ACTIVE_GESTURE_FLAGS` at
        /// `inventory/store.rs` 221 and 224 — and the reply's gesture section
        /// reads the row back whole.
        fn gesture_item(
            asset_id: Uuid,
            id: Uuid,
            owner: Uuid,
            folder: Uuid,
            name: &str,
            creator_id: &str,
        ) -> ItemBase {
            ItemBase {
                asset_id,
                asset_type: 21,
                name: name.to_string(),
                owner,
                id,
                inv_type: 0,
                folder,
                creator_id: creator_id.to_string(),
                creator_data: String::new(),
                description: String::new(),
                next_permissions: 0,
                current_permissions: 0,
                base_permissions: 0,
                everyone_permissions: 0,
                group_permissions: 0,
                group_id: Uuid::nil(),
                group_owned: false,
                sale_price: 0,
                sale_type: 0,
                flags: 1,
                creation_date: 0,
                experience_id: Uuid::nil(),
            }
        }

        /// The gestures method refuses a list past the login bound through
        /// the method itself — the trip the bound exists for, and one
        /// dropping the `list_bytes` call reddens rather than leaves green:
        /// the inventory store's row bound measures at 64 MiB
        /// (`MAX_ROW_BYTES`) and so never arrives first on the trip row, the
        /// refusal is the login bound's, and the counter delta below reads it
        /// off the diagnostics state. The friends route is the registered
        /// contrast, its store's bound dominating there. The trip row's text
        /// rides `creatorID`, the one item column the store does not cut
        /// (`inventory/store.rs` 67-68).
        #[tokio::test]
        async fn the_gestures_method_refuses_past_the_bound_and_maps_one_under_it() {
            let _guard = LIST_BOUND_SERIAL.lock().await;
            let harness = MethodHarness::new().await;
            let loud = uuid_of(0x50);
            harness
                .inventory
                .create_user_inventory(loud)
                .await
                .expect("create the inventory");
            let root = harness
                .inventory
                .get_root_folder(loud)
                .await
                .expect("the root")
                .expect("the root exists");
            harness
                .inventory
                .add_item(&gesture_item(
                    uuid_of(0x51),
                    uuid_of(0x52),
                    loud,
                    root.id,
                    "big gesture",
                    &"x".repeat(1024 * 1024),
                ))
                .await
                .expect("store the big item");
            let before = limit_hits(ferroan_diag::LOGIN_LIST_BYTES);
            assert!(harness.stores.active_gestures(loud).await.is_err());
            assert_eq!(
                limit_hits(ferroan_diag::LOGIN_LIST_BYTES),
                before + 1,
                "the gestures refusal is the login bound's"
            );

            let quiet = uuid_of(0x53);
            harness
                .inventory
                .create_user_inventory(quiet)
                .await
                .expect("create the inventory");
            let quiet_root = harness
                .inventory
                .get_root_folder(quiet)
                .await
                .expect("the root")
                .expect("the root exists");
            harness
                .inventory
                .add_item(&gesture_item(
                    uuid_of(0x54),
                    uuid_of(0x55),
                    quiet,
                    quiet_root.id,
                    "small gesture",
                    "creator",
                ))
                .await
                .expect("store the small item");
            let rows = harness
                .stores
                .active_gestures(quiet)
                .await
                .expect("the gestures answer")
                .expect("the rows are some");
            assert_eq!(rows.len(), 1);
            let row = &rows[0];
            assert_eq!(row.asset_id, uuid_of(0x54));
            assert_eq!(row.id, uuid_of(0x55));
            assert_eq!(row.asset_type, 21);
            assert_eq!(row.name, "small gesture");
            assert_eq!(row.owner, quiet);
            assert_eq!(row.folder, quiet_root.id);
            assert_eq!(row.creator_id, "creator");
            assert_eq!(row.flags, 1);
            assert!(!row.group_owned);
        }

        /// The skeleton method refuses a list past the login bound through
        /// the method — the bound the self-review round added — answers the
        /// folders `CreateUserInventory` creates under it, and `None` for the
        /// principal the store holds nothing for. The trip folder's name goes
        /// in through the raw connection: the store's write path cuts a folder
        /// name to 64 UTF-16 units and the read does not cut, and the store's
        /// row bound measures at 64 MiB, so the refusal that arrives is the
        /// login bound's as the counter delta below witnesses.
        #[tokio::test]
        async fn the_skeleton_method_refuses_past_the_bound_and_answers_none_for_nothing() {
            let _guard = LIST_BOUND_SERIAL.lock().await;
            let harness = MethodHarness::new().await;
            let full = uuid_of(0x60);
            sqlx::query(
                "INSERT INTO inventoryfolders (folderName, type, version, folderID, agentID, \
                 parentFolderID) VALUES (?, -1, 1, ?, ?, ?)",
            )
            .bind("x".repeat(1024 * 1024))
            .bind(uuid_of(0x61).to_string())
            .bind(full.to_string())
            .bind(Uuid::nil().to_string())
            .execute(&harness.raw_inventory)
            .await
            .expect("seed the folder");
            let before = limit_hits(ferroan_diag::LOGIN_LIST_BYTES);
            assert!(harness.stores.inventory_skeleton(full).await.is_err());
            assert_eq!(
                limit_hits(ferroan_diag::LOGIN_LIST_BYTES),
                before + 1,
                "the skeleton refusal is the login bound's"
            );

            let created = uuid_of(0x62);
            harness
                .inventory
                .create_user_inventory(created)
                .await
                .expect("create the inventory");
            let folders = harness
                .stores
                .inventory_skeleton(created)
                .await
                .expect("the skeleton answers")
                .expect("the folders are some");
            assert!(!folders.is_empty());
            assert!(folders.iter().all(|folder| folder.owner == created));

            let empty = uuid_of(0x63);
            assert!(
                harness
                    .stores
                    .inventory_skeleton(empty)
                    .await
                    .expect("the skeleton answers")
                    .is_none()
            );
        }

        /// The grid-user info method maps the record as held — the region ids
        /// parsed to uuids, the positions and looks the wire's own text —
        /// answers the wire's zero for the text that is not a uuid, and
        /// `None` for the principal the store holds no record for.
        #[tokio::test]
        async fn the_grid_user_info_method_maps_the_record() {
            let harness = MethodHarness::new().await;
            let principal = uuid_of(0x70);
            let home = uuid_of(0x71);
            let last = uuid_of(0x72);
            harness
                .grid_user
                .set_home(
                    &principal.to_string(),
                    &home.to_string(),
                    Vec3 {
                        x: 128.0,
                        y: 128.0,
                        z: 0.0,
                    },
                    Vec3 {
                        x: 0.0,
                        y: 1.0,
                        z: 0.0,
                    },
                )
                .await
                .expect("set the home");
            harness
                .grid_user
                .set_last_position(
                    &principal.to_string(),
                    &last.to_string(),
                    Vec3 {
                        x: 1.0,
                        y: 2.0,
                        z: 3.0,
                    },
                    Vec3::ZERO,
                )
                .await
                .expect("set the last");
            let row = harness
                .stores
                .grid_user_info(&principal.to_string())
                .await
                .expect("the info answers")
                .expect("the record is some");
            assert!(!row.online);
            assert_eq!(row.home_region, home);
            assert_eq!(row.last_region, last);
            // The positions ride as the wire's text: the seam's row and the
            // service's own reading of the record are the same text.
            let info = harness
                .grid_user
                .get_info(&principal.to_string())
                .await
                .expect("the info")
                .expect("the record is some");
            assert_eq!(row.home_position, info.home_position);
            assert_eq!(row.home_look, info.home_look);
            assert_eq!(row.last_position, info.last_position);
            assert_eq!(row.last_look, info.last_look);

            // The text that is not a uuid answers the wire's zero, and the
            // principal with no record answers none.
            let mangled = uuid_of(0x73);
            harness
                .grid_user
                .set_home(&mangled.to_string(), "not-a-uuid", Vec3::ZERO, Vec3::ZERO)
                .await
                .expect("set the home");
            let row = harness
                .stores
                .grid_user_info(&mangled.to_string())
                .await
                .expect("the info answers")
                .expect("the record is some");
            assert_eq!(row.home_region, Uuid::nil());
            let unknown = uuid_of(0x74);
            assert!(
                harness
                    .stores
                    .grid_user_info(&unknown.to_string())
                    .await
                    .expect("the info answers")
                    .is_none()
            );
        }

        /// The grid-user logged-in method marks the record online and answers
        /// the updated info — the pin's read-create-store-cache-answer at
        /// 654 — with the record's own home region as held. The stored write
        /// is the service's own, proved by its suite: a read-back through the
        /// seeding instance would answer from that instance's cache, which
        /// predates the marker.
        #[tokio::test]
        async fn the_grid_user_logged_in_method_marks_the_record_online() {
            let harness = MethodHarness::new().await;
            let principal = uuid_of(0x75);
            let home = uuid_of(0x76);
            harness
                .grid_user
                .set_home(
                    &principal.to_string(),
                    &home.to_string(),
                    Vec3::ZERO,
                    Vec3::ZERO,
                )
                .await
                .expect("set the home");
            let row = harness
                .stores
                .grid_user_logged_in(&principal.to_string())
                .await
                .expect("the login answers");
            assert!(row.online);
            assert_eq!(row.home_region, home);
        }

        /// The store-user-account method reads the record back, replaces its
        /// service URLs and stores — the seam's shape over the pin's
        /// field-by-field `SetServiceURLs` — and the principal the store holds
        /// no account for is the seam's failure.
        #[tokio::test]
        async fn the_store_user_account_method_replaces_the_urls_and_stores() {
            let harness = MethodHarness::new().await;
            let principal = uuid_of(0x80);
            let scope = uuid_of(0x81);
            let account = Account {
                first_name: "Fixture".to_string(),
                last_name: "Resident".to_string(),
                email: "fixture@example.test".to_string(),
                principal_id: principal,
                scope_id: scope,
                user_level: 0,
                user_flags: 0,
                user_title: None,
                user_country: None,
                local_to_grid: true,
                service_urls: vec![(
                    "LoginURI".to_string(),
                    "http://login.example.test/".to_string(),
                )],
                created: 0,
                display_name: None,
                name_changed: 0,
            };
            harness
                .account
                .store_user(&account)
                .await
                .expect("store the account");

            let row = AccountRow {
                principal_id: principal,
                scope_id: scope,
                user_level: 0,
                first_name: "Fixture".to_string(),
                last_name: "Resident".to_string(),
                service_urls: None,
            };
            let urls = vec![
                (
                    "LoginURI".to_string(),
                    "http://new.example.test/".to_string(),
                ),
                ("AddURI".to_string(), "http://add.example.test/".to_string()),
            ];
            assert!(
                harness
                    .stores
                    .store_user_account(&row, &urls)
                    .await
                    .expect("the store answers")
            );
            let stored = harness
                .account
                .get_by_principal(scope, principal)
                .await
                .expect("the read-back")
                .expect("the record is some");
            assert_eq!(stored.service_urls, urls);
            assert_eq!(stored.first_name, "Fixture");
            assert_eq!(stored.last_name, "Resident");

            let mut missing = row;
            missing.principal_id = uuid_of(0x82);
            assert!(
                harness
                    .stores
                    .store_user_account(&missing, &urls)
                    .await
                    .is_err()
            );
        }

        /// The user-account method maps the stored record — the principal, the
        /// names, the level and the service URLs the column's encoded pairs
        /// round-trip — and answers none for the name the store holds no
        /// account for.
        #[tokio::test]
        async fn the_user_account_method_maps_the_stored_record() {
            let harness = MethodHarness::new().await;
            let principal = uuid_of(0x85);
            let scope = uuid_of(0x86);
            let account = Account {
                first_name: "Fixture".to_string(),
                last_name: "Resident".to_string(),
                email: "fixture@example.test".to_string(),
                principal_id: principal,
                scope_id: scope,
                user_level: 3,
                user_flags: 0,
                user_title: None,
                user_country: None,
                local_to_grid: true,
                service_urls: vec![(
                    "LoginURI".to_string(),
                    "http://login.example.test/".to_string(),
                )],
                created: 0,
                display_name: None,
                name_changed: 0,
            };
            harness
                .account
                .store_user(&account)
                .await
                .expect("store the account");
            let row = harness
                .stores
                .user_account(scope, "Fixture", "Resident")
                .await
                .expect("the account answers")
                .expect("the record is some");
            assert_eq!(row.principal_id, principal);
            assert_eq!(row.scope_id, scope);
            assert_eq!(row.user_level, 3);
            assert_eq!(row.first_name, "Fixture");
            assert_eq!(row.last_name, "Resident");
            assert_eq!(
                row.service_urls,
                Some(vec![(
                    "LoginURI".to_string(),
                    "http://login.example.test/".to_string()
                )])
            );
            assert!(
                harness
                    .stores
                    .user_account(scope, "Nobody", "Here")
                    .await
                    .expect("the account answers")
                    .is_none()
            );
        }

        /// The authenticate method answers the issued token with the nil uuid
        /// as `real_id` — the re-measurement's answer, which every login this
        /// process can serve carries — and the empty token the service answers
        /// on a wrong password rides through as the token, which the
        /// admission's own test at 489–495 refuses. The password rides as the
        /// viewer presents it: the login MD5 text, which the service's
        /// presented hash matches the stored hash of the secret only for.
        #[tokio::test]
        async fn the_authenticate_method_answers_the_token_with_the_nil_real_id() {
            let harness = MethodHarness::new().await;
            let principal = uuid_of(0x90);
            harness
                .auth
                .set_password(principal, "harness-secret")
                .await
                .expect("set the password");
            let token = harness
                .stores
                .authenticate(principal, &md5_text("harness-secret"), 30)
                .await
                .expect("the token answers");
            assert_eq!(token.real_id, Uuid::nil());
            assert!(!token.token.is_empty());
            assert!(Uuid::parse_str(&token.token).is_ok());
            let wrong = harness
                .stores
                .authenticate(principal, &md5_text("wrong"), 30)
                .await
                .expect("the token answers");
            assert_eq!(wrong.real_id, Uuid::nil());
            assert!(wrong.token.is_empty());
        }

        /// The presence trio over the harness's real presence service: the
        /// write `presence_login_agent` makes is the row `presence_agents` then
        /// answers, which carries the one payload map among these methods —
        /// `PresenceInfo.user_id` into `god_kill::Session` — so a mis-mapped or
        /// dropped field reddens it, and `presence_logout` releases the row the
        /// next read no longer answers. A principal the service holds no
        /// session for answers the empty list and not the failure.
        #[tokio::test]
        async fn the_presence_methods_write_the_session_and_read_it_back() {
            let harness = MethodHarness::new().await;
            let principal = "Presence Probe".to_string();
            let session = uuid_of(0x91);
            let secure = uuid_of(0x92);

            assert!(
                harness
                    .stores
                    .presence_login_agent(&principal, session, secure)
                    .await
                    .expect("the login answers")
            );

            let agents = harness
                .stores
                .presence_agents(std::slice::from_ref(&principal))
                .await
                .expect("the read answers")
                .expect("the service never answers null");
            assert_eq!(agents.len(), 1);
            assert_eq!(agents[0].user_id, principal);

            let absent = harness
                .stores
                .presence_agents(&["Nobody At Home".to_string()])
                .await
                .expect("the read answers")
                .expect("the service never answers null");
            assert!(absent.is_empty());

            assert!(
                harness
                    .stores
                    .presence_logout(session)
                    .await
                    .expect("the logout answers")
            );

            let after = harness
                .stores
                .presence_agents(&[principal])
                .await
                .expect("the read answers")
                .expect("the service never answers null");
            assert!(after.is_empty());

            // The mount refuses a startup with no inventory section, so the
            // state query is constant and the pin's 527 null test has no
            // counterpart here.
            assert!(harness.stores.inventory_configured());
        }

        /// The avatar appearance over the harness's real avatar store: the
        /// appearance the seam answers is the one a second service over a
        /// second pool to the same file wrote, so a dropped read or a
        /// mis-mapped field reddens it, and a principal the store holds no
        /// rows for answers the default appearance the pin answers too.
        #[tokio::test]
        async fn the_avatar_method_answers_the_stored_appearance_and_the_default() {
            let harness = MethodHarness::new().await;
            let principal = uuid_of(0x93);
            // A serial the default does not carry, so the read-back proves the
            // stored row and not the empty-row-set default the absent case
            // below answers — the two would compare equal otherwise.
            let appearance = AvatarAppearance {
                serial: 4242,
                ..AvatarAppearance::default()
            };

            assert!(
                harness
                    .avatar
                    .set_appearance(principal, &appearance)
                    .await
                    .expect("the write answers")
            );

            let read = harness
                .stores
                .avatar_appearance(principal)
                .await
                .expect("the read answers")
                .expect("the stored appearance answers");
            assert_eq!(read.serial, 4242);
            assert_eq!(read, appearance);

            // A principal with no stored rows answers the default, and the pin
            // answers the same: `GetAvatar` returns an empty `AvatarData` with
            // `AvatarType = 1` on an empty row set (`AvatarService.cs` 70–78)
            // and `ToAvatarAppearance` returns `new AvatarAppearance()` when
            // `Data.Count == 0` (`IAvatarService.cs` 274–279). The seam's
            // `None` is the failed fetch, not the empty row set.
            let absent = harness
                .stores
                .avatar_appearance(uuid_of(0x94))
                .await
                .expect("the read answers")
                .expect("an empty row set answers the default");
            assert_eq!(absent, AvatarAppearance::default());
        }

        /// The grid-user logout over the harness's real store: the write the
        /// pin's 509 and 519 make, read back through the store's own record so
        /// the asserted fields are the ones the seam wrote and not a count.
        /// The read-back is the first query this handle makes, deliberately:
        /// `load` caches a miss (`griduser/service.rs` 271–273), so a read
        /// before the write would answer the cached miss after it.
        #[tokio::test]
        async fn the_logged_out_method_marks_the_record_offline() {
            let harness = MethodHarness::new().await;
            let principal = uuid_of(0x95);
            let region = uuid_of(0x96);
            assert!(
                harness
                    .stores
                    .logged_out(
                        &principal.to_string(),
                        Uuid::nil(),
                        region,
                        "<0.0, 0.0, 0.0>",
                        "<0.0, 0.0, 0.0>",
                    )
                    .await
                    .expect("the write answers")
            );

            let row = harness
                .grid_user
                .get_info(&principal.to_string())
                .await
                .expect("the read answers")
                .expect("the record exists");
            assert!(!row.online);
            assert_eq!(row.last_region, region.to_string());
            assert!(row.logout > 0);
        }

        /// The seam's own endpoint resolution, over the harness's real stores.
        /// `IGridRegion.ExternalEndPoint` (IGridService.cs 473–476) puts the row's
        /// host name and the row's internal endpoint port through
        /// `Util.getEndPoint` (Util.cs 1835–1883), and this is the one test that
        /// drives the production [`ServiceStores::region_endpoint`]: the two
        /// other implementations of the method are test doubles, so a body
        /// answering a constant null, or reading the row's `http_port` where the
        /// pin reads `internal_end_point_port`, would leave every other test in
        /// the crate green while a host-name login silently answered no region
        /// field. The hosts are literal addresses, so the resolver answers them
        /// at its literal arm and never asks a resolver of this machine; the
        /// name's own arm is `endpoint.rs`'s to test.
        #[tokio::test]
        async fn the_region_endpoint_method_resolves_the_rows_host_and_its_port() {
            let harness = MethodHarness::new().await;
            let row = region_row(&grid_region(Some("192.0.2.20"), Some(9001)));
            assert_eq!(
                harness.stores.region_endpoint(&row).await,
                Some("192.0.2.20:9001".parse().unwrap()),
                "the row's host name beside the row's internal endpoint port"
            );

            // The port is the internal endpoint's and not the HTTP one the row
            // carries beside it: `grid_region` leaves `http_port` at 0, so a
            // body reading that field answers `:0` and reddens here.
            let other = region_row(&grid_region(Some("192.0.2.21"), Some(19001)));
            assert_eq!(other.http_port, 0, "the field this answer is not from");
            assert_eq!(
                harness.stores.region_endpoint(&other).await,
                Some("192.0.2.21:19001".parse().unwrap())
            );

            // The two nulls the resolver answers without a lookup: the absent
            // name (Util.cs 1837–1838), and the port the getter reads before
            // `getEndPoint` runs, which a row whose map carries no `serverPort`
            // leaves null (`docs/found/Q36g1.md`).
            let nameless = region_row(&grid_region(None, Some(9001)));
            assert_eq!(harness.stores.region_endpoint(&nameless).await, None);
            let portless = region_row(&grid_region(Some("192.0.2.20"), None));
            assert_eq!(harness.stores.region_endpoint(&portless).await, None);
        }
    }
}
