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
//   Addons/OpenSim.Addons.Groups/Service/GroupsService.cs
//     250-300, 302-383, 466-482, 699-724, 748-843, 897-922,
//     1074-1097, 1099-1136, 1164-1186, 1188-1216, 1269-1277
//     106-248, 385-465, 484-590, 591-605, 607-698, 845-896, 946-1161,
//     1231-1259, 1264-1364
//   Addons/OpenSim.Addons.Groups/Service/GroupRules.cs
//   Addons/OpenSim.Addons.Groups/GroupsExtendedData.cs (`GroupInviteInfo`,
//     the record `GetAgentToGroupInvite` answers)
//   Source/OpenSim.Framework/GroupData.cs (the record structs the seven
//     read types mirror: `GroupRecord`, `GroupMembershipData`,
//     `GroupMembersData`, `GroupRolesData`, `GroupRoleMembersData`,
//     `GroupBanData` and `GroupNoticeData`)
//   Source/OpenSim.Framework/Util.cs (`UnixTimeSinceEpoch` 1143-1147,
//     `ParseUniversalUserIdentifier` 4333-4340: the seconds the ban and notice
//     rows carry and the universal-identifier head the three hypergrid lookups
//     retry with)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The Groups V2 service: `GroupsService`'s read half (Q33d) and its writes
//! (Q33e, P1.10e) over the store.
//!
//! Every method here follows one named C# method and answers what it answers.
//! Where the C# throws — a `new UUID(string)` on text that is not an id, an
//! `Int32.Parse` on text that is not a number, a `Data["Key"]` the row does not
//! carry — this answers [`GroupsError::Row`], because
//! `GroupsServiceRobustConnector.Dispatch` catches the exception and answers
//! the failure document (`GroupsServiceRobustConnector.cs` 245-250). The
//! handler turns either kind of error into that document.
//!
//! Of the two parts of `GroupsService.cs` 106-167 that are not service behavior
//! over the wire, the `groups import flotsam` console command
//! (`RegisterImportCommand` 119-148, whose `FlotsamGroupsImport` is a row of
//! its own) is still not ported, and `docs/found/Q33e.md` records it. The
//! 24-hour cleanup timer (150-165) is ported as of Q824: `cleanup.rs` runs the
//! two statements the stores carry as `delete_old_notices` and
//! `delete_old_invites`, and [`GroupsService::start_cleanup`] is what
//! `groups/open.rs` starts on the service it builds.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use uuid::Uuid;

use super::backend::GroupsStoreBackend;
use super::cleanup::{CLEANUP_INTERVAL, Cleanup};
use super::model::{
    BanData, GroupData, InvitationData, MembershipData, NoticeData, PrincipalData, RoleData,
    RoleMembershipData, omv_uuid_ctor, parse_u64,
};
use super::rules::{self, MEMBER_VISIBLE, owner_role_of, powers_of};
use super::store::StoreError;
use crate::dotnet;
use crate::griduser::{GridUser, GridUserStore};

/// `groups.reply-rows`: rows in one groups reply. The pin has no cap.
pub const REPLY_ROWS: usize = 4096;

/// `groups.notice-list-rows`: the notices one `GETNOTICES` reply answers before
/// Ferroan keeps its newest and reports the hit (Q824). The pin has no cap —
/// `GetGroupNotices` answers every notice `RetrieveNotices` returned, in the
/// order the store gave it — so this is the one groups reply that answers past
/// its bound instead of failing, and the reason it is not [`REPLY_ROWS`]: one
/// id carries one kind and one action, and this one is soft and truncates.
const NOTICE_ROWS: usize = 4096;

/// `UUID.Zero.ToString()`, which `GetGroupMembers` 328 compares the requester
/// with to decide whether to check visibility.
const ZERO_AGENT: &str = "00000000-0000-0000-0000-000000000000";

/// What a Groups V2 read can fail on: a store error, a grid-user store error,
/// or a row the pin's own code would have thrown on.
#[derive(Debug, thiserror::Error)]
pub enum GroupsError {
    #[error("groups store: {0}")]
    Store(#[from] StoreError),
    #[error("grid user store: {0}")]
    GridUser(#[from] crate::griduser::StoreError),
    #[error("groups reply: {0}")]
    Row(String),
}

/// `ExtendedGroupRecord` as `_GroupDataToRecord` (1164-1186) builds it.
/// `founder_uui` is always empty: nothing in the read path assigns it, and
/// `GroupsDataUtils.GroupRecord` renders the null as `""`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRecord {
    pub allow_publish: bool,
    pub charter: String,
    pub founder_id: Uuid,
    pub founder_uui: String,
    pub group_id: Uuid,
    pub group_name: String,
    pub group_picture: Uuid,
    pub mature_publish: bool,
    pub membership_fee: i32,
    pub open_enrollment: bool,
    pub owner_role_id: Uuid,
    pub service_location: String,
    pub show_in_list: bool,
    pub member_count: i32,
    pub role_count: i32,
}

/// `ExtendedGroupMembershipData` as `MembershipOf` (783-815) builds it.
/// `group_title` is empty when the selected role is not among the group's
/// roles, because the C# assigns it only inside that branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipRecord {
    pub accept_notices: bool,
    pub access_token: String,
    pub active: bool,
    pub active_role: Uuid,
    pub allow_publish: bool,
    pub charter: String,
    pub contribution: i32,
    pub founder_id: Uuid,
    pub group_id: Uuid,
    pub group_name: String,
    pub group_picture: Uuid,
    pub group_powers: u64,
    pub group_title: String,
    pub list_in_profile: bool,
    pub mature_publish: bool,
    pub membership_fee: i32,
    pub open_enrollment: bool,
    pub show_in_list: bool,
}

/// `ExtendedGroupMembersData` as `GetGroupMembers` (339-377) builds it.
/// `access_token` is always empty: that method never assigns it.
/// `online_status` and `title` are empty when the grid-user store has no row
/// for the member, or the role the member selected is not a visible one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRecord {
    pub accept_notices: bool,
    pub access_token: String,
    pub agent_id: String,
    pub agent_powers: u64,
    pub contribution: i32,
    pub is_owner: bool,
    pub list_in_profile: bool,
    pub online_status: String,
    pub title: String,
}

/// `GroupRolesData`. `_GetGroupRoles` (1074-1097) fills all six fields;
/// `GetAgentGroupRoles` (699-724) fills four and leaves `description` empty
/// and `members` zero, as the C# struct's defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRecord {
    pub description: String,
    pub members: i32,
    pub name: String,
    pub powers: u64,
    pub role_id: Uuid,
    pub title: String,
}

/// `ExtendedGroupRoleMembersData` as `_GetGroupRoleMembers` (1099-1136) builds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleMemberRecord {
    pub role_id: Uuid,
    pub member_id: String,
}

/// `ExtendedGroupNoticeData` as `_NoticeDataToData` (1198-1216) builds it. The
/// four attachment fields keep their defaults unless the notice has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeRecord {
    pub notice_id: Uuid,
    pub timestamp: u32,
    pub from_name: String,
    pub subject: String,
    pub has_attachment: bool,
    pub attachment_item_id: Uuid,
    pub attachment_name: String,
    pub attachment_type: u8,
    pub attachment_owner_id: String,
}

/// `GroupNoticeInfo`: the notice record plus the two fields
/// `_NoticeDataToInfo` (1188-1196) adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeInfo {
    pub record: NoticeRecord,
    pub group_id: Uuid,
    pub message: String,
}

/// `DirGroupsReplyData` as `FindGroups` (264-300) builds it. `search_order` is
/// never assigned, so it is always the C# default `0f`, which renders as `0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindHit {
    pub group_id: Uuid,
    pub group_name: String,
    pub members: i32,
}

/// The two ban fields `HandleGetBans` (`GroupsServiceRobustConnector.cs`
/// 549-553) reads out of a `BanData`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanRecord {
    pub agent_id: String,
    pub ban_time: String,
}

/// `GroupInviteInfo` as `GetAgentToGroupInvite` (591-605) builds it: the
/// stored row's four declared fields, and nothing the `Data` dictionary
/// carries — the invite's `TMStamp` is a column of its own and no form reads
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteInfo {
    pub invite_id: Uuid,
    pub group_id: Uuid,
    pub role_id: Uuid,
    pub agent_id: String,
}

/// `GroupsService.MaxBans` (1266): the most bans a group keeps, "as SL's ban
/// list does". `BanAgents` enforces it at 1303 and Ferroan reports the hit
/// under `groups.max-bans` (`docs/LIMITS.md`), keeping the pin's own shape:
/// the loop stops adding and answers whatever it stored.
pub const MAX_BANS: usize = 500;

/// `GroupsService.DefaultEveryonePowers` (44-51): `AllowSetHome |
/// Accountable | JoinChat | AllowVoiceChat | ReceiveNotices | StartProposal |
/// VoteOnProposal`. The value is the sum of those OpenMetaverse `GroupPowers`
/// bits, read out of the `UtopiaSkye.OpenMetaverse` 1.2.9 assembly the pin
/// ships (`docs/found/Q33e.md` records the dump); `CreateGroup` stores it as
/// the new group's Everyone role, and the recorded rows of the
/// `putgroup add` steps pin the sum.
pub const DEFAULT_EVERYONE_POWERS: u64 = 62_672_565_501_952;

/// `GroupsService.OfficersPowers` (53-87): `DefaultEveryonePowers` plus
/// `AllowFly | AllowLandmark | AllowRez | AssignMemberLimited | ChangeIdentity
/// | ChangeMedia | ChangeOptions | DeedObject | Eject | FindPlaces | Invite |
/// LandChangeIdentity | LandDeed | LandDivideJoin | LandEdit |
/// AllowEnvironment | LandEjectAndFreeze | LandGardening | LandManageAllowed
/// | LandManageBanned | LandManagePasses | LandOptions | LandRelease |
/// LandSetSale | MemberVisible | ModerateChat | ObjectManipulate |
/// ObjectSetForSale | ReturnGroupOwned | ReturnGroupSet | ReturnNonGroup |
/// RoleProperties | SendNotices | SetLandingPoint`. The same dump and the same
/// recorded rows pin it.
pub const OFFICERS_POWERS: u64 = 560_750_921_775_310;

/// `GroupsService.OwnerPowers` (89-100): `OfficersPowers` plus `Accountable
/// | AllowEditLand | AssignMember | ChangeActions | CreateRole | DeleteRole |
/// ExperienceAdmin | ExperienceCreator | GroupBanAccess | HostEvent |
/// RemoveMember` — every bit but `None`, so the owners role answers
/// [`super::rules::ALL_POWERS`] through `GroupRules.PowersOf` whatever the
/// stored mask, as the seed's zero-mask Owners roles already show.
pub const OWNER_POWERS: u64 = 4_503_599_627_370_494;

impl BanData {
    /// `b.Data.TryGetValue("BanTime", out t) ? t : "0"` (552).
    pub fn record(&self) -> BanRecord {
        BanRecord {
            agent_id: self.principal_id.clone(),
            ban_time: self
                .data
                .get("BanTime")
                .cloned()
                .unwrap_or_else(|| "0".to_string()),
        }
    }
}

/// The Groups V2 service: the groups store and the grid-user store
/// `GetGroupMembers` reads online status from (`GroupsServiceBase.cs` 36-37,
/// 84-90). The connector loads its own `IGridUserData` plugin instance, so
/// this is a second pool over the same database, as in Robust.
pub struct GroupsService {
    store: Arc<GroupsStoreBackend>,
    griduser: GridUserStore,
    groups_closer: ferroan_db::PoolCloser,
    user_closer: ferroan_db::PoolCloser,
    /// The retention pass `groups/open.rs` starts and nothing else does. `None`
    /// on a service a test builds, so no test leaks a task and no test's
    /// database is written to by a timer it did not ask for.
    cleanup: Option<Cleanup>,
}

impl GroupsService {
    pub fn new(store: GroupsStoreBackend, griduser: GridUserStore) -> Self {
        let groups_closer = store.closer();
        let user_closer = griduser.closer();
        Self {
            store: Arc::new(store),
            griduser,
            groups_closer,
            user_closer,
            cleanup: None,
        }
    }

