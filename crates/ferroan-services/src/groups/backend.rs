// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The three groups stores behind one service (Q33f).
//!
//! The pin has one `IGroupsData` interface and three plugin classes —
//! `SQLiteGroupsData`, `MySQLGroupsData` and `PGSQLGroupsData` — and Ferroan
//! kept the three stores as their own types, because "the two plugins read the
//! same eight tables with different statements and different readers"
//! (`docs/found/Q33b.md`). The service is one code over the interface, so it
//! runs on this enum: every method is the same-named method of all three
//! stores, each of which refuses a pool of another engine and a realm that is
//! not one identifier in its own `new`. The enum adds no behavior of its own;
//! what a store answers is the port's and the engine's, and the cross-reads
//! (`cargo xtask groups cross …`) pin each store against its plugin.

use uuid::Uuid;

use super::model::{
    BanData, GroupData, InvitationData, MembershipData, NoticeData, PrincipalData, RoleData,
    RoleMembershipData,
};
use super::mysql::MysqlGroupsStore;
use super::postgres::PgGroupsStore;
use super::store::{GroupsStore, StoreError};
use ferroan_db::{Backend, Pool, PoolCloser};

/// The groups store of whichever engine the pool names: the three ports of
/// the pin's three `IGroupsData` plugins, behind the one interface the
/// service reads.
pub enum GroupsStoreBackend {
    /// `SQLiteGroupsData`'s port (Q33a), on `os_groups_Store` version 2.
    Sqlite(GroupsStore),
    /// `MySQLGroupsData`'s port (Q33b), on `os_groups_Store` version 5.
    Mysql(MysqlGroupsStore),
    /// `PGSQLGroupsData`'s port (Q33c), on `os_groups_Store` version 6.
    Postgres(PgGroupsStore),
}

impl GroupsStoreBackend {
    /// Open the store the pool's engine names, under the realm. Each store's
    /// own `new` runs: the realm must be one identifier, and the pool must be
    /// of the engine the store is. This does not migrate the database;
    /// `Pool::open` has already checked the version by the time a caller gets
    /// here, and `GroupsStore::new` is what `groups/open.rs` calls.
    pub fn open(pool: Pool, realm: &str) -> Result<Self, StoreError> {
        match pool.backend() {
            Backend::Sqlite => Ok(Self::Sqlite(GroupsStore::new(pool, realm)?)),
            Backend::Mysql => Ok(Self::Mysql(MysqlGroupsStore::new(pool, realm)?)),
            Backend::Postgres => Ok(Self::Postgres(PgGroupsStore::new(pool, realm)?)),
        }
    }

    /// The engine the store is on.
    pub fn backend(&self) -> Backend {
        match self {
            Self::Sqlite(store) => store.backend(),
            Self::Mysql(store) => store.backend(),
            Self::Postgres(store) => store.backend(),
        }
    }

    /// The pool occupancy, for the Robust status readout.
    pub fn pool_occupancy(&self) -> (u32, u32) {
        match self {
            Self::Sqlite(store) => store.pool_occupancy(),
            Self::Mysql(store) => store.pool_occupancy(),
            Self::Postgres(store) => store.pool_occupancy(),
        }
    }

    /// Close the store's pool, as each store's own `close` does. The service
    /// holds the closer instead (`GroupsService::close`); this is for callers
    /// that opened the store themselves, as the tests do.
    pub async fn close(self) {
        match self {
            Self::Sqlite(store) => store.close().await,
            Self::Mysql(store) => store.close().await,
            Self::Postgres(store) => store.close().await,
        }
    }

    /// The closer the service holds, closing the store's pool.
    pub fn closer(&self) -> PoolCloser {
        match self {
            Self::Sqlite(store) => store.closer(),
            Self::Mysql(store) => store.closer(),
            Self::Postgres(store) => store.closer(),
        }
    }

