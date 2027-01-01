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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/GroupsModule.cs
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//   Source/OpenSim.Framework/Constants.cs
//   Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   Source/OpenSim.Framework/EstateSettings.cs
//   Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/XmlRpcGroupsServicesConnectorModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's owner-name worker (Q368, P4.F3.4a): one task drains the frame's
//! owner-name queue and runs the lookup `llTextBox`'s send is gated on, because
//! the frame thread does no I/O (D39).
//!
//! The pin resolves that identity inside the send it is about to make:
//! `LSLSystemAPI.llTextBox` (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 1786
//! at Pin10 `7dbaf74dd6`) calls the six-argument
//! `DialogModule.SendTextBoxToUser`, which sends only when
//! `DialogModule.GetOwnerName` answers true
//! (`Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs`
//! 165-178) and which runs `SceneObjectPart.GetOwnerName` (6217-6225) into
//! `SceneObjectGroup.GetOwnerName`
//! (`Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs` 6973-6998).
//! The pin blocks on that inside its pool thread. Ferroan's frame thread may
//! not, so the send leaves the frame as a
//! [`ferroan_scene::owner_names::OwnerNameJob`] carrying the text box it defers
//! and comes back through [`TerrainFrame::owner_name_resolved`], the shape
//! Q484b's account queue already runs (`account_drive.rs`) and on a queue of its
//! own for the reason `docs/limits/region.owner-name-jobs.md` records.
//!
//! # The two legs
//!
//! [`OwnerNameReach`] is the pin's `GetOwnerName`, and it keeps the pin's own
//! shape including its two ways of answering false:
//!
//! - `RootPart.OwnerID.Equals(RootPart.GroupID)` is the whole test at 6977 —
//!   there is **no** non-nil half, so a root whose owner and group are both the
//!   zero key takes this leg and the individual leg never sees it. The leg is
//!   the XML-RPC groups module's `GetGroupRecord(UUID)`
//!   (`Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/GroupsModule.cs`
//!   820-823), which is
//!   `m_groupData.GetGroupRecord(UUID.Zero, GroupID, null)`: a record answers an
//!   empty first name and the group's name as the last (6985-6986), and a null
//!   record or a null module falls through to the two empty strings and false at
//!   6995-6997 with **no** account leg behind it.
//! - the individual leg is `UserManagementModule.GetUserName(OwnerID, out, out)`
//!   (`Source/OpenSim.Region.CoreModules/Framework/UserManagement/
//!   UserManagementModule.cs` 406-418), which is `GetUser`'s pair and
//!   `!IsUnknownUser` (990-1001, 1081). `GetUser` reads `m_userCacheByID` first
//!   and a record with `HasGridUserTried` returns at 1003-1006 before any
//!   service, so the two ids `Init` (1346-1347) seeds — [`SYSTEM_USERS`] — answer
//!   there and never reach a service. Past that, `GetUser` reads **two** services
//!   under it, in one order: `m_userAccountService.GetUserAccount(scopeID, uuid)`
//!   (1024), and on a null account the grid user's universal identifier
//!   (1040-1077) — `GetGridUserInfo`'s `UserID` parsed at 1049 and checked at
//!   1051, a resident of this grid answering its own first and last (1055-1062)
//!   and one of another answering `first.last`, `@host:port` and the home url
//!   (1063-1070). A successful account read sets `HasGridUserTried` (1032) and
//!   1040's leg is skipped for it, so the grid user is read only on a miss; and
//!   the awaiting-resident escape (1036-1037, 1106-1109) needs a cached local
//!   resident with `HasGridUserTried` false, which no first call can be. This
//!   leg needs no home url — `GetUserName` returns the pair and nothing else.
//!
//! Neither leg reads the presence, which is what the review's FIX turned on: an
//! owner who is offline, and an owner who is a group, both send.
//!
//! Ferroan holds both of the individual leg's services, and they are the same
//! pair `names.rs`'s `GridNames` runs for the client's own name cache and
//! `set_home_drive.rs`'s `grid_user_row` runs for the set-home chain:
//! `grid::account_name` for the account, and `GridUserClient::user_id` over
//! [`GridHome::name_from`](crate::names::GridHome::name_from) for the grid user.
//!
//! Two divergences are recorded rather than hidden. The grid user leg is
//! installed **behind** the account leg and not beside it, so a region with no
//! `[UserAccountService] UserAccountServerURI` reads neither and answers false:
//! the pin's 1040 leg sits inside `if (!userdata.HasGridUserTried)`, which is
//! only reached past 1024's unguarded read, and that read faults on such a
//! region — [TB426](../../../docs/tranquillity-bugs/tb426-getuser-reads-the-account-service-unguarded.md)
//! records it — so there is no grid-user outcome for that region to be faithful
//! to. And the pin dereferences `m_scene.UserManagementModule` (6992) unguarded,
//! which is a null-reference fault in a region without the module;
//! [TB454](../../../docs/tranquillity-bugs/tb454-getownername-dereferences-a-null-usermanagementmodule.md)
//! records it, and [D-Q368](../../../docs/decisions/D-Q368-the-text-box-owner-name-leaves-the-frame.md)
//! carries the divergence the reach keeps.
//!
//! # The queue
//!
//! `OWNER_NAME_JOBS` jobs are accepted and untaken, and the frame refuses a
//! job past the depth on `region.owner-name-jobs` and answers it the way a
//! lookup miss is answered: no send, and the script's 1 s at 1787 still due.
//! Shutdown aborts the task, as it aborts the account and notecard workers: a
//! lookup in flight is abandoned and its text box is left unsent, which is the
//! pin's own null-client case and not a new observable.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::owner_names::{OwnerNameFuture, OwnerNameInbox, OwnerNames};
use uuid::Uuid;