    /// `GroupsService.cs` 150-165: start the once-a-day retention pass.
    ///
    /// Only `groups/open.rs` calls this. The pin starts its timer in the
    /// constructor a connector runs, and that constructor is what
    /// [`GroupsService::new`] plus this stands in for, so a service a test
    /// builds from two pools has no timer and no task.
    pub fn start_cleanup(self) -> Self {
        self.start_cleanup_after(CLEANUP_INTERVAL)
    }

    /// The pass on an interval the caller names, so a test watches one run
    /// instead of a day. [`GroupsService::start_cleanup`] is the production
    /// entry and names [`CLEANUP_INTERVAL`].
    pub(crate) fn start_cleanup_after(self, interval: Duration) -> Self {
        Self {
            cleanup: Some(Cleanup::start(Arc::clone(&self.store), interval)),
            ..self
        }
    }

    /// Close both pools this service opened. A test that opens a temporary
    /// database leaves no handle behind, which Windows removal needs
    /// (docs/TESTING.md). Closing a pool twice is harmless: the second close
    /// waits for a pool that already holds no connection.
    ///
    /// A retention pass is stopped before either pool, and waited for: the pass
    /// runs its two statements over the groups pool, and closing the pool under
    /// a statement that is still running would answer that statement with an
    /// error the pass would then log as a failure of the retention rather than
    /// as part of the shutdown.
    pub async fn close(&self) {
        if let Some(cleanup) = &self.cleanup {
            cleanup.stop().await;
        }
        self.groups_closer.clone().close().await;
        self.user_closer.clone().close().await;
    }

    /// Test-only: whether [`GroupsService::close`] stopped the retention pass
    /// this service started. `false` both for a stopped pass and for a service
    /// with none, which is the answer a test that started no pass should read.
    ///
    /// The store cannot answer this. `close` stops the pass and then closes the
    /// pool the pass runs over, and a statement against a closed pool fails, so
    /// rows a leaked pass would have taken look untouched either way; the task
    /// handle is what is left to read.
    #[cfg(test)]
    pub(crate) fn retention_pass_stopped(&self) -> bool {
        self.cleanup
            .as_ref()
            .is_some_and(|cleanup| cleanup.stopped())
    }

    /// Test-only: whether this service carries a retention pass at all, which
    /// is what tells the open in `groups/open.rs` from a service a test built
    /// by hand. [`GroupsService::retention_pass_stopped`] answers `false` for
    /// both, so it alone cannot witness that the production open starts the
    /// pass; the pair is what a test reads to tell an attached pass that is
    /// running from one that was never attached.
    #[cfg(test)]
    pub(crate) fn retention_pass_attached(&self) -> bool {
        self.cleanup.is_some()
    }

    pub fn store(&self) -> &GroupsStoreBackend {
        &self.store
    }

    /// The groups pool's occupancy, for the Robust status readout. The
    /// grid-user pool this service opens is reported by the `GridUserService`
    /// entry when that service is mounted, and is not counted here.
    pub(crate) fn pool_occupancy(&self) -> (u32, u32) {
        self.store.pool_occupancy()
    }

    /// `GetGroupRecord(RequestingAgentID, GroupID)` (250-255).
    pub async fn group_by_id(&self, group_id: Uuid) -> Result<Option<GroupRecord>, GroupsError> {
        let data = self.store.retrieve_group(group_id).await?;
        self.group_record(data).await
    }

    /// `GetGroupRecord(RequestingAgentID, GroupName)` (257-262).
    pub async fn group_by_name(&self, name: &str) -> Result<Option<GroupRecord>, GroupsError> {
        let data = self.store.retrieve_group_by_name(name).await?;
        self.group_record(data).await
    }

    /// `_GroupDataToRecord` (1164-1186), including its `MemberCount` and
    /// `RoleCount` reads.
    async fn group_record(
        &self,
        data: Option<GroupData>,
    ) -> Result<Option<GroupRecord>, GroupsError> {
        let Some(data) = data else { return Ok(None) };
        let group_id = data.group_id;
        Ok(Some(GroupRecord {
            allow_publish: flag(&data.data, "AllowPublish")?,
            charter: text(&data.data, "Charter")?.to_string(),
            founder_id: uuid(&data.data, "FounderID")?,
            founder_uui: String::new(),
            group_id,
            group_name: text(&data.data, "Name")?.to_string(),
            group_picture: uuid(&data.data, "InsigniaID")?,
            mature_publish: flag(&data.data, "MaturePublish")?,
            membership_fee: int32(&data.data, "MembershipFee")?,
            open_enrollment: flag(&data.data, "OpenEnrollment")?,
            owner_role_id: uuid(&data.data, "OwnerRoleID")?,
            service_location: text(&data.data, "Location")?.to_string(),
            show_in_list: flag(&data.data, "ShowInList")?,
            member_count: count(self.store.member_count(group_id).await?)?,
            role_count: count(self.store.role_count(group_id).await?)?,
        }))
    }

    /// `FindGroups` (264-300): the listed groups whose text matches, minus the
    /// proxies and the groups with no member, and minus a row with no `Name`.
    pub async fn find_groups(&self, search: &str) -> Result<Vec<FindHit>, GroupsError> {
        let rows = bound(self.store.retrieve_groups(search).await?, "find-groups")?;
        let mut hits = Vec::new();
        for data in rows {
            // Don't list group proxies.
            if data
                .data
                .get("Location")
                .is_some_and(|text| !text.is_empty())
            {
                continue;
            }
            let members = count(self.store.member_count(data.group_id).await?)?;
            if members == 0 {
                continue;
            }
            let Some(name) = data.data.get("Name") else {
                tracing::debug!("[Groups]: Key Name not found");
                continue;
            };
            hits.push(FindHit {
                group_id: data.group_id,
                group_name: name.clone(),
                members,
            });
        }
        bound_rows(hits.len(), "find-groups")?;
        Ok(hits)
    }

    /// `GetGroupMembers` (302-380): a fixed number of statements whatever the
    /// group's size, with the visibility filter an outsider's request gets, and
    /// with no cap of the service's on how many members it answers (Q824).
    pub async fn group_members(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
    ) -> Result<Vec<MemberRecord>, GroupsError> {
        let Some(group) = self.store.retrieve_group(group_id).await? else {
            return Ok(Vec::new());
        };
        let roles = self.store.retrieve_roles(group_id).await?;
        // `RetrieveRoles` answering null means something is wrong with this
        // group; the Ferroan store answers an empty set instead, which the
        // membership read below refuses the same way.
        //
        // The member list carries no count of the service's (Q824): the pin
        // answers every member of the group, and the two store bounds that do
        // reach this read are `groups.store-rows` and `groups.store-row-bytes`.
        let members = self.store.retrieve_members(group_id).await?;
        if members.is_empty() {
            return Ok(Vec::new());
        }

        // The owners role is the one the group names, whatever its stored powers.
        let owner_role_id = owner_role_of(Some(&group));
        let all_roles: Vec<RoleData> = roles.clone();

        // Check visibility? When we don't want to check visibility, we pass it
        // "all" as the requestingAgentID. A requester outside the group sees
        // only the titles of roles whose members are visible.
        let check_visibility = requesting_agent_id != ZERO_AGENT;
        let mut visible = roles;
        if check_visibility
            && !members
                .iter()
                .any(|row| same_principal(&row.principal_id, requesting_agent_id))
        {
            visible = retain_visible(visible)?;
        }

        // `ToLookup(r => r.PrincipalID, StringComparer.OrdinalIgnoreCase)`, whose
        // key is `id_key` below and not Rust's Unicode `to_lowercase`: the two
        // disagree on a principal id outside ASCII, and the pin's comparer does
        // not fold the pairs Unicode folding would merge.
        let mut held_by: BTreeMap<String, Vec<RoleMembershipData>> = BTreeMap::new();
        for entry in self.store.retrieve_roles_members(group_id).await? {
            held_by
                .entry(id_key(&entry.principal_id))
                .or_default()
                .push(entry);
        }

        let ids: Vec<String> = members.iter().map(|row| row.principal_id.clone()).collect();
        let mut grid_users: BTreeMap<String, GridUser> = BTreeMap::new();
        for user in self.griduser.get_many(&ids).await? {
            grid_users.entry(id_key(&user.user_id)).or_insert(user);
        }

        let mut out = Vec::with_capacity(members.len());
        for row in &members {
            let held: Vec<RoleMembershipData> = held_by
                .get(&id_key(&row.principal_id))
                .cloned()
                .unwrap_or_default();

            let mut record = MemberRecord {
                accept_notices: false,
                access_token: String::new(),
                agent_id: row.principal_id.clone(),
                agent_powers: 0,
                contribution: 0,
                is_owner: false,
                list_in_profile: false,
                online_status: String::new(),
                title: String::new(),
            };

            // What's this person's current role in the group?
            let selected_role = uuid(&row.data, "SelectedRoleID")?;
            if let Some(selected) = visible.iter().find(|role| role.role_id == selected_role) {
                record.title = text(&selected.data, "Title")?.to_string();
            }
            // A member's powers are those of every role they hold, not only the
            // one whose title they show.
            record.agent_powers = powers_of(&held, &all_roles, owner_role_id);

            record.accept_notices = row
                .data
                .get("AcceptNotices")
                .is_some_and(|value| value == "1");
            record.contribution = int32(&row.data, "Contribution")?;
            record.list_in_profile = row
                .data
                .get("ListInProfile")
                .is_some_and(|value| value == "1");

            if let Some(user) = grid_users.get(&id_key(&row.principal_id)) {
                record.online_status = online_status(user)?;
            }

            // Is this person an owner of the group?
            record.is_owner =
                !owner_role_id.is_nil() && held.iter().any(|entry| entry.role_id == owner_role_id);

            out.push(record);
        }
        Ok(out)
    }

    /// `GetGroupRoles` (466-470) through `_GetGroupRoles` (1074-1097).
    pub async fn group_roles(&self, group_id: Uuid) -> Result<Vec<RoleRecord>, GroupsError> {
        let rows = bound(self.store.retrieve_roles(group_id).await?, "group-roles")?;
        let mut out = Vec::with_capacity(rows.len());
        for role in rows {
            out.push(RoleRecord {
                description: text(&role.data, "Description")?.to_string(),
                members: count(self.store.role_member_count(group_id, role.role_id).await?)?,
                name: text(&role.data, "Name")?.to_string(),
                powers: u64_value(&role.data, "Powers")?,
                role_id: role.role_id,
                title: text(&role.data, "Title")?.to_string(),
            });
        }
        bound_rows(out.len(), "group-roles")?;
        Ok(out)
    }

    /// `GetGroupRoleMembers` (472-482) through `_GetGroupRoleMembers`
    /// (1099-1136): an outsider sees only the members of a visible role, and
    /// the list carries no cap of the service's (Q824).
    pub async fn group_role_members(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
    ) -> Result<Vec<RoleMemberRecord>, GroupsError> {
        let in_group = self
            .store
            .retrieve_member(group_id, requesting_agent_id)
            .await?
            .is_some();

        // Is the requester a member of the group? An outsider reads only the
        // visible roles, and an empty role list answers no rows at all.
        let mut visible: Vec<Uuid> = Vec::new();
        if !in_group {
            let roles = bound(self.store.retrieve_roles(group_id).await?, "role-members")?;
            if roles.is_empty() {
                return Ok(Vec::new());
            }
            visible = retain_visible(roles)?
                .into_iter()
                .map(|role| role.role_id)
                .collect();
        }

        // The role-member list carries no count of the service's (Q824), so a
        // group whose members each hold two roles answers all of it; the store's
        // two bounds are what a very large group meets.
        let rows = self.store.retrieve_roles_members(group_id).await?;
        let mut out = Vec::with_capacity(rows.len());
        for entry in rows {
            if !in_group && !visible.contains(&entry.role_id) {
                continue;
            }
            out.push(RoleMemberRecord {
                role_id: entry.role_id,
                member_id: entry.principal_id,
            });
        }
        Ok(out)
    }