    pub async fn store_group(&self, data: &GroupData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.store_group(data).await,
            Self::Mysql(store) => store.store_group(data).await,
            Self::Postgres(store) => store.store_group(data).await,
        }
    }

    pub async fn retrieve_group(&self, group_id: Uuid) -> Result<Option<GroupData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_group(group_id).await,
            Self::Mysql(store) => store.retrieve_group(group_id).await,
            Self::Postgres(store) => store.retrieve_group(group_id).await,
        }
    }

    pub async fn retrieve_group_by_name(
        &self,
        name: &str,
    ) -> Result<Option<GroupData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_group_by_name(name).await,
            Self::Mysql(store) => store.retrieve_group_by_name(name).await,
            Self::Postgres(store) => store.retrieve_group_by_name(name).await,
        }
    }

    pub async fn retrieve_groups(&self, pattern: &str) -> Result<Vec<GroupData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_groups(pattern).await,
            Self::Mysql(store) => store.retrieve_groups(pattern).await,
            Self::Postgres(store) => store.retrieve_groups(pattern).await,
        }
    }

    pub async fn store_member(&self, data: &MembershipData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.store_member(data).await,
            Self::Mysql(store) => store.store_member(data).await,
            Self::Postgres(store) => store.store_member(data).await,
        }
    }

    pub async fn retrieve_member(
        &self,
        group_id: Uuid,
        principal_id: &str,
    ) -> Result<Option<MembershipData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_member(group_id, principal_id).await,
            Self::Mysql(store) => store.retrieve_member(group_id, principal_id).await,
            Self::Postgres(store) => store.retrieve_member(group_id, principal_id).await,
        }
    }

    pub async fn retrieve_members(
        &self,
        group_id: Uuid,
    ) -> Result<Vec<MembershipData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_members(group_id).await,
            Self::Mysql(store) => store.retrieve_members(group_id).await,
            Self::Postgres(store) => store.retrieve_members(group_id).await,
        }
    }

    pub async fn retrieve_memberships(
        &self,
        principal_id: &str,
    ) -> Result<Vec<MembershipData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_memberships(principal_id).await,
            Self::Mysql(store) => store.retrieve_memberships(principal_id).await,
            Self::Postgres(store) => store.retrieve_memberships(principal_id).await,
        }
    }

    pub async fn member_count(&self, group_id: Uuid) -> Result<i64, StoreError> {
        match self {
            Self::Sqlite(store) => store.member_count(group_id).await,
            Self::Mysql(store) => store.member_count(group_id).await,
            Self::Postgres(store) => store.member_count(group_id).await,
        }
    }

    pub async fn store_role(&self, data: &RoleData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.store_role(data).await,
            Self::Mysql(store) => store.store_role(data).await,
            Self::Postgres(store) => store.store_role(data).await,
        }
    }

    pub async fn retrieve_role(
        &self,
        group_id: Uuid,
        role_id: Uuid,
    ) -> Result<Option<RoleData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_role(group_id, role_id).await,
            Self::Mysql(store) => store.retrieve_role(group_id, role_id).await,
            Self::Postgres(store) => store.retrieve_role(group_id, role_id).await,
        }
    }

    pub async fn retrieve_roles(&self, group_id: Uuid) -> Result<Vec<RoleData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_roles(group_id).await,
            Self::Mysql(store) => store.retrieve_roles(group_id).await,
            Self::Postgres(store) => store.retrieve_roles(group_id).await,
        }
    }

    pub async fn delete_role(&self, group_id: Uuid, role_id: Uuid) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.delete_role(group_id, role_id).await,
            Self::Mysql(store) => store.delete_role(group_id, role_id).await,
            Self::Postgres(store) => store.delete_role(group_id, role_id).await,
        }
    }

    pub async fn role_count(&self, group_id: Uuid) -> Result<i64, StoreError> {
        match self {
            Self::Sqlite(store) => store.role_count(group_id).await,
            Self::Mysql(store) => store.role_count(group_id).await,
            Self::Postgres(store) => store.role_count(group_id).await,
        }
    }

    pub async fn role_member_count(
        &self,
        group_id: Uuid,
        role_id: Uuid,
    ) -> Result<i64, StoreError> {
        match self {
            Self::Sqlite(store) => store.role_member_count(group_id, role_id).await,
            Self::Mysql(store) => store.role_member_count(group_id, role_id).await,
            Self::Postgres(store) => store.role_member_count(group_id, role_id).await,
        }
    }

    pub async fn retrieve_roles_members(
        &self,
        group_id: Uuid,
    ) -> Result<Vec<RoleMembershipData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_roles_members(group_id).await,
            Self::Mysql(store) => store.retrieve_roles_members(group_id).await,
            Self::Postgres(store) => store.retrieve_roles_members(group_id).await,
        }
    }

    pub async fn retrieve_role_member(
        &self,
        group_id: Uuid,
        role_id: Uuid,
        principal_id: &str,
    ) -> Result<Option<RoleMembershipData>, StoreError> {
        match self {
            Self::Sqlite(store) => {
                store
                    .retrieve_role_member(group_id, role_id, principal_id)
                    .await
            }
            Self::Mysql(store) => {
                store
                    .retrieve_role_member(group_id, role_id, principal_id)
                    .await
            }
            Self::Postgres(store) => {
                store
                    .retrieve_role_member(group_id, role_id, principal_id)
                    .await
            }
        }
    }

    pub async fn retrieve_member_roles(
        &self,
        group_id: Uuid,
        principal_id: &str,
    ) -> Result<Vec<RoleMembershipData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_member_roles(group_id, principal_id).await,
            Self::Mysql(store) => store.retrieve_member_roles(group_id, principal_id).await,
            Self::Postgres(store) => store.retrieve_member_roles(group_id, principal_id).await,
        }
    }

    pub async fn retrieve_groups_by_id(
        &self,
        group_ids: &[Uuid],
    ) -> Result<Vec<GroupData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_groups_by_id(group_ids).await,
            Self::Mysql(store) => store.retrieve_groups_by_id(group_ids).await,
            Self::Postgres(store) => store.retrieve_groups_by_id(group_ids).await,
        }
    }

    pub async fn retrieve_roles_of_groups(
        &self,
        group_ids: &[Uuid],
    ) -> Result<Vec<RoleData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_roles_of_groups(group_ids).await,
            Self::Mysql(store) => store.retrieve_roles_of_groups(group_ids).await,
            Self::Postgres(store) => store.retrieve_roles_of_groups(group_ids).await,
        }
    }

    pub async fn retrieve_principal_roles(
        &self,
        principal_id: &str,
    ) -> Result<Vec<RoleMembershipData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_principal_roles(principal_id).await,
            Self::Mysql(store) => store.retrieve_principal_roles(principal_id).await,
            Self::Postgres(store) => store.retrieve_principal_roles(principal_id).await,
        }
    }

    pub async fn store_principal(&self, data: &PrincipalData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.store_principal(data).await,
            Self::Mysql(store) => store.store_principal(data).await,
            Self::Postgres(store) => store.store_principal(data).await,
        }
    }

    pub async fn retrieve_principal(
        &self,
        principal_id: &str,
    ) -> Result<Option<PrincipalData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_principal(principal_id).await,
            Self::Mysql(store) => store.retrieve_principal(principal_id).await,
            Self::Postgres(store) => store.retrieve_principal(principal_id).await,
        }
    }

    pub async fn delete_invite(&self, invite_id: Uuid) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.delete_invite(invite_id).await,
            Self::Mysql(store) => store.delete_invite(invite_id).await,
            Self::Postgres(store) => store.delete_invite(invite_id).await,
        }
    }

    pub async fn retrieve_invitation(
        &self,
        invite_id: Uuid,
    ) -> Result<Option<InvitationData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_invitation(invite_id).await,
            Self::Mysql(store) => store.retrieve_invitation(invite_id).await,
            Self::Postgres(store) => store.retrieve_invitation(invite_id).await,
        }
    }

    pub async fn retrieve_invitation_of(
        &self,
        group_id: Uuid,
        principal_id: &str,
    ) -> Result<Option<InvitationData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_invitation_of(group_id, principal_id).await,
            Self::Mysql(store) => store.retrieve_invitation_of(group_id, principal_id).await,
            Self::Postgres(store) => store.retrieve_invitation_of(group_id, principal_id).await,
        }
    }

    pub async fn store_invitation(&self, data: &InvitationData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.store_invitation(data).await,
            Self::Mysql(store) => store.store_invitation(data).await,
            Self::Postgres(store) => store.store_invitation(data).await,
        }
    }

    pub async fn delete_member_all_roles(
        &self,
        group_id: Uuid,
        principal_id: &str,
    ) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.delete_member_all_roles(group_id, principal_id).await,
            Self::Mysql(store) => store.delete_member_all_roles(group_id, principal_id).await,
            Self::Postgres(store) => store.delete_member_all_roles(group_id, principal_id).await,
        }
    }

    pub async fn retrieve_notices(&self, group_id: Uuid) -> Result<Vec<NoticeData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_notices(group_id).await,
            Self::Mysql(store) => store.retrieve_notices(group_id).await,
            Self::Postgres(store) => store.retrieve_notices(group_id).await,
        }
    }

    pub async fn store_notice(&self, data: &NoticeData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.store_notice(data).await,
            Self::Mysql(store) => store.store_notice(data).await,
            Self::Postgres(store) => store.store_notice(data).await,
        }
    }

    pub async fn retrieve_notice(&self, notice_id: Uuid) -> Result<Option<NoticeData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_notice(notice_id).await,
            Self::Mysql(store) => store.retrieve_notice(notice_id).await,
            Self::Postgres(store) => store.retrieve_notice(notice_id).await,
        }
    }

    pub async fn retrieve_bans(&self, group_id: Uuid) -> Result<Vec<BanData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_bans(group_id).await,
            Self::Mysql(store) => store.retrieve_bans(group_id).await,
            Self::Postgres(store) => store.retrieve_bans(group_id).await,
        }
    }

    pub async fn retrieve_ban(
        &self,
        group_id: Uuid,
        principal_id: &str,
    ) -> Result<Option<BanData>, StoreError> {
        match self {
            Self::Sqlite(store) => store.retrieve_ban(group_id, principal_id).await,
            Self::Mysql(store) => store.retrieve_ban(group_id, principal_id).await,
            Self::Postgres(store) => store.retrieve_ban(group_id, principal_id).await,
        }
    }

    pub async fn store_ban(&self, data: &BanData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.store_ban(data).await,
            Self::Mysql(store) => store.store_ban(data).await,
            Self::Postgres(store) => store.store_ban(data).await,
        }
    }

    pub async fn delete_ban(&self, group_id: Uuid, principal_id: &str) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.delete_ban(group_id, principal_id).await,
            Self::Mysql(store) => store.delete_ban(group_id, principal_id).await,
            Self::Postgres(store) => store.delete_ban(group_id, principal_id).await,
        }
    }

    pub async fn delete_member(
        &self,
        group_id: Uuid,
        principal_id: &str,
    ) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.delete_member(group_id, principal_id).await,
            Self::Mysql(store) => store.delete_member(group_id, principal_id).await,
            Self::Postgres(store) => store.delete_member(group_id, principal_id).await,
        }
    }

    pub async fn delete_role_member(&self, data: &RoleMembershipData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.delete_role_member(data).await,
            Self::Mysql(store) => store.delete_role_member(data).await,
            Self::Postgres(store) => store.delete_role_member(data).await,
        }
    }

    pub async fn store_role_member(&self, data: &RoleMembershipData) -> Result<bool, StoreError> {
        match self {
            Self::Sqlite(store) => store.store_role_member(data).await,
            Self::Mysql(store) => store.store_role_member(data).await,
            Self::Postgres(store) => store.store_role_member(data).await,
        }
    }

    /// `DeleteOldInvites` on whichever engine the pool names. The pin's timer
    /// calls it once a day (`GroupsService.cs` 150-165), and this is the half
    /// of that pair the service drives: `cleanup.rs` runs both passes.
    pub async fn delete_old_invites(&self) -> Result<(), StoreError> {
        match self {
            Self::Sqlite(store) => store.delete_old_invites().await,
            Self::Mysql(store) => store.delete_old_invites().await,
            Self::Postgres(store) => store.delete_old_invites().await,
        }
    }

    /// `DeleteOldNotices` on whichever engine the pool names, the other half of
    /// the pair (`GroupsService.cs` 150-165).
    pub async fn delete_old_notices(&self) -> Result<(), StoreError> {
        match self {
            Self::Sqlite(store) => store.delete_old_notices().await,
            Self::Mysql(store) => store.delete_old_notices().await,
            Self::Postgres(store) => store.delete_old_notices().await,
        }
    }
}