use crate::grid::{self, GridUserClient};
use crate::groups::GroupsClient;
use crate::names::GridHome;

/// Spawn the one owner-name worker. The inbox comes from
/// [`TerrainFrame::owner_name_inbox`] and `names` is the region's owner-identity
/// reach, the same `Arc` the frame holds. The drain ends when the frame drops
/// its sender, as every drive's does.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: OwnerNameInbox,
    names: Arc<dyn OwnerNames>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, names).await;
    })
}

async fn run(frame: Arc<TerrainFrame>, mut inbox: OwnerNameInbox, names: Arc<dyn OwnerNames>) {
    while let Some(job) = inbox.recv().await {
        let answer = names.owner_name(job.scope, job.owner, job.group).await;
        if let Err(error) = frame.owner_name_resolved(job, answer) {
            tracing::warn!("ferroan-region: the owner-name answer was not posted: {error}");
        }
    }
}

/// The pin's `SceneObjectGroup.GetOwnerName` group test (6977 at Pin10):
/// `RootPart.OwnerID.Equals(RootPart.GroupID)` and nothing else. There is no
/// non-nil half, so a root whose owner and group are both the zero key takes the
/// group leg and the account is never read for it.
fn group_owned(owner: Uuid, group: Uuid) -> bool {
    owner == group
}

/// [`Constants.m_MrOpenSimID`] (`Source/OpenSim.Framework/Constants.cs` 84-85),
/// the library owner `Init` seeds as `Mr Opensim`. Line 84 spells the id as the
/// canonical string `11111111-1111-0000-0000-000100bba000` and 85 builds the
/// UUID from it; the integer below is that string read big-endian, four digits
/// to a group, which is the grouping clippy's `unusual_byte_groupings` accepts.
/// `the_two_seeded_ids_are_the_pins_own_literals` anchors the integer against
/// the string it came from. Crate-private so `land_console`'s tests build a
/// parcel owned by the pin's own id rather than by a second copy of the
/// integer.
pub(crate) const MR_OPEN_SIM: Uuid = Uuid::from_u128(0x1111_1111_1111_0000_0000_0001_00bb_a000);

/// The two ids `UserManagementModule.Init` (1344-1347) seeds into
/// `m_userCacheByID` before any region starts, each with the pair
/// `AddSystemUser` (1135-1148) writes: `UUID.Zero` as `Unknown User` and
/// `m_MrOpenSimID` as `Mr Opensim`.
///
/// Both entries are permanent. `AddSystemUser` sets `HasGridUserTried` (1143) and
/// adds with `NOEXPIRE` (`int.MinValue`, 47), so `GetUser`'s cache test at
/// 1003-1006 takes the `return true` at 1006 **before** 1024 reads the account
/// service, and nothing expires or replaces an entry. `GetUserName` (399-404)
/// joins the pair with one space, which is the text both reports print and the
/// text box's last name.
///
/// `Init` runs from `Initialise` (95-104). Its guard at 97-98 compares the
/// `[Modules] UserManagementModule` string against the module's own `Name`,
/// which is `BasicUserManagementModule` for this class (111-114), and the
/// `GetString` default **is** `Name`, so an absent key satisfies the guard and a
/// present one has to match it. The loader instantiates every shared module it
/// discovers and calls `Initialise` on each
/// (`RegionModulesControllerPlugin.cs` 149-184, skipping one whose `Setup_<ID>`
/// reads `disabled` at 157-158; 401 and 463 are the non-shared paths and not
/// this module's), so exactly one of the two classes seeds: this one when the key
/// is absent or names it, and `HGUserManagementModule` when it names that
/// instead — its own `Initialise` (46-55) reads the key with a `null` default,
/// its `Name` is `"HGUserManagementModule"` (57-59), both shipped configs that
/// set the key set that string (`GridHypergrid.ini` 32,
/// `StandaloneHypergrid.ini` 28), and it seeds the same two through `base.Init`
/// at 52. A region that enables either class therefore holds both entries
/// whatever its services are.
///
/// The zero id is the common case rather than an edge: `CreateDefaultParcel`
/// (`LandManagementModule.cs` 312-325) gives a new parcel
/// `RegionInfo.EstateSettings.EstateOwner`, which is `UUID.Zero` until an estate
/// sets one (`Source/OpenSim.Framework/EstateSettings.cs` 228), and 1497 reads
/// that owner as public land.
const SYSTEM_USERS: [(Uuid, &str, &str); 2] = [
    (Uuid::nil(), "Unknown", "User"),
    (MR_OPEN_SIM, "Mr", "Opensim"),
];

/// The permanent entry [`SYSTEM_USERS`] holds for one id, or none.
///
/// Crate-private: the region builds one reach and nothing outside the crate names
/// an id, and the two entries are a fixed pair rather than a store, so there is
/// no bound to report and nothing to stale.
pub(crate) fn system_user_name(owner: Uuid) -> Option<(&'static str, &'static str)> {
    SYSTEM_USERS
        .iter()
        .find(|(id, _, _)| *id == owner)
        .map(|(_, first, last)| (*first, *last))
}

/// The group leg (6977-6990): the XML-RPC groups module's `GetGroupRecord(UUID)`
/// (`Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/GroupsModule.cs`
/// 820-823), which passes `UUID.Zero` as the requesting agent and `null` as the
/// name, so the remote form carries the id alone — its connector adds a `GroupID`
/// key only for a non-zero id and a `Name` key only for a non-empty one
/// (`XmlRpcGroupsServicesConnectorModule.cs` 348-358). A record's `GroupName` is
/// the last name the pin writes and its first name is empty (6985-6986); a null
/// record answers false, and so does an `Err`, which the pin's connector would
/// have thrown past its caller.
async fn group_name(groups: &GroupsClient, group: Uuid) -> Option<String> {
    match groups.group_record(Uuid::nil(), group, None).await {
        Ok(Some(record)) => Some(record.group_name),
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(group = %group, "grid group record lookup failed: {error}");
            None
        }
    }
}