    /// `GetAgentGroupRoles` (699-724): the roles one avatar holds, without the
    /// description and the member count `_GetGroupRoles` reads.
    pub async fn agent_roles(
        &self,
        agent_id: &str,
        group_id: Uuid,
    ) -> Result<Vec<RoleRecord>, GroupsError> {
        let held = bound(
            self.store.retrieve_member_roles(group_id, agent_id).await?,
            "agent-roles",
        )?;
        let mut out = Vec::with_capacity(held.len());
        for entry in held {
            let Some(role) = self.store.retrieve_role(group_id, entry.role_id).await? else {
                // hippos
                continue;
            };
            out.push(RoleRecord {
                description: String::new(),
                members: 0,
                name: text(&role.data, "Name")?.to_string(),
                powers: u64_value(&role.data, "Powers")?,
                role_id: role.role_id,
                title: text(&role.data, "Title")?.to_string(),
            });
        }
        bound_rows(out.len(), "agent-roles")?;
        Ok(out)
    }

    /// `GetAgentActiveMembership` (748-756): the principal's active group, then
    /// that group's membership of the agent.
    pub async fn active_membership(
        &self,
        agent_id: &str,
    ) -> Result<Option<MembershipRecord>, GroupsError> {
        let Some(principal) = self.store.retrieve_principal(agent_id).await? else {
            return Ok(None);
        };
        self.membership(agent_id, principal.active_group_id).await
    }

    /// `GetAgentGroupMembership` (758-780).
    pub async fn membership(
        &self,
        agent_id: &str,
        group_id: Uuid,
    ) -> Result<Option<MembershipRecord>, GroupsError> {
        let Some(group) = self.store.retrieve_group(group_id).await? else {
            return Ok(None);
        };
        let Some(member) = self.store.retrieve_member(group.group_id, agent_id).await? else {
            return Ok(None);
        };
        let roles = self.store.retrieve_roles(group.group_id).await?;
        let held = self
            .store
            .retrieve_member_roles(group.group_id, agent_id)
            .await?;
        Ok(Some(self.membership_of(&group, &member, &roles, &held)?))
    }

