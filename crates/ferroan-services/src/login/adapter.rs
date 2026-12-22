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
//!   `ServerURI` getter and `ExternalEndPoint`'s resolution, which the row
//!   conversion below carries with the literal-address-only policy
//!   (`docs/found/Q36e.md` records the DNS divergence).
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
}

impl ServiceStores {
    /// The mount's one construction: the seven services the login mount
    /// requires and the friends service the grid may or may not configure.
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
/// to, the sizes and location the clamp reads, the resolved endpoint and the
/// two inputs the `ServerURI` getter's fallback reads.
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
        http_port: region.http_port,
    }
}

/// The pin's `ExternalEndPoint` (IGridService.cs 473–476) over
/// `Util.getEndPoint` (Util.cs 1835–1883): a blank host name answers null,
/// a literal address resolves beside the row's internal endpoint port — the
/// any-addresses answering null and a port the `IPEndPoint` constructor
/// refuses answering null the way the pin's catch does — and a host name
/// that is not a literal would need the pin's DNS lookup and its 300 s
/// cache, which no Ferroan code performs: it answers null and
/// `docs/found/Q36e.md` records the divergence.
///
/// A row with no internal endpoint port carries the pin's null internal
/// endpoint, whose `.Port` read the getter evaluates before `getEndPoint`
/// can answer — a throw into the pin's catch. Ferroan answers null and the
/// login proceeds with the region fields at their defaults;
/// `docs/found/Q36g1.md` records the corner, which no recording reaches.
fn endpoint_of(region: &GridRegion) -> Option<SocketAddr> {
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
/// the pin's list does.
fn item_base(item: ItemView) -> ItemBase {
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
                .map_err(|_| Failure)?;
            Ok(region.as_ref().map(region_row))
        })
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
                .map_err(|_| Failure)?;
            Ok(region.as_ref().map(region_row))
        })
    }

    /// `IGridService.GetDefaultRegions(scopeID)` (734, 765, 825, 883).
    /// Ferroan's service builds the list and never answers null, so the
    /// seam's option is always `Some` here.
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
                .map_err(|_| Failure)?;
            Ok(Some(regions.iter().map(region_row).collect()))
        })
    }

    /// `IGridService.GetFallbackRegions(scopeID, x, y)` (902).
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
                .map_err(|_| Failure)?;
            Ok(Some(regions.iter().map(region_row).collect()))
        })
    }

    /// `IGridService.GetOnlineRegions(scopeID, x, y, maxCount)` (908).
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
                .map_err(|_| Failure)?
            else {
                return Err(Failure);
            };
            stored.service_urls = service_urls;
            self.account
                .service()
                .store_user(&stored)
                .await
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
                .map_err(|_| Failure)?;
            let bytes = list.iter().map(friend_row_bytes).sum();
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
    /// resolves beside the row's port, and every null the pin answers — the
    /// absent host, the blank host, the two any-addresses, the refused
    /// ports, the absent port and the host name that is not a literal —
    /// answers null here, the DNS arm's divergence `docs/found/Q36e.md`
    /// records.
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
        // The host name that is not a literal: the pin's DNS lookup and its
        // 300 s cache, which no Ferroan code performs.
        assert_eq!(resolved("region.example.com", Some(9001)), None);
    }

    /// The row conversion: the raw URI and the name the null cell leaves
    /// empty, the identity and the sizes and location the clamp reads, and
    /// the three the endpoint and the `ServerURI` getter read.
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
        assert_eq!(row.resolved_server_uri(), "http:///");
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
    /// refusal past the cap on the id's own report.
    #[test]
    fn the_list_bound_measures_the_rows_as_held_and_refuses_past_it() {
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
}