/// The individual leg (`UserManagementModule.cs` 406-418 over 990-1001, 1081):
/// the account's two names, and false when the service answers no account. The
/// connector's catch is the pin's own — a failed call logs and hands its caller
/// null — so an `Err` here logs and answers false like a miss, and the reply
/// body is not logged, as `grid`'s other account calls do not log it.
async fn account_name(uri: &str, scope: Uuid, owner: Uuid) -> Option<(String, String)> {
    match grid::account_name(uri, scope, owner).await {
        Ok(pair) => pair,
        Err(error) => {
            tracing::warn!(scope = %scope, owner = %owner, "grid account lookup failed: {error}");
            None
        }
    }
}

/// The individual leg's grid user read (`UserManagementModule.cs` 1040-1077),
/// reached only where 1024's account answered null: `GetGridUserInfo`'s
/// universal identifier, parsed and checked against this grid by
/// [`GridHome::name_from`], which answers a resident of this grid its own first
/// and last (1055-1062) and one of another `first.last` and `@host:port`
/// (1063-1070). `None` is the pin's `IsUnknownUser` left true — no row (1047),
/// a call the connector caught, an identifier that does not parse (1049, whose
/// `else` at 1073-1074 only logs) or a url that is not a valid host (1051-1053)
/// — and 1081 answers false for it. The home url 1066 writes is not read here:
/// `GetUserName` (406-418) returns the pair and nothing else.
async fn grid_user_name(
    client: &GridUserClient,
    home: &GridHome,
    owner: Uuid,
) -> Option<(String, String)> {
    let text = match client.user_id(owner).await {
        Ok(Some(text)) => text,
        Ok(None) => return None,
        Err(error) => {
            tracing::warn!(owner = %owner, "grid user lookup failed: {error}");
            return None;
        }
    };
    home.name_from(&text).map(|name| (name.first, name.last))
}

/// The groups connector behind [`OwnerNameReach`], so a test can seed the group
/// leg without a store or a grid behind it. Crate-private: the region installs
/// the concrete reach and nothing outside names this.
pub(crate) trait GroupRecords: Send + Sync {
    /// The record's `GroupName` for one group, or none.
    fn group_name(&self, group: Uuid) -> OwnerNameFuture<'_, Option<String>>;
}

/// The user-account service behind [`OwnerNameReach`], seamed the same way.
pub(crate) trait AccountRecords: Send + Sync {
    /// The account's pair for one resident, or none.
    fn account_name(
        &self,
        scope: Uuid,
        owner: Uuid,
    ) -> OwnerNameFuture<'_, Option<(String, String)>>;
}

/// The grid user service behind [`OwnerNameReach`], seamed the same way for the
/// individual leg's miss to fall through to.
pub(crate) trait GridUserRecords: Send + Sync {
    /// The pair 1065-1069 resolves for one resident, or none.
    fn grid_user_name(&self, owner: Uuid) -> OwnerNameFuture<'_, Option<(String, String)>>;
}

/// [`GroupsClient`] behind [`GroupRecords`].
struct RegionGroups {
    groups: GroupsClient,
}

impl GroupRecords for RegionGroups {
    fn group_name(&self, group: Uuid) -> OwnerNameFuture<'_, Option<String>> {
        Box::pin(async move { group_name(&self.groups, group).await })
    }
}

/// The region's account URI behind [`AccountRecords`].
struct GridAccount {
    uri: String,
}

impl AccountRecords for GridAccount {
    fn account_name(
        &self,
        scope: Uuid,
        owner: Uuid,
    ) -> OwnerNameFuture<'_, Option<(String, String)>> {
        let uri = self.uri.clone();
        Box::pin(async move { account_name(&uri, scope, owner).await })
    }
}

/// The region's grid user service behind [`GridUserRecords`].
struct RegionGridUser {
    client: GridUserClient,
    home: GridHome,
}

impl GridUserRecords for RegionGridUser {
    fn grid_user_name(&self, owner: Uuid) -> OwnerNameFuture<'_, Option<(String, String)>> {
        let client = self.client.clone();
        let home = self.home.clone();
        Box::pin(async move { grid_user_name(&client, &home, owner).await })
    }
}

/// The region's owner-identity reach (Q368): the pin's
/// `SceneObjectGroup.GetOwnerName` over the clients the region already has.
///
/// A leg whose client is not installed answers false, which is the pin's own
/// null-module and null-service shape: `SceneObjectGroup.cs` 6980's
/// `groups is not null` and 6992's unguarded `m_scene.UserManagementModule` are
/// the same branch seen from either side, and a region with no
/// `[UserAccountService] UserAccountServerURI` has the pin's null
/// `World.UserAccountService` at 1024.
#[derive(Clone)]
pub struct OwnerNameReach {
    groups: Option<Arc<dyn GroupRecords>>,
    account: Option<Arc<dyn AccountRecords>>,
    grid_user: Option<Arc<dyn GridUserRecords>>,
}