    /// `GetAgentGroupMemberships` (817-843): four statements whatever the
    /// number of groups.
    pub async fn memberships(&self, agent_id: &str) -> Result<Vec<MembershipRecord>, GroupsError> {
        let rows = bound(
            self.store.retrieve_memberships(agent_id).await?,
            "memberships",
        )?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let mut ids: Vec<Uuid> = Vec::new();
        for row in &rows {
            if !ids.contains(&row.group_id) {
                ids.push(row.group_id);
            }
        }
        let mut groups: BTreeMap<Uuid, GroupData> = BTreeMap::new();
        for group in self.store.retrieve_groups_by_id(&ids).await? {
            groups.entry(group.group_id).or_insert(group);
        }
        let mut roles: BTreeMap<Uuid, Vec<RoleData>> = BTreeMap::new();
        for role in self.store.retrieve_roles_of_groups(&ids).await? {
            roles.entry(role.group_id).or_default().push(role);
        }
        let mut held: BTreeMap<Uuid, Vec<RoleMembershipData>> = BTreeMap::new();
        for entry in self.store.retrieve_principal_roles(agent_id).await? {
            if !same_principal(&entry.principal_id, agent_id) {
                continue;
            }
            held.entry(entry.group_id).or_default().push(entry);
        }

        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let Some(group) = groups.get(&row.group_id) else {
                continue;
            };
            let empty: Vec<RoleData> = Vec::new();
            let no_roles: Vec<RoleMembershipData> = Vec::new();
            out.push(self.membership_of(
                group,
                row,
                roles.get(&row.group_id).unwrap_or(&empty),
                held.get(&row.group_id).unwrap_or(&no_roles),
            )?);
        }
        bound_rows(out.len(), "memberships")?;
        Ok(out)
    }

    /// `MembershipOf` (783-815).
    fn membership_of(
        &self,
        group: &GroupData,
        member: &MembershipData,
        group_roles: &[RoleData],
        held: &[RoleMembershipData],
    ) -> Result<MembershipRecord, GroupsError> {
        let active_role_id = uuid(&member.data, "SelectedRoleID")?;
        let role = group_roles
            .iter()
            .find(|role| role.role_id == active_role_id);
        Ok(MembershipRecord {
            accept_notices: member
                .data
                .get("AcceptNotices")
                .is_some_and(|value| value == "1"),
            access_token: text(&member.data, "AccessToken")?.to_string(),
            active: true,
            active_role: active_role_id,
            allow_publish: flag(&group.data, "AllowPublish")?,
            charter: text(&group.data, "Charter")?.to_string(),
            contribution: int32(&member.data, "Contribution")?,
            founder_id: uuid(&group.data, "FounderID")?,
            // `new UUID(group.GroupID)` is the copy constructor, not a parse.
            group_id: group.group_id,
            group_name: text(&group.data, "Name")?.to_string(),
            group_picture: uuid(&group.data, "InsigniaID")?,
            // A member's powers are those of every role they hold, not only the
            // one whose title they show; owners have all.
            group_powers: if held.is_empty() {
                0
            } else {
                powers_of(held, group_roles, owner_role_of(Some(group)))
            },
            group_title: role
                .map(|role| role.data.get("Title").cloned().unwrap_or_default())
                .unwrap_or_default(),
            list_in_profile: member
                .data
                .get("ListInProfile")
                .is_some_and(|value| value == "1"),
            mature_publish: flag(&group.data, "MaturePublish")?,
            membership_fee: int32(&group.data, "MembershipFee")?,
            open_enrollment: flag(&group.data, "OpenEnrollment")?,
            show_in_list: flag(&group.data, "ShowInList")?,
        })
    }

    /// `GetGroupBans` (1269-1277): null unless the requester may manage them.
    pub async fn group_bans(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
    ) -> Result<Option<Vec<BanRecord>>, GroupsError> {
        let rules = rules::Rules::for_agent(&self.store, group_id, requesting_agent_id).await?;
        if !rules.can_manage_bans() {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at reading the bans of group {group_id} \
                 denied because of lack of permission"
            );
            return Ok(None);
        }
        let rows = bound(self.store.retrieve_bans(group_id).await?, "group-bans")?;
        let out: Vec<BanRecord> = rows.iter().map(BanData::record).collect();
        bound_rows(out.len(), "group-bans")?;
        Ok(Some(out))
    }

    /// `GetGroupNotice` (897-905).
    pub async fn notice(&self, notice_id: Uuid) -> Result<Option<NoticeInfo>, GroupsError> {
        let Some(data) = self.store.retrieve_notice(notice_id).await? else {
            return Ok(None);
        };
        Ok(Some(NoticeInfo {
            group_id: data.group_id,
            message: text(&data.data, "Message")?.to_string(),
            record: notice_record(&data)?,
        }))
    }

    /// `GetGroupNotices` (907-922), which answers the group's notices and, past
    /// [`NOTICE_ROWS`], the newest of them with a readout instead of the failure
    /// document the other five numbered reads answer (Q824).
    pub async fn notices(&self, group_id: Uuid) -> Result<Vec<NoticeRecord>, GroupsError> {
        let rows = self.store.retrieve_notices(group_id).await?;
        let mut out = Vec::with_capacity(rows.len());
        for data in &rows {
            out.push(notice_record(data)?);
        }
        if out.len() <= NOTICE_ROWS {
            return Ok(out);
        }
        let observed = out.len();
        let kept = newest_notices(out, NOTICE_ROWS);
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: ferroan_diag::GROUPS_NOTICE_LIST_ROWS,
            kind: ferroan_diag::Kind::Soft,
            configured: NOTICE_ROWS as u64,
            observed: observed as u64,
            action: ferroan_diag::Action::Truncate,
            route: "group-notices",
            agent_id: None,
        });
        Ok(kept)
    }

    // ------------------------------------------------------------ the writes
    //
    // The eleven `POST /groups` write methods of P1.10e and the service code
    // behind them. Every method follows one named C# method, the pin's debug
    // lines come across with it, and a C# throw — `UInt64.Parse`,
    // `new UUID(string)`, `Int32.Parse` — answers [`GroupsError::Row`], as the
    // read half's readers do, because `Dispatch` catches it and answers the
    // failure document.

    /// `CreateGroup` (169-215): a new group with its three roles and its
    /// founder, or the reason it was not created. The three random ids are the
    /// pin's `UUID.Random()` calls, and the fixture normalises them.
    ///
    /// The second `_AddAgentToGroup` call (212) is the pin's dead one: the
    /// first call (211) has already stored the founder's membership, and
    /// `_AddAgentToGroup` (973-975) returns on a membership that exists, so
    /// the founder never joins the Officers role. It is ported as written and
    /// TB331 records it.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_group(
        &self,
        requesting_agent_id: &str,
        name: &str,
        charter: &str,
        show_in_list: bool,
        insignia_id: Uuid,
        membership_fee: i32,
        open_enrollment: bool,
        allow_publish: bool,
        mature_publish: bool,
        founder_id: Uuid,
    ) -> Result<(Uuid, String), GroupsError> {
        // Check if the group already exists.
        if self.store.retrieve_group_by_name(name).await?.is_some() {
            return Ok((
                Uuid::nil(),
                "A group with that name already exists".to_string(),
            ));
        }

        let group_id = Uuid::new_v4();
        let owner_role_id = Uuid::new_v4();
        let officers_role_id = Uuid::new_v4();

        let mut data = BTreeMap::new();
        data.insert("Name".to_string(), name.to_string());
        data.insert("Charter".to_string(), charter.to_string());
        data.insert("InsigniaID".to_string(), insignia_id.to_string());
        data.insert("FounderID".to_string(), founder_id.to_string());
        data.insert("MembershipFee".to_string(), membership_fee.to_string());
        data.insert(
            "OpenEnrollment".to_string(),
            flag_text(open_enrollment).to_string(),
        );
        data.insert(
            "ShowInList".to_string(),
            flag_text(show_in_list).to_string(),
        );
        data.insert(
            "AllowPublish".to_string(),
            flag_text(allow_publish).to_string(),
        );
        data.insert(
            "MaturePublish".to_string(),
            flag_text(mature_publish).to_string(),
        );
        data.insert("OwnerRoleID".to_string(), owner_role_id.to_string());

        // `Location` is not one of the ten `Data` keys (184-195), so the
        // column keeps its default: the pin's `REPLACE INTO` names the columns
        // the statement carries and SQLite answers the default for the rest
        // (`SQLiteGenericTableHandler.Store` 247-285), as the Rust store's does.
        if !self
            .store
            .store_group(&GroupData { group_id, data })
            .await?
        {
            return Ok((Uuid::nil(), String::new()));
        }

        // Create Everyone role.
        self.add_or_update_group_role(
            requesting_agent_id,
            group_id,
            Uuid::nil(),
            "Everyone",
            "Everyone in the group is in the everyone role.",
            &format!("Member of {name}"),
            DEFAULT_EVERYONE_POWERS,
            true,
        )
        .await?;

        // Create Officers role.
        self.add_or_update_group_role(
            requesting_agent_id,
            group_id,
            officers_role_id,
            "Officers",
            "The officers of the group, with more powers than regular members.",
            &format!("Officer of {name}"),
            OFFICERS_POWERS,
            true,
        )
        .await?;

        // Create Owner role.
        self.add_or_update_group_role(
            requesting_agent_id,
            group_id,
            owner_role_id,
            "Owners",
            "Owners of the group",
            &format!("Owner of {name}"),
            OWNER_POWERS,
            true,
        )
        .await?;

        // Add founder to group. The second call is the pin's dead one and is
        // kept as written: the membership the first call stored makes it a
        // no-op (973-975), so the founder holds Everyone and Owners and not
        // Officers (TB331).
        self.add_agent_to_group_row(
            requesting_agent_id,
            &founder_id.to_string(),
            group_id,
            owner_role_id,
            "",
        )
        .await?;
        self.add_agent_to_group_row(
            requesting_agent_id,
            &founder_id.to_string(),
            group_id,
            officers_role_id,
            "",
        )
        .await?;

        Ok((group_id, String::new()))
    }

    /// `UpdateGroup` (217-248): each part of the settings by its own ability;
    /// a requester with neither may change nothing, and the row stays.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_group(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        charter: &str,
        show_in_list: bool,
        insignia_id: Uuid,
        membership_fee: i32,
        open_enrollment: bool,
        allow_publish: bool,
        mature_publish: bool,
    ) -> Result<(), GroupsError> {
        let Some(mut data) = self.store.retrieve_group(group_id).await? else {
            return Ok(());
        };

        // Each part of the settings by its own ability; the viewer sends them
        // all, whichever its user may change.
        let rules =
            super::rules::Rules::for_agent(&self.store, group_id, requesting_agent_id).await?;
        let (identity, enrollment) = rules.may_change_group();
        if !identity && !enrollment {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at updating group {group_id} denied \
                 because of lack of permission"
            );
            return Ok(());
        }

        data.group_id = group_id;
        if identity {
            data.data.insert("Charter".to_string(), charter.to_string());
            data.data.insert(
                "ShowInList".to_string(),
                flag_text(show_in_list).to_string(),
            );
            data.data
                .insert("InsigniaID".to_string(), insignia_id.to_string());
            data.data.insert(
                "AllowPublish".to_string(),
                flag_text(allow_publish).to_string(),
            );
            data.data.insert(
                "MaturePublish".to_string(),
                flag_text(mature_publish).to_string(),
            );
        }
        if enrollment {
            data.data
                .insert("MembershipFee".to_string(), membership_fee.to_string());
            data.data.insert(
                "OpenEnrollment".to_string(),
                flag_text(open_enrollment).to_string(),
            );
        }

        self.store.store_group(&data).await?;

        Ok(())
    }

    /// `AddGroupRole` (385-398): the pin's `reason` ("Insufficient permission
    /// to create role") has no reader — `HandlePutRole` discards it — so this
    /// answers the bool alone.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_group_role(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
        name: &str,
        description: &str,
        title: &str,
        powers: u64,
    ) -> Result<bool, GroupsError> {
        // check that the requesting agent has permissions to add role
        if !self
            .has_power(requesting_agent_id, group_id, super::rules::CREATE_ROLE)
            .await?
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at creating role in group {group_id} \
                 denied because of lack of permission"
            );
            return Ok(false);
        }

        self.add_or_update_group_role(
            requesting_agent_id,
            group_id,
            role_id,
            name,
            description,
            title,
            powers,
            true,
        )
        .await
    }

    /// `UpdateGroupRole` (400-432): a role's name, description and title need
    /// `RoleProperties`; its abilities need `ChangeActions`. The viewer sends
    /// the whole role, so what the requester may not change is kept as it is.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_group_role(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
        name: &str,
        description: &str,
        title: &str,
        powers: u64,
    ) -> Result<bool, GroupsError> {
        let rules =
            super::rules::Rules::for_agent(&self.store, group_id, requesting_agent_id).await?;
        let (properties, abilities) = rules.may_change_role();
        // `if (current == null || (!properties && !abilities))` (408): one test,
        // one log, one refusal.
        let current = match self.store.retrieve_role(group_id, role_id).await? {
            Some(current) if properties || abilities => current,
            _ => {
                tracing::debug!(
                    "[Groups]: ({requesting_agent_id}) Attempt at changing role in group {group_id} \
                     denied because of lack of permission"
                );
                return Ok(false);
            }
        };
        let mut name = name.to_string();
        let mut description = description.to_string();
        let mut title = title.to_string();
        let mut powers = powers;
        if !properties {
            name = text(&current.data, "Name")?.to_string();
            description = text(&current.data, "Description")?.to_string();
            title = text(&current.data, "Title")?.to_string();
        }
        if !abilities {
            powers = u64_value(&current.data, "Powers")?;
        }

        // SL (wiki Group): "Owners always have all available abilities in the
        // group", and "Owner and Everyone role are the only two roles which
        // can't be renamed". The owners-role branch re-reads the stored powers
        // whatever the request carried, as 425 does.
        if role_id == rules.owner_role_id() {
            powers = u64_value(&current.data, "Powers")?;
            name = text(&current.data, "Name")?.to_string();
        } else if role_id.is_nil() {
            name = text(&current.data, "Name")?.to_string();
        }

        self.add_or_update_group_role(
            requesting_agent_id,
            group_id,
            role_id,
            &name,
            &description,
            &title,
            powers,
            false,
        )
        .await
    }

    /// `RemoveGroupRole` (434-464): Everyone and the group's own owners role
    /// cannot be deleted, and the delete itself is the pin's — the role row
    /// goes and its role memberships stay behind, because `DeleteRole`
    /// (`SQLiteGroupsData.cs` 113-118) does not cascade.
    pub async fn remove_group_role(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
    ) -> Result<(), GroupsError> {
        // check perms
        if !self
            .has_power(requesting_agent_id, group_id, super::rules::DELETE_ROLE)
            .await?
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at deleting role from group {group_id} \
                 denied because of lack of permission"
            );
            return Ok(());
        }

        // Can't delete Everyone and Owners roles.
        if role_id.is_nil() {
            tracing::debug!(
                "[Groups]: Attempt at deleting Everyone role from group {group_id} denied"
            );
            return Ok(());
        }

        let Some(group) = self.store.retrieve_group(group_id).await? else {
            tracing::debug!(
                "[Groups]: Attempt at deleting role from non-existing group {group_id}"
            );
            return Ok(());
        };

        // `new UUID(group.Data["OwnerRoleID"])` (457), the constructor's
        // acceptance: a group whose owners-role text is not an id throws here,
        // and `Dispatch` answers the failure document.
        let owner_role_id = omv_uuid_ctor(text(&group.data, "OwnerRoleID")?)
            .map_err(|_| GroupsError::Row("the group has no OwnerRoleID".to_string()))?;
        if role_id == owner_role_id {
            tracing::debug!(
                "[Groups]: Attempt at deleting Owners role from group {group_id} denied"
            );
            return Ok(());
        }

        self.store.delete_role(group_id, role_id).await?;

        Ok(())
    }

    /// `AddAgentToGroup` (484-535), with the reason the handler answers on a
    /// refusal.
    pub async fn add_agent_to_group(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
        token: &str,
    ) -> Result<(bool, String), GroupsError> {
        let Some(group) = self.store.retrieve_group(group_id).await? else {
            return Ok((false, "No such group".to_string()));
        };

        if !role_id.is_nil() && self.store.retrieve_role(group_id, role_id).await?.is_none() {
            return Ok((false, "No such role".to_string()));
        }

        // a banned avatar joins neither by itself nor through anyone, invited or not
        if self.is_banned(group_id, agent_id).await? {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at adding {agent_id}, who is banned, \
                 to group {group_id} denied"
            );
            return Ok((false, "You are banned from this group".to_string()));
        }

        // An agent joins through an invitation (to the role it names), or into
        // the Everyone role of a group open to enrollment. Adding someone else
        // needs the power to invite and to assign the role.
        let invite = self.find_invitation(group_id, agent_id).await?;
        let invited = invite
            .as_ref()
            .is_some_and(|invite| invite.role_id == role_id);
        if !invited {
            if same_principal(requesting_agent_id, agent_id) {
                if !role_id.is_nil()
                    || group
                        .data
                        .get("OpenEnrollment")
                        .is_none_or(|open| open != "1")
                {
                    tracing::debug!(
                        "[Groups]: ({requesting_agent_id}) Attempt at joining group {group_id} \
                         denied: not open to enrollment and no invitation"
                    );
                    return Ok((false, "This group is not open to enrollment".to_string()));
                }
            } else if !self
                .has_power(requesting_agent_id, group_id, super::rules::INVITE)
                .await?
                || !self
                    .can_assign_role(requesting_agent_id, group_id, role_id)
                    .await?
            {
                tracing::debug!(
                    "[Groups]: ({requesting_agent_id}) Attempt at adding {agent_id} to group \
                     {group_id} denied because of lack of permission"
                );
                return Ok((false, "Insufficient permission".to_string()));
            }
        }

        self.add_agent_to_group_row(requesting_agent_id, agent_id, group_id, role_id, token)
            .await?;

        Ok((true, String::new()))
    }

    /// `RemoveAgentFromGroup` (537-553).
    pub async fn remove_agent_from_group(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
    ) -> Result<bool, GroupsError> {
        let agent_id = self.member_principal(group_id, agent_id).await?;
        // check perms. Anyone may leave. SL (wiki Group): "An Owner can eject
        // anyone except another Owner", and "a Member can be ejected from a
        // group if, and only if, they're only in the Everyone Role" by anyone
        // else.
        let is_self = same_principal(requesting_agent_id, &agent_id);
        if !is_self {
            let ejector =
                super::rules::Rules::for_agent(&self.store, group_id, requesting_agent_id).await?;
            let member = ejector.for_other(&self.store, &agent_id).await?;
            if !ejector.can_eject(&member, is_self) {
                return Ok(false);
            }
        }

        self.remove_agent_from_group_row(requesting_agent_id, &agent_id, group_id)
            .await?;

        Ok(true)
    }

    /// `AddAgentToGroupInvite` (555-589).
    pub async fn add_agent_to_group_invite(
        &self,
        requesting_agent_id: &str,
        invite_id: Uuid,
        group_id: Uuid,
        role_id: Uuid,
        agent_id: &str,
    ) -> Result<bool, GroupsError> {
        // a banned avatar is not invited
        if self.is_banned(group_id, agent_id).await? {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at inviting {agent_id}, who is \
                 banned, to group {group_id} denied"
            );
            return Ok(false);
        }

        // Check whether the invitee is already a member of the group.
        if self
            .store
            .retrieve_member(group_id, agent_id)
            .await?
            .is_some()
        {
            return Ok(false);
        }

        // Check permission to invite, and to assign the role the invitation
        // is for.
        if !self
            .has_power(requesting_agent_id, group_id, super::rules::INVITE)
            .await?
            || !self
                .can_assign_role(requesting_agent_id, group_id, role_id)
                .await?
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at inviting to group {group_id} \
                 denied because of lack of permission"
            );
            return Ok(false);
        }

        // Check whether there are pending invitations and delete them.
        if let Some(invite) = self
            .store
            .retrieve_invitation_of(group_id, agent_id)
            .await?
        {
            self.store.delete_invite(invite.invite_id).await?;
        }

        Ok(self
            .store
            .store_invitation(&InvitationData {
                invite_id,
                principal_id: agent_id.to_string(),
                group_id,
                role_id,
                data: BTreeMap::new(),
            })
            .await?)
    }

    /// `GetAgentToGroupInvite` (591-605). The one read the dispatcher's
    /// `INVITE` reaches, through `HandleInvite`'s `op == "GET"` branch
    /// (803-814); `docs/found/Q33d.md` line 11 recorded it as unreachable and
    /// `docs/found/Q33e.md` corrects that.
    pub async fn agent_to_group_invite(
        &self,
        invite_id: Uuid,
    ) -> Result<Option<InviteInfo>, GroupsError> {
        let Some(data) = self.store.retrieve_invitation(invite_id).await? else {
            return Ok(None);
        };
        Ok(Some(InviteInfo {
            invite_id: data.invite_id,
            group_id: data.group_id,
            role_id: data.role_id,
            agent_id: data.principal_id,
        }))
    }

    /// `RemoveAgentToGroupInvite` (607-620): the invitee answers their
    /// invitation; someone who may invite to the group may withdraw it.
    pub async fn remove_agent_to_group_invite(
        &self,
        requesting_agent_id: &str,
        invite_id: Uuid,
    ) -> Result<(), GroupsError> {
        let Some(invite) = self.store.retrieve_invitation(invite_id).await? else {
            return Ok(());
        };
        if !same_invitee(&invite.principal_id, requesting_agent_id)
            && !self
                .has_power(requesting_agent_id, invite.group_id, super::rules::INVITE)
                .await?
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at removing invitation {invite_id}, \
                 sent to {}, denied",
                invite.principal_id
            );
            return Ok(());
        }
        self.store.delete_invite(invite_id).await?;

        Ok(())
    }

    /// `AddAgentToGroupRole` (631-652): only a member of the group can hold
    /// one of its roles, and a new role does not change the title the member
    /// shows (`select: false`, 649).
    pub async fn add_agent_to_group_role(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
    ) -> Result<bool, GroupsError> {
        let agent_id = self.member_principal(group_id, agent_id).await?;

        // check permissions
        if !self
            .can_assign_role(requesting_agent_id, group_id, role_id)
            .await?
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at assigning {agent_id} to role \
                 {role_id} in group {group_id} denied because of lack of permission"
            );
            return Ok(false);
        }

        // only a member of the group can hold one of its roles
        if self
            .store
            .retrieve_member(group_id, &agent_id)
            .await?
            .is_none()
            || self.store.retrieve_role(group_id, role_id).await?.is_none()
        {
            return Ok(false);
        }

        self.add_agent_to_group_role_row(&agent_id, group_id, role_id, false)
            .await?;

        Ok(true)
    }

    /// `RemoveAgentFromGroupRole` (654-697).
    pub async fn remove_agent_from_group_role(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
    ) -> Result<bool, GroupsError> {
        let agent_id = self.member_principal(group_id, agent_id).await?;
        // Don't remove from Everyone role!
        if role_id.is_nil() {
            return Ok(false);
        }

        // check permissions. SL (wiki Group): "Owners can't be removed"; the
        // founder, like any owner, may leave the owners role. Removing members
        // from other roles is the "Remove Members from Roles" ability
        // (RemoveMember).
        if !super::rules::Rules::for_agent(&self.store, group_id, requesting_agent_id)
            .await?
            .can_remove_from_role(role_id, same_principal(requesting_agent_id, &agent_id))
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at removing {agent_id} from role \
                 {role_id} in group {group_id} denied because of lack of permission"
            );
            return Ok(false);
        }

        let Some(rolemember) = self
            .store
            .retrieve_role_member(group_id, role_id, &agent_id)
            .await?
        else {
            return Ok(false);
        };

        self.store.delete_role_member(&rolemember).await?;

        // The member keeps the title they show, unless it was this role's:
        // then another role they hold, or Everyone.
        if let Some(mut member) = self.store.retrieve_member(group_id, &agent_id).await?
            && member
                .data
                .get("SelectedRoleID")
                .is_some_and(|selected| selected == &role_id.to_string())
        {
            let mut new_role_id = Uuid::nil(); // Everyone
            for entry in self
                .store
                .retrieve_member_roles(group_id, &agent_id)
                .await?
            {
                if !entry.role_id.is_nil() {
                    new_role_id = entry.role_id;
                    break;
                }
            }
            member
                .data
                .insert("SelectedRoleID".to_string(), new_role_id.to_string());
            self.store.store_member(&member).await?;
        }

        Ok(true)
    }

    /// `SetAgentActiveGroup` (726-746): an avatar chooses its own active
    /// group, among the groups it is in (or none). The zero group is stored
    /// and then answers no membership, so the handler's "Internal error"
    /// follows a write the dump shows.
    pub async fn set_agent_active_group(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
    ) -> Result<Option<MembershipRecord>, GroupsError> {
        // An avatar chooses its own active group, among the groups it is in
        // (or none).
        if !same_principal(requesting_agent_id, agent_id) {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at choosing the active group of \
                 {agent_id} denied"
            );
            return Ok(None);
        }
        if !group_id.is_nil()
            && self
                .store
                .retrieve_member(group_id, agent_id)
                .await?
                .is_none()
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at making group {group_id}, which \
                 they are not in, active denied"
            );
            return Ok(None);
        }

        self.store
            .store_principal(&PrincipalData {
                principal_id: agent_id.to_string(),
                active_group_id: group_id,
            })
            .await?;

        self.membership(agent_id, group_id).await
    }

    /// `SetAgentActiveGroupRole` (845-863): a member chooses their own title,
    /// from the roles they hold.
    pub async fn set_agent_active_group_role(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
    ) -> Result<(), GroupsError> {
        // A member chooses their own title, from the roles they hold.
        if !same_principal(requesting_agent_id, agent_id) {
            return Ok(());
        }

        let Some(mut data) = self.store.retrieve_member(group_id, agent_id).await? else {
            return Ok(());
        };

        if !role_id.is_nil()
            && self
                .store
                .retrieve_role_member(group_id, role_id, agent_id)
                .await?
                .is_none()
        {
            tracing::debug!(
                "[Groups]: ({agent_id}) Attempt at showing the title of role {role_id} in group \
                 {group_id}, which they do not hold, denied"
            );
            return Ok(());
        }

        data.data
            .insert("SelectedRoleID".to_string(), role_id.to_string());
        self.store.store_member(&data).await?;

        Ok(())
    }

    /// `UpdateMembership` (865-882): whether to take notices and to list the
    /// group in one's profile are the member's own to choose.
    pub async fn update_membership(
        &self,
        requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
        accept_notices: bool,
        list_in_profile: bool,
    ) -> Result<(), GroupsError> {
        // Whether to take notices and to list the group in one's profile are
        // the member's own to choose.
        if !same_principal(requesting_agent_id, agent_id) {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at changing the membership settings \
                 of {agent_id} denied"
            );
            return Ok(());
        }

        let Some(mut membership) = self.store.retrieve_member(group_id, agent_id).await? else {
            return Ok(());
        };

        membership.data.insert(
            "AcceptNotices".to_string(),
            flag_text(accept_notices).to_string(),
        );
        membership.data.insert(
            "ListInProfile".to_string(),
            flag_text(list_in_profile).to_string(),
        );

        self.store.store_member(&membership).await?;

        Ok(())
    }

    /// `AddGroupNotice` (884-895): the permission test, then [`_AddNotice`]
    /// ([`add_notice_unchecked`](Self::add_notice_unchecked)).
    #[allow(clippy::too_many_arguments)]
    pub async fn add_group_notice(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        notice_id: Uuid,
        from_name: &str,
        subject: &str,
        message: &str,
        has_attachment: bool,
        attachment_type: u8,
        attachment_name: &str,
        attachment_item_id: Uuid,
        attachment_owner_id: &str,
    ) -> Result<bool, GroupsError> {
        // Check perms.
        if !self
            .has_power(requesting_agent_id, group_id, super::rules::SEND_NOTICES)
            .await?
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at sending notice to group {group_id} \
                 denied because of lack of permission"
            );
            return Ok(false);
        }

        self.add_notice_unchecked(
            group_id,
            notice_id,
            from_name,
            subject,
            message,
            has_attachment,
            attachment_type,
            attachment_name,
            attachment_item_id,
            attachment_owner_id,
        )
        .await
    }

    /// `_AddNotice` (1138-1159), `protected`: the row, with no permission
    /// test. `HGGroupsService.AddNotice` (`HGGroupsService.cs` 287) calls it
    /// itself once the origin grid has confirmed the notice, so the gate
    /// belongs to the caller and not to the write.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn add_notice_unchecked(
        &self,
        group_id: Uuid,
        notice_id: Uuid,
        from_name: &str,
        subject: &str,
        message: &str,
        has_attachment: bool,
        attachment_type: u8,
        attachment_name: &str,
        attachment_item_id: Uuid,
        attachment_owner_id: &str,
    ) -> Result<bool, GroupsError> {
        let mut data = BTreeMap::from([
            ("FromName".to_string(), from_name.to_string()),
            ("Subject".to_string(), subject.to_string()),
            ("Message".to_string(), message.to_string()),
            (
                "HasAttachment".to_string(),
                flag_text(has_attachment).to_string(),
            ),
        ]);
        if has_attachment {
            data.insert("AttachmentType".to_string(), attachment_type.to_string());
            data.insert("AttachmentName".to_string(), attachment_name.to_string());
            data.insert(
                "AttachmentItemID".to_string(),
                attachment_item_id.to_string(),
            );
            data.insert(
                "AttachmentOwnerID".to_string(),
                attachment_owner_id.to_string(),
            );
        }
        // `((uint)Util.UnixTimeSinceEpoch()).ToString()` (1156): the pin's
        // `int` seconds cast to `uint`. The seconds saturate past 2038 as the
        // pin's cast does (`unix_seconds_now`), and the `uint` cast of a
        // non-negative `int` is the `int`, so the text carries the pin's
        // number at every date.
        data.insert(
            "TMStamp".to_string(),
            (unix_seconds_now() as u32).to_string(),
        );

        Ok(self
            .store
            .store_notice(&NoticeData {
                group_id,
                notice_id,
                data,
            })
            .await?)
    }

    /// `BanAgents` (1284-1325): someone who may manage bans; never an owner
    /// or oneself; at most [`MAX_BANS`]. A pending invitation of a banned
    /// avatar is withdrawn. The viewer ejects banned members itself, so a
    /// member stays one until ejected. False when nothing was banned.
    pub async fn ban_agents(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        agents: &[String],
    ) -> Result<bool, GroupsError> {
        let rules =
            super::rules::Rules::for_agent(&self.store, group_id, requesting_agent_id).await?;
        if !rules.group_exists() || !rules.can_manage_bans() {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at banning from group {group_id} \
                 denied because of lack of permission"
            );
            return Ok(false);
        }

        let mut count = self.store.retrieve_bans(group_id).await?.len();
        let mut any = false;
        // `.Where(a => !string.IsNullOrEmpty(a)).Distinct(StringComparer.OrdinalIgnoreCase)`
        // (1297): the first spelling of each id wins, folded as `id_key` folds
        // the principal column. A `HashSet`, because the request carries the
        // list and a linear scan of up to `groups.request-bytes` entries would
        // make the loop quadratic.
        let mut seen: HashSet<String> = HashSet::new();
        for agent in agents.iter().filter(|agent| !agent.is_empty()) {
            if !seen.insert(id_key(agent)) {
                continue;
            }

            if same_principal(agent, requesting_agent_id)
                || rules.for_other(&self.store, agent).await?.is_owner()
            {
                continue; // not oneself, not an owner
            }
            if self.store.retrieve_ban(group_id, agent).await?.is_some() {
                continue; // banned already
            }
            if count >= MAX_BANS {
                ferroan_diag::refuse(
                    ferroan_diag::GROUPS_MAX_BANS,
                    ferroan_diag::Kind::Soft,
                    MAX_BANS as u64,
                    (count + 1) as u64,
                    "groups",
                );
                break;
            }

            // `Util.UnixTimeSinceEpoch().ToString()` (1313) is the `int`
            // seconds, signed where the notice's `TMStamp` casts to `uint`.
            let stored = self
                .store
                .store_ban(&BanData {
                    group_id,
                    principal_id: agent.clone(),
                    data: BTreeMap::from([("BanTime".to_string(), unix_seconds_now().to_string())]),
                })
                .await?;
            if !stored {
                continue;
            }
            count += 1;
            any = true;

            if let Some(invite) = self.find_invitation(group_id, agent).await? {
                self.store.delete_invite(invite.invite_id).await?;
            }
        }
        Ok(any)
    }

    /// `UnbanAgents` (1328-1339): someone who may manage bans. False when
    /// nothing was lifted. No distinct pass and no owner or ban test: every
    /// named agent is lifted, and the bool is the OR of the deletes.
    pub async fn unban_agents(
        &self,
        requesting_agent_id: &str,
        group_id: Uuid,
        agents: &[String],
    ) -> Result<bool, GroupsError> {
        if !super::rules::Rules::for_agent(&self.store, group_id, requesting_agent_id)
            .await?
            .can_manage_bans()
        {
            tracing::debug!(
                "[Groups]: ({requesting_agent_id}) Attempt at unbanning from group {group_id} \
                 denied because of lack of permission"
            );
            return Ok(false);
        }
        let mut any = false;
        for agent in agents.iter().filter(|agent| !agent.is_empty()) {
            any |= self.store.delete_ban(group_id, agent).await?;
        }
        Ok(any)
    }

    // ------------------------------------------- actions without permission
    // checks (`GroupsService.cs` 946-1161)

    /// `_AddAgentToGroup` (970-1003) with the token: the membership, the
    /// Everyone role, the named role when it is not Everyone, and the active
    /// group. An agent already in the group is left exactly as it is (973-975)
    /// — the token and the selected role of an existing membership are not
    /// rewritten.
    async fn add_agent_to_group_row(
        &self,
        _requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
        token: &str,
    ) -> Result<(), GroupsError> {
        // Check if it's already there.
        if self
            .store
            .retrieve_member(group_id, agent_id)
            .await?
            .is_some()
        {
            return Ok(());
        }

        // Add the membership.
        let data = BTreeMap::from([
            ("SelectedRoleID".to_string(), role_id.to_string()),
            ("Contribution".to_string(), "0".to_string()),
            ("ListInProfile".to_string(), "1".to_string()),
            ("AcceptNotices".to_string(), "1".to_string()),
            ("AccessToken".to_string(), token.to_string()),
        ]);
        self.store
            .store_member(&MembershipData {
                group_id,
                principal_id: agent_id.to_string(),
                data,
            })
            .await?;

        // Add principal to everyone role.
        self.add_agent_to_group_role_row(agent_id, group_id, Uuid::nil(), true)
            .await?;

        // Add principal to role, if different from everyone role.
        if !role_id.is_nil() {
            self.add_agent_to_group_role_row(agent_id, group_id, role_id, true)
                .await?;
        }

        // Make this the active group.
        self.store
            .store_principal(&PrincipalData {
                principal_id: agent_id.to_string(),
                active_group_id: group_id,
            })
            .await?;

        Ok(())
    }

    /// `_RemoveAgentFromGroup` (953-968): the membership, every role
    /// membership, and the active group when it was this one.
    async fn remove_agent_from_group_row(
        &self,
        _requesting_agent_id: &str,
        agent_id: &str,
        group_id: Uuid,
    ) -> Result<(), GroupsError> {
        // 1. Delete membership.
        self.store.delete_member(group_id, agent_id).await?;

        // 2. Remove from rolememberships.
        self.store
            .delete_member_all_roles(group_id, agent_id)
            .await?;

        // 3. if it was active group, inactivate it.
        if let Some(mut principal) = self.store.retrieve_principal(agent_id).await?
            && principal.active_group_id == group_id
        {
            principal.active_group_id = Uuid::nil();
            self.store.store_principal(&principal).await?;
        }

        Ok(())
    }

    /// `_AddOrUpdateGroupRole` (1005-1033): the role row with its four `Data`
    /// keys, created or updated as `add` says. A create over an existing role
    /// and an update of a missing one both answer false, as the pin's two
    /// guards do.
    #[allow(clippy::too_many_arguments)]
    async fn add_or_update_group_role(
        &self,
        _requesting_agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
        name: &str,
        description: &str,
        title: &str,
        powers: u64,
        add: bool,
    ) -> Result<bool, GroupsError> {
        let existing = self.store.retrieve_role(group_id, role_id).await?;

        if add && existing.is_some() {
            // it already exists, can't create
            tracing::debug!("[Groups]: Group {group_id} already exists. Can't create it again");
            return Ok(false);
        }

        if !add && existing.is_none() {
            // it doesn't exist, can't update
            tracing::debug!("[Groups]: Group {group_id} doesn't exist. Can't update it");
            return Ok(false);
        }

        let data = BTreeMap::from([
            ("Name".to_string(), name.to_string()),
            ("Description".to_string(), description.to_string()),
            ("Title".to_string(), title.to_string()),
            ("Powers".to_string(), powers.to_string()),
        ]);

        Ok(self
            .store
            .store_role(&RoleData {
                group_id,
                role_id,
                data,
            })
            .await?)
    }

    /// `_AddAgentToGroupRole` (1040-1072), `select` saying whether the role
    /// becomes the one whose title the member shows. A membership the role is
    /// already held under answers without the select (1048-1050), so an
    /// already-held role never rewrites `SelectedRoleID`.
    async fn add_agent_to_group_role_row(
        &self,
        agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
        select: bool,
    ) -> Result<(), GroupsError> {
        if self
            .store
            .retrieve_role_member(group_id, role_id, agent_id)
            .await?
            .is_some()
        {
            return Ok(());
        }

        self.store
            .store_role_member(&RoleMembershipData {
                group_id,
                role_id,
                principal_id: agent_id.to_string(),
            })
            .await?;

        if !select {
            return Ok(());
        }

        // Make it the SelectedRoleID.
        let Some(mut membership) = self.store.retrieve_member(group_id, agent_id).await? else {
            tracing::debug!("[Groups]: ({agent_id}) No such member in group {group_id}");
            return Ok(());
        };

        membership
            .data
            .insert("SelectedRoleID".to_string(), role_id.to_string());
        self.store.store_member(&membership).await?;

        Ok(())
    }

    // ------------------------------------------------------------ the helpers

    /// `IsBanned` (1345-1353): a hypergrid visitor may be named by a universal
    /// identifier (uuid;url;name) on one side and by the bare UUID on the
    /// other (the viewer bans by UUID), so the UUID is tried too. The pin's
    /// `&&` chain short-circuits, and so do the three tests below.
    async fn is_banned(&self, group_id: Uuid, agent_id: &str) -> Result<bool, GroupsError> {
        if agent_id.is_empty() {
            return Ok(false);
        }
        if self.store.retrieve_ban(group_id, agent_id).await?.is_some() {
            return Ok(true);
        }
        if agent_id.contains(';')
            && let Ok(id) = super::model::parse_universal_uuid(agent_id)
            && self
                .store
                .retrieve_ban(group_id, &id.to_string())
                .await?
                .is_some()
        {
            return Ok(true);
        }
        Ok(false)
    }

    /// `FindInvitation` (1231-1238): the pending invitation, the universal
    /// identifier's UUID tried when the text carries one.
    async fn find_invitation(
        &self,
        group_id: Uuid,
        agent_id: &str,
    ) -> Result<Option<InvitationData>, GroupsError> {
        let invite = self
            .store
            .retrieve_invitation_of(group_id, agent_id)
            .await?;
        if invite.is_some() || !agent_id.contains(';') {
            return Ok(invite);
        }
        if let Ok(id) = super::model::parse_universal_uuid(agent_id) {
            return Ok(self
                .store
                .retrieve_invitation_of(group_id, &id.to_string())
                .await?);
        }
        Ok(None)
    }

    /// `MemberPrincipal` (1246-1256): the member as the group stores them. A
    /// bare UUID that is no member is looked for among the group's members by
    /// that UUID's `uuid;` prefix, folded as `id_key` folds the column.
    async fn member_principal(
        &self,
        group_id: Uuid,
        agent_id: &str,
    ) -> Result<String, GroupsError> {
        if agent_id.is_empty()
            || self
                .store
                .retrieve_member(group_id, agent_id)
                .await?
                .is_some()
        {
            return Ok(agent_id.to_string());
        }
        // `UUID.TryParse` (1250), the strict one, not the constructor's.
        let Ok(id) = super::model::parse_uuid_strict(agent_id) else {
            return Ok(agent_id.to_string());
        };
        if id.is_nil() {
            return Ok(agent_id.to_string());
        }
        let prefix = id.to_string() + ";";
        for member in self.store.retrieve_members(group_id).await? {
            if member
                .principal_id
                .to_ascii_lowercase()
                .starts_with(&prefix)
            {
                return Ok(member.principal_id);
            }
        }
        Ok(agent_id.to_string())
    }

    /// `HasPower` (1356-1357).
    async fn has_power(
        &self,
        agent_id: &str,
        group_id: Uuid,
        power: u64,
    ) -> Result<bool, GroupsError> {
        Ok(
            super::rules::Rules::for_agent(&self.store, group_id, agent_id)
                .await?
                .has(power),
        )
    }

    /// `CanAssignRole` (1363-1364): whether `agent_id` may put a member in
    /// `role_id`; see [`super::rules::Rules::can_assign`].
    async fn can_assign_role(
        &self,
        agent_id: &str,
        group_id: Uuid,
        role_id: Uuid,
    ) -> Result<bool, GroupsError> {
        Ok(
            super::rules::Rules::for_agent(&self.store, group_id, agent_id)
                .await?
                .can_assign(role_id),
        )
    }
}

