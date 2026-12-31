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
//   Source/OpenSim.Data/IGroupsData.cs
//   Source/OpenSim.Data.SQLite/SQLiteGroupsData.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The Groups V2 stores and the service over them.
//!
//! The stores are the ports of `SQLiteGroupsData` (`store.rs`, Q33a, P1.10a),
//! of `MySQLGroupsData` (`mysql.rs`, Q33b, P1.10b) and of `PGSQLGroupsData`
//! (`postgres.rs`, Q33c, P1.10c), the `IGroupsData` plugins a standalone runs
//! with the local connector on each engine. Each store is its own type over
//! the same `model` rows, because the plugins read the same eight tables with
//! different statements and different readers; each has the pinned oracle and
//! a two-way cross-read, and `docs/found/Q33b.md` records where the MySQL and
//! SQLite stores differ. The service runs on [`GroupsStoreBackend`], the enum
//! of the three, so one service code answers `POST /groups` on whichever
//! engine the ini names (Q33f).
//!
//! The service reads, `GroupRules` and `POST /groups` are P1.10d (Q33d):
//! `service.rs` follows `GroupsService`'s read half, `rules.rs` follows
//! `GroupRules`, `wire.rs` follows `GroupsDataUtils`' record forms and
//! `http.rs` follows `GroupsServiceRobustConnector`'s dispatcher and its
//! nine read methods.
//!
//! The writes (`PUTGROUP`, `ADDAGENTTOGROUP`, `PUTROLE`, `BAN`, …) are
//! P1.10e (Q33e): the eleven write methods join `service.rs`, the eleven
//! handlers their dispatcher joins, and the powers the write paths'
//! permission tests name join `rules.rs`. The `BAN` split carries one bound
//! the pin has none of — `groups.ban-entries` counts the entries and refuses
//! past 4,096, because the body bound caps bytes and not the store statements
//! each entry runs. The dispatcher's remaining unknown methods still answer
//! as it answers any method it does not know.
//!
//! The change notices are P1.10f (Q33f): `change_notice.rs` is
//! `GroupsChangeNotice.cs`, Robust's notifier telling the region servers of
//! each change to a group when `[Groups] SecretKey` is set, and the key gate
//! and the notifier branch it wires at `GroupsServiceRobustConnector.cs`
//! 143-149, 173-179 and 84-111 join `http.rs` and `open.rs`. The region
//! half of the file is ported with it and not mounted: the Ferroan region's
//! client has no groups cache to forget from, and the cache wrapper and the
//! region's `Listen` are P5.31b (Q770).
//!
//! The hypergrid class is P1.14f1 (Q37f1): `hg.rs` is `HGGroupsService.cs` and
//! `HGGroupsServiceRobustConnector.cs`, `POST /hg-groups` beside `POST
//! /groups` over the same `[Groups]` section and the same stores, adding to the
//! rules above rather than restating them. It is a second connector, so a grid
//! that serves both lists both, each router mounting on the listener its own
//! entry names and not necessarily on the other's; `open.rs` carries its ini
//! pass — the `HomeURI` chain, the two `LoadPlugin` keys and the
//! `ControlPlaneAccess` its handler gates `POSTGROUP` and `ADDNOTICE` with.
//! `GroupsServiceHGConnector` in the same file is the client half, the calls
//! this grid makes to a group's **own** grid, which is the other direction and
//! is what P1.14f2's two-grid scenario drives.
//!
//! The retention pass is Q824: `cleanup.rs` is the timer `GroupsService.cs`
//! 150-165 starts in the constructor a connector runs, and the first thing
//! outside a test that calls the three stores' `delete_old_notices` and
//! `delete_old_invites` — `docs/found/Q33e.md` scoped the timer out when it
//! ported the rest of that constructor. On PostgreSQL the pin's own statements
//! fail there and remove nothing (TB266); the statements the port issues work,
//! and the difference is `D-Q824`.