impl OwnerNameReach {
    /// The reach a region start installs: the groups connector while its setup
    /// gates answered, the `[UserAccountService] UserAccountServerURI` when it
    /// is set, and the grid user service behind that URI when it is. Neither half
    /// is installed when the region has none — the empty URI as
    /// [`LaneAccountNames::new`](crate::grid::LaneAccountNames::new) reads it,
    /// the connector by [`GroupsClient::registered`], which is the pin's
    /// `AddRegion` (100-108) test — and a region with neither has the pin's null
    /// groups module and null user-management module and spends no request.
    ///
    /// `grid_user_uri` and `home` are the grid user leg's two halves and are
    /// installed only behind the account leg: the pin reads them at 1045 inside
    /// `if (!userdata.HasGridUserTried)` (1040), which a region with no account
    /// service never reaches because 1024's unguarded read faults first —
    /// [TB426](../../../docs/tranquillity-bugs/tb426-getuser-reads-the-account-service-unguarded.md)
    /// — so holding the leg there would be a leg that can never answer, which is
    /// what the two gates above exist to not build.
    pub fn new(
        groups: Option<&GroupsClient>,
        account_uri: Option<&str>,
        grid_user_uri: &str,
        home: &GridHome,
    ) -> Self {
        // `registered` is 6980's `groups is not null` read from this side:
        // the pin's `AddRegion` (100-108) registers the connector only while
        // `m_Enabled`, and `Initialise` sets that after `Init` completes
        // (84-85). An unregistered client answers `group_record` with `None`
        // and spends no request, so a leg built on one could never answer —
        // and keeping it would make `installed` true for a region the pin
        // holds no groups module for, which is the reach installed for no
        // reason and the frame's false branch never reached.
        let groups = groups.filter(|groups| groups.registered()).map(|groups| {
            Arc::new(RegionGroups {
                groups: groups.clone(),
            }) as Arc<dyn GroupRecords>
        });
        let account = account_uri.filter(|uri| !uri.is_empty()).map(|uri| {
            Arc::new(GridAccount {
                uri: uri.to_owned(),
            }) as Arc<dyn AccountRecords>
        });
        let grid_user = account
            .as_ref()
            .filter(|_| !grid_user_uri.is_empty())
            .map(|_| {
                Arc::new(RegionGridUser {
                    client: GridUserClient::new(grid_user_uri),
                    home: home.clone(),
                }) as Arc<dyn GridUserRecords>
            });
        Self {
            groups,
            account,
            grid_user,
        }
    }

    /// Whether either leg can answer. A reach with neither is the pin's
    /// no-module-and-no-service region, and a start that finds one installs no
    /// reach at all rather than one that answers false on every job. The grid
    /// user leg does not count: it answers only behind the account leg's miss,
    /// so a reach holding one and no account is the region TB426 records.
    pub fn installed(&self) -> bool {
        self.groups.is_some() || self.account.is_some()
    }

    /// One group's record name, the leg 2791 and 2822 read (Q703).
    ///
    /// `m_groupManager` is `RequestModuleInterface<IGroupsModule>()`
    /// (`LandManagementModule.cs` 187), and the implementation Ferroan's
    /// [`GroupsClient`] talks to is the XML-RPC one at
    /// `Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/GroupsModule.cs`
    /// 820-823 — the same call [`group_name`] runs for the text box's group leg,
    /// and the same one 2422's god-parcel rule reads. A null record and a null
    /// module are one answer here, `None`, because 2792 and 2823 print the same
    /// text for both.
    pub fn group_record_name(&self, group: Uuid) -> OwnerNameFuture<'_, Option<String>> {
        Box::pin(async move {
            match &self.groups {
                Some(groups) => groups.group_name(group).await,
                None => None,
            }
        })
    }

    /// One resident's pair, the leg 2796 and 2827 read (Q703).
    ///
    /// This is [`OwnerNames::owner_name`]'s individual leg and **not** that
    /// method. 2796 and 2827 reach it from the `else` of `ld.IsGroupOwned`, a
    /// `LandData` field, so the `owner == group` test at 6977 is not in front of
    /// it here: a parcel that is neither group owned nor owned by anybody reaches
    /// this leg for the nil key, and the pin calls `GetUserName` there at 2796 and
    /// 2827 — but the nil key is one of the two ids `Init` seeds at 1346, so 1003-1006
    /// answers it and 1024 is never read for it; only an id no entry holds reaches the
    /// account. What runs is `GetUser` in the pin's order — its permanent cache entries
    /// at 1003-1006, then the account at 1024, then the grid user at 1040-1077 behind
    /// that account's miss — and nothing else. `UserManagementModule.GetUserName`
    /// (399-404) joins the pair with one space and answers `"UnknownUMM2 " + uuid` where
    /// this answers `None`; the join is the caller's, because this answers the
    /// pair [`OwnerNames::owner_name`] answers and the two callers print it
    /// differently.
    pub fn resident_name(
        &self,
        scope: Uuid,
        owner: Uuid,
    ) -> OwnerNameFuture<'_, Option<(String, String)>> {
        Box::pin(async move {
            // 1003-1006: `m_userCacheByID` is read first and a record with
            // `HasGridUserTried` returns at 1006, so the two ids `Init`
            // (1346-1347) seeds answer here and 1024's account service is never
            // read for them — which is also why a region with no account service
            // has a defined answer for these two and not for any other (Q703).
            if let Some((first, last)) = system_user_name(owner) {
                return Some((first.to_owned(), last.to_owned()));
            }
            // 1021-1038 over 1040-1077: the account, and on its null the grid
            // user. A pair from either sets `IsUnknownUser` false, which 1081
            // answers as true; both missing leaves it true and the send is not
            // made. The group leg has no such fall-through (6983-6997).
            let Some(account) = &self.account else {
                return None;
            };
            if let Some(pair) = account.account_name(scope, owner).await {
                return Some(pair);
            }
            match &self.grid_user {
                Some(grid_user) => grid_user.grid_user_name(owner).await,
                None => None,
            }
        })
    }

    /// A reach over legs a test supplies.
    ///
    /// Test-only and crate-private. Production builds one through [`Self::new`],
    /// which gates each leg on the region's own configuration and holds concrete
    /// clients; the three traits are crate-private for the same reason, so the
    /// door a console test needs — a reach over stub services, to drive the
    /// production seams [`crate::land_console::name_seams`] installs — opens
    /// inside the crate and not on its public API.
    #[cfg(test)]
    pub(crate) fn from_test_legs(
        groups: Option<Arc<dyn GroupRecords>>,
        account: Option<Arc<dyn AccountRecords>>,
        grid_user: Option<Arc<dyn GridUserRecords>>,
    ) -> Self {
        Self {
            groups,
            account,
            grid_user,
        }
    }
}