/// `string.Empty` or `"1"`, as every stored flag is written.
fn flag_text(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

/// `Util.UnixTimeSinceEpoch` (`Util.cs` 1143-1147): `(int)(DateTime.UtcNow -
/// UnixEpoch).TotalSeconds`, the seconds as the pin's `int` carries them. A
/// clock before the epoch answers 0 here where the pin would answer a negative
/// count; no test or grid runs with one, and the value only ever lands in a
/// `BanTime` or `TMStamp` cell. Past `i32::MAX` seconds the pin's double cast
/// saturates rather than wraps: measured on .NET 10.0.15, the runtime the
/// pin's assemblies carry, `(int)` of every positive out-of-range double
/// answers `2147483647` where `as i32` would answer a negative number (the
/// run is in `docs/found/Q33e.md`), so the seconds saturate here the same way
/// and both cells carry the pin's number at every date.
fn unix_seconds_now() -> i32 {
    unix_seconds_at(std::time::SystemTime::now())
}

/// [`unix_seconds_now`] at one instant, so the cast's post-2038 shape has a
/// recorded case: the seconds answer as the pin's `(int)` cast carries them.
fn unix_seconds_at(now: std::time::SystemTime) -> i32 {
    now.duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i32::try_from(elapsed.as_secs()).unwrap_or(i32::MAX)
        })
}