mod backend;
mod change_notice;
mod cleanup;
mod hg;
mod http;
mod model;
mod mysql;
#[cfg(test)]
mod mysql_tests;
mod open;
mod postgres;
mod rules;
mod service;
mod store;
#[cfg(test)]
mod tests;
mod wire;

pub use backend::GroupsStoreBackend;
pub use change_notice::{
    ChangeNotifier, GATHER, GroupsCache, GroupsChangeNotifier, GroupsChangedHandler, KEY_HEADER,
    NOTICE_REPLY_BYTES, NoticeReply, PATH, Poster, ServerLister, agents_of, body, changes_a_group,
    forget, forget_groups, groups_of, key_matches, listen, register_cache,
};
pub use hg::{
    GroupsServiceHGConnector, HgError, HgGroupsHttp, HgGroupsService, HttpNoticeOrigin,
    NoticeOrigin, REPLY_BYTES as HG_REPLY_BYTES, REQUEST_BYTES as HG_REQUEST_BYTES,
    UniversalUserIdentifier, parse_universal_user_identifier,
};
pub use http::{BAN_ENTRIES, GroupsHttp, QUERY_BYTES, REQUEST_BYTES};
pub use model::{
    BATCH_SIZE, BanData, DEFAULT_REALM, GroupData, InvitationData, MembershipData, NoticeData,
    OLD_ROWS_SECONDS, PrincipalData, RoleData, RoleMembershipData, TABLES, Table, escape_like,
    omv_uuid, omv_uuid_ctor, omv_uuid_parsed, search_pattern,
};
pub use mysql::{LIKE_ESCAPE, MysqlGroupsStore, prefix_pattern};
pub use open::{CONNECTOR, GroupsOpenError, HG_CONNECTOR, SECTION, open_local_service};
pub use postgres::PgGroupsStore;
pub use rules::{
    ALL_POWERS, ASSIGN_MEMBER, ASSIGN_MEMBER_LIMITED, CHANGE_ACTIONS, CHANGE_IDENTITY,
    CHANGE_OPTIONS, CREATE_ROLE, DELETE_ROLE, EJECT, GROUP_BAN_ACCESS, INVITE, JOIN_CHAT,
    MEMBER_VISIBLE, RECEIVE_NOTICES, REMOVE_MEMBER, ROLE_PROPERTIES, Rules, SEND_NOTICES,
    owner_role_of, powers_of,
};
pub use service::{
    BanRecord, DEFAULT_EVERYONE_POWERS, FindHit, GroupRecord, GroupsError, GroupsService,
    InviteInfo, MAX_BANS, MemberRecord, MembershipRecord, NoticeInfo, NoticeRecord,
    OFFICERS_POWERS, OWNER_POWERS, REPLY_ROWS, RoleMemberRecord, RoleRecord,
};
pub use store::{GroupsStore, MAX_STORE_ROW_BYTES, MAX_STORE_ROWS, StoreError};
// The four record forms a hypergrid connector's answer holds, out of the
// private reply-writing module. The oracle records each one through the pin's
// own `GroupsDataUtils` counterpart, which the connector calls at
// `GroupsServiceHGConnector.cs` 116, 139, 166 and 194, so the replay of
// `fixtures/groups/hg-groups.json` renders a connector answer through these
// and not through a second copy of the key list: the two copies could then
// disagree with each other and both match a fixture nobody checks (Q37f1).
// The region's remote connector builds the PUTGROUP body with the pin's own
// record form (Q748): `GroupsServiceRemoteConnector.cs` 95 and 125 call
// `GroupsDataUtils.GroupRecord(ExtendedGroupRecord)` before they add
// `RequestingAgentID`, `OP` and `METHOD`, and `wire.rs`'s header names this
// region-side connector as the reader the other eight forms belong to.
pub use wire::{group_record, members_record, role_members_record, roles_record};