impl OwnerNames for OwnerNameReach {
    fn owner_name(
        &self,
        scope: Uuid,
        owner: Uuid,
        group: Uuid,
    ) -> OwnerNameFuture<'_, Option<(String, String)>> {
        Box::pin(async move {
            if group_owned(owner, group) {
                // 6977-6997: the group leg, and no account leg behind it. The
                // first name is empty and the group's name is the last, which
                // is what `SendTextBoxRequest` (13463-13464) writes.
                let last = self.group_record_name(group).await;
                return last.map(|last| (String::new(), last));
            }
            self.resident_name(scope, owner).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0368_0021);
    const OWNER: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0368_0022);
    const GROUP: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0368_0023);
    const ACCOUNT_URI: &str = "http://127.0.0.1:9000/";
    const GRID_USER_URI: &str = "http://127.0.0.1:9001/";

    /// A reach that holds one group, one account and one grid user and answers
    /// false for anything else, and records which leg each call took.
    ///
    /// Five gates, each standing for a way `owner_name` could get the pin wrong
    /// and still answer something:
    ///
    /// - the group leg is taken only when `owner == group`, so a dispatch that
    ///   inverted the test reads as the account's pair rather than as
    ///   `("", group name)`.
    /// - the group leg reads **no** account, so a reach that fell through to it
    ///   on a missing record — the pin does not, at 6983-6997 — reads as the
    ///   account's pair instead of false. The seeded account is present in
    ///   every case so that fall-through would be visible.
    /// - the individual leg reads **no** group, so a dispatch that took the
    ///   group leg for every root reads as the group's name for a resident.
    /// - the scope rides the account call, so a `owner_name` that lost it reads
    ///   as a miss: the seeded account answers only for `SCOPE`, and the pin's
    ///   `GetUserAccount` takes the scope as its first argument (1024).
    /// - the grid user is read **only** where the account answered null, so a
    ///   reach that read it first — or read it for a resident this grid holds —
    ///   reads as the visitor's pair instead of the account's. The seeded grid
    ///   user is present beside the seeded account in every case so that read
    ///   would be visible.
    #[derive(Default)]
    struct Seeded {
        group: Option<String>,
        account: Option<(String, String)>,
        grid_user: Option<(String, String)>,
        group_calls: std::sync::atomic::AtomicUsize,
        account_calls: std::sync::atomic::AtomicUsize,
        grid_user_calls: std::sync::atomic::AtomicUsize,
        scoped: std::sync::atomic::AtomicBool,
    }

    impl GroupRecords for Seeded {
        fn group_name(&self, group: Uuid) -> OwnerNameFuture<'_, Option<String>> {
            use std::sync::atomic::Ordering;
            self.group_calls.fetch_add(1, Ordering::SeqCst);
            let answer = match (group == GROUP, &self.group) {
                (true, Some(name)) => Some(name.clone()),
                _ => None,
            };
            Box::pin(std::future::ready(answer))
        }
    }

    impl AccountRecords for Seeded {
        fn account_name(
            &self,
            scope: Uuid,
            owner: Uuid,
        ) -> OwnerNameFuture<'_, Option<(String, String)>> {
            use std::sync::atomic::Ordering;
            self.account_calls.fetch_add(1, Ordering::SeqCst);
            self.scoped.store(scope == SCOPE, Ordering::SeqCst);
            let answer = match (scope == SCOPE, owner == OWNER) {
                (true, true) => self.account.clone(),
                _ => None,
            };
            Box::pin(std::future::ready(answer))
        }
    }

    impl GridUserRecords for Seeded {
        fn grid_user_name(&self, owner: Uuid) -> OwnerNameFuture<'_, Option<(String, String)>> {
            use std::sync::atomic::Ordering;
            self.grid_user_calls.fetch_add(1, Ordering::SeqCst);
            let answer = (owner == OWNER).then(|| self.grid_user.clone()).flatten();
            Box::pin(std::future::ready(answer))
        }
    }

    /// A reach over one `Seeded`, every leg of it the same object, so the
    /// counters and the values an assertion reads are the same cells. Each flag
    /// is the leg the reach installs: a leg left out is the region that has no
    /// groups connector, no account URI, or no grid user service behind one.
    fn seeded(
        seed: Seeded,
        with_group: bool,
        with_account: bool,
        with_grid_user: bool,
    ) -> (Arc<OwnerNameReach>, Arc<Seeded>) {
        let seed = Arc::new(seed);
        let reach = Arc::new(OwnerNameReach {
            groups: with_group.then(|| Arc::clone(&seed) as Arc<dyn GroupRecords>),
            account: with_account.then(|| Arc::clone(&seed) as Arc<dyn AccountRecords>),
            grid_user: with_grid_user.then(|| Arc::clone(&seed) as Arc<dyn GridUserRecords>),
        });
        (reach, seed)
    }

    /// The pin's group test (6977), including the both-nil case its missing
    /// non-nil half allows: `RootPart.OwnerID.Equals(RootPart.GroupID)` is the
    /// whole of it, so a root owned by nobody and in no group takes the group
    /// leg and the account is never read.
    #[test]
    fn the_group_test_is_equality_and_nothing_else() {
        assert!(
            group_owned(GROUP, GROUP),
            "6977's test read as requiring a non-nil key"
        );
        assert!(
            group_owned(Uuid::nil(), Uuid::nil()),
            "a both-nil root did not take the group leg 6977 gives it"
        );
        assert!(
            !group_owned(OWNER, GROUP),
            "a resident-owned root took the group leg"
        );
    }

    /// A group-owned root answers an empty first name and the group's name as
    /// the last: `SceneObjectGroup.cs` 6985-6986, the pair
    /// `SendTextBoxRequest` (13463-13464) writes. The individual leg is not
    /// read, and the seeded account is installed beside it so that a dispatch
    /// which fell through would be visible rather than merely absent.
    #[tokio::test]
    async fn a_group_owned_root_answers_the_empty_first_name_and_the_group_name() {
        let seed = Seeded {
            group: Some("Test Group".to_owned()),
            account: Some(("Nora".to_owned(), "Present".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, true, true, true);

        let answer = reach.owner_name(SCOPE, GROUP, GROUP).await;

        assert_eq!(
            answer,
            Some((String::new(), "Test Group".to_owned())),
            "6985-6986's pair did not come back for a group-owned root"
        );
        assert_eq!(
            seed.group_calls.load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        assert_eq!(
            seed.account_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the group leg read the account, which 6983-6997 does not do"
        );
    }

    /// A group the record does not answer sends nothing and does **not** fall
    /// through to the account: 6983-6997 returns false when `GetGroupRecord`
    /// answers null or the module is null, and the account leg is behind the
    /// `else` of the owner-equals-group test, not behind this one.
    #[tokio::test]
    async fn a_group_with_no_record_answers_false_and_not_the_account() {
        let seed = Seeded {
            group: None,
            account: Some(("Nora".to_owned(), "Present".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, true, true, true);

        let answer = reach.owner_name(SCOPE, GROUP, GROUP).await;

        assert_eq!(
            answer, None,
            "a missing group record answered instead of 6995-6997's false"
        );
        assert_eq!(
            seed.account_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the group leg fell through to the account, which the pin does not do"
        );
    }

    /// A resident-owned root answers the account's pair, and neither the group
    /// leg nor the grid user leg is read: the pin's `else` at 6991-6992, and
    /// 1032's `HasGridUserTried = true` skipping 1040's leg for a successful
    /// account read. The scope is `SCOPE`, which the seeded account answers only
    /// for, and the seeded grid user is present beside it so that a reach which
    /// read the grid user first would answer the visitor's pair here.
    #[tokio::test]
    async fn an_individual_root_answers_the_accounts_pair() {
        let seed = Seeded {
            group: Some("Test Group".to_owned()),
            account: Some(("Nora".to_owned(), "Present".to_owned())),
            grid_user: Some(("Bob.Jones".to_owned(), "@other.example:443".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, true, true, true);

        let answer = reach.owner_name(SCOPE, OWNER, GROUP).await;

        assert_eq!(
            answer,
            Some(("Nora".to_owned(), "Present".to_owned())),
            "1024's account pair did not come back for a resident-owned root"
        );
        assert_eq!(
            seed.group_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the individual leg read the group, which 6991-6992's else does not do"
        );
        assert_eq!(
            seed.grid_user_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the individual leg read the grid user for a resident the account holds, \
             which 1040's `!HasGridUserTried` does not do"
        );
        assert!(
            seed.scoped.load(std::sync::atomic::Ordering::SeqCst),
            "the account call lost the scope, which 1024's first argument carries"
        );
    }

    /// An account the service does not answer sends nothing when the grid user
    /// answers nothing either: `GetUser`'s `!IsUnknownUser` at 1081 over a null
    /// `GetUserAccount` (1024-1035) and a null `GetGridUserInfo` (1047), and the
    /// awaiting-resident escape (1106-1109) unreachable on a first call.
    #[tokio::test]
    async fn an_account_the_service_does_not_hold_answers_false() {
        let (reach, _seed) = seeded(Seeded::default(), false, true, true);

        let answer = reach.owner_name(SCOPE, OWNER, GROUP).await;

        assert_eq!(
            answer, None,
            "1081's false did not come back for an unknown user"
        );
    }

    /// The grid user leg, and the two shapes 1055-1070 resolves it to. This is
    /// the review's FIX: a resident of another grid is a valid identity, not a
    /// miss, and the seated recipient receives the box under the visitor's name
    /// and the home host's `@host:port` rather than nothing.
    #[tokio::test]
    async fn a_grid_user_the_account_does_not_hold_answers_its_pair() {
        let seed = Seeded {
            grid_user: Some(("Bob.Jones".to_owned(), "@other.example:443".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, false, true, true);

        let answer = reach.owner_name(SCOPE, OWNER, GROUP).await;

        assert_eq!(
            answer,
            Some(("Bob.Jones".to_owned(), "@other.example:443".to_owned())),
            "1065-1069's pair did not come back for a resident of another grid"
        );
        assert_eq!(
            seed.account_calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "1024's account read was not made before the grid user's"
        );
        assert_eq!(
            seed.grid_user_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            1,
            "1045's grid user read was not made after the account's null"
        );
    }

    /// A grid user this grid holds answers its own first and last (1055-1062),
    /// and the leg is read for the individual branch only: a group-owned root
    /// answers the group record and reads neither service, which
    /// `a_group_owned_root_answers_the_empty_first_name_and_the_group_name`
    /// pins for the account. Both legs are seeded here so the count says which
    /// was read.
    #[tokio::test]
    async fn the_grid_user_leg_is_behind_the_individual_branch_alone() {
        let seed = Seeded {
            group: Some("Test Group".to_owned()),
            grid_user: Some(("Ann".to_owned(), "Smith".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, true, true, true);

        assert_eq!(
            reach.owner_name(SCOPE, GROUP, GROUP).await,
            Some((String::new(), "Test Group".to_owned()))
        );
        assert_eq!(
            seed.grid_user_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the group leg read the grid user, which 6977-6990 does not do"
        );

        let answer = reach.owner_name(SCOPE, OWNER, GROUP).await;
        assert_eq!(
            answer,
            Some(("Ann".to_owned(), "Smith".to_owned())),
            "1057-1058's pair did not come back for a resident of this grid"
        );
        assert_eq!(
            seed.grid_user_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
    }

    /// A region with neither client installs no reach, and a reach built over
    /// one missing leg answers false for that leg alone: 6980's `groups is not
    /// null` and the null `World.UserAccountService` at 1024. The group leg's
    /// miss does not borrow the account's client, and the account's miss does
    /// not borrow the group's or the grid user's — the last because 1040's leg
    /// is never reached on a region whose 1024 read faults (TB426).
    #[tokio::test]
    async fn a_missing_client_answers_its_own_leg_false_and_no_other() {
        let (no_groups, _) = seeded(Seeded::default(), false, true, true);
        assert_eq!(
            no_groups.owner_name(SCOPE, GROUP, GROUP).await,
            None,
            "a region with no groups connector answered the group leg"
        );
        assert!(
            no_groups.installed(),
            "a reach with an account leg read as uninstalled"
        );

        let (no_account, no_account_seed) = seeded(Seeded::default(), true, false, false);
        assert_eq!(
            no_account.owner_name(SCOPE, OWNER, GROUP).await,
            None,
            "a region with no account URI answered the individual leg"
        );
        assert_eq!(
            no_account_seed
                .grid_user_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            0,
            "a region with no account service read the grid user behind 1024's fault"
        );
        assert!(no_account.installed());

        let (neither, _) = seeded(Seeded::default(), false, false, false);
        assert!(
            !neither.installed(),
            "a reach with no client read as installed, which would install a reach that \
             answers false on every job"
        );
        assert_eq!(neither.owner_name(SCOPE, GROUP, GROUP).await, None);
        assert_eq!(neither.owner_name(SCOPE, OWNER, GROUP).await, None);
    }

    /// An empty account URI is not installed, as
    /// [`LaneAccountNames::new`](crate::grid::LaneAccountNames::new) reads it:
    /// the region has the pin's null `World.UserAccountService` at 1024 and
    /// spends no request on it. A URI is installed and the reach reads as
    /// installed beside it.
    #[test]
    fn an_empty_account_uri_installs_no_leg() {
        let home = GridHome::default();
        let none = OwnerNameReach::new(None, Some(""), GRID_USER_URI, &home);
        assert!(
            !none.installed(),
            "an empty account URI installed a leg, which would spend a request on no service"
        );
        assert!(
            none.grid_user.is_none(),
            "an empty account URI installed the grid user leg behind 1024's fault"
        );

        let uri = OwnerNameReach::new(None, Some(ACCOUNT_URI), GRID_USER_URI, &home);
        assert!(uri.installed(), "a set account URI installed no leg");
        assert!(
            uri.grid_user.is_some(),
            "a set account URI installed no grid user leg beside it"
        );
    }

    /// The grid user leg's own gate, and the one place it is installed: behind
    /// the account leg, so a reach with no account service holds none — the pin
    /// never reaches 1045 on such a region, because 1024's unguarded read faults
    /// first and [TB426](../../../docs/tranquillity-bugs/tb426-getuser-reads-the-account-service-unguarded.md)
    /// records it. A set URI installs the leg beside a set account URI.
    ///
    /// Both URIs are required or optional in a shipped config already
    /// (`config.rs` 934 requires the grid user's and leaves the account's), so
    /// what this pins is the reach's own gating and not a region the start runs.
    #[test]
    fn an_empty_grid_user_uri_installs_no_leg() {
        let home = GridHome::default();
        let account_only = OwnerNameReach::new(None, Some(ACCOUNT_URI), "", &home);
        assert!(account_only.installed());
        assert!(
            account_only.grid_user.is_none(),
            "an empty grid user URI installed a leg that can never answer"
        );

        let both = OwnerNameReach::new(None, Some(ACCOUNT_URI), GRID_USER_URI, &home);
        assert!(
            both.grid_user.is_some(),
            "a set grid user URI installed no leg behind the account's"
        );

        let no_account = OwnerNameReach::new(None, None, GRID_USER_URI, &home);
        assert!(
            no_account.grid_user.is_none(),
            "a reach with no account service installed the grid user leg behind 1024's fault"
        );
    }

    /// The groups leg's own gate, both sides of it: `SceneObjectGroup.cs` 6980's
    /// `groups is not null`, which the pin's `AddRegion` (100-108) reads off
    /// `m_Enabled` and `Initialise` sets once `Init` completes (84-85). A
    /// connector that answered no setup gate installs no leg — it answers
    /// `group_record` with `None` and spends no request, so a leg built on one
    /// could never answer, and keeping it would make `installed` true for every
    /// region and leave the start's guard a formality. A connector that did
    /// answer installs one.
    ///
    /// Both sides are in one test because a registered-only half would pass for
    /// the wrong reason: the shipped default is unregistered, so without the
    /// first half the second proves nothing about the gate. The remote
    /// connector's gates are configuration alone — `from_config` builds its
    /// source and opens no connection — so neither side needs a service behind
    /// it.
    #[test]
    fn a_groups_connector_installs_its_leg_only_when_it_answered_its_gates() {
        let home = GridHome::default();
        let shipped = GroupsClient::default();
        assert!(
            !shipped.registered(),
            "the shipped default read as a connector that answered its setup gates"
        );
        assert!(
            !OwnerNameReach::new(Some(&shipped), None, "", &home).installed(),
            "an unregistered groups connector installed a leg that can never answer"
        );

        let config = ferroan_config::Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
             ServicesConnectorModule=Groups Remote Service Connector\n\
             GroupsServerURI=http://127.0.0.1:9000/\n",
        )
        .expect("the remote groups configuration parses");
        let groups = GroupsClient::from_config(&config).expect("the connector answered its gates");
        assert!(
            groups.registered(),
            "the configuration produced no registered connector, so the assertion \
             below would pass for the wrong reason"
        );
        assert!(
            OwnerNameReach::new(Some(&groups), None, "", &home).installed(),
            "a registered groups connector installed no leg"
        );
    }

    /// [`SYSTEM_USERS`] holds the pin's two literals and the pin's two pairs.
    ///
    /// The ids are anchored against the strings the pin writes rather than
    /// against this file's own constants, because a typed integer is the one part
    /// of `MR_OPEN_SIM` a reader cannot check by eye: `Constants.cs` 84 spells it
    /// as a string and 85 parses it, and `Uuid::from_u128` has to read the same
    /// big-endian integer. The pairs are anchored against 1346-1347's arguments
    /// joined the way 402 joins them, so the text a report prints comes from the
    /// pin's two lines and not from a transcription of them.
    #[test]
    fn the_two_seeded_ids_are_the_pins_own_literals() {
        assert_eq!(
            SYSTEM_USERS.len(),
            2,
            "Init seeds two ids and no more (1346-1347)"
        );
        assert_eq!(
            SYSTEM_USERS[0].0.to_string(),
            "00000000-0000-0000-0000-000000000000",
            "the first seeded id is not 1346's UUID.Zero argument"
        );
        assert_eq!(
            SYSTEM_USERS[1].0.to_string(),
            "11111111-1111-0000-0000-000100bba000",
            "the second seeded id is not Constants.m_MrOpenSimIDString (Constants.cs 84)"
        );
        assert_eq!(
            system_user_name(SYSTEM_USERS[0].0),
            Some(("Unknown", "User")),
            "1346's pair did not come back"
        );
        assert_eq!(
            system_user_name(SYSTEM_USERS[1].0),
            Some(("Mr", "Opensim")),
            "1347's pair did not come back"
        );
        // 402's join, and the text both reports' Owner row and the text box's
        // last name carry.
        assert_eq!(
            system_user_name(Uuid::nil()).map(|(first, last)| format!("{first} {last}")),
            Some("Unknown User".to_owned()),
            "1346's pair does not join to the text the pin prints"
        );
        assert_eq!(
            system_user_name(MR_OPEN_SIM).map(|(first, last)| format!("{first} {last}")),
            Some("Mr Opensim".to_owned()),
            "1347's pair does not join to the text the pin prints"
        );
        assert_eq!(
            system_user_name(OWNER),
            None,
            "a resident of this grid read as one of the two permanent ids"
        );
    }

    /// The two permanent entries answer a reach holding **no** leg, which is the
    /// shape that makes them worth having in the lookup and not in the console:
    /// 1003-1006 returns at 1006 before 1024's unguarded account read, so the
    /// pin has an answer for these two ids on a region whose account service is
    /// null (TB426) and has none for any other. `installed` is false here, so a
    /// fix that lived behind a service gate would read as a miss.
    #[tokio::test]
    async fn the_two_seeded_ids_answer_a_reach_holding_no_leg() {
        let (reach, seed) = seeded(Seeded::default(), false, false, false);
        assert!(
            !reach.installed(),
            "the leg-less reach read as installed, so this test would not witness \
             the no-service shape"
        );

        for (id, expected) in [
            (Uuid::nil(), ("Unknown", "User")),
            (MR_OPEN_SIM, ("Mr", "Opensim")),
        ] {
            assert_eq!(
                reach.resident_name(SCOPE, id).await,
                Some((expected.0.to_owned(), expected.1.to_owned())),
                "the permanent entry for {id} did not answer a reach with no service"
            );
        }
        assert_eq!(
            seed.account_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "1003-1006 was not in front of 1024"
        );
        assert_eq!(
            seed.grid_user_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the grid user leg was read for an id the cache answers"
        );
    }

    /// An id no entry holds still reads the services and still answers false on a
    /// leg-less reach: the two entries are two ids and not a rule that every
    /// parcel is owned by one of them. The first half is the account leg still
    /// running for an ordinary resident, and the second is TB426's region
    /// unchanged — no account service, no answer, and the caller's own miss text.
    #[tokio::test]
    async fn an_id_no_entry_holds_still_reads_the_services() {
        let seed = Seeded {
            account: Some(("Nora".to_owned(), "Present".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, false, true, false);

        assert_eq!(
            reach.resident_name(SCOPE, OWNER).await,
            Some(("Nora".to_owned(), "Present".to_owned())),
            "the account leg stopped answering an ordinary resident"
        );
        assert_eq!(
            seed.account_calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "the account service was not read for an id no entry holds"
        );

        let (bare, _) = seeded(Seeded::default(), false, false, false);
        assert_eq!(
            bare.resident_name(SCOPE, OWNER).await,
            None,
            "a leg-less reach answered a resident it holds no entry for"
        );
    }

    /// A both-nil root takes 6977's group leg and the permanent entries are not
    /// in front of it: `SceneObjectGroup.GetOwnerName` reaches `GetUserName` only
    /// from the `else`, so a root owned by nobody and in no group answers false
    /// on the pin even though `GetUserName(UUID.Zero)` would return `Unknown
    /// User`. This is the same precedence the two land reports hold at 2789 and
    /// 2820, and the one test that would read as a pass if the entries were
    /// consulted before the group leg.
    #[tokio::test]
    async fn a_both_nil_root_takes_the_group_leg_not_the_permanent_entries() {
        let (reach, seed) = seeded(Seeded::default(), false, false, false);

        assert_eq!(
            reach.owner_name(SCOPE, Uuid::nil(), Uuid::nil()).await,
            None,
            "6977's group leg was not taken for a both-nil root"
        );
        assert_eq!(
            seed.account_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the individual leg was read for a both-nil root"
        );
    }
}