/// `SameInvitee` (623-629): the invitee as stored, or by its UUID when one
/// side names a hypergrid visitor by `uuid;url;name`.
fn same_invitee(invitee: &str, agent_id: &str) -> bool {
    if same_principal(invitee, agent_id) {
        return true;
    }
    super::model::parse_universal_uuid(invitee).is_ok_and(|a| {
        super::model::parse_universal_uuid(agent_id).is_ok_and(|b| !a.is_nil() && a == b)
    })
}

/// `_NoticeDataToData` (1198-1216).
fn notice_record(data: &NoticeData) -> Result<NoticeRecord, GroupsError> {
    let has_attachment = data
        .data
        .get("HasAttachment")
        .is_some_and(|value| value == "1");
    let mut record = NoticeRecord {
        notice_id: data.notice_id,
        timestamp: u32_value(&data.data, "TMStamp")?,
        from_name: text(&data.data, "FromName")?.to_string(),
        subject: text(&data.data, "Subject")?.to_string(),
        has_attachment,
        attachment_item_id: Uuid::nil(),
        attachment_name: String::new(),
        attachment_type: 0,
        attachment_owner_id: String::new(),
    };
    if has_attachment {
        record.attachment_name = text(&data.data, "AttachmentName")?.to_string();
        record.attachment_item_id = uuid(&data.data, "AttachmentItemID")?;
        record.attachment_type = u8_value(&data.data, "AttachmentType")?;
        record.attachment_owner_id = text(&data.data, "AttachmentOwnerID")?.to_string();
    }
    Ok(record)
}

/// The `(UInt64.Parse(r.Data["Powers"]) & MemberVisible) != 0` test of
/// `GetGroupMembers` 330 and `_GetGroupRoleMembers` 1112. A mask that is not an
/// unsigned integer throws in the C# and is refused here.
fn member_visible(role: &RoleData) -> Result<bool, GroupsError> {
    Ok(u64_value(&role.data, "Powers")? & MEMBER_VISIBLE != 0)
}

/// `List<RoleData>.FindAll` with that predicate, keeping the throw.
fn retain_visible(roles: Vec<RoleData>) -> Result<Vec<RoleData>, GroupsError> {
    let mut out = Vec::with_capacity(roles.len());
    for role in roles {
        if member_visible(&role)? {
            out.push(role);
        }
    }
    Ok(out)
}

/// `OnlineStatus` (`GroupsService.cs` 359-371): `Online`, `unknown`, or the
/// last login as `MM/dd/yyyy`. `Util.ToDateTime` adds seconds to the Unix
/// epoch (`Util.cs` 1164-1172), so the date is in UTC and does not depend on
/// the host's zone.
fn online_status(user: &GridUser) -> Result<String, GroupsError> {
    let online = parse_bool(text(&user.data, "Online")?)?;
    if online {
        return Ok("Online".to_string());
    }
    // The viewer is very picky about how these strings are formed. Eg. it will
    // crash on malformed dates! `int.Parse` of the stored `Login`
    // (`GroupsService.cs` 367), through the pinned runtime's integer edges
    // and not Rust's `trim`.
    let seconds = user
        .data
        .get("Login")
        .and_then(|value| dotnet::parse_i32(value))
        .ok_or_else(|| GroupsError::Row("Login is not an integer".to_string()))?;
    if seconds == 0 {
        return Ok("unknown".to_string());
    }
    let (year, month, day) = civil_from_days(i64::from(seconds).div_euclid(86_400));
    Ok(format!("{month:02}/{day:02}/{year:04}"))
}

/// .NET `bool.Parse` (`GroupsService.cs` 361): the two words in any case,
/// after NUL and every Unicode whitespace character are stripped from both
/// ends — the boolean rule, which is wider than the integer edges, and
/// [`dotnet::parse_bool`] carries its probed answers.
fn parse_bool(value: &str) -> Result<bool, GroupsError> {
    dotnet::parse_bool(value).ok_or_else(|| GroupsError::Row("Online is not a boolean".to_string()))
}

/// Civil date from days since 1970-01-01 (Howard Hinnant's algorithm, the one
/// .NET's `DateTime` uses), so `MM/dd/yyyy` needs no calendar table.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let of_era = (shifted - era * 146_097) as u64;
    let of_year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let year = of_year as i64 + era * 400;
    let of_leap = of_era - (365 * of_year + of_year / 4 - of_year / 100);
    let month_prime = (5 * of_leap + 2) / 153;
    let day = (of_leap - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// `GroupsService.SamePrincipal` (383): `string.Equals(a, b,
/// StringComparison.OrdinalIgnoreCase)`, ids comparing as the stores' text
/// columns do without regard to case.
///
/// ASCII folding is the nearest rule that needs no case table, and the one the
/// rest of this crate uses (`connector.rs` 137, `library.rs` 784 and
/// `asset/fsfiles.rs` 465 among them). It is not the comparer, and neither is
/// Unicode folding: measured under .NET 10.0.114, `OrdinalIgnoreCase` answers
/// **false** for `("K", U+212A)` and for (`U+00DF`, `U+1E9E`) — the pairs
/// `to_lowercase` merges — **false** for `("I", U+0131)` and for (`U+212A`,
/// `U+004B`), so the dotless i and the Kelvin sign fold to nothing, and **true**
/// only for (`U+00E5`, `U+00C5`), whose invariant uppercases coincide. Every id
/// the service writes is a 36-character dashed UUID, where the two rules and
/// the comparer agree; `PrincipalID` is a `varchar(255)` and SQLite enforces no
/// length, so a row written by the C# service, an import or a direct write can
/// hold other text and land there. `docs/found/Q33d.md` records the measurement.
fn same_principal(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The key `group_members`' two lookups group by, and the same rule
/// `same_principal` answers with, so that one column is folded by one rule. The
/// pin groups `RetrieveRolesMembers` with `StringComparer.OrdinalIgnoreCase`
/// (332-333) and looks each membership's own `PrincipalID` up in that grouping
/// (341), and keys its grid users the same way (335-337). Unicode `to_lowercase`
/// was the other rule and merged `("K", U+212A)` into one key, which the
/// comparer answers false for; `id_key` is the ASCII fold `same_principal`
/// already used, so the visibility test at 329 and the two lookups cannot
/// disagree about one id.
fn id_key(text: &str) -> String {
    text.to_ascii_lowercase()
}

/// A store count into the C# `int` its record field is. `Convert.ToInt32`
/// throws past 2^31-1; so does this.
fn count(value: i64) -> Result<i32, GroupsError> {
    i32::try_from(value).map_err(|_| GroupsError::Row(format!("{value} does not fit an int")))
}

/// `groups.reply-rows`: refuse a reply that would carry more than the cap,
/// before its rows are built. The notice list does not come through here (Q824):
/// `notices` truncates and reports under `groups.notice-list-rows` instead, so
/// what this covers is the five reads that answer the failure document.
pub(crate) fn bound_rows(len: usize, context: &'static str) -> Result<(), GroupsError> {
    if len > REPLY_ROWS {
        ferroan_diag::refuse(
            ferroan_diag::GROUPS_REPLY_ROWS,
            ferroan_diag::Kind::Hard,
            REPLY_ROWS as u64,
            len as u64,
            context,
        );
        return Err(GroupsError::Row(format!(
            "{context}: more than {REPLY_ROWS} rows"
        )));
    }
    Ok(())
}

/// The `limit` newest of `records`, in the order the store returned them.
///
/// Newest is the notice's own `TMStamp`, the Unix seconds [`NoticeRecord`]
/// carries as `timestamp`. The pin sorts nothing: `GetGroupNotices` walks the
/// `NoticeData[]` `RetrieveNotices` returned and numbers it in that order, and
/// no backend's `RetrieveNotices` carries an `ORDER BY`, so that order is the
/// database's. A tie — two notices stored in the same second, which a `uint`
/// stamp makes ordinary — is broken on the store's own index, so the answer
/// never depends on the sort being stable.
fn newest_notices(records: Vec<NoticeRecord>, limit: usize) -> Vec<NoticeRecord> {
    let mut order: Vec<usize> = (0..records.len()).collect();
    order.sort_unstable_by(|&left, &right| {
        records[right]
            .timestamp
            .cmp(&records[left].timestamp)
            .then(left.cmp(&right))
    });
    order.truncate(limit);
    // Back into the store's order, which is the order a list at or under the
    // cap is answered in and the order the pin's list would have been in.
    order.sort_unstable();
    order.iter().map(|&index| records[index].clone()).collect()
}

/// The rows one store read answered, bounded before the reply is built from
/// them. The store's own bounds count rows and text per read (Q577), not
/// reply rows, so the count is checked here, where the reply rows are named.
/// The member and role-member lists do not come through here (Q824): the pin
/// answers every member and every role membership of a group, so what those two
/// lists carry is the store's bound and nothing of the service's.
fn bound<T>(rows: Vec<T>, context: &'static str) -> Result<Vec<T>, GroupsError> {
    bound_rows(rows.len(), context)?;
    Ok(rows)
}

// ---------------------------------------------------------------- the readers
//
// Every reader below stands in for a C# expression that throws when the row
// does not carry the key or the text is not the type named. `Data["Key"]` is
// `KeyNotFoundException`, `Int32.Parse` and `UInt64.Parse` are
// `FormatException`, `new UUID(string)` is the constructor's own throw. The
// handler answers the failure document for all of them alike.

/// `data.Data[key]`, which throws when the row does not carry the column.
fn text<'a>(data: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str, GroupsError> {
    data.get(key)
        .map(String::as_str)
        .ok_or_else(|| GroupsError::Row(format!("the row has no {key}")))
}

/// `data.Data[key] == "1"`, as every stored flag is compared.
fn flag(data: &BTreeMap<String, String>, key: &str) -> Result<bool, GroupsError> {
    Ok(text(data, key)? == "1")
}

/// One typed read: the key must be carried and the text must convert, or the
/// C# expression this stands in for threw.
fn convert<T>(
    data: &BTreeMap<String, String>,
    key: &str,
    what: &str,
    parse: impl FnOnce(&str) -> Result<T, ()>,
) -> Result<T, GroupsError> {
    let value = text(data, key)?;
    parse(value).map_err(|_| GroupsError::Row(format!("{key} is not {what}")))
}

/// `Int32.Parse` of a stored cell (`GroupsService.cs` 356, 799, 810 and
/// 1177): [`dotnet::parse_i32`]'s edges, not `str::trim`.
fn int32(data: &BTreeMap<String, String>, key: &str) -> Result<i32, GroupsError> {
    convert(data, key, "an integer", |value| {
        dotnet::parse_i32(value).ok_or(())
    })
}

/// `UInt64.Parse` of a stored powers mask. The same function `rules::powers_of`
/// uses for `UInt64.TryParse` of the same column, so one spelling cannot be an
/// ability here and nothing there.
fn u64_value(data: &BTreeMap<String, String>, key: &str) -> Result<u64, GroupsError> {
    convert(data, key, "an unsigned integer", parse_u64)
}

/// `uint.Parse` of a stored cell (`GroupsService.cs` 1204, the notice's
/// `TMStamp`): [`dotnet::parse_u32`]'s edges and sign rule, not `str::trim`.
fn u32_value(data: &BTreeMap<String, String>, key: &str) -> Result<u32, GroupsError> {
    convert(data, key, "an unsigned integer", |value| {
        dotnet::parse_u32(value).ok_or(())
    })
}

/// `byte.Parse` of a stored cell (`GroupsService.cs` 1210, the notice's
/// `AttachmentType`, read only when `HasAttachment` is `1`):
/// [`dotnet::parse_u8`]'s edges and sign rule, not `str::trim`.
fn u8_value(data: &BTreeMap<String, String>, key: &str) -> Result<u8, GroupsError> {
    convert(data, key, "a byte", |value| {
        dotnet::parse_u8(value).ok_or(())
    })
}

/// A stored id column read with OpenMetaverse's `UUID(string)` constructor, as
/// `GroupsService.cs` 346, 789, 800, 803, 1172, 1175, 1179 and 1209 read
/// `SelectedRoleID`, `FounderID`, `InsigniaID`, `OwnerRoleID` and
/// `AttachmentItemID`. The acceptance is [`omv_uuid_ctor`]'s and not
/// [`super::model::omv_uuid`]'s, so a column whose text carries a valid id
/// followed by more still answers the record, as the pin does; the one column
/// read with `UUID.TryParse` is `OwnerRoleID` inside the rules, which
/// `GroupRules.OwnerRoleOf` (155) reads and `rules::owner_role_of` mirrors.
fn uuid(data: &BTreeMap<String, String>, key: &str) -> Result<Uuid, GroupsError> {
    convert(data, key, "a UUID", omv_uuid_ctor)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Util.ToDateTime(0)` is the epoch, and `unixtime == 0` answers
    /// `unknown` before any formatting (`GroupsService.cs` 369).
    #[test]
    fn the_login_date_is_utc_and_the_epoch_is_unknown() {
        let user = |online: &str, login: &str| GridUser {
            user_id: "a".to_string(),
            data: BTreeMap::from([
                ("Online".to_string(), online.to_string()),
                ("Login".to_string(), login.to_string()),
            ]),
        };
        // `Online` answers `Online` whatever `Login` holds; the other two come
        // from it (GroupsService.cs 361-370).
        assert_eq!(online_status(&user("True", "0")).unwrap(), "Online");
        assert_eq!(online_status(&user("False", "0")).unwrap(), "unknown");
        assert_eq!(
            online_status(&user("False", "1700000000")).unwrap(),
            "11/14/2023"
        );
        assert_eq!(
            online_status(&user("False", "2147483647")).unwrap(),
            "01/19/2038"
        );
        // A negative Login is a date before the epoch.
        assert_eq!(
            online_status(&user("False", "-86400")).unwrap(),
            "12/31/1969"
        );
        assert_eq!(online_status(&user("False", "0")).unwrap(), "unknown");
        assert!(online_status(&user("maybe", "0")).is_err());
        assert!(online_status(&user("False", "x")).is_err());
        // A row that carries neither column is the C# KeyNotFoundException.
        assert!(
            online_status(&GridUser {
                user_id: "a".to_string(),
                data: BTreeMap::new(),
            })
            .is_err()
        );
    }

    /// The review's round-8 six sites over the spellings the .NET 10.0.15
    /// probe answers under both cultures alike (`docs/found/Q33d.md` records
    /// the run): the pinned runtime's integer edges — the six whitespace
    /// characters and a trailing NUL after them — and `bool.Parse`'s wider
    /// rule. `str::trim` answers neither: it strips every Unicode space and
    /// keeps every NUL. On SQLite the store's integer-column reads normalize
    /// these cells before the service sees them, as the pin's plugin integer
    /// reads do, so the four integer sites are pinned here and over the
    /// raw-text reads the PostgreSQL store answers; `Online` and `Login` are
    /// text columns on every backend, and `tests/groups_service.rs` drives
    /// them end to end.
    #[test]
    fn the_six_cell_reads_take_the_probed_runtime_text() {
        let cell = |key: &str, value: &str| BTreeMap::from([(key.to_string(), value.to_string())]);
        // int32 — Int32.Parse (GroupsService.cs 356, 799, 810, 1177).
        assert_eq!(
            int32(&cell("Contribution", "5"), "Contribution").unwrap(),
            5
        );
        assert_eq!(
            int32(&cell("Contribution", " 5 "), "Contribution").unwrap(),
            5
        );
        assert_eq!(
            int32(&cell("Contribution", "\t5\n"), "Contribution").unwrap(),
            5
        );
        assert_eq!(
            int32(&cell("Contribution", "+5"), "Contribution").unwrap(),
            5
        );
        assert_eq!(
            int32(&cell("Contribution", "-5"), "Contribution").unwrap(),
            -5
        );
        assert_eq!(
            int32(&cell("Contribution", "5\0"), "Contribution").unwrap(),
            5
        );
        assert_eq!(
            int32(&cell("Contribution", "5 \0"), "Contribution").unwrap(),
            5
        );
        assert_eq!(
            int32(&cell("Contribution", "5\u{b}\0"), "Contribution").unwrap(),
            5
        );
        assert!(int32(&cell("Contribution", "5\0 "), "Contribution").is_err());
        assert!(int32(&cell("Contribution", "5\0\t"), "Contribution").is_err());
        assert!(int32(&cell("Contribution", "\0\x35"), "Contribution").is_err());
        assert!(int32(&cell("Contribution", "\u{a0}5"), "Contribution").is_err());
        assert!(int32(&cell("Contribution", "5\u{a0}"), "Contribution").is_err());
        assert!(int32(&cell("Contribution", "5\u{85}"), "Contribution").is_err());
        assert!(int32(&cell("Contribution", "5.0"), "Contribution").is_err());
        assert!(int32(&cell("Contribution", "2147483648"), "Contribution").is_err());

        // u32_value — uint.Parse (GroupsService.cs 1204).
        assert_eq!(
            u32_value(&cell("TMStamp", "4294967295"), "TMStamp").unwrap(),
            4_294_967_295
        );
        assert_eq!(u32_value(&cell("TMStamp", "-0"), "TMStamp").unwrap(), 0);
        assert_eq!(u32_value(&cell("TMStamp", "8\0"), "TMStamp").unwrap(), 8);
        assert!(u32_value(&cell("TMStamp", "4294967296"), "TMStamp").is_err());
        assert!(u32_value(&cell("TMStamp", "-1"), "TMStamp").is_err());
        assert!(u32_value(&cell("TMStamp", "8\0 "), "TMStamp").is_err());
        assert!(u32_value(&cell("TMStamp", "\u{a0}5"), "TMStamp").is_err());

        // u8_value — byte.Parse (GroupsService.cs 1210).
        assert_eq!(
            u8_value(&cell("AttachmentType", "255"), "AttachmentType").unwrap(),
            255
        );
        assert_eq!(
            u8_value(&cell("AttachmentType", "-0"), "AttachmentType").unwrap(),
            0
        );
        assert_eq!(
            u8_value(&cell("AttachmentType", "5\0"), "AttachmentType").unwrap(),
            5
        );
        assert!(u8_value(&cell("AttachmentType", "256"), "AttachmentType").is_err());
        assert!(u8_value(&cell("AttachmentType", "-1"), "AttachmentType").is_err());
        assert!(u8_value(&cell("AttachmentType", "5\0 "), "AttachmentType").is_err());
        assert!(u8_value(&cell("AttachmentType", "\u{a0}5"), "AttachmentType").is_err());

        // u64_value — UInt64.Parse (GroupsService.cs 330 and 1112 through
        // member_visible), and powers_of's UInt64.TryParse (GroupRules.cs
        // 171), which skips a role whose mask does not parse instead of
        // throwing.
        assert_eq!(
            u64_value(&cell("Powers", "140737488355328\0"), "Powers").unwrap(),
            140_737_488_355_328
        );
        assert!(u64_value(&cell("Powers", "\u{a0}140737488355328"), "Powers").is_err());
        assert!(u64_value(&cell("Powers", "140737488355328\0 "), "Powers").is_err());
        let role = |powers: &str| RoleData {
            group_id: Uuid::nil(),
            role_id: Uuid::nil(),
            data: cell("Powers", powers),
        };
        assert!(member_visible(&role("140737488355328\0")).unwrap());
        assert!(!member_visible(&role("8\0")).unwrap());
        assert!(member_visible(&role("\u{a0}140737488355328")).is_err());
        let held = [RoleMembershipData {
            group_id: Uuid::nil(),
            role_id: Uuid::nil(),
            principal_id: "p".to_string(),
        }];
        assert_eq!(powers_of(&held, &[role("8\0")], Uuid::nil()), 8);
        assert_eq!(powers_of(&held, &[role("\u{a0}5")], Uuid::nil()), 0);

        // parse_bool — bool.Parse (GroupsService.cs 361): the boolean rule,
        // wider than the integer edges.
        assert!(parse_bool("True").unwrap());
        assert!(parse_bool("TRUE\0").unwrap());
        assert!(parse_bool("\0True").unwrap());
        assert!(parse_bool("True\0 ").unwrap());
        assert!(parse_bool("True \0").unwrap());
        assert!(parse_bool("\u{a0}True\u{a0}").unwrap());
        assert!(!parse_bool("\u{85}False").unwrap());
        assert!(!parse_bool("False\u{3000}").unwrap());
        assert!(parse_bool("\u{1c}True").is_err());
        assert!(parse_bool("True\u{1c}").is_err());
        assert!(parse_bool("Tr\0ue").is_err());
        assert!(parse_bool("True 5").is_err());
        assert!(parse_bool("yes").is_err());
        assert!(parse_bool("1").is_err());
        assert!(parse_bool("").is_err());

        // online_status — bool.Parse (361) and int.Parse (367).
        let user = |online: &str, login: &str| GridUser {
            user_id: "a".to_string(),
            data: BTreeMap::from([
                ("Online".to_string(), online.to_string()),
                ("Login".to_string(), login.to_string()),
            ]),
        };
        assert_eq!(online_status(&user("True\0", "x")).unwrap(), "Online");
        assert_eq!(online_status(&user("\0True", "0")).unwrap(), "Online");
        assert_eq!(online_status(&user("True\u{a0}", "0")).unwrap(), "Online");
        assert_eq!(
            online_status(&user("False\u{a0}", "\t1700000000\0")).unwrap(),
            "11/14/2023"
        );
        assert_eq!(
            online_status(&user("False", " 1700000000 ")).unwrap(),
            "11/14/2023"
        );
        assert!(online_status(&user("\u{1c}True", "0")).is_err());
        assert!(online_status(&user("False", "\u{a0}1700000000")).is_err());
        assert!(online_status(&user("False", "1700000000\0 ")).is_err());
    }

    /// The C# compares the requester with `UUID.Zero.ToString()` ordinally, so
    /// an upper-case zero id is not the zero id and still checks visibility.
    #[test]
    fn the_zero_requester_is_an_exact_string() {
        assert_eq!(ZERO_AGENT, Uuid::nil().to_string());
        assert_ne!("00000000-0000-0000-0000-00000000000A", ZERO_AGENT);
    }

    #[test]
    fn a_count_past_an_int_is_refused() {
        assert_eq!(count(2_147_483_647).ok(), Some(i32::MAX));
        assert!(count(2_147_483_648).is_err());
    }

    /// One case rule over one column. `group_members` compares the requester
    /// with each member through `same_principal` (`GroupsService.cs` 329) and
    /// groups the role memberships and the grid users through `id_key`
    /// (332-341), so the two must fold the same way or a visibility test and a
    /// lookup can disagree about one id.
    ///
    /// The `pin` column is what a scratch probe measured under .NET 10.0.114
    /// with `StringComparison.OrdinalIgnoreCase` and
    /// `StringComparer.OrdinalIgnoreCase`: thirteen of the nineteen pairs it ran,
    /// plus two ASCII pairs it did not need. Both rules agree with each other on
    /// every one of them, and they answer as the comparer does on fourteen of
    /// the fifteen. The exception is (`U+00E5`, `U+00C5`), which ASCII folding
    /// does not fold; the loop skips the comparer for that pair alone, and
    /// `docs/found/Q33d.md` records the measurement and why the divergence is
    /// not reproduced. Restoring `to_lowercase` in `id_key` turns this red on
    /// the first pair, `the two rules disagree on "K" vs "U+212A"`.
    ///
    /// This test pins `id_key`'s rule as a rule. The four call sites that use it
    /// are pinned by `group_members_folds_one_column_by_one_rule_at_every_lookup`
    /// in `tests/groups_service.rs`, which writes two principals one character
    /// apart and turns each site on from both sides; a site restored to Unicode
    /// `to_lowercase` turns that red, where this test and the recorded replay
    /// stay green, the replay because all 102,580 bytes of
    /// `fixtures/groups/service.json` are ASCII.
    #[test]
    fn one_case_rule_folds_the_comparison_and_both_lookup_keys() {
        for (a, b, pin) in [
            ("K", "\u{212a}", false),
            ("\u{00df}", "\u{1e9e}", false),
            ("ss", "\u{1e9e}", false),
            ("I", "\u{0131}", false),
            ("i", "\u{0131}", false),
            ("k", "\u{212a}", false),
            ("s", "\u{017f}", false),
            ("fi", "\u{fb01}", false),
            ("\u{0130}", "i", false),
            ("i", "\u{0130}", false),
            ("A", "\u{00c5}", false),
            ("\u{00e5}", "\u{00c5}", true),
            ("x", "X", true),
            ("ABC-def", "abc-DEF", true),
            (
                "00000000-0000-0000-0000-00000000000A",
                "00000000-0000-0000-0000-00000000000a",
                true,
            ),
        ] {
            assert_eq!(
                same_principal(a, b),
                id_key(a) == id_key(b),
                "the two rules disagree on {a:?} vs {b:?}"
            );
            if (a, b) != ("\u{00e5}", "\u{00c5}") {
                assert_eq!(
                    same_principal(a, b),
                    pin,
                    "{a:?} vs {b:?} does not answer as the comparer does"
                );
            }
        }
    }

    /// The pin's `(int)t.TotalSeconds` saturates where the cast leaves the
    /// `int` range: measured on .NET 10.0.15, the runtime the pin's
    /// assemblies carry, `(int)` of every positive out-of-range double answers
    /// `2147483647`, NaN answers 0 and negative infinity answers `i32::MIN`
    /// (`docs/found/Q33e.md` carries the run). The seconds the `BanTime` and
    /// `TMStamp` cells store carry that cast, so the case pins the shape at
    /// the boundary, one second past it, at 2^32 and at the probe's own
    /// post-2038 instant.
    #[test]
    fn the_unix_seconds_saturate_as_the_pins_double_cast_does() {
        let at =
            |secs: u64| std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        // The boundary and the instant one second past it.
        assert_eq!(unix_seconds_at(at(2147483647)), 2147483647);
        assert_eq!(unix_seconds_at(at(2147483648)), i32::MAX);
        // 2^32 seconds and the probe's 2039-06-15T12:00:00Z instant, where
        // the pin's chain answers 2147483647 in both cells and a wrapping
        // `as i32` answers -2103215296.
        assert_eq!(unix_seconds_at(at(4294967296)), i32::MAX);
        assert_eq!(unix_seconds_at(at(2191752000)), i32::MAX);
        // The real clock answers a positive number the cast carries unchanged
        // until 2038, so the fixture's stamps keep answering their own run.
        assert!(unix_seconds_now() > 1_700_000_000);
    }
}
