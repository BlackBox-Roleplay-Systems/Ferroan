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
// Ported from Addons/OpenSim.Addons.Groups/{GroupsModule,GroupsExtendedData}.cs,
// Remote/{GroupsServiceRemoteConnectorModule,GroupsServiceRemoteConnector,GroupsSecretKey}.cs,
// Local/GroupsServiceLocalConnectorModule.cs, Service/{GroupsService,GroupsServiceBase,GroupRules}.cs,
// Hypergrid/GroupsServiceHGConnectorModule.cs,
// Source/OpenSim.Data.SQLite/SQLiteGroupsData.cs, Source/OpenSim.Data/IGroupsData.cs,
// Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/{GroupsModule,XmlRpcGroupsServicesConnectorModule}.cs
// and Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (RefreshGroupMembership)
// at Tranquillity c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// GetGroupRecord was read again at 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// The local connector's Init, Initialise and Close, and the store base
// constructor's config reads and throws, were read again at
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Q747).
// The nine calls Q748 adds — CreateGroup, UpdateGroup, GetGroupRecord,
// FindGroups, AddGroupRole, UpdateGroupRole, RemoveGroupRole, GetGroupRoles
// and GetGroupRoleMembers — and the record conversions they read and build
// were read again at 7dbaf74dd6d4c520d31875b7e37a31fade29323a in
// {IGroupsServicesConnector,GroupsModule,GroupsExtendedData}.cs,
// Remote/{GroupsServiceRemoteConnector,GroupsServiceRemoteConnectorModule,
// GroupsServiceRobustConnector,RemoteConnectorCacheWrapper}.cs,
// Local/GroupsServiceLocalConnectorModule.cs, Service/GroupsService.cs,
// Source/OpenSim.Framework/GroupData.cs,
// Source/OpenSim.Data.SQLite/SQLiteGroupsData.cs and
// Source/OpenSim.Server.Base/ServerUtils.cs.
// Those files match c401bceecd outside the Jolt module.
// The five calls Q750 adds — GetGroupBans, ChangeGroupBans, AddGroupNotice,
// GetGroupNotice and GetGroupNotices — and the two record forms they read and
// build were read again at 7dbaf74dd6d4c520d31875b7e37a31fade29323a in
// {IGroupsServicesConnector,GroupsExtendedData}.cs,
// Remote/GroupsServiceRemoteConnector.cs,
// Local/GroupsServiceLocalConnectorModule.cs and Service/GroupsService.cs.
// The thirteen calls Q751 adds — GetGroupMembers, AddAgentToGroup,
// RemoveAgentFromGroup, AddAgentToGroupInvite, GetAgentToGroupInvite,
// RemoveAgentToGroupInvite, AddAgentToGroupRole, RemoveAgentFromGroupRole,
// GetAgentGroupRoles, SetAgentActiveGroup, SetAgentActiveGroupRole,
// UpdateMembership and GetAgentGroupMembership — and the three record forms
// they read were read again at 7dbaf74dd6d4c520d31875b7e37a31fade29323a in
// {IGroupsServicesConnector,GroupsExtendedData,ForeignImporter}.cs,
// Remote/{GroupsServiceRemoteConnector,GroupsServiceRobustConnector}.cs,
// RemoteConnectorCacheWrapper.cs,
// Local/GroupsServiceLocalConnectorModule.cs, Service/GroupsService.cs and
// Source/OpenSim.Framework/GroupData.cs.
// The reply condition `SynchronousRestFormsRequester` answers for a 200 whose
// `ContentLength` is absent or zero, which the create call reads, was read at
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a in
// Source/OpenSim.Framework/WebUtil.cs; nothing there is copied.
// `GetAgentGroupMemberships` and the three forms it reads and builds — the
// interface declaration, the local module's pass-through, the remote module's
// detour through `GetMemberships` and the row list the `ALL` handler answers —
// were read again at 7dbaf74dd6d4c520d31875b7e37a31fade29323a in
// {IGroupsServicesConnector,GroupsModule,GroupsExtendedData}.cs,
// Remote/{GroupsServiceRemoteConnector,GroupsServiceRemoteConnectorModule,
// GroupsServiceRobustConnector}.cs, RemoteConnectorCacheWrapper.cs,
// Local/GroupsServiceLocalConnectorModule.cs, Service/GroupsService.cs and
// Source/OpenSim.Framework/GroupData.cs.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Group memberships for the region's parcel overlay, and the group service's
//! region-side calls.
//!
//! The Remote connector reads Robust. The Local connector is the pin's own
//! local module's shape: `GroupsServiceLocalConnectorModule` constructs a
//! `GroupsService` in `Init` (64-68), and the region reads that one service
//! — the set of rules the Robust connector's service also runs — instead of
//! a second hand-written read of the same `os_groups` tables. The service
//! answers `GetAgentGroupMemberships`, `GetGroupRecord` and
//! `GetAgentActiveMembership` plus `MembershipOf` itself; this module maps
//! each to the region's shape. `active_membership` is the read
//! `GroupsModule.SendDataUpdate` makes for packet 387.
//!
//! The nine calls `IGroupsServicesConnector` (35-47) names beyond those reads
//! join here in Q748, one set of rules behind both connectors: the Remote arm
//! posts the form `GroupsServiceRemoteConnector` posts and reads the reply
//! `GroupsDataUtils` builds, and the Local arm delegates to the one
//! `GroupsService` the pin's local module runs. Where the pin's own two
//! connectors disagree — an empty search, an update of a group with no row —
//! the disagreement is each one's answer, and `docs/found/Q748.md` records it
//! with the run that shows it. The cache wrapper that sits between the remote
//! connector and its module is P5.31b (Q770) and is not ported, so the Remote
//! arm is the delegate the wrapper calls.
//!
//! The five calls the same interface names at 56-58 and 93-96 — the group's
//! bans, the ban and unban write, and the one notice, the notice by id and the
//! group's notices — join here in Q750 behind the same two arms. A ban
//! withdraws the banned avatar's pending invitation and leaves its membership
//! alone, because the viewer ejects banned members itself; the cap on how many
//! bans a group stores is the service's, and the region's own cap on what it
//! shows is P5.27b (Q764) and not this row.
//!
//! The thirteen calls `IGroupsServicesConnector` names at 41, 49-50, 52-53,
//! 59, 61-63, 65, 68-69 and 80 join here in Q751 behind the same two arms: the
//! member list, the add and the eject, the invite stored and read and
//! withdrawn, the two role-membership writes and the roles an avatar holds, the
//! active group and its role, the accept-notices flag, and one member's view of
//! one group. Every refusal by power is one of those answers, and each is a
//! case the live run measures on both arms.
//!
//! Seven of the thirteen are `void` on the interface. The pin's remote
//! connector answers a bool for two of them and a membership for a third
//! (`GroupsServiceRemoteConnector.cs` 453-474, 476-497 and 527-547), and
//! neither module answers a value with any of those three or with
//! `RemoveAgentFromGroup` (`GroupsServiceLocalConnectorModule.cs` 225-228,
//! 258-266 and 273-276; `GroupsServiceRemoteConnectorModule.cs` 214-221,
//! 223-229 and 308-322). The region answers the contract, so those seven answer
//! nothing on either arm and what they did is read back through the reads beside
//! them.
//!
//! The one answer the remote arm makes that the service does not is
//! `AddAgentToGroup`'s "Internal error" (`GroupsServiceRobustConnector.cs`
//! 353-355), and no row reaches it: the service stores the membership before it
//! answers true (`GroupsService.cs` 988), and neither `AddAgentToGroup` nor the
//! `GetAgentGroupMembership` the handler then calls narrows the principal
//! through `MemberPrincipal` (484-535, 758-780), so the row read back at 353 is
//! the one just stored. `docs/found/Q751.md` carries both.
use crate::{
    config::{RegionConfigError, boolean, boolean_or, check_uri, value},
    grid::GridError,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use ferroan_client::CreateWriteSlots;
use ferroan_config::Config;
use ferroan_http::{Field, FieldMap, FormOptions, parse_xml_response, post_form_with_client_text};
use ferroan_services::{
    groups::{
        FindHit, GroupRecord, GroupsError, GroupsService, InviteInfo, MemberRecord,
        MembershipRecord, NoticeInfo, NoticeRecord, RoleMemberRecord, RoleRecord,
        group_record as group_record_form, omv_uuid_ctor, open_local_service,
        parse_universal_user_identifier,
    },
    parse_bool, parse_i32, parse_u8, parse_u32, parse_u64,
};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use uuid::Uuid;

/// No Debug: the dedicated HTTP client can carry the configured service key.
#[derive(Clone)]
pub struct GroupsClient {
    source: Option<Source>,
    /// `GroupsModule.NoticesEnabled`, read only once a connector answered
    /// every setup gate, as the C# module reads it after its gates.
    notices_enabled: bool,
    /// `GroupsModule.m_levelGroupCreate`, the second of the two settings
    /// `Initialise` reads after its gates (61-92). `CreateGroup` (985-987)
    /// compares the requester's staff level against it and refuses below it.
    /// The field initialiser is `0` (57), and `Initialise` returns at three
    /// points before it reads the key — no `[Groups]` section (65-69),
    /// `Enabled` false (73-76) and `Module` not `Name` (78-83) — so a
    /// configuration that registers no module keeps the initialiser.
    level_group_create: i32,
}

impl Default for GroupsClient {
    /// The shipped default: no connector registered, notices on and the create
    /// gate at zero — `LevelGroupCreate` is commented out at
    /// `RegionServerDefaults.ini` 2756, so the shipped configuration takes the
    /// read's own default of 0.
    fn default() -> Self {
        Self {
            source: None,
            notices_enabled: true,
            level_group_create: 0,
        }
    }
}

#[derive(Clone)]
enum Source {
    Remote(Remote),
    /// The local connector's gates answered and its service has not opened
    /// yet. The pin's module is not live until `Initialise` completes —
    /// `Init` at 84, then `m_Enabled = true` at 85 — and the region's
    /// [`resolve_groups`](crate::config::RegionConfig::resolve_groups) opens
    /// the service before startup hands the client to consumers.
    PendingLocal,
    Local(Local),
}

#[derive(Clone)]
struct Remote {
    endpoint: String,
    http: reqwest::Client,
}

#[derive(Clone)]
struct Local {
    service: Arc<GroupsService>,
    /// The region's shared places for the durable group creates it has begun
    /// (Q759's seventh FIX). One `Arc` for every clone of this client, so every
    /// circuit of the region spends from the same figure and not from one each:
    /// a circuit's worker retains its create's driver only while that driver
    /// holds one of these places, and the figure is what bounds what a busy store
    /// can retain across the circuits that have gone away. It lives here and not
    /// on the client beside [`create_writes_here`](GroupsClient::create_writes_here)
    /// so the two cannot disagree — a source that is not local has no places to
    /// spend, and one that is has exactly this budget.
    writes: Arc<CreateWriteSlots>,
}

/// The agent's active group as `GroupsModule.SendDataUpdate` copies it: the
/// group name, the selected role's title, and the powers of every role the
/// agent holds there.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveMembership {
    pub group_id: Uuid,
    pub group_name: String,
    pub group_title: String,
    pub group_powers: u64,
}

/// One row of `ExtendedGroupBanData` (`GroupsExtendedData.cs` 33-38), the two
/// fields both connectors build and the only two the interface carries: the
/// banned avatar's principal text and the second the ban was stored. `BanTime`
/// is an `int` on both arms — the remote connector `int.TryParse`s the reply's
/// text (`GroupsServiceRemoteConnector.cs` 383) and the local module the same
/// of the stored `BanTime` cell
/// (`GroupsServiceLocalConnectorModule.cs` 240) — so a text either refuses
/// answers zero and not an error. The service's own
/// [`BanRecord`](ferroan_services::groups::BanRecord) keeps the
/// stored text as it is, because `HandleGetBans`
/// (`GroupsServiceRobustConnector.cs` 549-553) writes that text out and the
/// wire carries it, not the int.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BanEntry {
    pub agent_id: String,
    pub ban_time: i32,
}

/// `int.TryParse(t.ToString(), out int n) ? n : 0` — the local module's read of
/// the stored `BanTime` cell (`GroupsServiceLocalConnectorModule.cs` 240) and
/// the remote connector's of the reply's text
/// (`GroupsServiceRemoteConnector.cs` 383), the two reading the one cell the
/// store wrote. A text the parse refuses answers zero, so a ban stored before
/// the epoch and a junk cell are both zero and neither is an error.
fn ban_time_of(text: &str) -> i32 {
    parse_i32(text).unwrap_or(0)
}

/// `[Groups] key` as the module's `Initialise` reads it —
/// `groupsConfig.GetInt(key, default)` (`GroupsModule.cs` 89) — through the
/// same signed-32-bit text the region's other `[Groups]` readers take. Absent
/// answers `default`; a text the parse refuses stops startup, as
/// `boolean_or` does for the section's two booleans and `economy_int` does for
/// `[Economy]`. The parse is `csharp_int`'s, so the six whitespace characters,
/// trailing NULs and optional sign .NET allows are allowed here too.
fn groups_int(config: &Config, key: &'static str, default: i32) -> Result<i32, RegionConfigError> {
    match config.get("Groups", key) {
        None => Ok(default),
        Some(text) => {
            parse_i32(text).ok_or_else(|| value("Groups", key, "expected a signed 32-bit integer"))
        }
    }
}

impl GroupsClient {
    pub fn from_config(config: &Config) -> Result<Self, RegionConfigError> {
        if config.get("Modules", "Setup_GroupsModule") == Some("disabled")
            || !boolean(config, "Groups", "Enabled")?
        {
            return Ok(Self::default());
        }
        let module = config.get("Groups", "Module");
        let connector = config.get("Groups", "ServicesConnectorModule");
        let setup = match (module, connector) {
            (Some("Groups Module V2"), Some("Groups Remote Service Connector")) => {
                "Setup_GroupsServiceRemoteConnectorModule"
            }
            (Some("Groups Module V2"), Some("Groups Local Service Connector")) => {
                "Setup_GroupsServiceLocalConnectorModule"
            }
            (Some("Groups Module V2"), Some("Groups HG Service Connector")) => {
                "Setup_GroupsServiceHGConnectorModule"
            }
            // The legacy module defaults this key to its XML-RPC connector.
            (Some("GroupsModule"), None | Some("XmlRpcGroupsServicesConnector")) => {
                "Setup_XmlRpcGroupsServicesConnectorModule"
            }
            _ => return Ok(Self::default()),
        };
        if config.get("Modules", setup) == Some("disabled") {
            return Ok(Self::default());
        }
        if connector == Some("Groups Local Service Connector") {
            local_gates(config)?;
            return Ok(Self {
                source: Some(Source::PendingLocal),
                notices_enabled: boolean_or(config, "Groups", "NoticesEnabled", true)?,
                level_group_create: groups_int(config, "LevelGroupCreate", 0)?,
            });
        }
        if connector == Some(crate::hg_groups::NAME) {
            // The Hypergrid connector's arrival path is wired (`hg_arrival.rs`,
            // Q756's review-fix round), and the pin loads the region on this
            // pair, so the region starts. Its group-service half — the
            // `IGroupsServicesConnector` region from 184 onward — is not
            // ported: a membership answer through the HG connector needs the
            // foreign-user split P1.14 owns. The region therefore runs with no
            // membership source, and says so loudly rather than silently.
            tracing::warn!(
                "ferroan-region: ServicesConnectorModule is Groups HG Service Connector; group membership through the HG connector is not ported (P1.14), so the region starts without a membership source; the Hypergrid arrival path is wired"
            );
            return Ok(Self::default());
        }
        if connector != Some("Groups Remote Service Connector") {
            return Err(value(
                "Groups",
                "ServicesConnectorModule",
                "unsupported group membership source; supported pairs: Groups Module V2 with Groups Remote Service Connector, or Groups Module V2 with Groups Local Service Connector on SQLite",
            ));
        }
        let uri = config.get("Groups", "GroupsServerURI").unwrap_or_default();
        check_uri(uri).map_err(|why| value("Groups", "GroupsServerURI", why))?;
        let setting = |key| {
            config
                .get("Groups", key)
                .or_else(|| config.get("Network", key))
                .unwrap_or_default()
        };
        let mut headers = HeaderMap::new();
        if setting("AuthType") == "BasicHttpAuthentication" {
            let credentials = format!(
                "{}:{}",
                setting("HttpAuthUsername"),
                setting("HttpAuthPassword")
            );
            let encoded = format!("Basic {}", STANDARD.encode(credentials));
            let mut auth = HeaderValue::from_str(&encoded)
                .map_err(|_| value("Groups", "AuthType", "invalid credentials"))?;
            auth.set_sensitive(true);
            headers.insert(AUTHORIZATION, auth);
        }
        if let Some(key) = config.get("Groups", "SecretKey").filter(|s| !s.is_empty()) {
            let mut header = HeaderValue::from_str(key)
                .map_err(|_| value("Groups", "SecretKey", "invalid HTTP header value"))?;
            header.set_sensitive(true);
            headers.insert("x-opensim-groups-key", header);
        }
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| value("Groups", "GroupsServerURI", "could not open HTTP client"))?;
        Ok(Self {
            source: Some(Source::Remote(Remote {
                endpoint: format!("{}/groups", uri.trim_end_matches('/')),
                http,
            })),
            notices_enabled: boolean_or(config, "Groups", "NoticesEnabled", true)?,
            level_group_create: groups_int(config, "LevelGroupCreate", 0)?,
        })
    }

    /// The pin's `Init` (`GroupsServiceLocalConnectorModule.cs` 64-68) as the
    /// region's startup pass: a pending local source's service opens here,
    /// and a failure is the pin's constructor throwing inside `Initialise`,
    /// which the module loader does not catch
    /// (`RegionModulesControllerPlugin.cs` 173-184), so the region's start
    /// stops with it. A remote or absent source is already final at
    /// [`from_config`](Self::from_config), and this returns it unchanged.
    pub async fn open(config: &Config) -> Result<Self, RegionConfigError> {
        let mut client = Self::from_config(config)?;
        let source = match client.source {
            Some(Source::PendingLocal) => Some(Source::Local(Local {
                service: Arc::new(
                    open_local_service(config)
                        .await
                        .map_err(RegionConfigError::Groups)?,
                ),
                // Q759's seventh FIX: one budget for the whole region's local
                // store, held inside the source every clone of this client
                // shares, so the creates of every circuit spend from the same
                // figure and not from one each.
                writes: Arc::new(CreateWriteSlots::new()),
            })),
            source => source,
        };
        client.source = source;
        Ok(client)
    }

    /// Close the local service's pools, as `GroupsService::close` does. The
    /// pin's local module `Close()` (135-137) is empty, so no production
    /// caller closes; the region's tests do, because a test that opens a
    /// temporary database leaves no handle behind (docs/TESTING.md).
    pub async fn close(&self) {
        if let Some(Source::Local(local)) = &self.source {
            local.service.close().await;
        }
    }

    /// All group IDs the agent holds a membership row for, including the
    /// memberships with no roles and their zero powers. `IsMemberOf`
    /// (`LandObject.cs` 745-746) is `GetMembershipData(group, user) is not
    /// null`, and the pinned connector answers a record whenever the group
    /// row and the membership row both exist, whatever the powers and with
    /// no active-group filter (`GroupsModule.cs` 933-941 over
    /// `GroupsService.cs` 763-781; the powers answer reads zero roles as
    /// zero at 807, and the remote HTTP path mirrors the same rows at
    /// `GroupsServiceRemoteConnector.cs` 245). Key presence is therefore
    /// the membership and the unsigned mask carries the rights — the
    /// reading `LandObject.IsMemberOf` and `PermissionsModule.IsGroupMember`
    /// (530-544) both depend on. `docs/found/Q647.md` records the chain.
    pub async fn memberships(&self, agent: Uuid) -> Result<BTreeMap<Uuid, u64>, GridError> {
        match &self.source {
            None => Ok(BTreeMap::new()),
            Some(Source::Remote(remote)) => remote_memberships(remote, agent).await,
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_memberships(&local.service, agent).await,
        }
    }

    /// `GroupsModule.GetGroupRecord(id)` is not null. No connector, the zero
    /// id, a failed call or no row is false. A store error is no group.
    pub async fn group_exists(&self, group: Uuid) -> bool {
        if group.is_nil() {
            return false;
        }
        match &self.source {
            None => false,
            Some(Source::Remote(remote)) => remote_group_exists(remote, group).await,
            Some(Source::PendingLocal) => false,
            Some(Source::Local(local)) => local_group_exists(&local.service, group).await,
        }
    }

    /// `GroupsModule` loaded: a connector answered every setup gate and, for
    /// the local one, its service opened. The pin's `AddRegion` (100-108)
    /// registers the connector only while `m_Enabled`, which `Initialise`
    /// sets after `Init` completes (84-85), and every handler checks this
    /// first.
    pub fn registered(&self) -> bool {
        match &self.source {
            None | Some(Source::PendingLocal) => false,
            Some(Source::Remote(_)) | Some(Source::Local(_)) => true,
        }
    }

    /// `GroupsModule.NoticesEnabled`, true unless the configuration says false.
    pub fn notices_enabled(&self) -> bool {
        self.notices_enabled
    }

    /// Whether a create made through this client writes into the store this
    /// process owns, and so is work this region has begun by the time the
    /// service answers (Q759's fifth FIX).
    ///
    /// True for the local connector alone. `GroupsService.CreateGroup`
    /// (`GroupsService.cs` 169-215) stores the group row and then writes its
    /// three roles and its founder's membership as five further separate
    /// statements, each its own call into the store, with no transaction around
    /// them — the pin's `SQLiteGroupsData` has none either — so a driver
    /// cancelled between two of them leaves the name taken with no founder in
    /// it. The remote connector posts one request to another grid, whose own
    /// engine runs its own `CreateGroup` to completion whatever this region does
    /// with the request, so there is no half-written state here to protect and
    /// waiting on it would retain a task per disconnected viewer.
    ///
    /// `PendingLocal` answers false: the service has not opened, so
    /// [`create_group`](Self::create_group) answers an error and writes nothing.
    /// A caller reads this only after [`registered`](Self::registered), which
    /// both connectors that can write answer true.
    ///
    /// Since the seventh FIX the bridge itself asks
    /// [`create_write_slots`](Self::create_write_slots) rather than this, because
    /// the answer it needs is the budget and not the yes; the two agree by
    /// construction, each matching `Source::Local` alone, and
    /// `only_a_local_creates_driver_is_marked_as_holding_writes` holds the boolean
    /// half while `every_circuit_spends_from_one_regions_shared_create_places`
    /// holds the budget half.
    pub fn create_writes_here(&self) -> bool {
        matches!(self.source, Some(Source::Local(_)))
    }

    /// The region's shared places for the durable group creates it has begun, or
    /// `None` when a create made through this client does not write into the
    /// store this process owns (Q759's seventh FIX).
    ///
    /// `Some` exactly when [`create_writes_here`](Self::create_writes_here) is
    /// true, and the same `Arc` for every clone of this client: the region holds
    /// one budget inside its local source and the circuits each hold a clone of
    /// the client, so every circuit of the region spends from that one figure and
    /// not from one each. That is what the figure is for. A circuit's worker
    /// retains a create's driver only while the driver is inside the durable
    /// write, and a driver cannot be inside it without holding one of these
    /// places, so the workers a busy store retains for the circuits that have
    /// gone away are bounded by this budget and not by the count of circuits that
    /// left — `client.group-requests`' eight is per circuit and never sees their
    /// combined total.
    ///
    /// The driver takes a place immediately before `GroupsService.CreateGroup`
    /// and gives it back when that call returns, so everything in front of the
    /// write — the duplicate-name read, the level gate and the wait for the place
    /// itself — stays cancellable with the driver and writes nothing.
    pub fn create_write_slots(&self) -> Option<Arc<CreateWriteSlots>> {
        match &self.source {
            Some(Source::Local(local)) => Some(Arc::clone(&local.writes)),
            None | Some(Source::PendingLocal) | Some(Source::Remote(_)) => None,
        }
    }

    /// `GroupsModule.m_levelGroupCreate` (`GroupsModule.cs` 57, read at 89),
    /// the staff level `CreateGroup` (986) requires. Zero in every
    /// configuration that registers no module, because the C# field
    /// initialiser is zero and `Initialise` returns before 89 in each of those
    /// cases — so the shipped `[Groups] Enabled` false and an unknown
    /// `Module` both leave the gate at zero rather than at a default read
    /// from the file.
    pub fn level_group_create(&self) -> i32 {
        self.level_group_create
    }

    /// The agent's active group, or `None` when no principal row, no active
    /// group, no group row or no membership row answers — `SendDataUpdate`
    /// then sends the zero defaults. A failed call is an error.
    pub async fn active_membership(
        &self,
        agent: Uuid,
    ) -> Result<Option<ActiveMembership>, GridError> {
        match &self.source {
            None => Ok(None),
            Some(Source::Remote(remote)) => remote_active_membership(remote, agent).await,
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_active_membership(&local.service, agent).await,
        }
    }

    /// `IGroupsServicesConnector.CreateGroup` (35-36): the new group's id, or
    /// the zero id and the reason it was not created. `GroupsModule.CreateGroup`
    /// (1005-1019) sends both to the viewer, and both connectors carry a
    /// reason — the local module passes the service's own through
    /// (`GroupsServiceLocalConnectorModule.cs` 143-150), and the remote one
    /// reads the `REASON` of a `NULL` result
    /// (`GroupsServiceRemoteConnector.cs` 103-107), which
    /// `HandleAddOrUpdateGroup` writes with `NullResult` whenever it answers
    /// one (283-288, 931-935). A 200 whose body is empty is not that case:
    /// the connector answers its null before the parse
    /// (`GroupsServiceRemoteConnector.cs` 720-721, `WebUtil.cs` 1280-1286),
    /// `CreateGroup`'s null branch leaves the reason empty (100-101), the
    /// wrapper answers `UUID.Zero` (`RemoteConnectorCacheWrapper.cs` 156-157)
    /// and the module sends the zero id with the empty reason
    /// (`GroupsModule.cs` 1019) — which is what a call with an empty body
    /// answers here. A *parsed* reply with no `RESULT` at all is the pin's
    /// unguarded index at 103, and answers [`GridError::InvalidReply`] as the
    /// throw there would.
    ///
    /// The group is created with its three roles and its founder as
    /// `GroupsService.CreateGroup` (169-215) creates them; TB331 records the
    /// founder's Officers membership that the pin's dead second call never
    /// stores. No connector registered answers the zero id and no reason, as
    /// the reads above answer the empty shape: every `GroupsModule` handler
    /// checks `m_Enabled` first, so a caller reads
    /// [`registered`](Self::registered) before it calls this.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_group(
        &self,
        requesting: Uuid,
        name: &str,
        charter: &str,
        show_in_list: bool,
        insignia_id: Uuid,
        membership_fee: i32,
        open_enrollment: bool,
        allow_publish: bool,
        mature_publish: bool,
        founder_id: Uuid,
    ) -> Result<(Uuid, String), GridError> {
        match &self.source {
            None => Ok((Uuid::nil(), String::new())),
            Some(Source::Remote(remote)) => {
                remote_create_group(
                    remote,
                    requesting,
                    name,
                    charter,
                    show_in_list,
                    insignia_id,
                    membership_fee,
                    open_enrollment,
                    allow_publish,
                    mature_publish,
                    founder_id,
                )
                .await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_create_group(
                    &local.service,
                    requesting,
                    name,
                    charter,
                    show_in_list,
                    insignia_id,
                    membership_fee,
                    open_enrollment,
                    allow_publish,
                    mature_publish,
                    founder_id,
                )
                .await
            }
        }
    }

    /// `IGroupsServicesConnector.UpdateGroup` (37-38): whether the service
    /// answered the update. The interface carries an `out string reason`, and
    /// neither connector ever assigns it — the local module sets it empty and
    /// answers true whatever the service did
    /// (`GroupsServiceLocalConnectorModule.cs` 152-158), and the remote module
    /// sets it empty around the wrapper's bool
    /// (`GroupsServiceRemoteConnectorModule.cs` 168-180) — so this returns the
    /// bool alone, as `GroupsModule.UpdateGroupInfo` (949-959) reads it.
    ///
    /// The two connectors disagree on a group with no row: the local module's
    /// true is unconditional, and the remote one answers null because
    /// `HandleAddOrUpdateGroup` re-reads the record and writes
    /// `NullResult("Internal Error")` when the row is gone (279-288). Both
    /// answers are the pin's; `docs/found/Q748.md` records the run.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_group(
        &self,
        requesting: Uuid,
        group: Uuid,
        charter: &str,
        show_in_list: bool,
        insignia_id: Uuid,
        membership_fee: i32,
        open_enrollment: bool,
        allow_publish: bool,
        mature_publish: bool,
    ) -> Result<bool, GridError> {
        match &self.source {
            None => Ok(false),
            Some(Source::Remote(remote)) => {
                remote_update_group(
                    remote,
                    requesting,
                    group,
                    charter,
                    show_in_list,
                    insignia_id,
                    membership_fee,
                    open_enrollment,
                    allow_publish,
                    mature_publish,
                )
                .await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_update_group(
                    &local.service,
                    requesting,
                    group,
                    charter,
                    show_in_list,
                    insignia_id,
                    membership_fee,
                    open_enrollment,
                    allow_publish,
                    mature_publish,
                )
                .await
            }
        }
    }

    /// `IGroupsServicesConnector.GetGroupRecord` (39): the group's record, or
    /// `None` when no row answers. The id wins over the name on both
    /// connectors — the local module tests it first
    /// (`GroupsServiceLocalConnectorModule.cs` 160-168), and the remote one
    /// sends it first and Robust reads it first
    /// (`GroupsServiceRobustConnector.cs` 307-316) — and a zero id with no
    /// name answers `None` without a request on the remote side (138-139).
    ///
    /// The two differ on an empty name with a zero id: the local module tests
    /// `GroupName != null`, so it asks the store for a group named `""`, and
    /// the remote connector tests `IsNullOrEmpty` and sends nothing. Neither
    /// can find a row — the store's name lookup is an equality on the name
    /// column, and no group is stored unnamed — and the difference is one
    /// statement, recorded in `docs/found/Q748.md`.
    ///
    /// `requesting` rides in the form and no connector reads it: the service's
    /// two `GetGroupRecord` overloads (250-262) never look at it.
    pub async fn group_record(
        &self,
        requesting: Uuid,
        group: Uuid,
        name: Option<&str>,
    ) -> Result<Option<GroupRecord>, GridError> {
        match &self.source {
            None => Ok(None),
            Some(Source::Remote(remote)) => {
                remote_group_record(remote, requesting, group, name).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_group_record(&local.service, group, name).await,
        }
    }

    /// `IGroupsServicesConnector.FindGroups` (40): the listed groups whose
    /// name carries the query, with their member counts. The search itself is
    /// the store's — `ShowInList = 1` always, and `lower(Name) LIKE
    /// lower('%query%') ESCAPE '\'` when the query is not empty
    /// (`SQLiteGroupsData.cs` 74-82) — and the service then drops the group
    /// proxies and the groups with no member (`GroupsService.cs` 264-300).
    ///
    /// An empty query is where the two connectors part: the remote one answers
    /// no hits without sending a request (`GroupsServiceRemoteConnector.cs`
    /// 160-161), and the local one delegates it and gets every shown group
    /// with a member, because the store's empty pattern is `ShowInList = 1`
    /// alone. `GroupsModule.FindGroups` (1458-1460) passes the viewer's text
    /// through either way.
    pub async fn find_groups(
        &self,
        requesting: Uuid,
        query: &str,
    ) -> Result<Vec<FindHit>, GridError> {
        match &self.source {
            None => Ok(Vec::new()),
            Some(Source::Remote(remote)) => remote_find_groups(remote, requesting, query).await,
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_find_groups(&local.service, query).await,
        }
    }

    /// `IGroupsServicesConnector.AddGroupRole` (43): whether the role was
    /// created. A requester without `CreateRole` is refused by
    /// `GroupsService.AddGroupRole` (385-398), which sets the reason
    /// "Insufficient permission to create role"; the reason is not carried
    /// here, because the remote connector cannot answer one — TB410 records
    /// that `HandlePutRole` (481-513) writes `RESULT` and never `REASON`, so
    /// the pin's own `ret["REASON"]` at 324 throws on every refusal — and the
    /// two connectors would then not give the same answer.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_group_role(
        &self,
        requesting: Uuid,
        group: Uuid,
        role: Uuid,
        name: &str,
        description: &str,
        title: &str,
        powers: u64,
    ) -> Result<bool, GridError> {
        match &self.source {
            None => Ok(false),
            Some(Source::Remote(remote)) => {
                remote_add_group_role(
                    remote,
                    requesting,
                    group,
                    role,
                    name,
                    description,
                    title,
                    powers,
                )
                .await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_add_group_role(
                    &local.service,
                    requesting,
                    group,
                    role,
                    name,
                    description,
                    title,
                    powers,
                )
                .await
            }
        }
    }

    /// `IGroupsServicesConnector.UpdateGroupRole` (44): whether the role's
    /// name, description, title and powers were written. Its interface has no
    /// reason, and `GroupsService.UpdateGroupRole` (400-432) keeps what the
    /// requester may not change; the remote connector reads no `REASON` here
    /// either (`GroupsServiceRemoteConnector.cs` 331-354), so a refusal is
    /// false on both sides.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_group_role(
        &self,
        requesting: Uuid,
        group: Uuid,
        role: Uuid,
        name: &str,
        description: &str,
        title: &str,
        powers: u64,
    ) -> Result<bool, GridError> {
        match &self.source {
            None => Ok(false),
            Some(Source::Remote(remote)) => {
                remote_update_group_role(
                    remote,
                    requesting,
                    group,
                    role,
                    name,
                    description,
                    title,
                    powers,
                )
                .await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_update_group_role(
                    &local.service,
                    requesting,
                    group,
                    role,
                    name,
                    description,
                    title,
                    powers,
                )
                .await
            }
        }
    }

    /// `IGroupsServicesConnector.RemoveGroupRole` (45): the delete, which
    /// answers nothing. Everyone and the group's own owners role cannot be
    /// deleted and a requester without `DeleteRole` is refused, both silently
    /// (`GroupsService.cs` 434-464), and the remote connector's reply is
    /// ignored entirely (`GroupsServiceRemoteConnector.cs` 356-363) because
    /// `HandleRemoveRole` answers `"true"` whatever happened (515-531). A
    /// transport failure is an error on the remote side and cannot happen on
    /// the local one.
    pub async fn remove_group_role(
        &self,
        requesting: Uuid,
        group: Uuid,
        role: Uuid,
    ) -> Result<(), GridError> {
        match &self.source {
            None => Ok(()),
            Some(Source::Remote(remote)) => {
                remote_remove_group_role(remote, requesting, group, role).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_remove_group_role(&local.service, requesting, group, role).await
            }
        }
    }

    /// `IGroupsServicesConnector.GetGroupRoles` (46): the group's roles with
    /// their powers and member counts. A group with no roles answers an empty
    /// list on both sides — the remote connector reads `NullResult("No
    /// members")` as none (`GroupsServiceRemoteConnector.cs` 411-415,
    /// `GroupsServiceRobustConnector.cs` 592-595), and the local module
    /// delegates to a service that answers an empty list
    /// (`GroupsServiceLocalConnectorModule.cs` 202-205).
    pub async fn group_roles(
        &self,
        requesting: Uuid,
        group: Uuid,
    ) -> Result<Vec<RoleRecord>, GridError> {
        match &self.source {
            None => Ok(Vec::new()),
            Some(Source::Remote(remote)) => remote_group_roles(remote, requesting, group).await,
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_group_roles(&local.service, group).await,
        }
    }

    /// `IGroupsServicesConnector.GetGroupRoleMembers` (47): the (role, member)
    /// pairs of the group. An outsider reads only the members of a visible
    /// role, and a group with no roles answers no rows at all
    /// (`GroupsService.cs` 472-482); the local module maps those rows through
    /// the foreign importer and answers an empty list when the service gives
    /// none (`GroupsServiceLocalConnectorModule.cs` 207-218), which for a
    /// grid with no hypergrid members is the list unchanged.
    pub async fn group_role_members(
        &self,
        requesting: Uuid,
        group: Uuid,
    ) -> Result<Vec<RoleMemberRecord>, GridError> {
        match &self.source {
            None => Ok(Vec::new()),
            Some(Source::Remote(remote)) => {
                remote_group_role_members(remote, requesting, group).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_group_role_members(&local.service, requesting, group).await
            }
        }
    }

    /// `IGroupsServicesConnector.GetGroupBans` (56): the group's bans, or
    /// `None` when the requester may not manage them.
    /// `GroupsService.GetGroupBans` (1269-1277) answers null unless
    /// `GroupRules.CanManageBans`, and the remote connector answers null for
    /// that null too — `HandleGetBans` writes `NullResult("Insufficient
    /// permission")` (`GroupsServiceRobustConnector.cs` 542-543) and the
    /// connector reads any `RESULT` that is not the text `OK` as no answer
    /// (`GroupsServiceRemoteConnector.cs` 373-374) — so an outsider is `None`
    /// on both arms and a group with no ban is `Some` and empty on both. How
    /// many bans a group stores is the service's `MaxBans` (1266); how many the
    /// region shows is P5.27b (Q764).
    pub async fn group_bans(
        &self,
        requesting: Uuid,
        group: Uuid,
    ) -> Result<Option<Vec<BanEntry>>, GridError> {
        match &self.source {
            None => Ok(None),
            Some(Source::Remote(remote)) => remote_group_bans(remote, requesting, group).await,
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_group_bans(&local.service, requesting, group).await,
        }
    }

    /// `IGroupsServicesConnector.ChangeGroupBans` (58): ban, or with `ban`
    /// false lift, the named avatars, and whether anything changed. The flag
    /// picks the pin's `OP` — `"ADD"` and `"DELETE"`
    /// (`GroupsServiceRemoteConnector.cs` 393) — on the remote arm and the
    /// service call — `BanAgents` or `UnbanAgents`
    /// (`GroupsServiceLocalConnectorModule.cs` 244-246) — on the local one.
    ///
    /// A ban withdraws the banned avatar's pending invitation
    /// (`GroupsService.cs` 1320-1322) and leaves its membership alone, because
    /// the viewer ejects banned members itself; an owner and the requester are
    /// never banned and a second ban of one avatar changes nothing
    /// (1297-1302). The lift has neither test (1328-1339): every named agent is
    /// lifted and the bool is the OR of the deletes. Both answer false when
    /// nothing changed, and a requester without `GroupBanAccess` is refused
    /// with a debug line and no exception (1288-1293, 1330-1334).
    pub async fn change_group_bans(
        &self,
        requesting: Uuid,
        group: Uuid,
        ban: bool,
        agents: &[String],
    ) -> Result<bool, GridError> {
        match &self.source {
            None => Ok(false),
            Some(Source::Remote(remote)) => {
                remote_change_group_bans(remote, requesting, group, ban, agents).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_change_group_bans(&local.service, requesting, group, ban, agents).await
            }
        }
    }

    /// `IGroupsServicesConnector.AddGroupNotice` (93-94): the notice stored, or
    /// false when the requester holds no `SendNotices` power
    /// (`GroupsService.cs` 884-895). The four attachment fields are carried
    /// only when `has_attachment` is set, as the connector sends them
    /// (`GroupsServiceRemoteConnector.cs` 637-643) and the service stores them
    /// (`_AddNotice` 1149-1155); the notice id is the caller's, the pin's
    /// `UUID.Random()` being made by whoever calls the connector and not by it.
    /// The stored text carries the wall-clock second as its `TMStamp`
    /// (1156), which no caller of this method chooses.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_group_notice(
        &self,
        requesting: Uuid,
        group: Uuid,
        notice: Uuid,
        from_name: &str,
        subject: &str,
        message: &str,
        has_attachment: bool,
        attachment_type: u8,
        attachment_name: &str,
        attachment_item_id: Uuid,
        attachment_owner_id: &str,
    ) -> Result<bool, GridError> {
        match &self.source {
            None => Ok(false),
            Some(Source::Remote(remote)) => {
                remote_add_group_notice(
                    remote,
                    requesting,
                    group,
                    notice,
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
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_add_group_notice(
                    &local.service,
                    requesting,
                    group,
                    notice,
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
        }
    }

    /// `IGroupsServicesConnector.GetGroupNotice` (95): one notice with the two
    /// fields `_NoticeDataToInfo` (1188-1196) adds — its group and its message
    /// — or `None` when no row carries the id. The read has no permission test
    /// at all (`GroupsService.cs` 897-905), so the requesting agent rides to the
    /// wire on the remote arm and is read by nothing on the local one, as the
    /// pin's local module carries it without reading it
    /// (`GroupsServiceLocalConnectorModule.cs` 310-324, whose hypergrid
    /// attachment block is commented out at 314-321).
    pub async fn group_notice(
        &self,
        requesting: Uuid,
        notice: Uuid,
    ) -> Result<Option<NoticeInfo>, GridError> {
        match &self.source {
            None => Ok(None),
            Some(Source::Remote(remote)) => remote_group_notice(remote, requesting, notice).await,
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_group_notice(&local.service, notice).await,
        }
    }

    /// `IGroupsServicesConnector.GetGroupNotices` (96): the group's notices,
    /// each with the nine fields of `ExtendedGroupNoticeData`
    /// (`GroupsExtendedData.cs` 75-99) and no message — that struct carries no
    /// `Message` and `_NoticeDataToData` (1198-1216) does not read the column,
    /// so the list answers a notice without its text and
    /// [`GroupsClient::group_notice`] is the
    /// read that carries one. The four attachment fields answer the struct's
    /// defaults unless the notice has an attachment (1206-1212). A group with no
    /// notice answers an empty list on both arms: the service answers one
    /// (`GroupsService.cs` 907-922) and the remote connector reads the handler's
    /// `NullResult("No notices")` as one
    /// (`GroupsServiceRemoteConnector.cs` 695-696).
    pub async fn group_notices(
        &self,
        requesting: Uuid,
        group: Uuid,
    ) -> Result<Vec<NoticeRecord>, GridError> {
        match &self.source {
            None => Ok(Vec::new()),
            Some(Source::Remote(remote)) => remote_group_notices(remote, requesting, group).await,
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_group_notices(&local.service, group).await,
        }
    }

    /// `IGroupsServicesConnector.GetGroupMembers` (41): the group's members,
    /// each carrying the nine fields of `ExtendedGroupMembersData`
    /// (`GroupsExtendedData.cs` 53-65) and no access token, because
    /// `GetGroupMembers` (`GroupsService.cs` 302-380) never assigns one and
    /// both modules then drop the field entirely
    /// (`ForeignImporter.cs` 40-57). A group that does not exist, a group with
    /// no roles and a group with no members answer an empty list, as the
    /// service's three early returns do (308-319), and the remote arm reads the
    /// handler's `NullResult("No members")` as one
    /// (`GroupsServiceRobustConnector.cs` 458-461).
    ///
    /// The visibility rule at 326-330 is the service's and the reply already
    /// carries its answer: a requester who is not a member sees only the titles
    /// of roles carrying `MemberVisible`, and the zero requester sees every
    /// title. The principal is text, as the connector posts it, and
    /// [`MemberRecord::agent_id`] carries the universal identifier a hypergrid
    /// member is stored under — the narrowing both modules apply is recorded in
    /// `docs/found/Q751.md`.
    pub async fn group_members(
        &self,
        requesting: Uuid,
        group: Uuid,
    ) -> Result<Vec<MemberRecord>, GridError> {
        match &self.source {
            None => Ok(Vec::new()),
            Some(Source::Remote(remote)) => remote_group_members(remote, requesting, group).await,
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_group_members(&local.service, requesting, group).await
            }
        }
    }

    /// `IGroupsServicesConnector.AddAgentToGroup` (49): the member stored, or
    /// false with the reason the service refused. The five refusals are in the
    /// service's own order (`GroupsService.cs` 484-535) — no such group
    /// (488-493), no such role (495-499), banned (501-507), not open to
    /// enrollment (515-522), insufficient permission (523-529) — and each
    /// reaches the wire as a `NullResult`, which always writes both
    /// `RESULT="NULL"` and `REASON` (`GroupsServiceRobustConnector.cs`
    /// 931-935), so the remote arm's unguarded `ret["REASON"]` index (207) is
    /// satisfied by every refusal the handler can answer.
    ///
    /// A member already in the group leaves the rows unchanged and still
    /// answers true, because `_AddAgentToGroup` returns before it stores
    /// anything (972-975); a new one is added to Everyone, to the role named
    /// when that is not Everyone, and made the group's active one (977-1001),
    /// with both membership flags starting set (984-985).
    ///
    /// The membership the pin's connector parses at 211 is what the contract's
    /// bool is made of: the cache wrapper answers false when it is null and
    /// true when it is not (`RemoteConnectorCacheWrapper.cs` 241-243), and the
    /// module returns that bool with the service's own reason
    /// (`GroupsServiceRemoteConnectorModule.cs` 205-211). The region keeps no
    /// cache, so it parses the map and drops it, which keeps the cast's refusal
    /// of a reply whose `RESULT` is not one; the contract's own answer is the
    /// pair.
    pub async fn add_agent_to_group(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
        role: Uuid,
        token: &str,
    ) -> Result<(bool, String), GridError> {
        match &self.source {
            None => Ok((false, String::new())),
            Some(Source::Remote(remote)) => {
                remote_add_agent_to_group(remote, requesting, agent, group, role, token).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_add_agent_to_group(&local.service, requesting, agent, group, role, token)
                    .await
            }
        }
    }

    /// `IGroupsServicesConnector.RemoveAgentFromGroup` (50): the ejection or
    /// the leaving, and nothing else — the pin's remote connector answers a
    /// bool the interface drops (`GroupsServiceRemoteConnector.cs`
    /// 215-222 calls `MakeRequest` and discards the reply) and its local
    /// module drops the service's own (`GroupsServiceLocalConnectorModule.cs`
    /// 225-228). Both arms therefore answer no value, and what the call did is
    /// read back through [`group_members`](Self::group_members) or
    /// [`memberships`](Self::memberships).
    ///
    /// The refusal is the service's (`GroupsService.cs` 537-552): anyone may
    /// leave, an ejector needs the `Eject` power or to be an owner ejecting a
    /// non-owner, and `MemberPrincipal` resolves the ejectee first. A group the
    /// ejectee is not in answers `false` there and nothing here, as it does at
    /// the pin.
    pub async fn remove_agent_from_group(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
    ) -> Result<(), GridError> {
        match &self.source {
            None => Ok(()),
            Some(Source::Remote(remote)) => {
                remote_remove_agent_from_group(remote, requesting, agent, group).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_remove_agent_from_group(&local.service, requesting, agent, group).await
            }
        }
    }

    /// `IGroupsServicesConnector.AddAgentToGroupInvite` (52): the invite
    /// stored, or false when the service refused. The three refusals are in the
    /// service's order (`GroupsService.cs` 555-589) — a banned invitee
    /// (557-562), an avatar already in the group (564-567), and a requester
    /// with neither the `Invite` power nor the power to assign the role
    /// (569-574) — and each answers the same false on both arms, the remote one
    /// reading the handler's `RESULT` as a bool
    /// (`GroupsServiceRobustConnector.cs` 793) and the local one passing the
    /// service's through (`GroupsServiceLocalConnectorModule.cs` 230-233). A
    /// pending invite the invitee already holds in that group is deleted and
    /// replaced (576-579), not refused, and the stored row is the one `P5.26`
    /// (Q760) sends to the viewer.
    pub async fn add_agent_to_group_invite(
        &self,
        requesting: Uuid,
        invite: Uuid,
        group: Uuid,
        role: Uuid,
        agent: &str,
    ) -> Result<bool, GridError> {
        match &self.source {
            None => Ok(false),
            Some(Source::Remote(remote)) => {
                remote_add_agent_to_group_invite(remote, requesting, invite, group, role, agent)
                    .await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_add_agent_to_group_invite(
                    &local.service,
                    requesting,
                    invite,
                    group,
                    role,
                    agent,
                )
                .await
            }
        }
    }

    /// `IGroupsServicesConnector.GetAgentToGroupInvite` (53): the pending
    /// invite's four fields, or `None` when no row carries the id. The
    /// requesting agent is carried to the wire and read by nothing on the
    /// local arm — `GetAgentToGroupInvite` never reads its requester
    /// (`GroupsService.cs` 591-605), and the service method takes no such
    /// parameter — so an invite is readable by whoever knows its id, which is
    /// the pin's behaviour and the reason the withdraw below tests the invitee
    /// and the `Invite` power itself.
    pub async fn agent_to_group_invite(
        &self,
        requesting: Uuid,
        invite: Uuid,
    ) -> Result<Option<InviteInfo>, GridError> {
        match &self.source {
            None => Ok(None),
            Some(Source::Remote(remote)) => {
                remote_agent_to_group_invite(remote, requesting, invite).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => local_agent_to_group_invite(&local.service, invite).await,
        }
    }

    /// `IGroupsServicesConnector.RemoveAgentToGroupInvite` (59): the pending
    /// invite withdrawn, and nothing else — the pin's connector answers no
    /// value (617-625) and its local module answers none (253-256). The
    /// withdrawer must be the invitee or hold the `Invite` power
    /// (`GroupsService.cs` 607-619 over `SameInvitee` 623-629), and a refused
    /// withdraw leaves the row standing, which the read above answers.
    pub async fn remove_agent_to_group_invite(
        &self,
        requesting: Uuid,
        invite: Uuid,
    ) -> Result<(), GridError> {
        match &self.source {
            None => Ok(()),
            Some(Source::Remote(remote)) => {
                remote_remove_agent_to_group_invite(remote, requesting, invite).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_remove_agent_to_group_invite(&local.service, requesting, invite).await
            }
        }
    }

    /// `IGroupsServicesConnector.AddAgentToGroupRole` (61): the role held, and
    /// nothing else. The pin's remote connector answers a bool
    /// (`GroupsServiceRemoteConnector.cs` 453-474) and its local module drops
    /// the service's (`GroupsServiceLocalConnectorModule.cs` 258-261), so both
    /// arms answer no value and the effect is read back through
    /// [`agent_group_roles`](Self::agent_group_roles).
    ///
    /// The refusal is the service's (`GroupsService.cs` 631-652): the
    /// requester must be able to assign the role (638-643), and only a member
    /// of the group can hold one of its roles (645-646). A role that is not the
    /// group's answers false there and nothing here.
    pub async fn add_agent_to_group_role(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
        role: Uuid,
    ) -> Result<(), GridError> {
        match &self.source {
            None => Ok(()),
            Some(Source::Remote(remote)) => {
                remote_agent_role(remote, requesting, agent, group, role, true).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_add_agent_to_group_role(&local.service, requesting, agent, group, role).await
            }
        }
    }

    /// `IGroupsServicesConnector.RemoveAgentFromGroupRole` (62): the role
    /// released, and nothing else, for the same two reasons as
    /// [`add_agent_to_group_role`](Self::add_agent_to_group_role) — the
    /// connector answers a bool (476-497) and the module drops it (263-266).
    /// The Everyone role is never released (`GroupsService.cs` 654-697, at
    /// 658-659), a requester who cannot remove from the role answers false
    /// (663-667), and a member who does not hold it answers false (671-672).
    /// Releasing the selected role leaves the member showing another they hold,
    /// or Everyone (678-694).
    pub async fn remove_agent_from_group_role(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
        role: Uuid,
    ) -> Result<(), GridError> {
        match &self.source {
            None => Ok(()),
            Some(Source::Remote(remote)) => {
                remote_agent_role(remote, requesting, agent, group, role, false).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_remove_agent_from_group_role(&local.service, requesting, agent, group, role)
                    .await
            }
        }
    }

    /// `IGroupsServicesConnector.GetAgentGroupRoles` (63): the roles one
    /// avatar holds in one group, each with the four fields
    /// `GetAgentGroupRoles` assigns (`GroupsService.cs` 699-724) — the name,
    /// the powers, the id and the title — and `description` empty and
    /// `members` zero, the struct's own defaults, which is what the remote
    /// arm reads back too (`GroupsExtendedData.cs` 371-403 guards all six). A
    /// role row the group no longer has is skipped (711-712), and an avatar
    /// holding none answers an empty list on both arms.
    pub async fn agent_group_roles(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
    ) -> Result<Vec<RoleRecord>, GridError> {
        match &self.source {
            None => Ok(Vec::new()),
            Some(Source::Remote(remote)) => {
                remote_agent_group_roles(remote, requesting, agent, group).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_agent_group_roles(&local.service, agent, group).await
            }
        }
    }

    /// `IGroupsServicesConnector.SetAgentActiveGroup` (65): the active group
    /// chosen, and nothing else. The pin's remote connector answers a
    /// membership (527-547) and its local module drops it
    /// (`GroupsServiceLocalConnectorModule.cs` 273-276), so both arms answer no
    /// value and the choice is read back through
    /// [`active_membership`](Self::active_membership).
    ///
    /// An avatar chooses only its own active group, and only among the groups
    /// it is in; the zero group is stored without that test and so clears the
    /// choice (`GroupsService.cs` 729-743). A refusal answers no value on
    /// either arm, which is the pin's, and the read-back is what shows it.
    pub async fn set_agent_active_group(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
    ) -> Result<(), GridError> {
        match &self.source {
            None => Ok(()),
            Some(Source::Remote(remote)) => {
                remote_set_agent_active_group(remote, requesting, agent, group).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_set_agent_active_group(&local.service, requesting, agent, group).await
            }
        }
    }

    /// `IGroupsServicesConnector.SetAgentActiveGroupRole` (68): the title the
    /// member shows, chosen from the roles they hold. The pin's connector
    /// answers no value (549-559) and so does its local module (283-286); a
    /// requester who is not the member, a member with no row and a role the
    /// member does not hold all leave the stored `SelectedRoleID` alone
    /// (`GroupsService.cs` 848-859), which
    /// [`active_membership`](Self::active_membership) then shows unchanged. A
    /// zero role skips the held-role test and is stored, and `UUID.Zero` is the
    /// Everyone role, which adding a member stores alongside the named one
    /// (`GroupsService.cs` 990-995).
    pub async fn set_agent_active_group_role(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
        role: Uuid,
    ) -> Result<(), GridError> {
        match &self.source {
            None => Ok(()),
            Some(Source::Remote(remote)) => {
                remote_set_agent_active_group_role(remote, requesting, agent, group, role).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_set_agent_active_group_role(&local.service, requesting, agent, group, role)
                    .await
            }
        }
    }

    /// `IGroupsServicesConnector.UpdateMembership` (69): the two flags of a
    /// member's own membership — whether it takes the group's notices and
    /// whether it lists the group in its profile. The pin's connector answers
    /// no value (561-570) and so does its local module (288-291); a requester
    /// who is not the member and a member with no row both leave the stored
    /// cells alone (`GroupsService.cs` 868-877), which
    /// [`group_members`](Self::group_members) then shows.
    ///
    /// The two flags go to the wire as `bool.ToString()`, so `"True"` or
    /// `"False"` and not Rust's lower case
    /// (`GroupsServiceRemoteConnector.cs` 566-567). The handler reads them with
    /// `bool.Parse` and not `TryParse`
    /// (`GroupsServiceRobustConnector.cs` 763-764), so a text it refuses throws
    /// inside the handler and the dispatcher's `catch` (188) answers it
    /// `RESULT=NULL` with `REASON=Unknown method` (937-940) rather than as a
    /// field-named refusal; `docs/found/Q751.md` records the step. The region
    /// posts the two booleans it was handed, so it cannot send a text the pin
    /// would refuse, and it reads no reply — a refusal on either arm is
    /// invisible here and the read-back is what shows it.
    pub async fn update_membership(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
        accept_notices: bool,
        list_in_profile: bool,
    ) -> Result<(), GridError> {
        match &self.source {
            None => Ok(()),
            Some(Source::Remote(remote)) => {
                remote_update_membership(
                    remote,
                    requesting,
                    agent,
                    group,
                    accept_notices,
                    list_in_profile,
                )
                .await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_update_membership(
                    &local.service,
                    requesting,
                    agent,
                    group,
                    accept_notices,
                    list_in_profile,
                )
                .await
            }
        }
    }

    /// `IGroupsServicesConnector.GetAgentGroupMembership` (80): one member's
    /// view of one group, as `MembershipOf` (`GroupsService.cs` 783-815)
    /// builds it — the eighteen fields of `ExtendedGroupMembershipData`, with
    /// `Active` always true (795), `GroupTitle` assigned only when the selected
    /// role is among the group's roles (804-805) and `GroupPowers` zero when
    /// the avatar holds none (807). `None` for a group that does not exist and
    /// for an avatar with no row in it (767-775).
    ///
    /// The remote arm reaches the same read through `GetMembership`, which
    /// sends the `GroupID` only when it is not the zero id
    /// (`GroupsServiceRemoteConnector.cs` 224-243), so a nil group answers the
    /// active membership here exactly as
    /// [`active_membership`](Self::active_membership) does.
    pub async fn group_membership(
        &self,
        requesting: Uuid,
        agent: &str,
        group: Uuid,
    ) -> Result<Option<MembershipRecord>, GridError> {
        match &self.source {
            None => Ok(None),
            Some(Source::Remote(remote)) => {
                remote_group_membership(remote, requesting, agent, group).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_group_membership(&local.service, agent, group).await
            }
        }
    }

    /// `IGroupsServicesConnector.GetAgentGroupMemberships` (91): every group the
    /// agent holds a membership row for, in the order the store answers them and
    /// one row per membership whose group row still exists
    /// (`GroupsService.GetAgentGroupMemberships`, `GroupsService.cs` 817-843 —
    /// four statements whatever the number of groups, the avatar's memberships,
    /// those groups, their roles and the roles the avatar holds in them). Each
    /// row is `MembershipOf` (783-815) over those four reads, carrying the same
    /// eighteen fields [`group_membership`](Self::group_membership) does, with
    /// `Active` always true (795), `GroupTitle` only when the selected role is
    /// among the group's roles (804-805) and `GroupPowers` the mask of every
    /// role held, zero when the avatar holds none (807).
    ///
    /// The requester is carried and not judged: the service's own method takes
    /// `RequestingAgentID` and never reads it (817-843), so no permission test
    /// stands between the caller and another agent's rows. The filtering the
    /// caller does is `GroupsModule.GetProfileListedGroupMemberships`
    /// (`GroupsModule.cs` 1564-1605), which passes every row through for a god
    /// (1572-1577) or for the agent itself (1589-1592) and only the rows whose
    /// `ListInProfile` is set for anyone else (1580-1588); that predicate is the
    /// module's and not this call's, so both arms answer the unfiltered list.
    ///
    /// The two arms answer the same rows. The local arm is the local connector's
    /// pass-through (`GroupsServiceLocalConnectorModule.cs` 298-301) to
    /// [`GroupsService::memberships`], the port of that service method. The
    /// remote arm is the remote module's
    /// (`GroupsServiceRemoteConnectorModule.cs` 247-253), which reaches
    /// `GetMemberships` rather than `GetAgentGroupMemberships` and so posts the
    /// `ALL=true` form and reads the row list Robust's handler answers out of
    /// the same service method (`GroupsServiceRemoteConnector.cs` 245-271,
    /// `GroupsServiceRobustConnector.cs` 423-435) — not the single membership
    /// map [`active_membership`](Self::active_membership) reads, and not the
    /// `GroupID`-bearing form [`group_membership`](Self::group_membership) posts.
    /// The cache wrapper the remote module goes through keys on the agent alone
    /// (`RemoteConnectorCacheWrapper.cs` 366-410, the key at 370), so the
    /// requester reaches no cache key either.
    ///
    /// An agent with no membership row answers the empty list, which is the
    /// interface's own contract (87-90) and what `NullResult`'s `RESULT=NULL`
    /// reads as over the wire.
    ///
    /// Divergence: `agent` is a `Uuid` here where the pin's parameter is a
    /// `string`. Both connectors post the text they are handed unchanged
    /// (`GroupsServiceRemoteConnector.cs` 250,
    /// `GroupsServiceLocalConnectorModule.cs` 300), which is how a hypergrid
    /// invitee's universal identifier reaches the handler
    /// (`GroupsServiceRobustConnector.cs` 397 reads it back as text), so a
    /// caller holding one cannot post it through this signature.
    /// [`group_membership`](Self::group_membership) takes the text for that
    /// reason and is the entry a hypergrid caller uses.
    pub async fn agent_group_memberships(
        &self,
        requesting: Uuid,
        agent: Uuid,
    ) -> Result<Vec<MembershipRecord>, GridError> {
        match &self.source {
            None => Ok(Vec::new()),
            Some(Source::Remote(remote)) => {
                remote_agent_group_memberships(remote, requesting, agent).await
            }
            Some(Source::PendingLocal) => Err(not_opened()),
            Some(Source::Local(local)) => {
                local_agent_group_memberships(&local.service, agent).await
            }
        }
    }
}

/// One `MakeRequest` (`GroupsServiceRemoteConnector.cs` 709-727): the form
/// built by its caller, `METHOD` already in it because the connector appends
/// it last (711), posted to `{uri}/groups` on the client `from_config` built
/// with the key and basic-auth headers, and the reply parsed. The thirty-second
/// timeout and the one-megabyte reply bound are the reads above already use,
/// and the checked status policy is what `MakeRequest`'s
/// `SynchronousRestFormsRequester` gets: a non-2xx status is a failed call, as
/// its `EnsureSuccessStatusCode` throws there (`WebUtil.cs` 1278) and
/// `MakeRequest`'s own catch rethrows (1288-1291). The reply body is never
/// logged.
async fn post(remote: &Remote, fields: &FieldMap) -> Result<FieldMap, GridError> {
    let reply = post_reply(remote, fields).await?;
    Ok(parse_xml_response(&reply)?)
}

/// The reply text of one `MakeRequest`, before the parse. The connector keeps
/// the text until after its length check
/// (`GroupsServiceRemoteConnector.cs` 720-721): a zero-length body — what
/// `SynchronousRestFormsRequester` answers when `ContentLength` is absent or
/// zero (`WebUtil.cs` 1280-1286, 1312) — is the connector's null, reached
/// before `ParseXmlResponse` runs. Only `remote_create_group` reads that
/// split; the other calls take [`post`], which parses the text.
async fn post_reply(remote: &Remote, fields: &FieldMap) -> Result<String, GridError> {
    Ok(post_form_with_client_text(
        &remote.http,
        &remote.endpoint,
        fields,
        FormOptions::checked(Duration::from_secs(30), 1024 * 1024),
    )
    .await?)
}

async fn remote_memberships(
    remote: &Remote,
    agent: Uuid,
) -> Result<BTreeMap<Uuid, u64>, GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".into(), Field::Str(agent.to_string())),
        ("ALL".into(), Field::Str("true".into())),
        (
            "RequestingAgentID".into(),
            Field::Str(Uuid::nil().to_string()),
        ),
        ("METHOD".into(), Field::Str("GETMEMBERSHIP".into())),
    ]);
    let response = post(remote, &fields).await?;
    memberships(&response)
}

/// `GroupsServiceRemoteConnector.GetMemberships` (245-271), which the remote
/// module's `GetAgentGroupMemberships` (247-253) reaches instead of the service
/// method of the same name: `AgentID` (250), `ALL` = the text `true` (251),
/// `RequestingAgentID` — the requester passed through, not the zero id
/// [`remote_memberships`] posts, because the module hands the connector's own
/// parameter straight to it — the delegate at 251 of
/// `GroupsServiceRemoteConnectorModule.cs` — and `METHOD=GETMEMBERSHIP` last
/// (`MakeRequest` 711). No `GroupID` key:
/// 250-252 insert the three above and nothing else, so `HandleGetMembership`
/// takes its `all` branch on the key's presence alone
/// (`GroupsServiceRobustConnector.cs` 402) and answers the row list at
/// 421-437. The connector reads the list back at 264-268: a null reply
/// (255-256), an absent `RESULT` (258-259) and the text `NULL` (261-262) are
/// each the empty list, the cast at 264 is the `RESULT` itself and the one at
/// 266 each entry, and every entry is
/// [`parse_membership`]'s eighteen guarded keys.
async fn remote_agent_group_memberships(
    remote: &Remote,
    requesting: Uuid,
    agent: Uuid,
) -> Result<Vec<MembershipRecord>, GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".to_owned(), Field::Str(agent.to_string())),
        ("ALL".to_owned(), Field::Str("true".to_owned())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("GETMEMBERSHIP".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    agent_group_memberships(&response)
}

/// `GroupsServiceRemoteConnectorModule` asks for the agent's membership with
/// the same agent twice and `UUID.Zero` as the group, so the connector sends
/// no `GroupID` key and Robust answers with one membership map, not the list
/// `remote_memberships` reads.
async fn remote_active_membership(
    remote: &Remote,
    agent: Uuid,
) -> Result<Option<ActiveMembership>, GridError> {
    let agent_id = agent.to_string();
    let fields = FieldMap::from_iter([
        ("AgentID".into(), Field::Str(agent_id.clone())),
        ("RequestingAgentID".into(), Field::Str(agent_id)),
        ("METHOD".into(), Field::Str("GETMEMBERSHIP".into())),
    ]);
    let response = post(remote, &fields).await?;
    active_membership(&response)
}

/// `GroupsServiceRemoteConnector.GetGroupRecord`. The zero id never reaches
/// here. `RequestingAgentID` is `UUID.Zero`, and the form order is the
/// connector's insertion order. A `RESULT` map is a record. Anything else,
/// including a failed call, is no record. The reply body is not logged.
async fn remote_group_exists(remote: &Remote, group: Uuid) -> bool {
    let fields = FieldMap::from_iter([
        ("GroupID".into(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".into(),
            Field::Str(Uuid::nil().to_string()),
        ),
        ("METHOD".into(), Field::Str("GETGROUP".into())),
    ]);
    let Ok(response) = post(remote, &fields).await else {
        return false;
    };
    matches!(response.get("RESULT"), Some(Field::Map(_)))
}

/// `GroupsService.GetGroupRecord` over the local service: a row with that
/// GroupID is a record. A store error is no group — the pin's read answers a
/// record or throws, and the region's callers take a thrown read here as no
/// record, as the remote path takes a failed call.
async fn local_group_exists(service: &GroupsService, group: Uuid) -> bool {
    matches!(service.group_by_id(group).await, Ok(Some(_)))
}

/// `GroupsServiceRemoteConnector.CreateGroup` (79-111). The body is the pin's:
/// the fifteen record keys of `GroupsDataUtils.GroupRecord` over the nine
/// fields the connector assigns (85-93) and the defaults the record classes
/// carry (`GroupData.cs` 35-46, `GroupsExtendedData.cs` 40-46), then
/// `RequestingAgentID` and `OP=ADD` (96-97), and `METHOD=PUTGROUP` last.
#[allow(clippy::too_many_arguments)]
async fn remote_create_group(
    remote: &Remote,
    requesting: Uuid,
    name: &str,
    charter: &str,
    show_in_list: bool,
    insignia_id: Uuid,
    membership_fee: i32,
    open_enrollment: bool,
    allow_publish: bool,
    mature_publish: bool,
    founder_id: Uuid,
) -> Result<(Uuid, String), GridError> {
    let record = GroupRecord {
        allow_publish,
        charter: charter.to_owned(),
        founder_id,
        // The connector assigns no `FounderUUI`, so `Sanitize` renders the
        // null as the empty text (117).
        founder_uui: String::new(),
        // The new group has no id yet: the record class defaults `GroupID` to
        // the zero id, and `HandleAddOrUpdateGroup` answers the created one
        // from the service (268-269, 279-286).
        group_id: Uuid::nil(),
        group_name: name.to_owned(),
        group_picture: insignia_id,
        mature_publish,
        membership_fee,
        open_enrollment,
        owner_role_id: Uuid::nil(),
        service_location: String::new(),
        show_in_list,
        member_count: 0,
        role_count: 0,
    };
    let fields = put_group_fields(&record, &requesting, "ADD");
    // A zero-length body is the connector's null (720-721), reached before
    // `ParseXmlResponse`: `CreateGroup`'s null branch (100-101) leaves the
    // reason empty, the wrapper answers `UUID.Zero`
    // (`RemoteConnectorCacheWrapper.cs` 156-157) and `GroupsModule.CreateGroup`
    // sends that zero id with the empty reason (1004-1019). A parsed reply is
    // a different case: it goes on to the match below, and a dictionary with
    // no `RESULT` refuses there as the unguarded index would.
    let reply = post_reply(remote, &fields).await?;
    if reply.is_empty() {
        return Ok((Uuid::nil(), String::new()));
    }
    let response = parse_xml_response(&reply)?;
    match response.get("RESULT") {
        Some(Field::Map(row)) => Ok((parse_group_record(row)?.group_id, String::new())),
        Some(Field::Str(text)) if text == "NULL" => Ok((
            Uuid::nil(),
            reply_reason(&response).ok_or(GridError::InvalidReply)?,
        )),
        // An absent `RESULT` is the unguarded index at 103 throwing, and any
        // other shape is the cast at 109.
        _ => Err(GridError::InvalidReply),
    }
}

/// `GroupsServiceRemoteConnector.UpdateGroup` (113-134): the same form with
/// `OP=UPDATE`, the group's id set and no name, founder or owner role — the
/// connector assigns those seven settings and nothing else (115-123).
#[allow(clippy::too_many_arguments)]
async fn remote_update_group(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
    charter: &str,
    show_in_list: bool,
    insignia_id: Uuid,
    membership_fee: i32,
    open_enrollment: bool,
    allow_publish: bool,
    mature_publish: bool,
) -> Result<bool, GridError> {
    let record = GroupRecord {
        allow_publish,
        charter: charter.to_owned(),
        founder_id: Uuid::nil(),
        founder_uui: String::new(),
        group_id: group,
        group_name: String::new(),
        group_picture: insignia_id,
        mature_publish,
        membership_fee,
        open_enrollment,
        owner_role_id: Uuid::nil(),
        service_location: String::new(),
        show_in_list,
        member_count: 0,
        role_count: 0,
    };
    let fields = put_group_fields(&record, &requesting, "UPDATE");
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        // 130 answers null when the key is absent or `NULL`, and the wrapper
        // turns a null record into false
        // (`RemoteConnectorCacheWrapper.cs` 167-179).
        None => Ok(false),
        Some(row) => {
            // The parse runs for its throw alone: the record 133 answers with
            // is the wrapper's cache value and reaches no reader.
            parse_group_record(row)?;
            Ok(true)
        }
    }
}

/// `sendData["RequestingAgentID"]` and `sendData["OP"]` (96-97, 126-127),
/// after the fifteen record keys and before `MakeRequest`'s `METHOD` (711).
fn put_group_fields(record: &GroupRecord, requesting: &Uuid, op: &'static str) -> FieldMap {
    let mut fields = group_record_form(record);
    fields.insert(
        "RequestingAgentID".to_owned(),
        Field::Str(requesting.to_string()),
    );
    fields.insert("OP".to_owned(), Field::Str(op.to_owned()));
    fields.insert("METHOD".to_owned(), Field::Str("PUTGROUP".to_owned()));
    fields
}

/// `GroupsServiceRemoteConnector.GetGroupRecord` (136-155). A zero id with no
/// name sends nothing (138-139); otherwise the id goes first when it is not
/// zero and the sanitized name when it is not empty (142-145), and Robust
/// reads the id first (`GroupsServiceRobustConnector.cs` 307-316).
async fn remote_group_record(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
    name: Option<&str>,
) -> Result<Option<GroupRecord>, GridError> {
    if group.is_nil() && name.is_none_or(|text| text.is_empty()) {
        return Ok(None);
    }
    let mut fields = FieldMap::new();
    if !group.is_nil() {
        fields.insert("GroupID".to_owned(), Field::Str(group.to_string()));
    }
    if let Some(text) = name.filter(|text| !text.is_empty()) {
        // `Sanitize` is the identity on a string (103-106).
        fields.insert("Name".to_owned(), Field::Str(text.to_string()));
    }
    fields.insert(
        "RequestingAgentID".to_owned(),
        Field::Str(requesting.to_string()),
    );
    fields.insert("METHOD".to_owned(), Field::Str("GETGROUP".to_owned()));
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(None),
        Some(row) => Ok(Some(parse_group_record(row)?)),
    }
}

/// `GroupsServiceRemoteConnector.FindGroups` (157-185). An empty query
/// answers no hits and sends no request (160-161), so the store's
/// `ShowInList = 1` listing never happens on this side; that is the one place
/// the two connectors of the pin answer differently for the same call.
async fn remote_find_groups(
    remote: &Remote,
    requesting: Uuid,
    query: &str,
) -> Result<Vec<FindHit>, GridError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let fields = FieldMap::from_iter([
        ("Query".to_owned(), Field::Str(query.to_owned())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("FINDGROUPS".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(Vec::new()),
        Some(rows) => parse_find_hits(rows),
    }
}

/// `GroupsServiceRemoteConnector.AddGroupRole` (301-329) and
/// `UpdateGroupRole` (331-354): the eight keys before `METHOD`, the two ids,
/// the three sanitized texts, the powers as a `ulong`, the requester and the
/// operation.
#[allow(clippy::too_many_arguments)]
fn role_fields(
    requesting: &Uuid,
    group: &Uuid,
    role: &Uuid,
    name: &str,
    description: &str,
    title: &str,
    powers: u64,
    op: &'static str,
) -> FieldMap {
    let mut fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        ("RoleID".to_owned(), Field::Str(role.to_string())),
        ("Name".to_owned(), Field::Str(name.to_owned())),
        ("Description".to_owned(), Field::Str(description.to_owned())),
        ("Title".to_owned(), Field::Str(title.to_owned())),
        ("Powers".to_owned(), Field::Str(powers.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("OP".to_owned(), Field::Str(op.to_owned())),
    ]);
    fields.insert("METHOD".to_owned(), Field::Str("PUTROLE".to_owned()));
    fields
}

/// Whether a PUTROLE reply answers the role was written (316-328, 344-353):
/// no `RESULT` key is false, and a `RESULT` whose text is not `true` in any
/// case is the refusal branch. That branch reads `ret["REASON"]` on the add
/// (324), which `HandlePutRole` never writes (506), so the pin throws there
/// on every refusal; TB410 records it, and this answers the false the branch
/// returns instead of faulting, so that a refusal by power is the same answer
/// on both connectors.
fn role_result(response: &FieldMap) -> bool {
    matches!(
        response.get("RESULT"),
        Some(Field::Str(text)) if text.eq_ignore_ascii_case("true")
    )
}

#[allow(clippy::too_many_arguments)]
async fn remote_add_group_role(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
    role: Uuid,
    name: &str,
    description: &str,
    title: &str,
    powers: u64,
) -> Result<bool, GridError> {
    let fields = role_fields(
        &requesting,
        &group,
        &role,
        name,
        description,
        title,
        powers,
        "ADD",
    );
    let response = post(remote, &fields).await?;
    Ok(role_result(&response))
}

#[allow(clippy::too_many_arguments)]
async fn remote_update_group_role(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
    role: Uuid,
    name: &str,
    description: &str,
    title: &str,
    powers: u64,
) -> Result<bool, GridError> {
    let fields = role_fields(
        &requesting,
        &group,
        &role,
        name,
        description,
        title,
        powers,
        "UPDATE",
    );
    let response = post(remote, &fields).await?;
    Ok(role_result(&response))
}

/// `GroupsServiceRemoteConnector.RemoveGroupRole` (356-363): the reply is not
/// read at all, and `HandleRemoveRole` answers `"true"` whatever the service
/// did (515-531), so there is nothing to parse — only the call itself, which
/// a transport failure refuses as everywhere else here.
async fn remote_remove_group_role(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
    role: Uuid,
) -> Result<(), GridError> {
    let fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        ("RoleID".to_owned(), Field::Str(role.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("REMOVEROLE".to_owned())),
    ]);
    post(remote, &fields).await?;
    Ok(())
}

/// `GroupsServiceRemoteConnector.GetGroupRoles` (399-424) and
/// `GetGroupRoleMembers` (426-455): the two-key form, and a reply that
/// answers no `RESULT` or the text `NULL` as an empty list.
async fn remote_group_roles(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
) -> Result<Vec<RoleRecord>, GridError> {
    let fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("GETGROUPROLES".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(Vec::new()),
        Some(rows) => parse_roles(rows),
    }
}

async fn remote_group_role_members(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
) -> Result<Vec<RoleMemberRecord>, GridError> {
    let fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("GETROLEMEMBERS".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(Vec::new()),
        Some(rows) => parse_role_members(rows),
    }
}

/// `GroupsServiceRemoteConnector.GetGroupBans` (365-386): the two-key form and
/// `METHOD=GETBANS` last. Nothing below the `RESULT` test throws in the pin,
/// and this answers the two shapes it answers there the same: 373 takes any
/// `RESULT` that is not the text `OK` — including an absent key, which
/// `TryGetValue` answers false for — as no answer, and 377's `is` guard makes
/// an absent or non-dictionary `BANS` an empty list rather than a refusal.
/// Each entry is skipped, not refused, unless it is a dictionary that carries
/// an `AgentID` (379). Two shapes refuse instead of answering: a transport
/// failure, and an `AgentID` whose shape is not text, which the pin answers at
/// 382 with `.ToString()` — the C# type name, not an agent id — and which
/// `guarded_text` refuses as the list readers below refuse one.
async fn remote_group_bans(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
) -> Result<Option<Vec<BanEntry>>, GridError> {
    let fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("GETBANS".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    if !matches!(
        response.get("RESULT"),
        Some(Field::Str(text)) if text == "OK"
    ) {
        return Ok(None);
    }
    let Some(Field::Map(entries)) = response.get("BANS") else {
        return Ok(Some(Vec::new()));
    };
    let mut bans = Vec::with_capacity(entries.len());
    for row in entries.values() {
        let Field::Map(row) = row else { continue };
        let Some(agent_id) = guarded_text(row, "AgentID")? else {
            continue;
        };
        // 383: an absent `BanTime`, a shape that is not text, and a text the
        // parse refuses are all zero.
        let ban_time = match row.get("BanTime") {
            Some(Field::Str(text)) => ban_time_of(text),
            _ => 0,
        };
        bans.push(BanEntry { agent_id, ban_time });
    }
    Ok(Some(bans))
}

/// `GroupsServiceRemoteConnector.ChangeGroupBans` (388-397): the four keys and
/// `METHOD=BAN` last, `OP` the flag and `AgentIDs` the comma-joined list. An
/// empty list joins to the empty text, which `BuildQueryString` renders as the
/// bare key with no `=` (405-409) — the shape `HandleBan` answers
/// `NullResult("Bad network data")` for at 564-566, and the pin's own connector
/// posts the same shape for an empty array. The reply is read at 396: a reply
/// with no body, an absent `RESULT` and a text that is not `true` in that case
/// are one false, and `HandleBan` writes `done.ToString().ToLowerInvariant()`
/// (575), so a refusal and a no-op are the false the local arm answers too.
async fn remote_change_group_bans(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
    ban: bool,
    agents: &[String],
) -> Result<bool, GridError> {
    let fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        (
            "OP".to_owned(),
            Field::Str(if ban { "ADD" } else { "DELETE" }.to_owned()),
        ),
        ("AgentIDs".to_owned(), Field::Str(agents.join(","))),
        ("METHOD".to_owned(), Field::Str("BAN".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    Ok(matches!(
        response.get("RESULT"),
        Some(Field::Str(text)) if text == "true"
    ))
}

/// `GroupsServiceRemoteConnector.AddGroupNotice` (627-658): the six keys, the
/// four attachment keys only when the flag is set (637-643), then
/// `RequestingAgentID` (644) and `METHOD=ADDNOTICE` last (711). The three texts
/// go through `Sanitize`, which turns a null into the empty text (103-106) and
/// leaves a text alone, and this side carries no null; the flag is
/// `bool.ToString()`, so `"True"` or `"False"` and not Rust's lower case, and
/// the three ids and the byte are their `ToString()`. The reply is read at
/// 648-657: a reply with no body, an absent `RESULT` and a text whose lower
/// case is not `true` are one false, and `HandleAddNotice` writes
/// `success.ToString()` (852), which is `"True"` or `"False"`.
#[allow(clippy::too_many_arguments)]
async fn remote_add_group_notice(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
    notice: Uuid,
    from_name: &str,
    subject: &str,
    message: &str,
    has_attachment: bool,
    attachment_type: u8,
    attachment_name: &str,
    attachment_item_id: Uuid,
    attachment_owner_id: &str,
) -> Result<bool, GridError> {
    let mut fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        ("NoticeID".to_owned(), Field::Str(notice.to_string())),
        ("FromName".to_owned(), Field::Str(from_name.to_owned())),
        ("Subject".to_owned(), Field::Str(subject.to_owned())),
        ("Message".to_owned(), Field::Str(message.to_owned())),
        ("HasAttachment".to_owned(), Field::Bool(has_attachment)),
    ]);
    if has_attachment {
        fields.insert(
            "AttachmentType".to_owned(),
            Field::Int(i32::from(attachment_type)),
        );
        fields.insert(
            "AttachmentName".to_owned(),
            Field::Str(attachment_name.to_owned()),
        );
        fields.insert(
            "AttachmentItemID".to_owned(),
            Field::Str(attachment_item_id.to_string()),
        );
        fields.insert(
            "AttachmentOwnerID".to_owned(),
            Field::Str(attachment_owner_id.to_owned()),
        );
    }
    fields.insert(
        "RequestingAgentID".to_owned(),
        Field::Str(requesting.to_string()),
    );
    fields.insert("METHOD".to_owned(), Field::Str("ADDNOTICE".to_owned()));
    let response = post(remote, &fields).await?;
    Ok(matches!(
        response.get("RESULT"),
        Some(Field::Str(text)) if text.eq_ignore_ascii_case("true")
    ))
}

/// `GroupsServiceRemoteConnector.GetGroupNotice` (660-678): the two-key form
/// and `METHOD=GETNOTICES` last. A reply with no body, an absent `RESULT` and
/// the text `NULL` are no notice (668-675); anything else is the cast at 677,
/// which throws on a shape that is not a dictionary, and then the eleven
/// unguarded indexes of `GroupsDataUtils.GroupNoticeInfo` (501-510) over its
/// nine of `GroupNoticeData` (471-489).
async fn remote_group_notice(
    remote: &Remote,
    requesting: Uuid,
    notice: Uuid,
) -> Result<Option<NoticeInfo>, GridError> {
    let fields = FieldMap::from_iter([
        ("NoticeID".to_owned(), Field::Str(notice.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("GETNOTICES".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(None),
        Some(rows) => parse_notice_info(rows).map(Some),
    }
}

/// `GroupsServiceRemoteConnector.GetGroupNotices` (680-705): the two-key form
/// and `METHOD=GETNOTICES` last. A reply with no body, an absent `RESULT` and
/// the text `NULL` are an empty list (689-696); anything else is the cast at
/// 698 and then one cast per entry at 700, each throwing on a shape that is not
/// a dictionary, and nine unguarded indexes per entry.
async fn remote_group_notices(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
) -> Result<Vec<NoticeRecord>, GridError> {
    let fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("GETNOTICES".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(Vec::new()),
        Some(rows) => parse_notice_rows(rows),
    }
}

/// `GroupsServiceRemoteConnector.GetGroupMembers` (273-299): `GroupID`, then
/// `RequestingAgentID` and `METHOD=GETGROUPMEMBERS` last. No agent key — the
/// connector sends the group and the requester and nothing else. A reply with
/// no body, an absent `RESULT` and the text `NULL` are an empty list, and
/// anything else is 292's cast of the result and 294's of each entry, each
/// throwing on a shape that is not a dictionary.
async fn remote_group_members(
    remote: &Remote,
    requesting: Uuid,
    group: Uuid,
) -> Result<Vec<MemberRecord>, GridError> {
    let fields = FieldMap::from_iter([
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        (
            "METHOD".to_owned(),
            Field::Str("GETGROUPMEMBERS".to_owned()),
        ),
    ]);
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(Vec::new()),
        Some(rows) => parse_members(rows),
    }
}

/// `GroupsServiceRemoteConnector.AddAgentToGroup` (187-213): `AgentID` — the
/// principal text passed through unconverted, which is how a hypergrid
/// invitee's universal identifier reaches the handler — then `GroupID`,
/// `RoleID`, `RequestingAgentID`, `AccessToken` and `METHOD=ADDAGENTTOGROUP`
/// last. The four reply shapes are not the three [`result_rows`] merges: an
/// absent `RESULT` (202-203) and a `NULL` one (205-209) answer two different
/// falses, the second carrying the `REASON` the unguarded index at 207 reads,
/// and the membership the cast at 211 parses is what the contract's bool is
/// made of: the cache wrapper answers false when it is null and caches it when
/// it is not (`RemoteConnectorCacheWrapper.cs` 241-254), and the module returns
/// that bool (`GroupsServiceRemoteConnectorModule.cs` 205-211). Parsing it here
/// keeps a malformed map refusing on both arms rather than on one.
async fn remote_add_agent_to_group(
    remote: &Remote,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    role: Uuid,
    token: &str,
) -> Result<(bool, String), GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".to_owned(), Field::Str(agent.to_owned())),
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        ("RoleID".to_owned(), Field::Str(role.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("AccessToken".to_owned(), Field::Str(token.to_owned())),
        (
            "METHOD".to_owned(),
            Field::Str("ADDAGENTTOGROUP".to_owned()),
        ),
    ]);
    let response = post(remote, &fields).await?;
    match response.get("RESULT") {
        None => Ok((false, String::new())),
        Some(Field::Map(row)) => {
            let _ = parse_membership(row)?;
            Ok((true, String::new()))
        }
        Some(Field::Str(text)) if text == "NULL" => Ok((
            false,
            reply_reason(&response).ok_or(GridError::InvalidReply)?,
        )),
        // An absent `REASON` beside the `NULL` is the throw at 207, which no
        // refusal the handler answers can reach: `NullResult` writes both
        // (`GroupsServiceRobustConnector.cs` 931-935).
        _ => Err(GridError::InvalidReply),
    }
}

/// `GroupsServiceRemoteConnector.RemoveAgentFromGroup` (215-222): `AgentID`,
/// `GroupID`, `RequestingAgentID` and `METHOD=REMOVEAGENTFROMGROUP` last. The
/// reply is not read — the connector is void and discards what `MakeRequest`
/// answers (221), and the interface is void too (50), so neither module answers
/// a value with it (`GroupsServiceRemoteConnectorModule.cs` 214-221,
/// `GroupsServiceLocalConnectorModule.cs` 225-228) — and a malformed reply
/// cannot refuse here where it cannot refuse at the pin either.
async fn remote_remove_agent_from_group(
    remote: &Remote,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
) -> Result<(), GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".to_owned(), Field::Str(agent.to_owned())),
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        (
            "METHOD".to_owned(),
            Field::Str("REMOVEAGENTFROMGROUP".to_owned()),
        ),
    ]);
    post(remote, &fields).await?;
    Ok(())
}

/// `GroupsServiceRemoteConnector.AddAgentToGroupInvite` (572-594): `InviteID`,
/// `GroupID`, `RoleID`, the invitee's principal text, `RequestingAgentID`,
/// `OP=ADD` and `METHOD=INVITE` last. The reply is read as a bool: the
/// connector lower-cases `RESULT` and compares it with `true` (590), under its
/// own comment that it "may return NULL", and this ignores case where it does.
/// `HandleInvite` answers `success.ToString()` for `ADD` (793), so a refusal is
/// `"False"` and both are false here.
async fn remote_add_agent_to_group_invite(
    remote: &Remote,
    requesting: Uuid,
    invite: Uuid,
    group: Uuid,
    role: Uuid,
    agent: &str,
) -> Result<bool, GridError> {
    let fields = FieldMap::from_iter([
        ("InviteID".to_owned(), Field::Str(invite.to_string())),
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        ("RoleID".to_owned(), Field::Str(role.to_string())),
        ("AgentID".to_owned(), Field::Str(agent.to_owned())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("OP".to_owned(), Field::Str("ADD".to_owned())),
        ("METHOD".to_owned(), Field::Str("INVITE".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    Ok(matches!(
        response.get("RESULT"),
        Some(Field::Str(text)) if text.eq_ignore_ascii_case("true")
    ))
}

/// `GroupsServiceRemoteConnector.GetAgentToGroupInvite` (596-615): `InviteID`,
/// `RequestingAgentID`, `OP=GET` and `METHOD=INVITE` last. A reply with no
/// body, an absent `RESULT` and the text `NULL` are no invite — which is what
/// `HandleInvite` answers for an id no row carries (811) — and anything else
/// is 614's cast and then the four unguarded indexes of
/// [`parse_invite_info`].
async fn remote_agent_to_group_invite(
    remote: &Remote,
    requesting: Uuid,
    invite: Uuid,
) -> Result<Option<InviteInfo>, GridError> {
    let fields = FieldMap::from_iter([
        ("InviteID".to_owned(), Field::Str(invite.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("OP".to_owned(), Field::Str("GET".to_owned())),
        ("METHOD".to_owned(), Field::Str("INVITE".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(None),
        Some(row) => parse_invite_info(row).map(Some),
    }
}

/// `GroupsServiceRemoteConnector.RemoveAgentToGroupInvite` (617-625):
/// `InviteID`, `RequestingAgentID`, `OP=DELETE` and `METHOD=INVITE` last, and
/// no reply read. `HandleInvite` answers `RESULT="true"` for a `DELETE` (800)
/// whatever the withdraw did, so the connector's discarded value carries
/// nothing and the invite's standing is read back through
/// [`remote_agent_to_group_invite`].
async fn remote_remove_agent_to_group_invite(
    remote: &Remote,
    requesting: Uuid,
    invite: Uuid,
) -> Result<(), GridError> {
    let fields = FieldMap::from_iter([
        ("InviteID".to_owned(), Field::Str(invite.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("OP".to_owned(), Field::Str("DELETE".to_owned())),
        ("METHOD".to_owned(), Field::Str("INVITE".to_owned())),
    ]);
    post(remote, &fields).await?;
    Ok(())
}

/// `GroupsServiceRemoteConnector.AddAgentToGroupRole` (453-474) and
/// `RemoveAgentFromGroupRole` (476-497), which differ in nothing but the `OP`:
/// `AgentID`, `GroupID`, `RoleID`, `RequestingAgentID`, `OP=ADD` or `OP=DELETE`
/// and `METHOD=AGENTROLE` last. Neither reply is read. The connector answers a
/// bool from a `RESULT` that is not lower-case `true` (470, 493), and both
/// modules drop it — the interface is void (61-62) and
/// `HandleAgentRole` always writes `success.ToString()` (667), never a
/// `NullResult`, so reading it would make the region stricter than the pin on a
/// refusal it cannot express.
async fn remote_agent_role(
    remote: &Remote,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    role: Uuid,
    add: bool,
) -> Result<(), GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".to_owned(), Field::Str(agent.to_owned())),
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        ("RoleID".to_owned(), Field::Str(role.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        (
            "OP".to_owned(),
            Field::Str(if add { "ADD" } else { "DELETE" }.to_owned()),
        ),
        ("METHOD".to_owned(), Field::Str("AGENTROLE".to_owned())),
    ]);
    post(remote, &fields).await?;
    Ok(())
}

/// `GroupsServiceRemoteConnector.GetAgentGroupRoles` (499-525): `AgentID`,
/// `GroupID`, `RequestingAgentID` and `METHOD=GETAGENTROLES` last. A reply with
/// no body, an absent `RESULT` and the text `NULL` are an empty list, and
/// anything else is 518's cast and 520's of each entry over the six keys
/// [`parse_roles`] guards.
async fn remote_agent_group_roles(
    remote: &Remote,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
) -> Result<Vec<RoleRecord>, GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".to_owned(), Field::Str(agent.to_owned())),
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("METHOD".to_owned(), Field::Str("GETAGENTROLES".to_owned())),
    ]);
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(Vec::new()),
        Some(rows) => parse_roles(rows),
    }
}

/// `GroupsServiceRemoteConnector.SetAgentActiveGroup` (527-547): `AgentID`,
/// `GroupID`, `RequestingAgentID`, `OP=GROUP` and `METHOD=SETACTIVE` last. The
/// connector reads back the membership `HandleSetActive` writes at 733, or the
/// `NullResult` "Internal error" it writes at 731 when the service refuses, and
/// the module answers no value with it
/// (`GroupsServiceRemoteConnectorModule.cs` 223-229), so this reads neither and
/// a refused choice shows only in the read-back.
async fn remote_set_agent_active_group(
    remote: &Remote,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
) -> Result<(), GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".to_owned(), Field::Str(agent.to_owned())),
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("OP".to_owned(), Field::Str("GROUP".to_owned())),
        ("METHOD".to_owned(), Field::Str("SETACTIVE".to_owned())),
    ]);
    post(remote, &fields).await?;
    Ok(())
}

/// `GroupsServiceRemoteConnector.SetAgentActiveGroupRole` (549-559): `AgentID`,
/// `GroupID`, `RoleID`, `RequestingAgentID`, `OP=ROLE` and `METHOD=SETACTIVE`
/// last, and no reply read at all — the connector does not even call
/// `MakeRequest`'s result.
async fn remote_set_agent_active_group_role(
    remote: &Remote,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    role: Uuid,
) -> Result<(), GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".to_owned(), Field::Str(agent.to_owned())),
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        ("RoleID".to_owned(), Field::Str(role.to_string())),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        ("OP".to_owned(), Field::Str("ROLE".to_owned())),
        ("METHOD".to_owned(), Field::Str("SETACTIVE".to_owned())),
    ]);
    post(remote, &fields).await?;
    Ok(())
}

/// `GroupsServiceRemoteConnector.UpdateMembership` (561-570): `AgentID`,
/// `GroupID`, the two flags as `bool.ToString()` — `"True"` or `"False"`, which
/// [`Field::Bool`] renders — then `RequestingAgentID` and
/// `METHOD=UPDATEMEMBERSHIP` last. No reply is read.
async fn remote_update_membership(
    remote: &Remote,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    accept_notices: bool,
    list_in_profile: bool,
) -> Result<(), GridError> {
    let fields = FieldMap::from_iter([
        ("AgentID".to_owned(), Field::Str(agent.to_owned())),
        ("GroupID".to_owned(), Field::Str(group.to_string())),
        ("AcceptNotices".to_owned(), Field::Bool(accept_notices)),
        ("ListInProfile".to_owned(), Field::Bool(list_in_profile)),
        (
            "RequestingAgentID".to_owned(),
            Field::Str(requesting.to_string()),
        ),
        (
            "METHOD".to_owned(),
            Field::Str("UPDATEMEMBERSHIP".to_owned()),
        ),
    ]);
    post(remote, &fields).await?;
    Ok(())
}

/// `GroupsServiceRemoteConnector.GetMembership` (224-243), which the remote
/// module's `GetAgentGroupMembership` reaches with the group it names
/// (`GroupsServiceRemoteConnectorModule.cs` 239-245): `AgentID`, `GroupID`
/// **only when it is not the zero id** (228-229), `RequestingAgentID` and
/// `METHOD=GETMEMBERSHIP` last. A nil group therefore posts no `GroupID` key
/// and `HandleGetMembership` answers the active membership (407-414), the same
/// shape [`remote_active_membership`] posts. A reply with no body, an absent
/// `RESULT` and the text `NULL` are no membership, and anything else is 242's
/// cast over the eighteen guarded keys [`parse_membership`] reads.
async fn remote_group_membership(
    remote: &Remote,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
) -> Result<Option<MembershipRecord>, GridError> {
    let mut fields = FieldMap::from_iter([("AgentID".to_owned(), Field::Str(agent.to_owned()))]);
    // 228-229 insert the key here, between `AgentID` and `RequestingAgentID`,
    // so a nil group posts no `GroupID` at all rather than an empty one last.
    if !group.is_nil() {
        fields.insert("GroupID".to_owned(), Field::Str(group.to_string()));
    }
    fields.insert(
        "RequestingAgentID".to_owned(),
        Field::Str(requesting.to_string()),
    );
    fields.insert("METHOD".to_owned(), Field::Str("GETMEMBERSHIP".to_owned()));
    let response = post(remote, &fields).await?;
    match result_rows(&response)? {
        None => Ok(None),
        Some(row) => parse_membership(row).map(Some),
    }
}

/// The `RESULT` of a reply, as the readers of a record and of a list test it
/// (130, 151, 172-176, 411-415, 438-442, 671-674, 692-695): an absent key or
/// the text `NULL` is the pin's no-answer, and any other shape is the cast at
/// 109, 133, 154, 178, 417, 444, 677 or 700 throwing. `CreateGroup` does not
/// use this — its index at 103 is unguarded, so an absent key refuses there.
fn result_rows(response: &FieldMap) -> Result<Option<&FieldMap>, GridError> {
    let Some(result) = response.get("RESULT") else {
        return Ok(None);
    };
    match result {
        Field::Map(rows) => Ok(Some(rows)),
        Field::Str(text) if text == "NULL" => Ok(None),
        _ => Err(GridError::InvalidReply),
    }
}

/// `ret["REASON"].ToString()` (105), the unguarded index every `NullResult`
/// satisfies (283-288, 931-935). An absent one is the throw at 105.
fn reply_reason(response: &FieldMap) -> Option<String> {
    match response.get("REASON") {
        Some(Field::Str(text)) => Some(text.clone()),
        _ => None,
    }
}

/// `GroupsServiceLocalConnectorModule.CreateGroup` (143-150): the service's
/// own answer, the new group's id and the reason, passed through as the
/// module passes them.
#[allow(clippy::too_many_arguments)]
async fn local_create_group(
    service: &GroupsService,
    requesting: Uuid,
    name: &str,
    charter: &str,
    show_in_list: bool,
    insignia_id: Uuid,
    membership_fee: i32,
    open_enrollment: bool,
    allow_publish: bool,
    mature_publish: bool,
    founder_id: Uuid,
) -> Result<(Uuid, String), GridError> {
    service
        .create_group(
            &requesting.to_string(),
            name,
            charter,
            show_in_list,
            insignia_id,
            membership_fee,
            open_enrollment,
            allow_publish,
            mature_publish,
            founder_id,
        )
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.UpdateGroup` (152-158): the module calls
/// the void service and answers true whatever it did, with an empty reason.
/// The remote connector answers false for a group with no row, and that
/// disagreement is the pin's.
#[allow(clippy::too_many_arguments)]
async fn local_update_group(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
    charter: &str,
    show_in_list: bool,
    insignia_id: Uuid,
    membership_fee: i32,
    open_enrollment: bool,
    allow_publish: bool,
    mature_publish: bool,
) -> Result<bool, GridError> {
    service
        .update_group(
            &requesting.to_string(),
            group,
            charter,
            show_in_list,
            insignia_id,
            membership_fee,
            open_enrollment,
            allow_publish,
            mature_publish,
        )
        .await
        .map_err(store_error)?;
    Ok(true)
}

/// `GroupsServiceLocalConnectorModule.GetGroupRecord` (160-168): the id first,
/// then a name that is not null — an empty one included, which is the
/// difference from the remote connector's `IsNullOrEmpty` test (138, 144).
/// The service's two overloads never read the requester
/// (`GroupsService.cs` 250-262), so it does not ride along.
async fn local_group_record(
    service: &GroupsService,
    group: Uuid,
    name: Option<&str>,
) -> Result<Option<GroupRecord>, GridError> {
    if !group.is_nil() {
        return service.group_by_id(group).await.map_err(store_error);
    }
    match name {
        Some(text) => service.group_by_name(text).await.map_err(store_error),
        None => Ok(None),
    }
}

/// `GroupsServiceLocalConnectorModule.FindGroups` (170-173): the query is
/// delegated whatever it is, an empty one included, and the store's empty
/// pattern lists every shown group (`SQLiteGroupsData.cs` 76-77). The
/// requester never reaches the service either (`GroupsService.cs` 264-300).
async fn local_find_groups(
    service: &GroupsService,
    query: &str,
) -> Result<Vec<FindHit>, GridError> {
    service.find_groups(query).await.map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.AddGroupRole` (187-190): the service's
/// bool, which is false for a requester without `CreateRole`
/// (`GroupsService.cs` 385-398).
#[allow(clippy::too_many_arguments)]
async fn local_add_group_role(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
    role: Uuid,
    name: &str,
    description: &str,
    title: &str,
    powers: u64,
) -> Result<bool, GridError> {
    service
        .add_group_role(
            &requesting.to_string(),
            group,
            role,
            name,
            description,
            title,
            powers,
        )
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.UpdateGroupRole` (192-195): the
/// service's bool, which keeps what the requester may not change
/// (`GroupsService.cs` 400-432).
#[allow(clippy::too_many_arguments)]
async fn local_update_group_role(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
    role: Uuid,
    name: &str,
    description: &str,
    title: &str,
    powers: u64,
) -> Result<bool, GridError> {
    service
        .update_group_role(
            &requesting.to_string(),
            group,
            role,
            name,
            description,
            title,
            powers,
        )
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.RemoveGroupRole` (197-200): the void
/// service, which refuses Everyone, the group's own owners role and a
/// requester without `DeleteRole` silently (`GroupsService.cs` 434-464).
async fn local_remove_group_role(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
    role: Uuid,
) -> Result<(), GridError> {
    service
        .remove_group_role(&requesting.to_string(), group, role)
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.GetGroupRoles` (202-205): the service's
/// list, which is empty for a group with no roles.
async fn local_group_roles(
    service: &GroupsService,
    group: Uuid,
) -> Result<Vec<RoleRecord>, GridError> {
    service.group_roles(group).await.map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.GetGroupRoleMembers` (207-218): the
/// module maps the service's rows through the foreign importer and answers an
/// empty list when the service gives none. On a grid with no hypergrid members
/// the import is the pair unchanged, and an empty list is empty, so the
/// service's list is the answer.
async fn local_group_role_members(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
) -> Result<Vec<RoleMemberRecord>, GridError> {
    service
        .group_role_members(&requesting.to_string(), group)
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.GetGroupBans` (235-242): the service's
/// own list, null-preserving — `?` at 236 answers null for a requester the
/// rules refuse — and each row mapped to the principal and the parsed `BanTime`
/// cell, which is the same cell the remote arm reads out of the reply
/// (`GroupsServiceRobustConnector.cs` 552).
async fn local_group_bans(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
) -> Result<Option<Vec<BanEntry>>, GridError> {
    let bans = service
        .group_bans(&requesting.to_string(), group)
        .await
        .map_err(store_error)?;
    Ok(bans.map(|rows| {
        rows.iter()
            .map(|ban| BanEntry {
                agent_id: ban.agent_id.clone(),
                ban_time: ban_time_of(&ban.ban_time),
            })
            .collect()
    }))
}

/// `GroupsServiceLocalConnectorModule.ChangeGroupBans` (244-246): the flag
/// picks the service call, and the expression-bodied member answers whatever
/// the service answers, `BanAgents`' `out reason` dropped at 245 as the pin's
/// `out _` drops it.
async fn local_change_group_bans(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
    ban: bool,
    agents: &[String],
) -> Result<bool, GridError> {
    let requester = requesting.to_string();
    if ban {
        service
            .ban_agents(&requester, group, agents)
            .await
            .map_err(store_error)
    } else {
        service
            .unban_agents(&requester, group, agents)
            .await
            .map_err(store_error)
    }
}

/// `GroupsServiceLocalConnectorModule.AddGroupNotice` (303-308): the service's
/// own bool, passed through as the module passes it.
#[allow(clippy::too_many_arguments)]
async fn local_add_group_notice(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
    notice: Uuid,
    from_name: &str,
    subject: &str,
    message: &str,
    has_attachment: bool,
    attachment_type: u8,
    attachment_name: &str,
    attachment_item_id: Uuid,
    attachment_owner_id: &str,
) -> Result<bool, GridError> {
    service
        .add_group_notice(
            &requesting.to_string(),
            group,
            notice,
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
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.GetGroupNotice` (310-324): the service's
/// own answer. The module's hypergrid attachment block is commented out at
/// 314-321, so the requesting agent is not read and the notice is the one the
/// service built.
async fn local_group_notice(
    service: &GroupsService,
    notice: Uuid,
) -> Result<Option<NoticeInfo>, GridError> {
    service.notice(notice).await.map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.GetGroupNotices` (326-329): the service's
/// own list, which is empty for a group with no notice.
async fn local_group_notices(
    service: &GroupsService,
    group: Uuid,
) -> Result<Vec<NoticeRecord>, GridError> {
    service.notices(group).await.map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.GetGroupMembers` (175-185): the service's
/// own list, which is empty for a group that does not exist, for a group with no
/// members and for a missing `GroupID`, and which the module maps through
/// `ConvertGroupMembersData` when it is not. That import keeps seven of the
/// nine fields, drops `AccessToken` — which `GetGroupMembers` never assigns
/// anyway — and narrows `AgentID` through `Util.ParseUniversalUserIdentifier`,
/// which leaves a grid principal's text as it is and registers a hypergrid one's
/// user (`ForeignImporter.cs` 40-57). The region carries the service's rows and
/// does not register a user; `docs/found/Q751.md` records the narrowing.
async fn local_group_members(
    service: &GroupsService,
    requesting: Uuid,
    group: Uuid,
) -> Result<Vec<MemberRecord>, GridError> {
    service
        .group_members(&requesting.to_string(), group)
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.AddAgentToGroup` (220-223): the service's
/// own pair, passed through as the module passes it, `out reason` and all.
async fn local_add_agent_to_group(
    service: &GroupsService,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    role: Uuid,
    token: &str,
) -> Result<(bool, String), GridError> {
    service
        .add_agent_to_group(&requesting.to_string(), agent, group, role, token)
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.RemoveAgentFromGroup` (225-228): the
/// service's bool dropped, as the module drops it, so a refused ejection and a
/// stored one answer the same nothing.
async fn local_remove_agent_from_group(
    service: &GroupsService,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
) -> Result<(), GridError> {
    service
        .remove_agent_from_group(&requesting.to_string(), agent, group)
        .await
        .map_err(store_error)?;
    Ok(())
}

/// `GroupsServiceLocalConnectorModule.AddAgentToGroupInvite` (230-233): the
/// service's own bool, which is false for each of the three refusals and true
/// for the stored row that replaces a pending invite (`GroupsService.cs`
/// 557-588).
async fn local_add_agent_to_group_invite(
    service: &GroupsService,
    requesting: Uuid,
    invite: Uuid,
    group: Uuid,
    role: Uuid,
    agent: &str,
) -> Result<bool, GridError> {
    service
        .add_agent_to_group_invite(&requesting.to_string(), invite, group, role, agent)
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.GetAgentToGroupInvite` (248-251): the
/// service's own answer, the requesting agent carried to a method that takes
/// no such parameter and reads it nowhere.
async fn local_agent_to_group_invite(
    service: &GroupsService,
    invite: Uuid,
) -> Result<Option<InviteInfo>, GridError> {
    service
        .agent_to_group_invite(invite)
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.RemoveAgentToGroupInvite` (253-256): the
/// service answers no value, so a withdraw the invitee and the `Invite` power
/// both refuse leaves the row standing and answers the same nothing.
async fn local_remove_agent_to_group_invite(
    service: &GroupsService,
    requesting: Uuid,
    invite: Uuid,
) -> Result<(), GridError> {
    service
        .remove_agent_to_group_invite(&requesting.to_string(), invite)
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.AddAgentToGroupRole` (258-261): the
/// service's bool dropped, as the module drops it.
async fn local_add_agent_to_group_role(
    service: &GroupsService,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    role: Uuid,
) -> Result<(), GridError> {
    service
        .add_agent_to_group_role(&requesting.to_string(), agent, group, role)
        .await
        .map_err(store_error)?;
    Ok(())
}

/// `GroupsServiceLocalConnectorModule.RemoveAgentFromGroupRole` (263-266): the
/// service's bool dropped, as the module drops it.
async fn local_remove_agent_from_group_role(
    service: &GroupsService,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    role: Uuid,
) -> Result<(), GridError> {
    service
        .remove_agent_from_group_role(&requesting.to_string(), agent, group, role)
        .await
        .map_err(store_error)?;
    Ok(())
}

/// `GroupsServiceLocalConnectorModule.GetAgentGroupRoles` (268-271): the
/// service's own list, which fills four of the six fields and leaves `description`
/// empty and `members` zero (`GroupsService.cs` 699-724). The requesting agent
/// is carried and read by nothing — the service has a `// TODO: check
/// permissions` at 702.
async fn local_agent_group_roles(
    service: &GroupsService,
    agent: &str,
    group: Uuid,
) -> Result<Vec<RoleRecord>, GridError> {
    service.agent_roles(agent, group).await.map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.SetAgentActiveGroup` (273-276): the
/// service's membership dropped, as the module drops it, so a refusal and a
/// stored choice answer the same nothing.
async fn local_set_agent_active_group(
    service: &GroupsService,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
) -> Result<(), GridError> {
    service
        .set_agent_active_group(&requesting.to_string(), agent, group)
        .await
        .map_err(store_error)?;
    Ok(())
}

/// `GroupsServiceLocalConnectorModule.SetAgentActiveGroupRole` (283-286): the
/// service answers no value, and a member, a stored row and a held role are all
/// preconditions it answers by leaving the stored `SelectedRoleID` alone.
async fn local_set_agent_active_group_role(
    service: &GroupsService,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    role: Uuid,
) -> Result<(), GridError> {
    service
        .set_agent_active_group_role(&requesting.to_string(), agent, group, role)
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.UpdateMembership` (288-291): the service
/// answers no value, and a requester who is not the member leaves both stored
/// cells alone (`GroupsService.cs` 868-877).
async fn local_update_membership(
    service: &GroupsService,
    requesting: Uuid,
    agent: &str,
    group: Uuid,
    accept_notices: bool,
    list_in_profile: bool,
) -> Result<(), GridError> {
    service
        .update_membership(
            &requesting.to_string(),
            agent,
            group,
            accept_notices,
            list_in_profile,
        )
        .await
        .map_err(store_error)
}

/// `GroupsServiceLocalConnectorModule.GetAgentGroupMembership` (293-296): the
/// service's own answer, which is `None` for a group that does not exist and for
/// an avatar with no row in it, and no permission test at all
/// (`GroupsService.cs` 758-780).
async fn local_group_membership(
    service: &GroupsService,
    agent: &str,
    group: Uuid,
) -> Result<Option<MembershipRecord>, GridError> {
    service.membership(agent, group).await.map_err(store_error)
}

/// `GroupsDataUtils.GroupRecord(Dictionary)` (133-193): the fifteen keys, each
/// present and parseable or the C# default — the three enrollment and publish
/// flags start true and `ShownInList` false, from `GroupRecord`'s field
/// initializers (`GroupData.cs` 37-38, 43, 45). The four ids are
/// `UUID.Parse`, which the pin's own assembly answers with the constructor's
/// acceptance (`omv_uuid_ctor`, and `docs/found/Q33e.md` carries the probe);
/// the flags are `bool.Parse` and the three numbers `Int32.Parse`. Each of
/// those throws on a text it refuses, so a refusal here is
/// [`GridError::InvalidReply`] and never a default.
fn parse_group_record(row: &FieldMap) -> Result<GroupRecord, GridError> {
    Ok(GroupRecord {
        allow_publish: guarded_bool(row, "AllowPublish", true)?,
        charter: guarded_or(row, "Charter", "")?,
        founder_id: guarded_id(row, "FounderID", Uuid::nil())?,
        founder_uui: guarded_or(row, "FounderUUI", "")?,
        group_id: guarded_id(row, "GroupID", Uuid::nil())?,
        group_name: guarded_or(row, "GroupName", "")?,
        group_picture: guarded_id(row, "InsigniaID", Uuid::nil())?,
        mature_publish: guarded_bool(row, "MaturePublish", true)?,
        membership_fee: guarded_i32(row, "MembershipFee", 0)?,
        open_enrollment: guarded_bool(row, "OpenEnrollment", true)?,
        owner_role_id: guarded_id(row, "OwnerRoleID", Uuid::nil())?,
        service_location: guarded_or(row, "ServiceLocation", "")?,
        show_in_list: guarded_bool(row, "ShownInList", false)?,
        member_count: guarded_i32(row, "MemberCount", 0)?,
        role_count: guarded_i32(row, "RoleCount", 0)?,
    })
}

/// `GroupsDataUtils.DirGroupsReplyData(Dictionary)` (524-534): the four keys at
/// unguarded indexes, so a hit with no `GroupID`, `Name`, `NMembers` or
/// `SearchOrder` is the pin's `KeyNotFoundException` and refuses the reply.
/// `NMembers` is an `Int32.TryParse`, which answers zero on a text it refuses,
/// and `SearchOrder` is read and dropped: `FindHit` carries the three fields
/// the record keeps, and the pin never assigns `searchOrder` (264-300).
fn parse_find_hits(rows: &FieldMap) -> Result<Vec<FindHit>, GridError> {
    let mut hits = Vec::with_capacity(rows.len());
    for row in rows.values() {
        // 178's cast of a value that is not a dictionary.
        let Field::Map(row) = row else {
            return Err(GridError::InvalidReply);
        };
        // `SearchOrder` is read and dropped: 531's index is unguarded, so a hit
        // with no such key is the pin's throw, and `FindHit` carries the three
        // fields the record keeps.
        required_text(row, "SearchOrder")?;
        hits.push(FindHit {
            group_id: required_id(row, "GroupID")?,
            group_name: required_text(row, "Name")?,
            members: try_parse_i32(row, "NMembers")?,
        });
    }
    Ok(hits)
}

/// `GroupsDataUtils.GroupRolesData(Dictionary)` (371-403): the six keys, each
/// guarded, with `Members` an `Int32.Parse`, `Powers` a `UInt64.Parse` and
/// `RoleID` a `UUID.Parse`, so a text those refuse throws and leaves the list
/// unread. The record's field order is the struct's, not the dictionary's.
fn parse_roles(rows: &FieldMap) -> Result<Vec<RoleRecord>, GridError> {
    let mut roles = Vec::with_capacity(rows.len());
    for row in rows.values() {
        // 417's cast of a value that is not a dictionary.
        let Field::Map(row) = row else {
            return Err(GridError::InvalidReply);
        };
        roles.push(RoleRecord {
            description: guarded_or(row, "Description", "")?,
            members: guarded_i32(row, "Members", 0)?,
            name: guarded_or(row, "Name", "")?,
            powers: guarded_u64(row, "Powers", 0)?,
            role_id: guarded_id(row, "RoleID", Uuid::nil())?,
            title: guarded_or(row, "Title", "")?,
        });
    }
    Ok(roles)
}

/// `GroupsDataUtils.GroupRoleMembersData(Dictionary)` (414-425): the two keys,
/// each guarded, `RoleID` through the `UUID(string)` constructor and
/// `MemberID` a plain text. A missing `MemberID` leaves the pin's field null;
/// `RoleMemberRecord` carries a `String`, so it reads as the empty text, and
/// no reader of a role-member pair tests it for null.
fn parse_role_members(rows: &FieldMap) -> Result<Vec<RoleMemberRecord>, GridError> {
    let mut members = Vec::with_capacity(rows.len());
    for row in rows.values() {
        // 444's cast of a value that is not a dictionary.
        let Field::Map(row) = row else {
            return Err(GridError::InvalidReply);
        };
        members.push(RoleMemberRecord {
            role_id: guarded_id(row, "RoleID", Uuid::nil())?,
            member_id: guarded_or(row, "MemberID", "")?,
        });
    }
    Ok(members)
}

/// `GroupsDataUtils.GroupNoticeData(Dictionary)` (471-489): the nine keys at
/// unguarded indexes, so a notice with no `Timestamp`, `HasAttachment` or
/// `AttachmentType` is the pin's `KeyNotFoundException` and leaves the whole
/// list unread. Every one is a parse that throws on a text it refuses —
/// `new UUID` at 478 and 483, `UInt32.Parse` at 479, `bool.Parse` at 482 and
/// `byte.Parse` at 485 — so each refusal is [`GridError::InvalidReply`] and
/// never a default. The four attachment keys are read whatever
/// `HasAttachment` says, which is how a notice with no attachment answers the
/// struct's own defaults on the write side (1206-1212) and zero, the empty text
/// and the zero id on this one.
fn parse_notice_record(row: &FieldMap) -> Result<NoticeRecord, GridError> {
    Ok(NoticeRecord {
        notice_id: required_id(row, "NoticeID")?,
        timestamp: required_u32(row, "Timestamp")?,
        from_name: required_text(row, "FromName")?,
        subject: required_text(row, "Subject")?,
        has_attachment: required_bool(row, "HasAttachment")?,
        attachment_item_id: required_id(row, "AttachmentItemID")?,
        attachment_name: required_text(row, "AttachmentName")?,
        attachment_type: required_u8(row, "AttachmentType")?,
        attachment_owner_id: required_text(row, "AttachmentOwnerID")?,
    })
}

/// `GroupsDataUtils.GroupNoticeInfo(Dictionary)` (501-510): the nine keys of
/// [`parse_notice_record`] and then `GroupID` and `Message` at 506-507, both
/// unguarded. `GetGroupNotice` is the only read that carries the message,
/// because `ExtendedGroupNoticeData` has no field for it.
fn parse_notice_info(row: &FieldMap) -> Result<NoticeInfo, GridError> {
    Ok(NoticeInfo {
        record: parse_notice_record(row)?,
        group_id: required_id(row, "GroupID")?,
        message: required_text(row, "Message")?,
    })
}

/// The `RESULT` of a `GETNOTICES` reply read as a list: 698's cast of the
/// result and 700's of each entry, so an entry that is not a dictionary leaves
/// the whole list unread.
fn parse_notice_rows(rows: &FieldMap) -> Result<Vec<NoticeRecord>, GridError> {
    let mut notices = Vec::with_capacity(rows.len());
    for row in rows.values() {
        let Field::Map(row) = row else {
            return Err(GridError::InvalidReply);
        };
        notices.push(parse_notice_record(row)?);
    }
    Ok(notices)
}

/// `GroupsDataUtils.GroupMembersData(Dictionary)` (312-355): the nine keys,
/// each guarded, with `AcceptNotices`, `IsOwner` and `ListInProfile` a
/// `bool.Parse`, `AgentPowers` a `UInt64.Parse`, `Contribution` an `Int32.Parse`
/// and the four texts a plain `.ToString()` — `Sanitize` leaves a text alone
/// (100-105). The four with an `else` answer the empty text when the key is
/// absent or null, and `AgentID` answers `UUID.Zero.ToString()` rather than the
/// empty text (330); the other five keep the struct's own defaults, which are
/// false and zero, `ExtendedGroupMembersData` declaring no initializers (53-65).
/// A dict that is null answers a default member rather than null (316-317), a
/// shape neither the handler's writer nor the XML reader can produce.
fn parse_members(rows: &FieldMap) -> Result<Vec<MemberRecord>, GridError> {
    let mut members = Vec::with_capacity(rows.len());
    for row in rows.values() {
        // The connector's cast of an entry that is not a dictionary (294).
        let Field::Map(row) = row else {
            return Err(GridError::InvalidReply);
        };
        members.push(MemberRecord {
            accept_notices: guarded_bool(row, "AcceptNotices", false)?,
            access_token: guarded_or(row, "AccessToken", "")?,
            agent_id: guarded_or(row, "AgentID", &Uuid::nil().to_string())?,
            agent_powers: guarded_u64(row, "AgentPowers", 0)?,
            contribution: guarded_i32(row, "Contribution", 0)?,
            is_owner: guarded_bool(row, "IsOwner", false)?,
            list_in_profile: guarded_bool(row, "ListInProfile", false)?,
            online_status: guarded_or(row, "OnlineStatus", "")?,
            title: guarded_or(row, "Title", "")?,
        });
    }
    Ok(members)
}

/// `ForeignImporter.ConvertGroupMembersData`'s narrowing of one member row's
/// principal (`ForeignImporter.cs` 40-57, the parse at 52), the rule both
/// connectors apply to every row before the region sees it: the local module at
/// `GroupsServiceLocalConnectorModule.cs` 175-185 and the cache wrapper at
/// `RemoteConnectorCacheWrapper.cs` 428, over the same
/// `ExtendedGroupMembersData` list `GroupsService.GetGroupMembers` (302-380)
/// answers with `d.PrincipalID` (354) un-narrowed.
/// [`parse_universal_user_identifier`] is `Util.ParseUniversalUserIdentifier`
/// (`Util.cs` 3928-4009), and the uuid is the one of its five `out` values
/// `ConvertGroupMembersData` keeps.
///
/// A text the narrowing refuses answers [`Uuid::nil`] and not the id its head
/// carries — `Util.cs` 3965-3972 writes `UUID.Zero` — and the row is kept either
/// way, `ConvertGroupMembersData` dropping nothing, so a caller that narrows a
/// whole list never loses a member and never over-counts one. That is why the
/// (366)'s `GroupData.MemberCount` (11967) can be the whole list's length while
/// every block carries the narrowed rows.
///
/// [`omv_uuid_ctor`] is the *other* narrowing, `new UUID(string)`, and answers a
/// different id for a text carrying a valid head followed by something else. It
/// is the right rule for the connector's own id fields and the wrong one for a
/// principal (`docs/found/Q751.md`).
pub fn member_agent_id(agent_id: &str) -> Uuid {
    parse_universal_user_identifier(agent_id).uuid
}

/// `GroupsDataUtils.GroupMembershipData(Dictionary)` (223-293): the eighteen
/// keys, each guarded, with `ActiveRole`, `FounderID`, `GroupID` and
/// `GroupPicture` a `UUID.Parse`, `GroupPowers` a `UInt64.Parse`, `Contribution`
/// and `MembershipFee` an `Int32.Parse`, the seven flags a `bool.Parse` and the
/// four texts a plain `.ToString()`. The four with an `else` answer the empty
/// text; the other fourteen keep `GroupMembershipData`'s own field
/// initializers (`GroupData.cs` 47-69), which is where the five that start true
/// come from — `AcceptNotices`, `AllowPublish`, `MaturePublish`,
/// `OpenEnrollment` and `ShowInList` — and where `Active`, `ListInProfile`,
/// `Contribution`, `GroupPowers` and `MembershipFee` start false and zero and
/// the three ids start `UUID.Zero`.
fn parse_membership(row: &FieldMap) -> Result<MembershipRecord, GridError> {
    Ok(MembershipRecord {
        accept_notices: guarded_bool(row, "AcceptNotices", true)?,
        access_token: guarded_or(row, "AccessToken", "")?,
        active: guarded_bool(row, "Active", false)?,
        active_role: guarded_id(row, "ActiveRole", Uuid::nil())?,
        allow_publish: guarded_bool(row, "AllowPublish", true)?,
        charter: guarded_or(row, "Charter", "")?,
        contribution: guarded_i32(row, "Contribution", 0)?,
        founder_id: guarded_id(row, "FounderID", Uuid::nil())?,
        group_id: guarded_id(row, "GroupID", Uuid::nil())?,
        group_name: guarded_or(row, "GroupName", "")?,
        group_picture: guarded_id(row, "GroupPicture", Uuid::nil())?,
        group_powers: guarded_u64(row, "GroupPowers", 0)?,
        group_title: guarded_or(row, "GroupTitle", "")?,
        list_in_profile: guarded_bool(row, "ListInProfile", false)?,
        mature_publish: guarded_bool(row, "MaturePublish", true)?,
        membership_fee: guarded_i32(row, "MembershipFee", 0)?,
        open_enrollment: guarded_bool(row, "OpenEnrollment", true)?,
        show_in_list: guarded_bool(row, "ShowInList", true)?,
    })
}

/// `GroupsDataUtils.GroupInviteInfo(Dictionary)` (439-452): the four keys at
/// unguarded indexes, so an invite reply carrying no `InviteID`, `GroupID`,
/// `RoleID` or `AgentID` is the pin's `KeyNotFoundException` and leaves the
/// whole reply unread. The three ids are `new UUID(text)` and the agent a
/// `Sanitize`, which leaves a text alone.
fn parse_invite_info(row: &FieldMap) -> Result<InviteInfo, GridError> {
    Ok(InviteInfo {
        invite_id: required_id(row, "InviteID")?,
        group_id: required_id(row, "GroupID")?,
        role_id: required_id(row, "RoleID")?,
        agent_id: required_text(row, "AgentID")?,
    })
}

/// `dict.ContainsKey(key) && dict[key] != null` (139 and after, 378 and after,
/// 418 and after): the key's text, or `None` for an absent or null one. Any
/// other shape refuses — the pin's `.ToString()` of a list answers its type
/// name, which no parse accepts, and `http.rs`'s `present` and `form_text`
/// carry the same rule on the request side.
fn guarded_text(row: &FieldMap, key: &str) -> Result<Option<String>, GridError> {
    match row.get(key) {
        None | Some(Field::Null) => Ok(None),
        Some(Field::Str(text)) => Ok(Some(text.clone())),
        Some(_) => Err(GridError::InvalidReply),
    }
}

/// The guarded text, or the empty text the C# assigns when the key is absent
/// or null (145, 153, 161, 181, 381, 389, 397).
fn guarded_or(row: &FieldMap, key: &str, default: &str) -> Result<String, GridError> {
    Ok(guarded_text(row, key)?.unwrap_or_else(|| default.to_owned()))
}

/// `bool.Parse(dict[key].ToString())` (140, 167, 173, 184): the rule
/// [`ferroan_services::parse_bool`] carries, probed on the pinned runtime.
fn guarded_bool(row: &FieldMap, key: &str, default: bool) -> Result<bool, GridError> {
    match guarded_text(row, key)? {
        Some(text) => parse_bool(&text).ok_or(GridError::InvalidReply),
        None => Ok(default),
    }
}

/// `Int32.Parse(dict[key].ToString())` (170, 187, 190, 384), the rule
/// [`ferroan_services::parse_i32`] carries.
fn guarded_i32(row: &FieldMap, key: &str, default: i32) -> Result<i32, GridError> {
    match guarded_text(row, key)? {
        Some(text) => parse_i32(&text).ok_or(GridError::InvalidReply),
        None => Ok(default),
    }
}

/// `UInt64.Parse(dict[key].ToString())` (392), the rule
/// [`ferroan_services::parse_u64`] carries — the same one the Robust reads a
/// PUTROLE request's `Powers` with (`http.rs` 1157).
fn guarded_u64(row: &FieldMap, key: &str, default: u64) -> Result<u64, GridError> {
    match guarded_text(row, key)? {
        Some(text) => parse_u64(&text).ok_or(GridError::InvalidReply),
        None => Ok(default),
    }
}

/// `UUID.Parse(dict[key].ToString())` (148, 156, 164, 176, 400).
fn guarded_id(row: &FieldMap, key: &str, default: Uuid) -> Result<Uuid, GridError> {
    match guarded_text(row, key)? {
        Some(text) => omv_uuid_ctor(&text).map_err(|_| GridError::InvalidReply),
        None => Ok(default),
    }
}

/// `dict[key].ToString()` at an unguarded index (528-529): an absent key is
/// the pin's `KeyNotFoundException`, which leaves the whole reply unread, so
/// this refuses rather than defaulting.
fn required_text(row: &FieldMap, key: &str) -> Result<String, GridError> {
    guarded_text(row, key)?.ok_or(GridError::InvalidReply)
}

/// `new UUID(dict[key].ToString())` (528), at an unguarded index.
fn required_id(row: &FieldMap, key: &str) -> Result<Uuid, GridError> {
    omv_uuid_ctor(&required_text(row, key)?).map_err(|_| GridError::InvalidReply)
}

/// `bool.Parse(dict[key].ToString())` (482), at an unguarded index.
fn required_bool(row: &FieldMap, key: &str) -> Result<bool, GridError> {
    parse_bool(&required_text(row, key)?).ok_or(GridError::InvalidReply)
}

/// `UInt32.Parse(dict[key].ToString())` (479), at an unguarded index.
fn required_u32(row: &FieldMap, key: &str) -> Result<u32, GridError> {
    parse_u32(&required_text(row, key)?).ok_or(GridError::InvalidReply)
}

/// `byte.Parse(dict[key].ToString())` (485), at an unguarded index.
fn required_u8(row: &FieldMap, key: &str) -> Result<u8, GridError> {
    parse_u8(&required_text(row, key)?).ok_or(GridError::InvalidReply)
}

/// `Int32.TryParse(dict[key].ToString(), out …)` (530): the index is
/// unguarded, and a text the parse refuses answers zero.
fn try_parse_i32(row: &FieldMap, key: &str) -> Result<i32, GridError> {
    let text = required_text(row, key)?;
    Ok(parse_i32(&text).unwrap_or(0))
}

/// `[Groups]` overrides `[DatabaseService]` for a key that is present, including
/// an empty value. `GroupsServiceBase` does not read `[SimulationDataStore]`.
/// An empty `StorageProvider` carries the pin's throw-1 message
/// (`GroupsServiceBase.cs` 74-75), which the region's start stops with.
fn groups_setting<'a>(
    config: &'a Config,
    key: &'static str,
) -> Result<Option<&'a str>, RegionConfigError> {
    if let Some(text) = config.get("Groups", key) {
        if text.is_empty() {
            let reason = match key {
                "StorageProvider" => "No StorageProvider configured",
                _ => "no connection string configured",
            };
            return Err(value("Groups", key, reason));
        }
        return Ok(Some(text));
    }
    Ok(config
        .get("DatabaseService", key)
        .filter(|text| !text.is_empty()))
}

/// The local connector's config pass: the gates the hand-written read ran
/// before every lookup, unchanged by Q747's rewire. The pin reads the same
/// three in its constructor (`GroupsServiceBase.cs` 46-94); the region reads
/// them here so a bad config still stops at `from_config`, and `open` runs
/// the provider gate again through the service's own `groups_backend`, which
/// carries the pin's throw-1 message.
fn local_gates(config: &Config) -> Result<(), RegionConfigError> {
    match config.get("Groups", "Realm") {
        None | Some("os_groups") => {}
        Some(_) => {
            return Err(value(
                "Groups",
                "Realm",
                "local memberships read the os_groups tables",
            ));
        }
    }
    let Some(provider) = groups_setting(config, "StorageProvider")? else {
        return Err(value(
            "Groups",
            "StorageProvider",
            "No StorageProvider configured",
        ));
    };
    if !provider.to_ascii_lowercase().contains("sqlite") {
        return Err(value(
            "Groups",
            "StorageProvider",
            "local memberships read a SQLite os_groups store",
        ));
    }
    let Some(connection) = groups_setting(config, "ConnectionString")? else {
        return Err(value(
            "Groups",
            "ConnectionString",
            "no connection string configured",
        ));
    };
    if ferroan_db::sqlite_filename(connection).is_err() {
        return Err(value(
            "Groups",
            "ConnectionString",
            "not a SQLite connection string",
        ));
    }
    Ok(())
}

/// `GroupsService.GetAgentGroupMemberships` over the local service: one entry
/// per group the agent holds a membership row for and whose group row exists,
/// with the unsigned powers of every role held there. The service folds
/// duplicate group rows and skips a membership whose group row is gone; the
/// map is its answer, which is the read the parcel overlay paints from.
async fn local_memberships(
    service: &GroupsService,
    agent: Uuid,
) -> Result<BTreeMap<Uuid, u64>, GridError> {
    let records = service
        .memberships(&agent.to_string())
        .await
        .map_err(store_error)?;
    let mut result = BTreeMap::new();
    for record in records {
        result.insert(record.group_id, record.group_powers);
    }
    Ok(result)
}

/// `GroupsServiceLocalConnectorModule.GetAgentGroupMemberships` (298-301) over
/// the local service: the module passes both texts through and answers the
/// service's own list, so this is [`GroupsService::memberships`] with the store
/// error mapped, and the rows keep the store's order and the service's own
/// skipping of a membership whose group row is gone
/// (`GroupsService.cs` 836-840). [`local_memberships`] folds the same list into
/// the parcel overlay's map; this keeps every field.
async fn local_agent_group_memberships(
    service: &GroupsService,
    agent: Uuid,
) -> Result<Vec<MembershipRecord>, GridError> {
    service
        .memberships(&agent.to_string())
        .await
        .map_err(store_error)
}

/// `GroupsService.GetAgentActiveMembership` over the local service: the
/// principal's active group, then that group's membership of the agent, as
/// `MembershipOf` builds it. No principal row, no active group, no group row
/// or no membership row answers `None`, as the pin's does.
async fn local_active_membership(
    service: &GroupsService,
    agent: Uuid,
) -> Result<Option<ActiveMembership>, GridError> {
    let Some(record) = service
        .active_membership(&agent.to_string())
        .await
        .map_err(store_error)?
    else {
        return Ok(None);
    };
    Ok(Some(ActiveMembership {
        group_id: record.group_id,
        group_name: record.group_name,
        group_title: record.group_title,
        group_powers: record.group_powers,
    }))
}

/// A read that reached a pending local source. The region resolves the
/// connector during startup
/// ([`resolve_groups`](crate::config::RegionConfig::resolve_groups)) before
/// any consumer reads, so this answers only to a caller that skipped that
/// pass — loudly, never as an empty map that would paint every group cell as
/// non-member.
fn not_opened() -> GridError {
    GridError::Store("the groups service has not opened".to_owned())
}

/// `UInt64.TryParse` with `NumberStyles.Integer`: surrounding spaces, a leading
/// `+`, and a leading `-` only when the value is zero.
fn parse_powers(text: &str) -> Option<u64> {
    let trimmed = text.trim_matches(|c: char| matches!(c, '\t'..='\r' | ' '));
    let (negative, digits) = match trimmed.as_bytes().first().copied() {
        Some(b'+') => (false, &trimmed[1..]),
        Some(b'-') => (true, &trimmed[1..]),
        _ => (false, trimmed),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value = digits.parse().ok()?;
    if negative && value != 0 {
        return None;
    }
    Some(value)
}

/// OpenMetaverse `UUID.Parse`: the acceptance of `TryParse`, where a failure
/// throws instead of giving nil. C#'s thrown parse leaves `SendDataUpdate`
/// before it sends the 387, so the remote read refuses the reply: a garbage
/// id is never a zero group.
fn parse_uuid_strict(text: &str) -> Option<Uuid> {
    let trimmed = text.trim_matches(' ');
    if matches!(trimmed.len(), 32 | 36) {
        Uuid::parse_str(trimmed).ok()
    } else {
        None
    }
}

/// A groups service failure as the region's store error. The service's own
/// `Store` prefix would double inside `GridError::Store`'s, so its inner
/// message rides alone; the grid-user and row failures keep theirs, naming a
/// store or read of their own.
fn store_error(error: GroupsError) -> GridError {
    let inner = match error {
        GroupsError::Store(inner) => inner.to_string(),
        other => other.to_string(),
    };
    GridError::Store(inner)
}

fn memberships(response: &FieldMap) -> Result<BTreeMap<Uuid, u64>, GridError> {
    let mut result = BTreeMap::new();
    let rows = match response.get("RESULT") {
        None => return Ok(result),
        Some(Field::Str(s)) if s == "NULL" => return Ok(result),
        Some(Field::Map(rows)) => rows,
        _ => return Err(GridError::InvalidReply),
    };
    for row in rows.values() {
        let Field::Map(row) = row else {
            return Err(GridError::InvalidReply);
        };
        let group = match row.get("GroupID") {
            None => Uuid::nil(),
            Some(Field::Str(s)) => s.parse().map_err(|_| GridError::InvalidReply)?,
            _ => return Err(GridError::InvalidReply),
        };
        let powers = match row.get("GroupPowers") {
            None => 0,
            Some(Field::Str(s)) => s
                .trim_matches(|c| matches!(c, '\t'..='\r' | ' '))
                .parse()
                .map_err(|_| GridError::InvalidReply)?,
            _ => return Err(GridError::InvalidReply),
        };
        result.insert(group, powers);
    }
    Ok(result)
}

/// Robust's `HandleGetMembership` answers with one membership map, or
/// `NullResult`'s `RESULT=NULL` plus a REASON sibling this reader ignores
/// (`GroupsServiceRemoteConnector.GetMembership` 224–244). Every key is
/// present from `GroupMembershipData`; a missing or null key reads as the
/// zero default, as in `SendDataUpdate`. A malformed `GroupID` or
/// `GroupPowers` is an error, not a default: C# reads them with `UUID.Parse`
/// and `UInt64.Parse` (`GroupsExtendedData.cs` 259, 270), which throw there,
/// and a thrown parse leaves `SendDataUpdate` before it sends the 387. The
/// acceptance follows those parses: `parse_uuid_strict` for the id,
/// `parse_powers` for the mask.
fn active_membership(response: &FieldMap) -> Result<Option<ActiveMembership>, GridError> {
    let row = match response.get("RESULT") {
        None => return Ok(None),
        Some(Field::Str(s)) if s == "NULL" => return Ok(None),
        Some(Field::Map(map)) => map,
        _ => return Err(GridError::InvalidReply),
    };
    let group_id = match row.get("GroupID") {
        None | Some(Field::Null) => Uuid::nil(),
        Some(Field::Str(s)) => parse_uuid_strict(s).ok_or(GridError::InvalidReply)?,
        _ => return Err(GridError::InvalidReply),
    };
    let text = |key: &str| match row.get(key) {
        None | Some(Field::Null) => Ok(String::new()),
        Some(Field::Str(s)) => Ok(s.clone()),
        _ => Err(GridError::InvalidReply),
    };
    let group_name = text("GroupName")?;
    let group_title = text("GroupTitle")?;
    let group_powers = match row.get("GroupPowers") {
        None | Some(Field::Null) => 0,
        Some(Field::Str(s)) => parse_powers(s).ok_or(GridError::InvalidReply)?,
        _ => return Err(GridError::InvalidReply),
    };
    Ok(Some(ActiveMembership {
        group_id,
        group_name,
        group_title,
        group_powers,
    }))
}

/// The row list `GetMemberships` (264-268) reads out of the `ALL` reply.
/// `HandleGetMembership`'s `all` branch answers `RESULT` as a dictionary of
/// `m-0`, `m-1`, … maps written by
/// `GroupsDataUtils.GroupMembershipData(ExtendedGroupMembershipData)`
/// (`GroupsServiceRobustConnector.cs` 430-435), or `NullResult`'s
/// `RESULT=NULL` beside a `REASON` this reader drops (424-427, 931-935) when
/// the service found no row. [`result_rows`] merges the connector's three
/// no-answer shapes into that one `None` — a null reply (255-256), an absent
/// `RESULT` (258-259) and the text `NULL` (261-262) — and refuses any other
/// shape as the cast at 264 throwing.
///
/// Every one of the eighteen fields [`MembershipRecord`] carries reaches this
/// reader: the writer sets all eighteen keys (`GroupsExtendedData.cs` 201-218)
/// and the parse it answers reads all eighteen back (230-290), so
/// [`parse_membership`] — the file's own reader of those eighteen guarded keys,
/// which `remote_group_membership` already uses on the single-row form — is the
/// whole parse and no field is left at a Ferroan-chosen default. A key the
/// reply omits or nulls still reads as the C# default, because
/// `GroupMembershipData(Dictionary)` guards every one of them
/// (230-290) and five of the flags start true from `GroupMembershipData`'s own
/// field initializers (`Source/OpenSim.Framework/GroupData.cs` 53, 54, 59, 60
/// and 63, the base of `ExtendedGroupMembershipData`, `GroupsExtendedData.cs`
/// 48-51). A malformed `GroupID`, `GroupPowers`, `ActiveRole`, `FounderID` or
/// `GroupPicture`, `Contribution`, `MembershipFee` or any of the seven flags is
/// [`GridError::InvalidReply`]: C# reads those with `UUID.Parse`, `UInt64.Parse`,
/// `Int32.Parse` and `bool.Parse`, each of which throws on a text it refuses
/// (231, 239, 242, 245, 253, 256, 259, 267, 270, 278, 281, 284, 287 and 290),
/// and a thrown parse leaves `GetMemberships` before it answers (266) — never as
/// a default.
///
/// The reply size is bounded where every other call here is: the one-megabyte
/// body and the thirty-second timeout of [`post_reply`], which
/// [`post`] applies before the parse. The row count carries no second bound of
/// its own, as [`parse_members`] and [`parse_notice_rows`] carry none either.
fn agent_group_memberships(response: &FieldMap) -> Result<Vec<MembershipRecord>, GridError> {
    let Some(rows) = result_rows(response)? else {
        return Ok(Vec::new());
    };
    let mut records = Vec::with_capacity(rows.len());
    for row in rows.values() {
        // 266's cast of an entry that is not a dictionary.
        let Field::Map(row) = row else {
            return Err(GridError::InvalidReply);
        };
        records.push(parse_membership(row)?);
    }
    Ok(records)
}

/// The viewer's query text this module's search entry bounds, in bytes
/// (Q749). The figure is the service's own allowance for the same text —
/// `crates/ferroan-services/src/groups/http.rs`, reported under
/// `groups.query-bytes` — so a search this entry lets through is one the
/// remote service would not refuse either, and the region reports its own
/// hits under `groups.find-query-bytes`. The pin bounds no text on this
/// path (`SQLiteGroupsData.cs` 74-82 binds the `LIKE` parameter with no
/// length limit), so the bound is Ferroan's own under AGENTS.md section 6,
/// and its entry is `docs/limits/groups.find-query-bytes.md`.
const FIND_QUERY_BYTES: usize = ferroan_services::groups::QUERY_BYTES;

/// `GroupsModule.FindGroups` (1458-1460): the region's own search entry —
/// the caller's agent id and the viewer's query text in, the list the
/// service returns out. The pin's method is the delegation itself
/// (`return m_groupData.FindGroups(remoteClient.AgentId.ToString(), query);`),
/// and this is that delegation with the two things the region adds around a
/// viewer's text: the bound above, and the one line a failed call leaves.
///
/// The text is measured before anything else runs. Past the bound the entry
/// reports under `groups.find-query-bytes` and answers the empty list: the
/// service's own bound answers the failure document past the same figure
/// (`RESULT NULL`), which the pin's connector shape reads as no hits
/// (`result_rows`), so a viewer asking past the bound is answered the same
/// on both arms and no search runs here. The text is the viewer's and is
/// passed as data: it reaches the store only as the `LIKE` parameter
/// (`SQLiteGroupsData.cs` 80-81), and `EscapeLike` (215) makes `\`, `%` and
/// `_` in it literal, so the wildcard characters match the text and never
/// widen the query.
///
/// An empty text is not special here and is not trimmed: it passes through
/// as it stands, which is where the pin's two connectors part — the remote
/// one answers no hits without sending a request
/// (`GroupsServiceRemoteConnector.cs` 160-161), and the local one lists
/// every shown group with a member, because the store's empty pattern is
/// `ShowInList = 1` alone (`SQLiteGroupsData.cs` 76-77). The trim the pin
/// makes is at the packet layer (`LLClientView.cs` 11720-11729, the
/// `.Trim()` at 11726), the alert for a null service is the caller's
/// (`BasicSearchModule.cs` 201-206), and both belong to the search packet —
/// Phase 6's P6.20 calls this entry, and the packet is not this row's.
///
/// What a caller may see of a group that is not listed follows the pin:
/// `ShowInList = 1` is in every statement (`SQLiteGroupsData.cs` 74-82), so
/// an unlisted group is found by no one — its owner included — and a listed
/// group is found by whoever asks, member or stranger alike, because the
/// service reads no membership in a search (`GroupsService.cs` 264-300
/// drops the proxies and the memberless groups and nothing else), and the
/// `RequestingAgentID` the remote arm rides is one no connector reads.
///
/// A failed call is the pin's answer: the error leaves this entry as the
/// pin's exception leaves the method, so no reply reaches the viewer, after
/// one line naming it — the pin's `MakeRequest` logs one line per failed
/// request and rethrows (`WebUtil.cs` 1288-1291), and the region's own
/// failed connector calls log one line each the same way (the active group
/// membership lookup in `main.rs`). The frame thread is not in this path:
/// the entry is a future the caller awaits on its own task, as the 386
/// bridge's is, so a service that is down does not block the frame (D6).
pub async fn find_groups(
    groups: &GroupsClient,
    agent: Uuid,
    query: &str,
) -> Result<Vec<FindHit>, GridError> {
    let bytes = query.len();
    if bytes > FIND_QUERY_BYTES {
        // The refusal is the readout: one report under the region's own id
        // and no second line for the same hit, and the empty list both arms
        // already answer for text past the service's bound.
        ferroan_diag::refuse(
            ferroan_diag::GROUPS_FIND_QUERY_BYTES,
            ferroan_diag::Kind::Hard,
            FIND_QUERY_BYTES as u64,
            bytes as u64,
            "groups",
        );
        return Ok(Vec::new());
    }
    match groups.find_groups(agent, query).await {
        Ok(hits) => Ok(hits),
        Err(error) => {
            tracing::error!("ferroan-region: groups search failed: {error}");
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const MEMBER: &str = include_str!("../../../fixtures/group-memberships/member.xml");
    const OWNER: &str = include_str!("../../../fixtures/group-memberships/owner.xml");
    const NONMEMBER: &str = include_str!("../../../fixtures/group-memberships/nonmember.xml");

    #[test]
    fn all_memberships_and_unsigned_powers_match_pin8() {
        let east = Uuid::from_u128(10);
        for (xml, expected) in [
            (
                MEMBER,
                BTreeMap::from([(east, 33554440), (Uuid::from_u128(11), 0)]),
            ),
            (NONMEMBER, BTreeMap::new()),
            (OWNER, BTreeMap::from([(east, u64::MAX)])),
        ] {
            assert_eq!(
                memberships(&ferroan_http::parse_xml_response(xml).unwrap()).unwrap(),
                expected
            );
        }
        for xml in [
            MEMBER.replace("33554440", "18446744073709551616"),
            MEMBER.replace(&east.to_string(), "broken"),
        ] {
            assert!(memberships(&ferroan_http::parse_xml_response(&xml).unwrap()).is_err());
        }
    }

    /// `UUID.Parse`'s acceptance case by case: space padding and both hex
    /// shapes pass, everything else is refused, and a refusal is `None`
    /// rather than nil so the remote read can reject the reply.
    #[test]
    fn parse_uuid_strict_accepts_what_uuid_parse_accepts() {
        let east = Uuid::from_u128(10);
        let dashed = east.to_string();
        let compact = dashed.replace('-', "");
        assert_eq!(parse_uuid_strict(&dashed), Some(east));
        assert_eq!(parse_uuid_strict(&compact), Some(east));
        assert_eq!(parse_uuid_strict(&format!(" {dashed} ")), Some(east));
        assert_eq!(parse_uuid_strict(&dashed.to_uppercase()), Some(east));
        assert_eq!(parse_uuid_strict("broken"), None);
        assert_eq!(parse_uuid_strict(""), None);
        // The trim is spaces only, as in the `TryParse` port: a tab does not
        // pad, and neither do braces.
        assert_eq!(parse_uuid_strict(&format!("\t{dashed}")), None);
        assert_eq!(parse_uuid_strict(&format!("{{{dashed}}}")), None);
        // The length gate is checked, then the shape: 36 plain hex digits are
        // not a dashed id, and 32 non-hex characters are not compact.
        assert_eq!(parse_uuid_strict(&"0".repeat(36)), None);
        assert_eq!(parse_uuid_strict(&"z".repeat(32)), None);
    }

    /// The remote read rejects what C#'s parse throws on, keeps the zero
    /// defaults for missing and null keys, and answers a NULL or absent
    /// result with no active group (`GroupsServiceRemoteConnector.cs`
    /// 224–244, `GroupsExtendedData.cs` 259, 270).
    #[test]
    fn active_membership_refuses_what_the_csharp_parse_throws_on() {
        let east = Uuid::from_u128(10);
        let row = |body: &str| {
            let xml = format!(
                "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">{body}</RESULT></ServerResponse>"
            );
            active_membership(&ferroan_http::parse_xml_response(&xml).unwrap())
        };
        let full = |group_id: &str, powers: &str| {
            format!(
                "<GroupID>{group_id}</GroupID><GroupName>East</GroupName><GroupTitle>Member</GroupTitle><GroupPowers>{powers}</GroupPowers>"
            )
        };
        let member = ActiveMembership {
            group_id: east,
            group_name: "East".to_owned(),
            group_title: "Member".to_owned(),
            group_powers: 33554440,
        };
        assert_eq!(
            row(&full(&east.to_string(), "33554440")).unwrap(),
            Some(member.clone())
        );
        // A garbage id or an overflowing mask is refused, never defaulted:
        // C#'s parse throws there and the throw skips the 387.
        assert!(matches!(
            row(&full("broken", "33554440")),
            Err(GridError::InvalidReply)
        ));
        assert!(matches!(
            row(&full(&east.to_string(), "18446744073709551616")),
            Err(GridError::InvalidReply)
        ));
        // `UInt64.Parse` reads `-0` as zero; the old inline parse refused it.
        assert_eq!(
            row(&full(&east.to_string(), "-0")).unwrap(),
            Some(ActiveMembership {
                group_powers: 0,
                ..member
            })
        );
        // A missing key reads as its zero default: no id, no name, no title.
        assert_eq!(
            row("<GroupName>East</GroupName>").unwrap(),
            Some(ActiveMembership {
                group_id: Uuid::nil(),
                group_name: "East".to_owned(),
                group_title: String::new(),
                group_powers: 0,
            })
        );
        // The absent result carries no membership at all.
        assert_eq!(active_membership(&FieldMap::new()).unwrap(), None);
        assert_eq!(
            active_membership(
                &ferroan_http::parse_xml_response(
                    "<?xml version=\"1.0\"?><ServerResponse><RESULT>NULL</RESULT></ServerResponse>"
                )
                .unwrap()
            )
            .unwrap(),
            None
        );
        // A null key is the missing key; a non-string id is refused.
        let nulls = FieldMap::from([(
            "RESULT".to_owned(),
            Field::Map(FieldMap::from([
                ("GroupID".to_owned(), Field::Null),
                ("GroupPowers".to_owned(), Field::Null),
            ])),
        )]);
        assert_eq!(
            active_membership(&nulls).unwrap(),
            Some(ActiveMembership {
                group_id: Uuid::nil(),
                group_name: String::new(),
                group_title: String::new(),
                group_powers: 0,
            })
        );
        let typed = FieldMap::from([(
            "RESULT".to_owned(),
            Field::Map(FieldMap::from([("GroupID".to_owned(), Field::Int(1))])),
        )]);
        assert!(matches!(
            active_membership(&typed),
            Err(GridError::InvalidReply)
        ));
    }

    fn groups() -> Config {
        Config::parse("[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Remote Service Connector\n").unwrap()
    }

    #[tokio::test]
    async fn disabled_groups_and_missing_connectors_supply_no_memberships() {
        assert!(matches!(
            GroupsClient::from_config(&groups()),
            Err(RegionConfigError::Value {
                key: "GroupsServerURI",
                ..
            })
        ));
        let without_connector =
            Config::parse("[Groups]\nEnabled=true\nModule=Groups Module V2").unwrap();
        assert!(
            GroupsClient::from_config(&without_connector)
                .unwrap()
                .memberships(Uuid::nil())
                .await
                .unwrap()
                .is_empty()
        );
        for (section, key, val) in [
            ("Groups", "Enabled", "false"),
            ("Groups", "Module", "Default"),
            ("Groups", "ServicesConnectorModule", "unknown"),
            ("Groups", "ServicesConnectorModule", ""),
            ("Modules", "Setup_GroupsModule", "disabled"),
            (
                "Modules",
                "Setup_GroupsServiceRemoteConnectorModule",
                "disabled",
            ),
        ] {
            let mut config = groups();
            config.set(section, key, val);
            let source = GroupsClient::from_config(&config).unwrap();
            assert!(source.memberships(Uuid::nil()).await.unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn enabled_unsupported_membership_sources_refuse_region_startup() {
        for (module, connector, setup) in [
            (
                "GroupsModule",
                Some("XmlRpcGroupsServicesConnector"),
                "Setup_XmlRpcGroupsServicesConnectorModule",
            ),
            (
                "GroupsModule",
                None,
                "Setup_XmlRpcGroupsServicesConnectorModule",
            ),
        ] {
            let mut config =
                Config::parse("[Groups]\nEnabled=true\nGroupsServerURI=http://groups.invalid")
                    .unwrap();
            config.set("Groups", "Module", module);
            if let Some(name) = connector {
                config.set("Groups", "ServicesConnectorModule", name);
            }
            // Disabling the Remote connector must not hide the selected XML-RPC service.
            config.set(
                "Modules",
                "Setup_GroupsServiceRemoteConnectorModule",
                "disabled",
            );
            assert!(
                matches!(
                    GroupsClient::from_config(&config),
                    Err(RegionConfigError::Value {
                        key: "ServicesConnectorModule",
                        ..
                    })
                ),
                "{module} {connector:?}"
            );
            config.set("Modules", setup, "disabled");
            let source = GroupsClient::from_config(&config).unwrap();
            assert!(source.memberships(Uuid::nil()).await.unwrap().is_empty());
        }
    }

    /// Q756's review-fix round: the Hypergrid pair no longer refuses startup,
    /// because the pin loads a region on it and the connector's arrival path
    /// is this row's close. The membership half is unported, so the region
    /// runs with no membership source; the arrival wiring gates separately
    /// (`hg_arrival.rs`).
    #[tokio::test]
    async fn the_hg_connector_pair_starts_without_a_membership_source() {
        let mut config =
            Config::parse("[Groups]\nEnabled=true\nGroupsServerURI=http://groups.invalid").unwrap();
        config.set("Groups", "Module", "Groups Module V2");
        config.set("Groups", "ServicesConnectorModule", crate::hg_groups::NAME);
        // Disabling the Remote connector must not hide the selected HG service.
        config.set(
            "Modules",
            "Setup_GroupsServiceRemoteConnectorModule",
            "disabled",
        );
        let source = GroupsClient::from_config(&config).unwrap();
        assert!(source.memberships(Uuid::nil()).await.unwrap().is_empty());
        // The loader's skip still lands on the same no-source default.
        config.set(
            "Modules",
            "Setup_GroupsServiceHGConnectorModule",
            "disabled",
        );
        let source = GroupsClient::from_config(&config).unwrap();
        assert!(source.memberships(Uuid::nil()).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn membership_redirect_reports_the_original_status() {
        use axum::{Router, response::Redirect, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = groups();
        config.set(
            "Groups",
            "GroupsServerURI",
            &format!("http://{}", socket.local_addr().unwrap()),
        );
        let app = Router::new().route(
            "/groups",
            post(|| async { Redirect::temporary("/elsewhere") }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let result = GroupsClient::from_config(&config)
            .unwrap()
            .memberships(Uuid::nil())
            .await;
        task.abort();
        assert!(matches!(
            result,
            Err(GridError::Http(ferroan_http::HttpError::Status {
                status: 307
            }))
        ));
    }

    #[tokio::test]
    async fn authenticated_request_uses_the_configured_path_and_both_credentials() {
        use axum::{Router, http::StatusCode, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = groups();
        config.set(
            "Groups",
            "GroupsServerURI",
            &format!("http://{}/private/", socket.local_addr().unwrap()),
        );
        let key = Uuid::new_v4().to_string();
        let user = Uuid::new_v4().to_string();
        let password = Uuid::new_v4().to_string();
        config.set("Network", "AuthType", "None");
        config.set("Groups", "AuthType", "BasicHttpAuthentication");
        config.set("Network", "HttpAuthUsername", &user);
        config.set("Groups", "HttpAuthPassword", &password);
        config.set("Groups", "SecretKey", &key);
        let auth = format!("Basic {}", STANDARD.encode(format!("{user}:{password}")));
        let agent = Uuid::new_v4();
        let app = Router::new().route(
            "/private/groups",
            post(move |headers: HeaderMap, body: String| async move {
                if headers
                    .get("x-opensim-groups-key")
                    .and_then(|v| v.to_str().ok())
                    == Some(&key)
                    && headers.get("authorization").and_then(|v| v.to_str().ok()) == Some(&auth)
                    && body
                        == format!(
                            "AgentID={agent}&ALL=true&RequestingAgentID={}&METHOD=GETMEMBERSHIP",
                            Uuid::nil()
                        )
                {
                    (StatusCode::OK, OWNER)
                } else {
                    (StatusCode::FORBIDDEN, "")
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GroupsClient::from_config(&config).unwrap();
        let result = client.memberships(agent).await;
        task.abort();
        assert_eq!(
            result.unwrap(),
            BTreeMap::from([(Uuid::from_u128(10), u64::MAX)])
        );
    }

    /// The rule the pin's `UInt64.Parse` answers, case by case. The last three
    /// blocks were measured rather than assumed (Q577): .NET 10.0.15 on this
    /// host, `ulong.TryParse` under `NumberStyles.Integer`, invariant culture
    /// and under en-US, ar-SA, hi-IN, th-TH, fa-IR and de-DE, which refused the
    /// same shapes in every one of them.
    #[test]
    fn power_text_follows_uint64_try_parse() {
        assert_eq!(parse_powers(" 8 "), Some(8));
        assert_eq!(parse_powers("8\t"), Some(8));
        assert_eq!(parse_powers("+8"), Some(8));
        assert_eq!(parse_powers(" +8"), Some(8));
        assert_eq!(parse_powers("-0"), Some(0));
        assert_eq!(parse_powers("-00"), Some(0));
        assert_eq!(parse_powers("-1"), None);
        assert_eq!(parse_powers("+ 8"), None);
        assert_eq!(parse_powers("nope"), None);
        assert_eq!(parse_powers(""), None);
        // The digits are ASCII only: no culture's Unicode digit shapes parse.
        assert_eq!(parse_powers("\u{661}\u{662}\u{663}"), None);
        assert_eq!(parse_powers("\u{6f5}"), None);
        assert_eq!(parse_powers("\u{967}\u{968}\u{969}"), None);
        assert_eq!(parse_powers("\u{ff11}\u{ff12}\u{ff13}"), None);
        // The trim is ASCII whitespace and nothing else, so a digit behind
        // NBSP or FIGURE SPACE is not read.
        assert_eq!(parse_powers("\u{b}8"), Some(8));
        assert_eq!(parse_powers("8\u{c}"), Some(8));
        assert_eq!(parse_powers("\u{a0}8"), None);
        assert_eq!(parse_powers("\u{2007}8"), None);
        // A run past `u64::MAX` refuses; the parse does not saturate.
        assert_eq!(parse_powers("18446744073709551615"), Some(u64::MAX));
        assert_eq!(parse_powers("18446744073709551616"), None);
        assert_eq!(parse_powers("99999999999999999999"), None);
        // Leading zeros are no shape of their own; an inner space is not read.
        assert_eq!(parse_powers("000000000000000000008"), Some(8));
        assert_eq!(parse_powers("8 8"), None);
    }

    struct Scratch {
        dir: ferroan_testkit::TempDir,
    }

    impl Scratch {
        fn new() -> Self {
            Self {
                dir: ferroan_testkit::TempDir::new("ferroan-q86"),
            }
        }

        fn groups(&self, name: &str) -> std::path::PathBuf {
            let dest = self.dir.path().join(name);
            std::fs::copy(fixture("db/sqlite/os_groups_Store.db"), &dest).unwrap();
            dest
        }

        /// A copy of the grid user fixture, as the shipped
        /// `SQLiteStandalone.ini` names its own `griduser.db`: the local
        /// service opens the grid user pool beside the groups one.
        fn griduser(&self) -> std::path::PathBuf {
            let dest = self.dir.path().join("griduser.db");
            std::fs::copy(fixture("db/sqlite/GridUserStore.db"), &dest).unwrap();
            dest
        }

        fn land(&self) -> std::path::PathBuf {
            let dest = self.dir.path().join("OpenSim.db");
            std::fs::copy(fixture("regionstore/objects.db"), &dest).unwrap();
            dest
        }
    }

    fn fixture(path: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(path)
    }

    fn connection(path: &std::path::Path) -> String {
        format!("Data Source={};Version=3", path.display())
    }

    /// Provider from DatabaseService, connection and realm from Groups, and
    /// the grid user pool from `[GridUserService]`, as SQLiteStandalone.ini
    /// names them: the shipped ini gives the groups store `groups.db` and the
    /// grid user store `griduser.db`, and the local service opens both pools.
    fn local_ini(connection: &str, user_connection: &str) -> Config {
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Local Service Connector\n",
        )
        .unwrap();
        config.set(
            "DatabaseService",
            "StorageProvider",
            "OpenSim.Data.SQLite.dll",
        );
        config.set("Groups", "ConnectionString", connection);
        config.set("Groups", "Realm", "os_groups");
        config.set("GridUserService", "ConnectionString", user_connection);
        config
    }

    async fn apply_sql(path: &std::path::Path, sql: &str) {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(path)
                    .create_if_missing(false),
            )
            .await
            .unwrap();
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();
        ferroan_db::close_sqlx_pool(&pool).await;
    }

    /// A call that reached a pending local source answers the one refusal: a
    /// store error naming the service that has not opened. It never answers an
    /// empty shape, which would read as an answer from a service that was
    /// never asked. The label names the call, so a failure says which one
    /// answered instead of refusing.
    fn assert_unopened<T: std::fmt::Debug>(label: &str, result: Result<T, GridError>) {
        match result {
            Ok(answer) => panic!(
                "{label} answered a pending local service instead of refusing it: {answer:?}"
            ),
            Err(error) => {
                assert!(
                    matches!(error, GridError::Store(_)),
                    "{label} refused with something other than a store error: {error}"
                );
                assert!(
                    error
                        .to_string()
                        .contains("the groups service has not opened"),
                    "{label} refused without naming the unopened service: {error}"
                );
            }
        }
    }

    fn captured_map(xml: &str) -> BTreeMap<Uuid, u64> {
        memberships(&ferroan_http::parse_xml_response(xml).unwrap()).unwrap()
    }

    /// One recorded agent of the Pin10 membership recording: what the pinned
    /// C# answers locally for the seeded store, and what the pinned remote
    /// connector posts and reads back over the wire — the single membership
    /// Q745 records, and the row list Q758 adds beside it, each of the two arms
    /// with its own request, reply and parsed answer.
    struct RecordedAgent {
        agent: Uuid,
        label: String,
        local: Option<ActiveMembership>,
        local_rows: Vec<MembershipRecord>,
        request: String,
        response: String,
        parsed: Option<ActiveMembership>,
        rows_request: String,
        rows_response: String,
        rows: Vec<MembershipRecord>,
    }

    impl RecordedAgent {
        fn from_value(value: &serde_json::Value) -> Self {
            let membership = |row: &serde_json::Value| {
                if row.is_null() {
                    None
                } else {
                    Some(ActiveMembership {
                        group_id: row["group_id"].as_str().unwrap().parse().unwrap(),
                        group_name: row["group_name"].as_str().unwrap().to_owned(),
                        group_title: row["group_title"].as_str().unwrap().to_owned(),
                        group_powers: row["group_powers"].as_str().unwrap().parse().unwrap(),
                    })
                }
            };
            let rows = |list: &serde_json::Value| {
                list.as_array()
                    .unwrap()
                    .iter()
                    .map(recorded_row)
                    .collect::<Vec<_>>()
            };
            Self {
                agent: value["agent"].as_str().unwrap().parse().unwrap(),
                label: value["label"].as_str().unwrap().to_owned(),
                local: membership(&value["local"]),
                local_rows: rows(&value["local_rows"]),
                request: value["remote"]["request"].as_str().unwrap().to_owned(),
                response: value["remote"]["response"].as_str().unwrap().to_owned(),
                parsed: membership(&value["remote"]["parsed"]),
                rows_request: value["remote_rows"]["request"].as_str().unwrap().to_owned(),
                rows_response: value["remote_rows"]["response"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                rows: rows(&value["remote_rows"]["rows"]),
            }
        }
    }

    /// One recorded row: all eighteen fields [`MembershipRecord`] carries in
    /// `crates/ferroan-services/src/groups/service.rs`, the census
    /// `GroupMembershipKey` states in `xtask/src/owner_lookups.rs`. The
    /// three numbers are read from the decimal text the pin's own writer puts on
    /// the wire (`GroupsDataUtils.GroupMembershipData` 207, 212, 216) and not
    /// from JSON numbers, because `group_powers` reaches `u64::MAX` in the
    /// owner's row and a JSON number is not exact for it; the four texts are
    /// already through the pin's `Sanitize` (`GroupsExtendedData.cs` 103-106),
    /// so a null and an empty text are one recorded value; the seven flags are
    /// JSON booleans.
    fn recorded_row(value: &serde_json::Value) -> MembershipRecord {
        let text = |key: &str| value[key].as_str().unwrap().to_owned();
        MembershipRecord {
            accept_notices: value["accept_notices"].as_bool().unwrap(),
            access_token: text("access_token"),
            active: value["active"].as_bool().unwrap(),
            active_role: text("active_role").parse().unwrap(),
            allow_publish: value["allow_publish"].as_bool().unwrap(),
            charter: text("charter"),
            contribution: text("contribution").parse().unwrap(),
            founder_id: text("founder_id").parse().unwrap(),
            group_id: text("group_id").parse().unwrap(),
            group_name: text("group_name"),
            group_picture: text("group_picture").parse().unwrap(),
            group_powers: text("group_powers").parse().unwrap(),
            group_title: text("group_title"),
            list_in_profile: value["list_in_profile"].as_bool().unwrap(),
            mature_publish: value["mature_publish"].as_bool().unwrap(),
            membership_fee: text("membership_fee").parse().unwrap(),
            open_enrollment: value["open_enrollment"].as_bool().unwrap(),
            show_in_list: value["show_in_list"].as_bool().unwrap(),
        }
    }

    /// The canonical order the oracle sorts the recorded rows into (`Canonical`
    /// and `CompareRows` in `tools/groups-oracle/MembershipCases.cs`): the
    /// eighteen fields in `GroupMembershipKey`'s order, each with its own
    /// type's natural order. That key derives `Ord` over a struct, and Rust
    /// implements `Ord` for tuples only to twelve fields, so this module states
    /// the same order as a comparator; the two agree because a lowercase
    /// hyphenated id compares as text in the order it compares by bytes, and a
    /// `str` compares by UTF-8 bytes, which is code point order.
    fn compare_rows(left: &MembershipRecord, right: &MembershipRecord) -> std::cmp::Ordering {
        left.group_id
            .cmp(&right.group_id)
            .then_with(|| left.group_name.cmp(&right.group_name))
            .then_with(|| left.group_powers.cmp(&right.group_powers))
            .then_with(|| left.group_title.cmp(&right.group_title))
            .then_with(|| left.accept_notices.cmp(&right.accept_notices))
            .then_with(|| left.access_token.cmp(&right.access_token))
            .then_with(|| left.active.cmp(&right.active))
            .then_with(|| left.active_role.cmp(&right.active_role))
            .then_with(|| left.allow_publish.cmp(&right.allow_publish))
            .then_with(|| left.charter.cmp(&right.charter))
            .then_with(|| left.contribution.cmp(&right.contribution))
            .then_with(|| left.founder_id.cmp(&right.founder_id))
            .then_with(|| left.group_picture.cmp(&right.group_picture))
            .then_with(|| left.list_in_profile.cmp(&right.list_in_profile))
            .then_with(|| left.mature_publish.cmp(&right.mature_publish))
            .then_with(|| left.membership_fee.cmp(&right.membership_fee))
            .then_with(|| left.open_enrollment.cmp(&right.open_enrollment))
            .then_with(|| left.show_in_list.cmp(&right.show_in_list))
    }

    /// A copy of `rows` in the canonical order, which is what a comparison
    /// against the recording reads. Neither arm promises an order — the pin's
    /// four statements carry no `ORDER BY` (`GroupsService.cs` 824-834), and
    /// `fixtures/groups/README.md` records the same of `RetrieveRoles`, whose
    /// order "flipped in about one run in ten", the `alike_lists` doc in
    /// `xtask/src/owner_lookups.rs` comparing the two role lists after a sort
    /// for that reason — so both sides are sorted before they are compared list
    /// for list. `the_recorded_rows_are_already_in_the_canonical_order`
    /// witnesses the recorded side.
    fn canonical_rows(mut rows: Vec<MembershipRecord>) -> Vec<MembershipRecord> {
        rows.sort_by(compare_rows);
        rows
    }

    /// The recorded row lists are already in the canonical order the oracle
    /// sorts them into, under the comparator this module sorts its own side
    /// with. That is what lets the two arms compare list for list rather than as
    /// a set: the oracle writes the rows in this order, so a Ferroan answer
    /// sorted the same way reads the committed file exactly.
    #[test]
    fn the_recorded_rows_are_already_in_the_canonical_order() {
        for recorded in membership_recording() {
            assert_eq!(
                canonical_rows(recorded.local_rows.clone()),
                recorded.local_rows,
                "agent {} ({}) local_rows",
                recorded.agent,
                recorded.label
            );
            assert_eq!(
                canonical_rows(recorded.rows.clone()),
                recorded.rows,
                "agent {} ({}) remote_rows",
                recorded.agent,
                recorded.label
            );
        }
    }

    /// The recording `cargo xtask groups membership-generate` takes at the
    /// pin: the three seed agents' active-membership answers, Local and
    /// Remote, with the request and reply bytes of the wire read, and beside
    /// each the row list one `ActivateGroup` (368) sends the viewer as 389 —
    /// Q758's `GetAgentGroupMemberships` locally and `GetMemberships` over the
    /// `ALL=true` wire — every one of the eighteen fields, in the canonical
    /// order [`compare_rows`] states.
    fn membership_recording() -> Vec<RecordedAgent> {
        let recording: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/group-memberships/active-membership.json"
        ))
        .unwrap();
        assert!(recording["pin"].as_str().unwrap().starts_with("7dbaf74dd6"));
        recording["agents"]
            .as_array()
            .unwrap()
            .iter()
            .map(RecordedAgent::from_value)
            .collect()
    }

    #[tokio::test]
    async fn local_group_record_follows_the_seeded_row() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        let east = Uuid::from_u128(10);
        let west = Uuid::from_u128(11);
        assert!(client.group_exists(east).await);
        assert!(client.group_exists(west).await);
        assert!(!client.group_exists(Uuid::from_u128(99)).await);
        assert!(!client.group_exists(Uuid::nil()).await);
        assert!(!GroupsClient::default().group_exists(east).await);
        client.close().await;
        scratch.dir.assert_removed();
    }

    #[tokio::test]
    async fn the_active_membership_reads_the_seeded_store() {
        let recording = membership_recording();
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        let east = Uuid::from_u128(10);
        assert!(client.registered());
        assert!(client.notices_enabled());
        // Every recorded agent reads what the pinned C# answered for this
        // seed: the member gets East as Member with 33,554,440, and the
        // owner and the non-member hold no principal row, so both answer no
        // active group.
        for recorded in &recording {
            assert_eq!(
                client.active_membership(recorded.agent).await.unwrap(),
                recorded.local,
                "agent {} ({})",
                recorded.agent,
                recorded.label
            );
        }
        // Q758: the row list beside it. The local arm is the local connector's
        // pass-through (`GroupsServiceLocalConnectorModule.cs` 298-301) to
        // `GroupsService.GetAgentGroupMemberships` (817-843), which reads this
        // same seeded store, so every recorded agent answers the rows the pin
        // answered for it — the owner's included, whose single membership above
        // is a null because no principal row names East as its active group
        // while its membership row still grants the owners role's powers.
        for recorded in &recording {
            assert_eq!(
                canonical_rows(
                    client
                        .agent_group_memberships(recorded.agent, recorded.agent)
                        .await
                        .unwrap()
                ),
                recorded.local_rows,
                "agent {} ({})",
                recorded.agent,
                recorded.label
            );
        }
        // With a principal row agent two reads East as an owner. The owners
        // role's stored mask is zero and its holders get every bit, the
        // `owner.xml` capture's 18,446,744,073,709,551,615. This state is
        // past the recorded seed, so it stays a Ferroan-side check.
        apply_sql(
            &db,
            "INSERT INTO os_groups_principals(PrincipalID,ActiveGroupID)
             VALUES ('00000000-0000-0000-0000-000000000002','00000000-0000-0000-0000-00000000000a')",
        )
        .await;
        assert_eq!(
            client.active_membership(Uuid::from_u128(2)).await.unwrap(),
            Some(ActiveMembership {
                group_id: east,
                group_name: "East".to_owned(),
                group_title: "Owner".to_owned(),
                group_powers: u64::MAX,
            })
        );
        // The shipped default registers nothing and answers no membership.
        let shipped = GroupsClient::default();
        assert!(!shipped.registered());
        assert!(shipped.notices_enabled());
        assert_eq!(
            shipped.active_membership(Uuid::from_u128(1)).await.unwrap(),
            None
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    #[tokio::test]
    async fn notices_enabled_follows_the_config() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        let mut config = local_ini(&connection(&db), &connection(&user));
        config.set("Groups", "NoticesEnabled", "false");
        let client = GroupsClient::open(&config).await.unwrap();
        assert!(client.registered());
        assert!(!client.notices_enabled());
        client.close().await;
        config.set("Groups", "NoticesEnabled", "true");
        let client = GroupsClient::open(&config).await.unwrap();
        assert!(client.notices_enabled());
        client.close().await;
        // The gates short-circuit before the key is read: a disabled module
        // with junk notices text neither registers nor errors.
        config.set("Groups", "Enabled", "false");
        config.set("Groups", "NoticesEnabled", "not-a-bool");
        let client = GroupsClient::from_config(&config).unwrap();
        assert!(!client.registered());
        assert!(client.notices_enabled());
        // Past the gates, junk notices text refuses the region's startup.
        let mut config = local_ini(&connection(&db), &connection(&user));
        config.set("Groups", "NoticesEnabled", "not-a-bool");
        assert!(GroupsClient::from_config(&config).is_err());
    }

    #[tokio::test]
    async fn level_group_create_follows_the_config() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        // Absent: `RegionServerDefaults.ini` 2756 carries the key commented
        // out, so the shipped configuration reads the default.
        let mut config = local_ini(&connection(&db), &connection(&user));
        let client = GroupsClient::open(&config).await.unwrap();
        assert!(client.registered());
        assert_eq!(client.level_group_create(), 0);
        client.close().await;
        config.set("Groups", "LevelGroupCreate", "5");
        let client = GroupsClient::open(&config).await.unwrap();
        assert_eq!(client.level_group_create(), 5);
        client.close().await;
        // The remote connector reads the same key through the same read.
        let mut config = groups();
        config.set("Groups", "GroupsServerURI", "http://groups.invalid");
        config.set("Groups", "LevelGroupCreate", "7");
        assert_eq!(
            GroupsClient::from_config(&config)
                .unwrap()
                .level_group_create(),
            7
        );
        // The gates short-circuit before the key is read, as they do for
        // notices: a disabled module with junk text neither registers nor
        // errors, and keeps the field initialiser's zero.
        config.set("Groups", "Enabled", "false");
        config.set("Groups", "LevelGroupCreate", "not-a-number");
        let client = GroupsClient::from_config(&config).unwrap();
        assert!(!client.registered());
        assert_eq!(client.level_group_create(), 0);
        // Past the gates, junk text refuses the region's startup.
        let mut config = local_ini(&connection(&db), &connection(&user));
        config.set("Groups", "LevelGroupCreate", "not-a-number");
        assert!(GroupsClient::from_config(&config).is_err());
    }

    #[tokio::test]
    async fn remote_active_membership_posts_the_same_agent_twice() {
        use axum::{Router, http::StatusCode, routing::post};
        let recording = membership_recording();
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Remote Service Connector\n",
        )
        .unwrap();
        config.set(
            "Groups",
            "GroupsServerURI",
            &format!("http://{}/", socket.local_addr().unwrap()),
        );
        // The server answers each recorded request with its recorded reply,
        // and captures what the reader actually posted. Q758's row list posts a
        // form of its own — `AgentID`, `ALL=true`, `RequestingAgentID` and
        // `METHOD` last (`GroupsServiceRemoteConnector.cs` 250-253) — and reads
        // its own reply back, so the stub answers that pair beside the single
        // membership's.
        let posts: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let posts_to_handler = std::sync::Arc::clone(&posts);
        let mut replies: Vec<(String, String)> = recording
            .iter()
            .map(|recorded| (recorded.request.clone(), recorded.response.clone()))
            .collect();
        replies.extend(recording.iter().map(|recorded| {
            (
                recorded.rows_request.clone(),
                recorded.rows_response.clone(),
            )
        }));
        let app = Router::new().route(
            "/groups",
            post(move |body: String| {
                let posts = std::sync::Arc::clone(&posts_to_handler);
                let replies = replies.clone();
                async move {
                    posts.lock().unwrap().push(body.clone());
                    match replies.iter().find(|(request, _)| *request == body) {
                        Some((_, response)) => (StatusCode::OK, response.clone()),
                        None => (
                            StatusCode::OK,
                            "<?xml version=\"1.0\"?><ServerResponse><RESULT>NULL</RESULT></ServerResponse>"
                                .to_owned(),
                        ),
                    }
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GroupsClient::from_config(&config).unwrap();
        // Every recorded agent reads back what the pinned C# connector read,
        // the member's East membership and the two NULL answers alike.
        for recorded in &recording {
            assert_eq!(
                client.active_membership(recorded.agent).await.unwrap(),
                recorded.parsed,
                "agent {} ({})",
                recorded.agent,
                recorded.label
            );
        }
        // Q758: the row list the remote module reaches through
        // `GroupsServiceRemoteConnectorModule.cs` 247-253, every one of the
        // eighteen fields, canonicalised the way the oracle sorts what it
        // records. The owner's rows are the point: its single membership above
        // is a null, and the list still carries East's owners row.
        for recorded in &recording {
            assert_eq!(
                canonical_rows(
                    client
                        .agent_group_memberships(recorded.agent, recorded.agent)
                        .await
                        .unwrap()
                ),
                recorded.rows,
                "agent {} ({})",
                recorded.agent,
                recorded.label
            );
        }
        // The bytes the reader posted are the bytes the pinned connector
        // posted: the same agent as both AgentID and RequestingAgentID,
        // METHOD last, one request per agent in the recording's order — and
        // then, for the row list, the same three agents' `ALL=true` form in the
        // same order.
        let mut posted: Vec<String> = recording
            .iter()
            .map(|recorded| recorded.request.clone())
            .collect();
        posted.extend(
            recording
                .iter()
                .map(|recorded| recorded.rows_request.clone()),
        );
        assert_eq!(*posts.lock().unwrap(), posted);
        task.abort();
    }

    #[tokio::test]
    async fn remote_getgroup_posts_the_zero_requesting_agent() {
        use axum::{Router, http::StatusCode, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Remote Service Connector\n",
        )
        .unwrap();
        config.set(
            "Groups",
            "GroupsServerURI",
            &format!("http://{}/", socket.local_addr().unwrap()),
        );
        let east = Uuid::from_u128(10);
        let app = Router::new().route(
            "/groups",
            post(move |body: String| async move {
                let expected = format!(
                    "GroupID={east}&RequestingAgentID={}&METHOD=GETGROUP",
                    Uuid::nil()
                );
                if body == expected {
                    (
                        StatusCode::OK,
                        format!(
                            "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"><GroupID>{east}</GroupID><Name>East</Name></RESULT></ServerResponse>"
                        ),
                    )
                } else {
                    (
                        StatusCode::OK,
                        "<?xml version=\"1.0\"?><ServerResponse><RESULT>NULL</RESULT></ServerResponse>"
                            .to_owned(),
                    )
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let client = GroupsClient::from_config(&config).unwrap();
        assert!(client.group_exists(east).await);
        assert!(!client.group_exists(Uuid::from_u128(99)).await);
        assert!(!client.group_exists(Uuid::nil()).await);
        task.abort();
    }

    #[tokio::test]
    async fn local_memberships_match_the_pin8_store() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        assert_eq!(
            client.memberships(Uuid::from_u128(1)).await.unwrap(),
            captured_map(MEMBER)
        );
        assert_eq!(
            client.memberships(Uuid::from_u128(2)).await.unwrap(),
            captured_map(OWNER)
        );
        assert_eq!(
            client.memberships(Uuid::from_u128(3)).await.unwrap(),
            captured_map(NONMEMBER)
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    #[tokio::test]
    async fn local_memberships_paint_the_captured_overlay() {
        let scratch = Scratch::new();
        let groups = scratch.groups("groups.db");
        let user = scratch.griduser();
        apply_sql(
            &groups,
            include_str!("../../../fixtures/parcel-overlay/membership.sql"),
        )
        .await;
        let land = scratch.land();
        apply_sql(
            &land,
            include_str!("../../../fixtures/regionstore/parcels.sql"),
        )
        .await;
        apply_sql(
            &land,
            include_str!("../../../fixtures/parcel-overlay/home-region.sql"),
        )
        .await;
        let owner = uuid::uuid!("4f0c8d2e-7a51-4b8e-9c3d-2e6f1a0b7c55");
        let member = uuid::uuid!("8c4e1a70-2b59-4d6f-9e13-5a7c0d8b2f44");
        let home = uuid::uuid!("6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01");
        let map =
            ferroan_scene::parcels::open_parcels(Some(&connection(&land)), home, [256, 256], owner)
                .await
                .unwrap();
        let client = GroupsClient::open(&local_ini(&connection(&groups), &connection(&user)))
            .await
            .unwrap();
        let member_groups = client.memberships(member).await.unwrap();
        let owner_groups = client.memberships(owner).await.unwrap();
        let other = client.memberships(Uuid::from_u128(99)).await.unwrap();
        assert!(member_groups.contains_key(&Uuid::from_u128(3)));
        assert!(owner_groups.is_empty());
        assert!(other.is_empty());
        assert_overlay(
            &map,
            member,
            |group| member_groups.contains_key(&group),
            &std::fs::read(fixture("parcel-overlay/parcel-multi-member.bin")).unwrap(),
        );
        assert_overlay(
            &map,
            owner,
            |group| owner_groups.contains_key(&group),
            &std::fs::read(fixture("parcel-overlay/parcel-multi-owner.bin")).unwrap(),
        );
        // No `assert_removed` here: the parcel map holds the land store's pool
        // open until this test ends, and the scratch directory outlives it.
        client.close().await;
    }

    fn assert_overlay(
        map: &ferroan_scene::parcels::ParcelMap,
        agent: Uuid,
        is_member: impl Fn(Uuid) -> bool,
        raw: &[u8],
    ) {
        assert_eq!(raw.len(), 4 * 1030);
        let mut packets = map.overlay(agent, is_member);
        for (index, body) in raw.as_chunks::<1030>().0.iter().enumerate() {
            let packet = packets.next().unwrap();
            assert_eq!(packet.sequence_id as usize, index);
            assert_eq!(&body[..4], &packet.sequence_id.to_le_bytes());
            assert_eq!(&body[4..6], &1024u16.to_le_bytes());
            assert_eq!(&body[6..], &packet.data);
        }
        assert!(packets.next().is_none());
    }

    #[tokio::test]
    async fn groups_connection_overrides_the_database_service() {
        let scratch = Scratch::new();
        let seeded = scratch.groups("seeded.db");
        let empty = scratch.groups("empty.db");
        let user = scratch.griduser();
        apply_sql(
            &seeded,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Local Service Connector\n",
        )
        .unwrap();
        config.set(
            "DatabaseService",
            "StorageProvider",
            "OpenSim.Data.MySQL.dll",
        );
        config.set("DatabaseService", "ConnectionString", &connection(&empty));
        config.set("Groups", "StorageProvider", "OpenSim.Data.SQLite.dll");
        config.set("Groups", "ConnectionString", &connection(&seeded));
        config.set("GridUserService", "ConnectionString", &connection(&user));
        let client = GroupsClient::open(&config).await.unwrap();
        assert_eq!(
            client.memberships(Uuid::from_u128(1)).await.unwrap(),
            captured_map(MEMBER)
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// The gates run at `from_config`, before the service opens, and each
    /// carries its own reason: a missing provider is the pin constructor's
    /// first throw (`GroupsServiceBase.cs` 74-75), and the region's own
    /// narrowings name what the local read answers.
    #[tokio::test]
    async fn local_connector_refuses_a_missing_or_non_sqlite_store() {
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Local Service Connector\n",
        )
        .unwrap();
        assert!(matches!(
            GroupsClient::from_config(&config),
            Err(RegionConfigError::Value {
                key: "StorageProvider",
                reason: "No StorageProvider configured",
                ..
            })
        ));
        config.set("Groups", "StorageProvider", "OpenSim.Data.MySQL.dll");
        config.set(
            "Groups",
            "ConnectionString",
            "Server=db.invalid;Database=opensim;",
        );
        assert!(matches!(
            GroupsClient::from_config(&config),
            Err(RegionConfigError::Value {
                key: "StorageProvider",
                reason: "local memberships read a SQLite os_groups store",
                ..
            })
        ));
        config.set("Groups", "StorageProvider", "OpenSim.Data.SQLite.dll");
        config.set("Groups", "ConnectionString", "");
        assert!(matches!(
            GroupsClient::from_config(&config),
            Err(RegionConfigError::Value {
                key: "ConnectionString",
                reason: "no connection string configured",
                ..
            })
        ));
        config.set(
            "Groups",
            "ConnectionString",
            "Server=db.invalid;Database=opensim;",
        );
        assert!(matches!(
            GroupsClient::from_config(&config),
            Err(RegionConfigError::Value {
                key: "ConnectionString",
                reason: "not a SQLite connection string",
                ..
            })
        ));
        config.set(
            "Groups",
            "ConnectionString",
            "Data Source=groups.db;Version=3",
        );
        config.set("Groups", "Realm", "custom");
        assert!(matches!(
            GroupsClient::from_config(&config),
            Err(RegionConfigError::Value {
                key: "Realm",
                reason: "local memberships read the os_groups tables",
                ..
            })
        ));
        config.set(
            "Modules",
            "Setup_GroupsServiceLocalConnectorModule",
            "disabled",
        );
        let source = GroupsClient::from_config(&config).unwrap();
        assert!(source.memberships(Uuid::nil()).await.unwrap().is_empty());
    }

    /// A store that cannot open stops the region's start, as the pin's
    /// constructor throwing inside `Initialise` stops it
    /// (`RegionModulesControllerPlugin.cs` 173-184). The gates pass — the
    /// connection string is a well-formed SQLite one — and the open fails on
    /// the missing file, which `resolve_groups` turns into a refused startup.
    #[tokio::test]
    async fn the_local_connector_stops_startup_when_the_service_cannot_open() {
        let scratch = ferroan_testkit::TempDir::new("ferroan-q86-missing");
        let missing = scratch.path().join("missing.db");
        let config = local_ini(&connection(&missing), &connection(&missing));
        let client = GroupsClient::from_config(&config).unwrap();
        assert!(!client.registered());
        assert!(matches!(
            GroupsClient::open(&config).await,
            Err(RegionConfigError::Groups(_))
        ));
        scratch.assert_removed();
    }

    /// Before the open the local source is pending, and a call that reaches it
    /// answers loudly: `registered()` false as the pin's `AddRegion` registers
    /// only an initialised connector (`GroupsServiceLocalConnectorModule.cs`
    /// 100-108, `m_Enabled` 84-85), the membership reads, the membership list,
    /// the notice and ban calls and Q751's thirteen refuse, and `group_exists`
    /// is false. A silent empty answer would paint every group cell as
    /// non-member and pass a ban, a notice, a membership or an invite off as
    /// stored.
    #[tokio::test]
    async fn a_read_before_the_open_answers_loudly() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        let client =
            GroupsClient::from_config(&local_ini(&connection(&db), &connection(&user))).unwrap();
        assert!(!client.registered());
        let error = client.memberships(Uuid::from_u128(1)).await.unwrap_err();
        assert!(matches!(error, GridError::Store(_)));
        assert!(
            error
                .to_string()
                .contains("the groups service has not opened"),
            "the refusal names the unopened service: {error}"
        );
        assert!(matches!(
            client.active_membership(Uuid::from_u128(1)).await,
            Err(GridError::Store(_))
        ));
        assert!(!client.group_exists(Uuid::from_u128(10)).await);
        // The notice and ban calls reach the same pending source, and each of
        // them refuses with the same one error rather than answering the empty
        // shape a call with no connector answers.
        let agent = Uuid::from_u128(1);
        let east = Uuid::from_u128(10);
        let notice = Uuid::from_u128(11);
        assert_unopened("group_bans", client.group_bans(agent, east).await);
        assert_unopened(
            "change_group_bans",
            client
                .change_group_bans(agent, east, true, &["banned".to_owned()])
                .await,
        );
        assert_unopened(
            "add_group_notice",
            client
                .add_group_notice(
                    agent,
                    east,
                    notice,
                    "From",
                    "subject",
                    "message",
                    true,
                    3,
                    "notes.txt",
                    Uuid::from_u128(12),
                    "owner",
                )
                .await,
        );
        assert_unopened("group_notice", client.group_notice(agent, notice).await);
        assert_unopened("group_notices", client.group_notices(agent, east).await);
        // Q751's thirteen reach the same pending source, and the five that
        // answer a value on success — the member list, the add, the invite
        // stored and read, the roles held and the one membership — refuse
        // rather than answering the empty shape each of them answers with no
        // connector at all.
        let role = Uuid::from_u128(14);
        let invite = Uuid::from_u128(13);
        let me = agent.to_string();
        let other = Uuid::from_u128(2).to_string();
        assert_unopened("group_members", client.group_members(agent, east).await);
        assert_unopened(
            "add_agent_to_group",
            client
                .add_agent_to_group(agent, &other, east, role, "token")
                .await,
        );
        assert_unopened(
            "remove_agent_from_group",
            client.remove_agent_from_group(agent, &other, east).await,
        );
        assert_unopened(
            "add_agent_to_group_invite",
            client
                .add_agent_to_group_invite(agent, invite, east, role, &other)
                .await,
        );
        assert_unopened(
            "agent_to_group_invite",
            client.agent_to_group_invite(agent, invite).await,
        );
        assert_unopened(
            "remove_agent_to_group_invite",
            client.remove_agent_to_group_invite(agent, invite).await,
        );
        assert_unopened(
            "add_agent_to_group_role",
            client
                .add_agent_to_group_role(agent, &other, east, role)
                .await,
        );
        assert_unopened(
            "remove_agent_from_group_role",
            client
                .remove_agent_from_group_role(agent, &other, east, role)
                .await,
        );
        assert_unopened(
            "agent_group_roles",
            client.agent_group_roles(agent, &other, east).await,
        );
        assert_unopened(
            "set_agent_active_group",
            client.set_agent_active_group(agent, &me, east).await,
        );
        assert_unopened(
            "set_agent_active_group_role",
            client
                .set_agent_active_group_role(agent, &me, east, role)
                .await,
        );
        assert_unopened(
            "update_membership",
            client
                .update_membership(agent, &me, east, true, false)
                .await,
        );
        assert_unopened(
            "group_membership",
            client.group_membership(agent, &other, east).await,
        );
        assert_unopened(
            "agent_group_memberships",
            client
                .agent_group_memberships(agent, Uuid::from_u128(2))
                .await,
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// The service skips a membership whose group row is gone and a role whose
    /// mask text it cannot parse, and the read still answers the known-good
    /// pairs. The synthetic groups carry explicit founder and insignia ids:
    /// what the schema's `''` default would leave is a text the pin's record
    /// read throws on, so a group row without parseable values refuses the
    /// whole read, as it does at the pin.
    #[tokio::test]
    async fn local_reads_skip_a_missing_group_and_an_unparsable_mask() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        let agent = Uuid::from_u128(0xbb);
        let masks = Uuid::from_u128(0x100);
        let gone = Uuid::from_u128(0x101);
        let titled = Uuid::from_u128(0x102);
        let negative = Uuid::from_u128(0x103);
        let eight = Uuid::from_u128(0x104);
        let junk = Uuid::from_u128(0x105);
        let four = Uuid::from_u128(0x106);
        let nil = Uuid::nil();
        let sql = format!(
            "INSERT INTO os_groups_groups(GroupID, Name, OwnerRoleID, FounderID, InsigniaID) VALUES
                ('{masks}', 'masks', '00000000-0000-0000-0000-000000000000', '{nil}', '{nil}'),
                ('{titled}', 'titled', 'not-a-uuid', '{nil}', '{nil}');
             INSERT INTO os_groups_roles(GroupID, RoleID, Name, Powers) VALUES
                ('{masks}', '{negative}', 'negative', -1),
                ('{masks}', '{eight}', 'eight', 8),
                ('{masks}', '{junk}', 'junk', 'nope'),
                ('{titled}', '{four}', 'four', 4);
             INSERT INTO os_groups_membership(GroupID, PrincipalID, SelectedRoleID) VALUES
                ('{masks}', '{agent}', '{eight}'),
                ('{gone}', '{agent}', '00000000-0000-0000-0000-000000000000'),
                ('{titled}', '{agent}', '{four}');
             INSERT INTO os_groups_rolemembership(GroupID, RoleID, PrincipalID) VALUES
                ('{masks}', '{negative}', '{agent}'),
                ('{masks}', '{eight}', '{agent}'),
                ('{masks}', '{junk}', '{agent}'),
                ('{titled}', '{four}', '{agent}');"
        );
        apply_sql(&db, &sql).await;
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        assert_eq!(
            client.memberships(agent).await.unwrap(),
            BTreeMap::from([(masks, 8), (titled, 4)])
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    #[tokio::test]
    async fn an_uppercase_principal_id_is_not_a_membership() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        let agent = Uuid::from_u128(0xcc);
        let stored = agent.to_string().to_ascii_uppercase();
        apply_sql(
            &db,
            &format!(
                "INSERT INTO os_groups_membership(GroupID, PrincipalID, SelectedRoleID)
                 VALUES ('00000000-0000-0000-0000-00000000000a', '{stored}', '00000000-0000-0000-0000-000000000000')"
            ),
        )
        .await;
        let user = scratch.griduser();
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        assert!(client.memberships(agent).await.unwrap().is_empty());
        client.close().await;
        scratch.dir.assert_removed();
    }

    async fn seeded_member(extra: &str) -> BTreeMap<Uuid, u64> {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        if !extra.is_empty() {
            apply_sql(&db, extra).await;
        }
        let user = scratch.griduser();
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        let map = client.memberships(Uuid::from_u128(1)).await.unwrap();
        client.close().await;
        scratch.dir.assert_removed();
        map
    }

    fn assert_pin8_member(map: &BTreeMap<Uuid, u64>) {
        assert_eq!(map, &captured_map(MEMBER));
        assert_eq!(map[&Uuid::from_u128(0xa)], 33_554_440);
        assert_eq!(map[&Uuid::from_u128(0xb)], 0);
    }

    #[tokio::test]
    async fn a_junk_group_id_row_is_skipped() {
        let member = "00000000-0000-0000-0000-000000000001";
        let junk_membership = format!(
            "INSERT INTO os_groups_membership(GroupID, PrincipalID, SelectedRoleID)
             VALUES ('junk', '{member}', '00000000-0000-0000-0000-000000000000')"
        );
        let junk_held = format!(
            "INSERT INTO os_groups_rolemembership(GroupID, RoleID, PrincipalID)
             VALUES ('junk', '00000000-0000-0000-0000-000000000000', '{member}')"
        );
        assert_pin8_member(&seeded_member(&junk_membership).await);
        assert_pin8_member(&seeded_member(&junk_held).await);
        assert_pin8_member(&seeded_member(&format!("{junk_membership}; {junk_held}")).await);

        let padded = format!(
            "UPDATE os_groups_membership SET GroupID = ' 00000000-0000-0000-0000-00000000000a'
             WHERE GroupID = '00000000-0000-0000-0000-00000000000a' AND PrincipalID = '{member}'"
        );
        assert_pin8_member(&seeded_member(&padded).await);

        let braced = format!(
            "UPDATE os_groups_membership SET GroupID = '{{00000000-0000-0000-0000-00000000000a}}'
             WHERE GroupID = '00000000-0000-0000-0000-00000000000a' AND PrincipalID = '{member}'"
        );
        let map = seeded_member(&braced).await;
        assert_eq!(map, BTreeMap::from([(Uuid::from_u128(0xb), 0)]));
    }

    #[tokio::test]
    async fn a_second_group_batch_is_read() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let agent = Uuid::from_u128(0xaa);
        let count = 501;
        let nil = Uuid::nil();
        let mut groups_sql = String::from(
            "INSERT INTO os_groups_groups(GroupID, Name, FounderID, InsigniaID) VALUES ",
        );
        let mut members_sql = String::from(
            "INSERT INTO os_groups_membership(GroupID, PrincipalID, SelectedRoleID) VALUES ",
        );
        for n in 1..=count {
            let id = format!("00000000-0000-4000-8000-{n:012x}");
            if n > 1 {
                groups_sql.push(',');
                members_sql.push(',');
            }
            groups_sql.push_str(&format!("('{id}','batch-{n}','{nil}','{nil}')"));
            members_sql.push_str(&format!(
                "('{id}','{agent}','00000000-0000-0000-0000-000000000000')"
            ));
        }
        let last = format!("00000000-0000-4000-8000-{count:012x}");
        let roles_sql = format!(
            "INSERT INTO os_groups_roles(GroupID, RoleID, Name, Powers) VALUES
                ('{last}', '00000000-0000-0000-0000-000000000001', 'Land', 8);
             INSERT INTO os_groups_rolemembership(GroupID, RoleID, PrincipalID) VALUES
                ('{last}', '00000000-0000-0000-0000-000000000001', '{agent}')"
        );
        apply_sql(&db, &groups_sql).await;
        apply_sql(&db, &members_sql).await;
        apply_sql(&db, &roles_sql).await;
        let user = scratch.griduser();
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        let map = client.memberships(agent).await.unwrap();
        let last_id = last.parse::<Uuid>().unwrap();
        assert_eq!(map.len(), count);
        assert_eq!(map[&last_id], 8);
        assert!(
            map.iter()
                .all(|(id, powers)| *id == last_id || *powers == 0)
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    #[tokio::test]
    async fn more_than_4096_membership_rows_are_refused() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let agent = Uuid::from_u128(0xdd);
        let mut sql = String::from(
            "INSERT INTO os_groups_membership(GroupID, PrincipalID, SelectedRoleID) VALUES ",
        );
        for n in 1..=4097 {
            if n > 1 {
                sql.push(',');
            }
            sql.push_str(&format!(
                "('00000000-0000-4000-8000-{n:012x}','{agent}','00000000-0000-0000-0000-000000000000')"
            ));
        }
        apply_sql(&db, &sql).await;
        let user = scratch.griduser();
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        // The bound reports through the counter, not the rendered line:
        // `ferroan_diag` logs at most one line per id per `RATE_INTERVAL`
        // (60 s, `crates/ferroan-diag/src/lib.rs` 27) and counts the rest as
        // suppressed, while `count_hit` runs before that check and always
        // increments. The counter is the monotone witness.
        let before = limit_hits(ferroan_diag::GROUPS_REPLY_ROWS);
        assert!(matches!(
            client.memberships(agent).await,
            Err(GridError::Store(_))
        ));
        assert!(
            limit_hits(ferroan_diag::GROUPS_REPLY_ROWS) > before,
            "the refusal reports through groups.reply-rows"
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// A group of 5,000 members, each holding two roles: the list the region
    /// reads for a group answers all 10,000 pairs (Q824).
    ///
    /// The pin's notice fan-out walks the member list of the whole group
    /// (`GroupsModule.cs` 516), and a groups limit reaches the region as a store
    /// failure that leaves the membership map empty, so a cap below the group's
    /// size stopped the notice at the cap and made every group cell of a larger
    /// group read as non-member.
    ///
    /// The readout is not asserted here, for the reason the service's acceptance
    /// tests give: `ferroan_diag`'s counters are process wide and these tests
    /// share a process, so an assertion that it stayed quiet would race a
    /// sibling. The length of the list is the evidence.
    #[tokio::test]
    async fn a_group_of_5000_members_in_two_roles_answers_every_role_member() {
        const MEMBERS: i64 = 5_000;
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let group = Uuid::from_u128(0xc84);
        let nil = Uuid::nil();
        let [role_a, role_b] = [Uuid::from_u128(0xc91), Uuid::from_u128(0xc92)];
        let roles = [role_a, role_b];
        let principals: Vec<Uuid> = (0..MEMBERS)
            .map(|n| {
                let index = u64::try_from(n).expect("the index counts up from zero");
                Uuid::from_u128(0xc800_0000_0000 + u128::from(index))
            })
            .collect();
        apply_sql(
            &db,
            &format!(
                "INSERT INTO os_groups_groups(GroupID, Name, OwnerRoleID, FounderID, InsigniaID)
                 VALUES ('{group}', 'q824-crowd', '{nil}', '{nil}', '{nil}');
                 INSERT INTO os_groups_roles(GroupID, RoleID, Name, Powers) VALUES
                 ('{group}', '{role_a}', 'q824-a', 0),
                 ('{group}', '{role_b}', 'q824-b', 0);"
            ),
        )
        .await;
        // The two lists are written in chunks: one statement carrying 15,000
        // rows is a megabyte of SQL, and the seed's own rows stay in the file
        // either way.
        for chunk in principals.chunks(2_000) {
            let rows: Vec<String> = chunk
                .iter()
                .map(|principal| format!("('{group}', '{principal}', '{nil}')"))
                .collect();
            apply_sql(
                &db,
                &format!(
                    "INSERT INTO os_groups_membership(GroupID, PrincipalID, SelectedRoleID) \
                     VALUES {};",
                    rows.join(", ")
                ),
            )
            .await;
        }
        for chunk in principals.chunks(1_000) {
            let rows: Vec<String> = chunk
                .iter()
                .flat_map(|principal| {
                    roles
                        .iter()
                        .map(move |role| format!("('{group}', '{role}', '{principal}')"))
                })
                .collect();
            apply_sql(
                &db,
                &format!(
                    "INSERT INTO os_groups_rolemembership(GroupID, RoleID, PrincipalID) \
                     VALUES {};",
                    rows.join(", ")
                ),
            )
            .await;
        }
        let user = scratch.griduser();
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        // The requester is one of the 5,000, so no role is filtered out: an
        // outsider reads only the members of a visible role, and these two carry
        // no powers at all.
        let rows = client
            .group_role_members(principals[0], group)
            .await
            .unwrap();
        assert_eq!(
            rows.len(),
            (MEMBERS * roles.len() as i64) as usize,
            "every role membership of a 5,000-member group is answered, not the \
             first 4,096 and not one short"
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// Duplicate group rows fold instead of refusing: the service's group
    /// read is unbounded and folds first-wins per group id, so the read
    /// answers the folded map. The duplicates carry the seed's own East
    /// values — owners role, founder and nil insignia — so the fold's winner
    /// does not move agent one's powers: the member holds East's Everyone and
    /// Land roles, not its owners role, and the powers are the seed's either
    /// way. The region-side row bound this test used to refuse at is gone with
    /// the hand-written read (Q747); `groups.store-rows` still bounds the
    /// store's own rows, far above this size.
    #[tokio::test]
    async fn duplicate_group_rows_fold_instead_of_refusing() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        apply_sql(
            &db,
            "CREATE TABLE os_groups_groups_open AS SELECT * FROM os_groups_groups;
             DROP TABLE os_groups_groups;
             ALTER TABLE os_groups_groups_open RENAME TO os_groups_groups;
             INSERT INTO os_groups_groups (GroupID, Name, OwnerRoleID, FounderID, InsigniaID)
             SELECT '00000000-0000-0000-0000-00000000000a', 'dup-' || n,
                    '00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000002',
                    '00000000-0000-0000-0000-000000000000'
             FROM (WITH RECURSIVE seq(n) AS (
                 SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 4096
             ) SELECT n FROM seq);",
        )
        .await;
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        assert_eq!(
            client.memberships(Uuid::from_u128(1)).await.unwrap(),
            captured_map(MEMBER)
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// How many times a limit id has refused in this process, read from
    /// `ferroan_diag::metrics()` — the same shape as the services groups tests'
    /// helper (`crates/ferroan-services/src/groups/tests.rs`).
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

    // ------------------------------------------------------------- Q577 fuzz

    /// splitmix64 — the deterministic generator the services groups fuzz
    /// (`crates/ferroan-services/tests/groups_fuzz.rs`) uses; a fixed seed
    /// makes every round reproducible, and the round counts below are fixed.
    struct FuzzRng(u64);

    impl FuzzRng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// The edge-case text corpus: the `UUID.TryParse` spellings the pin's
    /// probes pin, integer text the plugin's integer read answers, `LIKE`
    /// metacharacters and Unicode shapes. No raw control character XML 1.0
    /// forbids: `xml_text` drops them, and the pin's reader would never show
    /// one to the connector.
    fn fuzz_corpus() -> &'static [&'static str] {
        &[
            "",
            " ",
            "  padded  ",
            "00000000-0000-0000-0000-000000000000",
            "00000000-0000-0000-0000-00000000000a",
            "0000000000000000000000000000000a",
            "00000000-0000-0000-0000-00000000000A",
            "{00000000-0000-0000-0000-00000000000a}",
            "urn:uuid:00000000-0000-0000-0000-00000000000a",
            "\t00000000-0000-0000-0000-00000000000a",
            " 00000000-0000-0000-0000-00000000000a",
            "00000000-0000-000-0000-00000000000a",
            "zzzzzzzz-zzzz-zzzz-zzzz-zzzzzzzzzzzz",
            "not-a-uuid",
            "0",
            "-1",
            "+7",
            "18446744073709551615",
            "18446744073709551616",
            "-0",
            " 8 ",
            "8\t",
            "abc",
            "1.5",
            "12abc",
            "١٢٣",
            "%",
            "_",
            "\\",
            "a'b\"c&d<e>f",
            "café",
            "𝄞",
            "line\nbreak",
            "NULL",
        ]
    }

    /// Escape text for XML element content, dropping the control characters
    /// XML 1.0 forbids (other than tab, line feed and carriage return).
    fn xml_text(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for ch in text.chars() {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
                c => out.push(c),
            }
        }
        out
    }

    /// One junk id text: a spelling of a seeded `Uuid`, unique per round by
    /// the row counter, from the corpus or the seeded draw.
    fn junk_id(rng: &mut FuzzRng, id: Uuid, counter: usize) -> String {
        let dashed = id.to_string();
        match rng.below(9) {
            0 => dashed.to_ascii_uppercase(),
            1 => id.as_simple().to_string(),
            2 => format!(" {dashed}"),
            3 => format!("  {dashed}  "),
            4 => format!("{{{dashed}}}"),
            5 => format!("urn:uuid:{dashed}"),
            6 => format!("{}-{}-{}", &dashed[..9], &dashed[10..20], counter),
            7 => {
                let mut chars: Vec<char> = dashed.chars().collect();
                chars[30] = 'z';
                chars.into_iter().collect()
            }
            _ => format!("{}-q577-{counter:04}", rng.pick_corpus()),
        }
    }

    impl FuzzRng {
        fn pick_corpus(&mut self) -> &'static str {
            let corpus = fuzz_corpus();
            corpus[(self.next() as usize) % corpus.len()]
        }

        fn uuid(&mut self) -> Uuid {
            let hi = self.next();
            let lo = self.next();
            let mut bytes = [0u8; 16];
            bytes[0..8].copy_from_slice(&hi.to_be_bytes());
            bytes[8..16].copy_from_slice(&lo.to_be_bytes());
            bytes[6] = (bytes[6] & 0x0f) | 0x40;
            bytes[8] = (bytes[8] & 0x3f) | 0x80;
            Uuid::from_bytes(bytes)
        }
    }

    /// Escape text for a SQL literal: single quotes double, as every
    /// statement below builds its literals by hand.
    fn sql_text(text: &str) -> String {
        text.replace('\'', "''")
    }

    /// A generated `ServerResponse` document. `rows` non-empty shapes the
    /// document the way the pin's connector answers a membership read: a
    /// `RESULT` list of row maps, each with a lowercase dashed `GroupID` and
    /// decimal `GroupPowers`, plus the fixture's other fields. An empty
    /// `rows` draws one of the shapes the connector must refuse or skip: a
    /// missing, `NULL`, text or empty `RESULT`, a row that is not a map, a
    /// row with a missing, nested or junk `GroupID` or `GroupPowers`, or a
    /// document nested past the XML depth cap.
    fn fuzz_response(rng: &mut FuzzRng, rows: &[(Uuid, u64)]) -> String {
        if !rows.is_empty() {
            let mut out =
                String::from("<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">");
            for (index, (group, powers)) in rows.iter().enumerate() {
                out.push_str(&format!(
                    "<m-{index} type=\"List\"><Active>True</Active><GroupID>{group}</GroupID>\
                     <GroupName>q577</GroupName><GroupPowers>{powers}</GroupPowers>\
                     <GroupTitle>Member</GroupTitle></m-{index}>"
                ));
            }
            out.push_str("</RESULT></ServerResponse>");
            return out;
        }
        let mut out = String::from("<?xml version=\"1.0\"?><ServerResponse>");
        match rng.below(8) {
            0 => {}
            1 => out.push_str("<RESULT>NULL</RESULT>"),
            2 => out.push_str(&format!("<RESULT>{}</RESULT>", rng.pick_corpus())),
            3 => out.push_str("<RESULT type=\"List\"/>"),
            4 => {
                out.push_str("<RESULT type=\"List\"><m-0>");
                out.push_str(&xml_text(rng.pick_corpus()));
                out.push_str("</m-0></RESULT>");
            }
            5 => {
                out.push_str("<RESULT type=\"List\"><m-0 type=\"List\">");
                match rng.below(4) {
                    0 => {}
                    1 => out.push_str(&format!("<GroupID>{}</GroupID>", {
                        let id = rng.uuid();
                        xml_text(&junk_id(rng, id, 0))
                    })),
                    2 => out.push_str("<GroupID type=\"List\"><a>x</a></GroupID>"),
                    _ => out.push_str(&format!(
                        "<GroupPowers>{}</GroupPowers>",
                        xml_text(rng.pick_corpus())
                    )),
                }
                out.push_str("</m-0></RESULT>");
            }
            6 => {
                out.push_str("<RESULT type=\"List\">");
                let count = 1 + rng.below(3);
                for index in 0..count {
                    out.push_str(&format!("<m-{index} type=\"List\">"));
                    if rng.below(2) == 0 {
                        out.push_str(&format!("<GroupID>{}</GroupID>", {
                            let id = rng.uuid();
                            xml_text(&junk_id(rng, id, index as usize))
                        }));
                    }
                    if rng.below(2) == 0 {
                        out.push_str(&format!(
                            "<GroupPowers>{}</GroupPowers>",
                            xml_text(rng.pick_corpus())
                        ));
                    }
                    out.push_str(&format!(
                        "<GroupName>{}</GroupName>",
                        xml_text(rng.pick_corpus())
                    ));
                    out.push_str(&format!("</m-{index}>"));
                }
                out.push_str("</RESULT>");
            }
            _ => {
                // Past the 64-level depth cap: the parser refuses it, which
                // is the structured refusal the connector's caller sees.
                out.push_str("<RESULT type=\"List\">");
                for _ in 0..70 {
                    out.push_str("<a type=\"List\">");
                }
                out.push('x');
                for _ in 0..70 {
                    out.push_str("</a>");
                }
                out.push_str("</RESULT>");
            }
        }
        out.push_str("</ServerResponse>");
        out
    }

    /// The remote membership parse never panics: generated documents of every
    /// shape the corpus draws answer `Ok` or a structured `GridError`, and a
    /// generated valid document answers the map it seeded. No server and no
    /// network: the documents go through the same `parse_xml_response` the
    /// connector's caller uses.
    #[test]
    fn the_remote_membership_parses_never_panic() {
        let mut rng = FuzzRng(0x0577_5EED_C0DE_2026);
        // The valid documents: the seeded rows come back as the seeded map.
        for round in 0..64 {
            let count = 1 + rng.below(3);
            let rows: Vec<(Uuid, u64)> = (0..count)
                .map(|_| (rng.uuid(), rng.below(u64::MAX)))
                .collect();
            let xml = fuzz_response(&mut rng, &rows);
            let map = memberships(
                &ferroan_http::parse_xml_response(&xml).expect("the generated document parses"),
            )
            .expect("a valid response parses");
            let expected: BTreeMap<Uuid, u64> = rows.into_iter().collect();
            assert_eq!(map, expected, "the valid document of round {round}");
            // The record test `remote_group_exists` applies to the same
            // parse: a `RESULT` map is a record.
            let doc = fuzz_response(&mut rng, &[(Uuid::nil(), 0)]);
            let map = ferroan_http::parse_xml_response(&doc).expect("the record document parses");
            assert!(matches!(map.get("RESULT"), Some(Field::Map(_))));
        }
        // The junk documents: structured, never a panic.
        for _ in 0..512 {
            let xml = fuzz_response(&mut rng, &[]);
            if let Ok(map) = ferroan_http::parse_xml_response(&xml) {
                let _ = memberships(&map);
                let _ = matches!(map.get("RESULT"), Some(Field::Map(_)));
            }
        }
    }

    /// The local membership reads never panic on junk rows: seeded junk group
    /// ids, junk role ids and junk powers text are skipped or refused with a
    /// structured error, and the known-good membership still answers its map.
    #[tokio::test]
    async fn the_local_membership_reads_never_panic_on_junk_rows() {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let mut rng = FuzzRng(0x0577_0000_0000_0001);
        let agent = Uuid::from_u128(0x577_1000_0000_0000_0000_0000_0000_0000);
        let gid = Uuid::from_u128(0x577_2000_0000_0000_0000_0000_0000_0000);
        let rol = Uuid::from_u128(0x577_3000_0000_0000_0000_0000_0000_0000);
        let nil = Uuid::nil();
        // The known-good set: the agent holds `rol` in `gid`, whose powers
        // are 8, and the owner role is the nil id, so no owners shortcut. The
        // group carries explicit founder and insignia ids: the schema's `''`
        // default is a text the pin's record read throws on.
        let mut sql = format!(
            "INSERT INTO os_groups_groups(GroupID,Name,OwnerRoleID,FounderID,InsigniaID) \
             VALUES ('{gid}','q577-good','{nil}','{nil}','{nil}');
             INSERT INTO os_groups_roles(GroupID,RoleID,Name,Powers) \
             VALUES ('{gid}','{rol}','Land','8');
             INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID) \
             VALUES ('{gid}','{agent}','{rol}');
             INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) \
             VALUES ('{gid}','{rol}','{agent}');"
        );
        // Thirty-two junk rows: memberships under junk group spellings for
        // this agent, roles and held roles under junk role ids with junk
        // powers text, and principals of their own.
        for counter in 0..32 {
            let group_id = rng.uuid();
            let junk_group = junk_id(&mut rng, group_id, counter);
            let role_id = rng.uuid();
            let junk_role = junk_id(&mut rng, role_id, counter + 64);
            let junk_powers = rng.pick_corpus();
            let junk_name = rng.pick_corpus();
            sql.push_str(&format!(
                "INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID) \
                 VALUES ('{}','{agent}','{nil}');
                 INSERT INTO os_groups_roles(GroupID,RoleID,Name,Powers) \
                 VALUES ('{gid}','{}','{}','{}');
                 INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) \
                 VALUES ('{gid}','{}','q577-other-{counter:04}');",
                sql_text(&junk_group),
                sql_text(&junk_role),
                sql_text(junk_name),
                sql_text(junk_powers),
                sql_text(&junk_role),
            ));
        }
        // The seeding pool's hundred commits need not put the journal on
        // disk: this host's fsync is ~300 ms, and at the default setting the
        // seeding alone spends the whole test waiting on it (the services
        // fuzz seeding pool sets the same two pragmas for the same reason).
        // The rows the test reads are the ones committed before the reader
        // pool opens, so the pragmas change no answer.
        let sql = format!("PRAGMA synchronous = OFF;\nPRAGMA journal_mode = MEMORY;\n{sql}");
        apply_sql(&db, &sql).await;
        let user = scratch.griduser();
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        let map = client
            .memberships(agent)
            .await
            .expect("the junk rows answer structured");
        assert_eq!(
            map,
            BTreeMap::from([(gid, 8)]),
            "the junk rows are skipped and the known-good membership answers"
        );
        assert!(client.group_exists(gid).await);
        assert!(!client.group_exists(Uuid::from_u128(0x577_9999)).await);
        assert!(!client.group_exists(nil).await);
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// The powers parser never panics on seeded text, and every seeded text
    /// reaches it: the decimal-alphabet texts whose trimmed form carries no
    /// minus sign answer what a decimal parse of them answers, the
    /// minus-prefixed ones answer what the pin's minus rule answers, and the
    /// rest — Arabic-Indic digits and corpus junk — answer `None`, as the
    /// table test's measured junk shapes do.
    ///
    /// The value expectations are never `parse_powers`'s own answer: a text of
    /// the decimal alphabet whose trimmed form carries no minus sign must answer
    /// exactly what trimming it and parsing it as `u64` answers, `None`
    /// included past `u64::MAX`, so a parser that invented, transposed or
    /// saturated a digit fails here. The minus sign is where the two rules part
    /// company — the pin answers `Some(0)` for `-0`, which a decimal parse
    /// refuses — so those texts are judged by the rule the table test pins:
    /// `Some(0)` when the rest is zeros and `None` otherwise. The trim, the
    /// sign and the Unicode digits are pinned case by case by
    /// `power_text_follows_uint64_try_parse`, and all three expectations were
    /// cross-checked against .NET's `ulong.TryParse` under the invariant
    /// culture on every one of the 4,096 seeded texts (the record's Notes name
    /// the probe and its version).
    #[test]
    fn the_powers_parser_never_panics_on_seeded_text() {
        let mut rng = FuzzRng(0x0577_0000_0000_0002);
        let mut compared = 0usize;
        let mut minus_rule = 0usize;
        let mut junk = 0usize;
        for _ in 0..PURE_FUZZ_ROUNDS {
            let text = seeded_powers_text(&mut rng);
            if decimal_alphabet(&text) {
                if assert_decimal_text(&text) {
                    compared += 1;
                } else {
                    minus_rule += 1;
                }
            } else {
                // Outside the decimal alphabet, every character the generator
                // can draw is one the parser's trim does not remove and its
                // digit test refuses, so the pin's rule answers `None` — the
                // table test pins the junk shapes it was measured with. A
                // corpus edit that drew a character the parser trims but the
                // alphabet excludes (VT or FF) turns this assertion red rather
                // than skipping the text.
                assert_eq!(parse_powers(&text), None, "the junk text {text:?}");
                junk += 1;
            }
        }
        // The floors are coverage guards, not values: the fixed seed compares
        // 552 of the 4,096 texts against a decimal parse, judges 66 by the
        // minus rule and 3,478 as junk, and a corpus change that cut any of
        // those counts below its floor would leave the sweep testing almost
        // none of them.
        assert!(
            compared >= 512,
            "the seeded sweep compared {compared} texts against a decimal parse"
        );
        assert!(
            minus_rule >= 48,
            "the seeded sweep judged {minus_rule} texts by the minus rule"
        );
        assert!(
            junk >= 2_800,
            "the seeded sweep judged {junk} texts against the junk rule"
        );

        // The decimal alphabet on its own, and half of it as a pure digit run of
        // nineteen to twenty-five digits: a run of twenty or more is what a
        // saturating parser gets wrong, and the seeded sweep above reaches one
        // almost never.
        let mut digits = FuzzRng(0x0577_0000_0000_0003);
        for round in 0..DIGIT_FUZZ_ROUNDS {
            let mut text = String::new();
            if round % 2 == 0 {
                let len = 19 + digits.below(7);
                for _ in 0..len {
                    text.push((b'0' + (digits.next() as u8 % 10)) as char);
                }
            } else {
                let len = 1 + digits.below(12);
                for _ in 0..len {
                    text.push(match digits.below(8) {
                        0..=5 => (b'0' + (digits.next() as u8 % 10)) as char,
                        6 => ' ',
                        _ => ['+', '-', '\t'][(digits.next() as usize) % 3],
                    });
                }
            }
            assert_decimal_text(&text);
        }

        // The boundary itself, spelled out.
        for (text, expected) in [
            ("18446744073709551615", Some(u64::MAX)),
            (" 18446744073709551615 ", Some(u64::MAX)),
            ("+18446744073709551615", Some(u64::MAX)),
            ("18446744073709551616", None),
            (" 18446744073709551616 ", None),
            ("-18446744073709551616", None),
        ] {
            assert_eq!(parse_powers(text), expected, "the boundary {text:?}");
        }
    }

    /// One seeded powers text: digits, the two signs, the spaces and the
    /// whitespace XML 1.0 allows, a corpus character and an Arabic-Indic digit.
    fn seeded_powers_text(rng: &mut FuzzRng) -> String {
        let mut text = String::new();
        let len = rng.below(24);
        for _ in 0..len {
            text.push(match rng.below(5) {
                0 => (b'0' + (rng.next() as u8 % 10)) as char,
                1 => ['+', '-', ' '][(rng.next() as usize) % 3],
                2 => ['\t', '\r', '\n'][(rng.next() as usize) % 3],
                3 => rng.pick_corpus().chars().next().unwrap_or('x'),
                _ => char::from_u32(0x660 + rng.below(10) as u32).unwrap_or('0'),
            });
        }
        text
    }

    /// The alphabet both sides of the comparison share: ASCII digits, the two
    /// signs and the whitespace the parser trims. A text outside it carries a
    /// character whose answer is the pin's rule rather than a decimal parse's,
    /// so the sweep judges those against the rule instead — `None` for every
    /// character this generator can draw outside the alphabet — and not against
    /// a decimal parse.
    fn decimal_alphabet(text: &str) -> bool {
        text.bytes().all(|byte| {
            matches!(
                byte,
                b'0'..=b'9' | b'+' | b'-' | b' ' | b'\t' | b'\r' | b'\n'
            )
        })
    }

    /// One seeded text of the decimal alphabet, judged against the reference
    /// rather than against the parser's own answer. A trimmed text carrying no
    /// minus sign must answer exactly what trimming it and parsing it as `u64`
    /// answers, `None` included past `u64::MAX`. A text whose trimmed form
    /// starts with '-' is judged by the pin's minus rule the table test pins —
    /// `Some(0)` when the rest is zeros, `None` otherwise — a decimal parse
    /// refusing every one of them. `str::trim` is std's and not the parser's,
    /// so the two normalisations agree only on that alphabet, which is why the
    /// sweeps filter on it. Answers whether the decimal comparison ran, so each
    /// sweep counts only real comparisons.
    fn assert_decimal_text(text: &str) -> bool {
        let trimmed = text.trim();
        if let Some(rest) = trimmed.strip_prefix('-') {
            let expected = if !rest.is_empty() && rest.bytes().all(|byte| byte == b'0') {
                Some(0)
            } else {
                None
            };
            assert_eq!(
                parse_powers(text),
                expected,
                "parse_powers({text:?}) disagrees with the pin's minus rule"
            );
            false
        } else {
            assert_eq!(
                parse_powers(text),
                trimmed.parse::<u64>().ok(),
                "parse_powers({text:?}) disagrees with a decimal parse of it"
            );
            true
        }
    }

    /// The pure-function round count of this module's fuzzes.
    const PURE_FUZZ_ROUNDS: usize = 4096;

    /// The decimal-alphabet round count, which is what reaches the overflow
    /// boundary the seeded sweep almost never does.
    const DIGIT_FUZZ_ROUNDS: usize = 512;

    // Q748: the nine region-side calls.
    //
    // Every remote reply below is the pinned Robust's own, read out of
    // `fixtures/groups/service.json` at Pin10 — the recording
    // `cargo xtask groups service-verify` re-runs against the C# and
    // `crates/ferroan-services/tests/groups_service.rs` replays through the
    // ported connector. The expected request bodies are the pin's insertion
    // order (`GroupsServiceRemoteConnector.cs` 79-455, with `MakeRequest`'s
    // `METHOD` last at 711) as `ServerUtils.BuildQueryString`
    // (`ServerUtils.cs` 396-410) renders it: no `=` for an empty value, and a
    // space encoded as `+`. The local reads are the committed seed
    // `fixtures/group-memberships/seed.sql` over a copy of
    // `fixtures/db/sqlite/os_groups_Store.db`, read through the mappings the
    // pin cites. The two seeds are not the same data — the service fixture's
    // is `fixtures/groups/seed.json`, six groups against the seed's two — so
    // the Local-versus-Remote comparison of one store is the live
    // owner-lookups phase, where the pinned Robust and the local service open
    // the same file.

    /// The recorded exchanges of `fixtures/groups/service.json`, parsed once
    /// per process, with the pin asserted the way the membership recording
    /// above asserts its own.
    fn service_fixture() -> &'static serde_json::Value {
        static FIXTURE: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
        FIXTURE.get_or_init(|| {
            let text = std::fs::read_to_string(fixture("groups/service.json")).unwrap();
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert!(
                value["pin"].as_str().unwrap().starts_with("7dbaf74dd6"),
                "the groups service recording is not the pin's"
            );
            value
        })
    }

    /// One recorded reply, decoded from its hex. The step's target, status and
    /// content type are asserted with it: every step is a 200
    /// `application/xml` on `/groups`, and a reply read out of a step that is
    /// not would prove nothing about `POST /groups`.
    fn recorded(label: &str) -> String {
        let steps = service_fixture()["steps"].as_array().unwrap();
        let step = steps
            .iter()
            .find(|step| step["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("service.json has no step {label:?}"));
        assert_eq!(step["target"].as_str().unwrap(), "/groups");
        assert_eq!(step["status"].as_u64().unwrap(), 200);
        assert_eq!(step["contentType"].as_str().unwrap(), "application/xml");
        let hex = step["reply"].as_str().unwrap();
        assert!(hex.len() % 2 == 0, "the reply hex is not byte pairs");
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|pair| u8::from_str_radix(&hex[pair..pair + 2], 16).unwrap())
            .collect();
        String::from_utf8(bytes).unwrap()
    }

    /// One of the recorded replies' ids. The fixture's ids carry OpenMetaverse's
    /// `4000-8000` variant of the zero prefix, which `Uuid::from_u128` does not
    /// give, and the one id that is plain is the zero UUID — the README's note
    /// that a `4000-8000` spelling of zero is not zero, which is why the
    /// Everyone role is stored plain.
    fn pin_id(number: u128) -> Uuid {
        Uuid::parse_str(&format!("00000000-0000-4000-8000-{number:012x}")).unwrap()
    }

    /// A stub Robust on an ephemeral loopback port, as the two remote tests
    /// above build one: `answer` receives the body the connector posted and
    /// answers the reply, and every body is kept so a test reads the form
    /// back. The reply carries no content type, which the port's form post
    /// does not read.
    async fn stub_robust(
        answer: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> (
        GroupsClient,
        Arc<Mutex<Vec<String>>>,
        tokio::task::JoinHandle<()>,
    ) {
        use axum::{Router, http::StatusCode, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Remote Service Connector\n",
        )
        .unwrap();
        config.set(
            "Groups",
            "GroupsServerURI",
            &format!("http://{}/", socket.local_addr().unwrap()),
        );
        let posts: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&posts);
        let answer = Arc::new(answer);
        let app = Router::new().route(
            "/groups",
            post(move |body: String| {
                let (kept, answer) = (Arc::clone(&kept), Arc::clone(&answer));
                async move {
                    kept.lock().unwrap().push(body.clone());
                    (StatusCode::OK, answer(&body))
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (GroupsClient::from_config(&config).unwrap(), posts, task)
    }

    /// A local client over a copy of the committed store seeded by
    /// `fixtures/group-memberships/seed.sql`, with the database path beside it
    /// so a test can seed the rows the recorded seed does not carry. The
    /// scratch directory rides along and the caller closes the client before
    /// dropping it.
    async fn seeded_local() -> (Scratch, std::path::PathBuf, GroupsClient) {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        let client = GroupsClient::open(&local_ini(&connection(&db), &connection(&user)))
            .await
            .unwrap();
        (scratch, db, client)
    }

    /// `GroupID` first, then `RequestingAgentID`, then `METHOD`
    /// (`GroupsServiceRemoteConnector.cs` 142-149), and the fifteen keys of
    /// the record the pin answers. The expectation is transcribed from the
    /// `getgroup by id` step of `fixtures/groups/service.json`.
    #[tokio::test]
    async fn the_record_reply_reads_the_fifteen_keys() {
        let east = pin_id(10);
        let requesting = pin_id(2);
        let reply = recorded("getgroup by id");
        let (client, posts, task) = stub_robust(move |_| reply.clone()).await;
        let record = client
            .group_record(requesting, east, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            record,
            GroupRecord {
                allow_publish: false,
                charter: "The East charter".to_owned(),
                founder_id: pin_id(2),
                founder_uui: String::new(),
                group_id: east,
                group_name: "East".to_owned(),
                group_picture: pin_id(0xb2),
                mature_publish: false,
                membership_fee: 500,
                open_enrollment: true,
                owner_role_id: pin_id(0x20),
                service_location: String::new(),
                show_in_list: true,
                member_count: 5,
                role_count: 5,
            }
        );
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(
            posts[0],
            format!("GroupID={east}&RequestingAgentID={requesting}&METHOD=GETGROUP")
        );
        task.abort();
    }

    /// A group with no row answers `None`, and a zero id with no name sends no
    /// request at all (138-139): an empty name is not a name on this side
    /// either (144). The reply is the `getgroup missing` step.
    #[tokio::test]
    async fn the_record_of_a_missing_group_is_none() {
        let missing = Uuid::from_u128(99);
        let reply = recorded("getgroup missing");
        let (client, posts, task) = stub_robust(move |_| reply.clone()).await;
        assert!(
            client
                .group_record(Uuid::nil(), missing, None)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            client
                .group_record(Uuid::nil(), Uuid::nil(), Some(""))
                .await
                .unwrap()
                .is_none()
        );
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 1, "the zero id with no name posted nothing");
        assert_eq!(
            posts[0],
            format!(
                "GroupID={missing}&RequestingAgentID={}&METHOD=GETGROUP",
                Uuid::nil()
            )
        );
        task.abort();
    }

    /// The record's four ids are `UUID.Parse` (148, 156, 164, 176), which the
    /// pin's own assembly answers with the constructor's acceptance: a text
    /// carrying a valid id and a tail reads as that id. The reply is the
    /// `getgroup by id` step with East's id given a tail, the substitution the
    /// recording makes on six of its own steps (`fixtures/groups/README.md`:
    /// each tailed step "answers byte for byte the record the clean id
    /// answers").
    #[tokio::test]
    async fn the_record_reads_an_id_with_a_tail_as_the_pin_does() {
        let east = pin_id(10);
        let plain = recorded("getgroup by id");
        let tailed = plain.replace(&east.to_string(), &format!("{east}x"));
        assert_ne!(tailed, plain, "the tail did not land in the reply");
        let (client, _posts, task) = stub_robust(move |_| tailed.clone()).await;
        let record = client
            .group_record(Uuid::nil(), Uuid::from_u128(7), None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(record.group_id, east);
        assert_eq!(record.owner_role_id, pin_id(0x20));
        assert_eq!(record.group_name, "East");
        task.abort();
    }

    /// The two list replies. `roles` carries six keys per role and
    /// `role members member` carries two, both transcribed from
    /// `fixtures/groups/service.json`; the forms are the two-key one at 403-405
    /// and 430-432, with `METHOD` last.
    #[tokio::test]
    async fn the_roles_and_role_members_replies_read_the_pins_keys() {
        let east = pin_id(10);
        let member = pin_id(1);
        let roles = recorded("roles");
        let members = recorded("role members member");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("METHOD=GETGROUPROLES") {
                roles.clone()
            } else {
                members.clone()
            }
        })
        .await;
        let (everyone, land, owners, public, bans) = (
            Uuid::nil(),
            pin_id(0x10),
            pin_id(0x20),
            pin_id(0x30),
            pin_id(0x40),
        );
        assert_eq!(
            client.group_roles(Uuid::nil(), east).await.unwrap(),
            vec![
                RoleRecord {
                    description: "all members".to_owned(),
                    members: 5,
                    name: "Everyone".to_owned(),
                    powers: 8,
                    role_id: everyone,
                    title: "Member".to_owned(),
                },
                RoleRecord {
                    description: String::new(),
                    members: 2,
                    name: "Land".to_owned(),
                    powers: 33554432,
                    role_id: land,
                    title: "Officer".to_owned(),
                },
                RoleRecord {
                    description: String::new(),
                    members: 1,
                    name: "Owners".to_owned(),
                    powers: 0,
                    role_id: owners,
                    title: "Owner".to_owned(),
                },
                RoleRecord {
                    description: String::new(),
                    members: 1,
                    name: "Public".to_owned(),
                    powers: 140_737_488_355_328,
                    role_id: public,
                    title: "Public".to_owned(),
                },
                RoleRecord {
                    description: String::new(),
                    members: 1,
                    name: "Bans".to_owned(),
                    powers: 2_251_799_813_685_248,
                    role_id: bans,
                    title: "Ban manager".to_owned(),
                },
            ]
        );
        let holder = |n: u128| pin_id(n).to_string();
        assert_eq!(
            client.group_role_members(member, east).await.unwrap(),
            vec![
                RoleMemberRecord {
                    role_id: everyone,
                    member_id: holder(1)
                },
                RoleMemberRecord {
                    role_id: everyone,
                    member_id: holder(2)
                },
                RoleMemberRecord {
                    role_id: everyone,
                    member_id: holder(3)
                },
                RoleMemberRecord {
                    role_id: everyone,
                    member_id: holder(4)
                },
                RoleMemberRecord {
                    role_id: everyone,
                    member_id: holder(7)
                },
                RoleMemberRecord {
                    role_id: land,
                    member_id: holder(1)
                },
                RoleMemberRecord {
                    role_id: land,
                    member_id: holder(3)
                },
                RoleMemberRecord {
                    role_id: owners,
                    member_id: holder(2)
                },
                RoleMemberRecord {
                    role_id: public,
                    member_id: holder(1)
                },
                RoleMemberRecord {
                    role_id: bans,
                    member_id: holder(7)
                },
            ]
        );
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert_eq!(
            posts[0],
            format!(
                "GroupID={east}&RequestingAgentID={}&METHOD=GETGROUPROLES",
                Uuid::nil()
            )
        );
        assert_eq!(
            posts[1],
            format!("GroupID={east}&RequestingAgentID={member}&METHOD=GETROLEMEMBERS")
        );
        task.abort();
    }

    /// The search: one hit reads four keys at unguarded indexes (528-531), and
    /// no hits answers the empty list without reading the `REASON` beside it.
    /// An empty query sends no request at all (160-161), which is the first of
    /// the two places the pin's own connectors answer differently.
    #[tokio::test]
    async fn the_search_reply_reads_the_four_keys_and_an_empty_query_sends_nothing() {
        let east = pin_id(10);
        let by_name = recorded("find groups by name");
        let no_hits = recorded("find groups no hits");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("Query=NoSuchGroup") {
                no_hits.clone()
            } else {
                by_name.clone()
            }
        })
        .await;
        assert_eq!(
            client.find_groups(Uuid::nil(), "East").await.unwrap(),
            vec![FindHit {
                group_id: east,
                group_name: "East".to_owned(),
                members: 5,
            }]
        );
        assert!(
            client
                .find_groups(Uuid::nil(), "NoSuchGroup")
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            client
                .find_groups(Uuid::nil(), "")
                .await
                .unwrap()
                .is_empty()
        );
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 2, "the empty query posted nothing");
        assert_eq!(
            posts[0],
            format!(
                "Query=East&RequestingAgentID={}&METHOD=FINDGROUPS",
                Uuid::nil()
            )
        );
        assert_eq!(
            posts[1],
            format!(
                "Query=NoSuchGroup&RequestingAgentID={}&METHOD=FINDGROUPS",
                Uuid::nil()
            )
        );
        task.abort();
    }

    // ------------------------------------------------ the region's search entry

    /// Serialises the tests that drive `groups.find-query-bytes`, in either
    /// direction. The counter is process-wide and this binary runs `#[test]`
    /// fns in parallel, so a test that only *causes* a refusal disturbs a test
    /// that measures one — the hazard `ferroan-scene`'s attach tests record at
    /// their `BOUND_GUARD`. Every test that reaches this id's report takes the
    /// guard; today that is exactly the two below, which both drive and read
    /// it. The service-down test reaches neither.
    ///
    /// A `tokio` mutex and not `std`'s, as `region_restart.rs`'s gate is: the
    /// guard is held across the awaits below, and a `std` guard across an
    /// await point trips `clippy::await_holding_lock` and blocks the runtime
    /// worker it is parked on.
    static FIND_BOUND_GUARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    async fn find_bound_guard() -> tokio::sync::MutexGuard<'static, ()> {
        FIND_BOUND_GUARD.lock().await
    }

    /// A `MakeWriter` collecting everything the subscriber formats, as
    /// `grid.rs`'s capture does, so the failed request's line is an observed
    /// fact rather than a timing claim.
    #[derive(Clone)]
    struct CapturedLines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// The region's search entry on the Remote arm: the text passes through to
    /// the form and the recorded reply comes back out, an empty text sends
    /// nothing (160-161), and the bound measures bytes — the text at the
    /// figure is searched and posted, one byte past it nothing runs and the id
    /// reports. The stub answers the recorded `find groups by name` only for
    /// `Query=East` and the recorded no-hits for everything else, so a refused
    /// query cannot be answered with a hit it never earned.
    #[tokio::test]
    async fn the_search_entry_bounds_the_viewer_text_and_passes_the_rest_through() {
        let _guard = find_bound_guard().await;
        let east = pin_id(10);
        let by_name = recorded("find groups by name");
        let no_hits = recorded("find groups no hits");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("Query=East") {
                by_name.clone()
            } else {
                no_hits.clone()
            }
        })
        .await;
        // The hit comes out of the entry, as the service answers it.
        assert_eq!(
            find_groups(&client, Uuid::nil(), "East").await.unwrap(),
            vec![FindHit {
                group_id: east,
                group_name: "East".to_owned(),
                members: 5,
            }]
        );
        // An empty text is not special here: it passes through, and the remote
        // arm answers it without a request.
        assert!(
            find_groups(&client, Uuid::nil(), "")
                .await
                .unwrap()
                .is_empty()
        );
        let before = limit_hits(ferroan_diag::GROUPS_FIND_QUERY_BYTES);
        // At the bound the text is the viewer's and is searched: posted, and
        // answered with the recorded no-hits.
        let at = "x".repeat(ferroan_services::groups::QUERY_BYTES);
        assert!(
            find_groups(&client, Uuid::nil(), &at)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            posts.lock().unwrap().len(),
            2,
            "the text at the bound posted"
        );
        assert_eq!(
            limit_hits(ferroan_diag::GROUPS_FIND_QUERY_BYTES),
            before,
            "the text at the bound is not a refusal"
        );
        // One byte past it nothing runs: no post, the empty list, and the
        // refusal reported under the region's own id.
        let over = "x".repeat(ferroan_services::groups::QUERY_BYTES + 1);
        assert!(
            find_groups(&client, Uuid::nil(), &over)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            posts.lock().unwrap().len(),
            2,
            "the text past the bound posted nothing"
        );
        assert_eq!(
            limit_hits(ferroan_diag::GROUPS_FIND_QUERY_BYTES),
            before + 1,
            "the refusal reports under groups.find-query-bytes"
        );
        // Bytes, not characters: 4,097 `é` are 8,194 bytes and are refused,
        // where a character bound would let them through.
        let wide = "é".repeat(ferroan_services::groups::QUERY_BYTES / 2 + 1);
        assert_eq!(wide.len(), ferroan_services::groups::QUERY_BYTES + 2);
        assert!(
            find_groups(&client, Uuid::nil(), &wide)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(posts.lock().unwrap().len(), 2);
        assert_eq!(
            limit_hits(ferroan_diag::GROUPS_FIND_QUERY_BYTES),
            before + 2
        );
        assert!(
            ferroan_diag::render()
                .lines()
                .any(|line| line.starts_with(&format!(
                    "limit {} hard refuse ",
                    ferroan_diag::GROUPS_FIND_QUERY_BYTES
                ))),
            "the readout names the id"
        );
        task.abort();
    }

    /// The region's search entry on the Local arm and what a caller may see:
    /// the seed's two groups are unlisted, so no one finds them — the founder
    /// and the member included, because `ShowInList = 1` is in every statement
    /// (74-82) — and once listed, the owner and a stranger get the same list,
    /// because the service reads no membership in a search (264-300).
    #[tokio::test]
    async fn the_search_entry_gives_the_owner_and_a_stranger_the_same_list() {
        let (scratch, db, client) = seeded_local().await;
        let owner = Uuid::from_u128(2);
        let member = Uuid::from_u128(1);
        let stranger = Uuid::from_u128(7);
        // Unlisted: no one, the owner included, finds either group.
        for who in [owner, member, stranger] {
            assert!(find_groups(&client, who, "East").await.unwrap().is_empty());
            assert!(find_groups(&client, who, "West").await.unwrap().is_empty());
        }
        apply_sql(&db, "UPDATE os_groups_groups SET ShowInList=1").await;
        // Listed: the empty text lists every shown group with a member, for
        // each of them alike, with the counts the service fills.
        for who in [owner, member, stranger] {
            let mut found: Vec<(String, i32)> = find_groups(&client, who, "")
                .await
                .unwrap()
                .into_iter()
                .map(|hit| (hit.group_name, hit.members))
                .collect();
            found.sort();
            assert_eq!(
                found,
                [("East".to_owned(), 2), ("West".to_owned(), 1)],
                "the owner and the stranger see the same list"
            );
        }
        // And the name search gives the owner and the stranger the same hit.
        for who in [owner, stranger] {
            let hits = find_groups(&client, who, "east").await.unwrap();
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].group_name, "East");
            assert_eq!(hits[0].members, 2);
        }
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// The wildcard characters and the whitespace at the entry, on the Local
    /// arm: the three LIKE characters are literal (`EscapeLike` 215), so `%`
    /// matches a name carrying `%` and `\` matches a name carrying `\` — and
    /// the entry neither trims nor special-cases the empty text, which lists
    /// every shown group with a member. The trim is the packet layer's
    /// (`LLClientView.cs` 11726) and the caller's.
    #[tokio::test]
    async fn the_search_entry_passes_the_wildcards_and_whitespace_through() {
        let (scratch, db, client) = seeded_local().await;
        apply_sql(&db, "UPDATE os_groups_groups SET ShowInList=1").await;
        // A group whose name carries `%` and `_` and one carrying `\`, as the
        // fixture's seed carries the first (`fixtures/groups/README.md`).
        apply_sql(
            &db,
            "INSERT INTO os_groups_groups(GroupID,Name,Location,ShowInList,FounderID,InsigniaID,OwnerRoleID) VALUES
               ('00000000-0000-0000-0000-00000000000e','Sale 100% _off','',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000'),
               ('00000000-0000-0000-0000-00000000000f','Back\\slash','',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000');
             INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID)
             VALUES ('00000000-0000-0000-0000-00000000000e','00000000-0000-0000-0000-000000000003','00000000-0000-0000-0000-000000000000'),
                ('00000000-0000-0000-0000-00000000000f','00000000-0000-0000-0000-000000000003','00000000-0000-0000-0000-000000000000');",
        )
        .await;
        // The empty text is not special: every shown group with a member.
        let mut found: Vec<String> = find_groups(&client, Uuid::nil(), "")
            .await
            .unwrap()
            .into_iter()
            .map(|hit| hit.group_name)
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                "Back\\slash".to_owned(),
                "East".to_owned(),
                "Sale 100% _off".to_owned(),
                "West".to_owned(),
            ]
        );
        // `%` and `_` are the text's own: `%` matches only the name carrying
        // it, where an unescaped `%` would match every group.
        let percent = find_groups(&client, Uuid::nil(), "%").await.unwrap();
        assert_eq!(percent.len(), 1);
        assert_eq!(percent[0].group_name, "Sale 100% _off");
        assert_eq!(
            find_groups(&client, Uuid::nil(), "100%")
                .await
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            find_groups(&client, Uuid::nil(), "_off")
                .await
                .unwrap()
                .len(),
            1
        );
        // `\` is the text's own: it matches the name carrying it, where an
        // unescaped `\` would escape the following `%` and match the name
        // carrying `%` instead.
        let backslash = find_groups(&client, Uuid::nil(), "\\").await.unwrap();
        assert_eq!(backslash.len(), 1);
        assert_eq!(backslash[0].group_name, "Back\\slash");
        // The case-insensitive match the store's `lower()` carries, and no
        // trim: ` East ` matches nothing, because the entry passes the
        // whitespace through and no name carries it.
        assert_eq!(
            find_groups(&client, Uuid::nil(), "east").await.unwrap()[0].group_name,
            "East"
        );
        assert!(
            find_groups(&client, Uuid::nil(), " East ")
                .await
                .unwrap()
                .is_empty()
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// The bound's own witness, on the Local arm where a search can run: a
    /// group whose name is the whole query. At the bound the search runs and
    /// finds it; past it the entry answers empty although the same search
    /// would have matched, so the empty answer is the bound and not the LIKE.
    #[tokio::test]
    async fn the_search_bound_witnesses_a_search_that_would_have_matched() {
        let _guard = find_bound_guard().await;
        let (scratch, db, client) = seeded_local().await;
        apply_sql(&db, "UPDATE os_groups_groups SET ShowInList=1").await;
        let long = "y".repeat(ferroan_services::groups::QUERY_BYTES + 9);
        apply_sql(
            &db,
            &format!(
                "INSERT INTO os_groups_groups(GroupID,Name,Location,ShowInList,FounderID,InsigniaID,OwnerRoleID) VALUES
                   ('00000000-0000-0000-0000-0000000000f1','{long}','',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000');
                 INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID)
                 VALUES ('00000000-0000-0000-0000-0000000000f1','00000000-0000-0000-0000-000000000003','00000000-0000-0000-0000-000000000000');"
            ),
        )
        .await;
        let before = limit_hits(ferroan_diag::GROUPS_FIND_QUERY_BYTES);
        // At the bound: the text is searched, and the 8,192-byte prefix of the
        // name is found in it.
        let at = find_groups(
            &client,
            Uuid::nil(),
            &long[..ferroan_services::groups::QUERY_BYTES],
        )
        .await
        .unwrap();
        assert_eq!(at.len(), 1);
        assert_eq!(at[0].group_name, long);
        assert_eq!(at[0].members, 1);
        assert_eq!(
            limit_hits(ferroan_diag::GROUPS_FIND_QUERY_BYTES),
            before,
            "the text at the bound is searched, not refused"
        );
        // Past it: the search would have matched the whole name, and the
        // answer is the empty list the bound reports under.
        let over = find_groups(&client, Uuid::nil(), &long).await.unwrap();
        assert!(over.is_empty());
        assert_eq!(
            limit_hits(ferroan_diag::GROUPS_FIND_QUERY_BYTES),
            before + 1
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// A service that is down: the error leaves the entry as the pin's
    /// exception leaves the method, after exactly one line naming the failure
    /// — the pin's `MakeRequest` logs one line per failed request and rethrows
    /// (`WebUtil.cs` 1288-1291). A port nothing listens on: bound, read,
    /// dropped.
    #[tokio::test]
    async fn a_search_with_the_service_down_logs_once_and_leaves_no_answer() {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = socket.local_addr().unwrap();
        drop(socket);
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Remote Service Connector\n",
        )
        .unwrap();
        config.set("Groups", "GroupsServerURI", &format!("http://{addr}/"));
        let client = GroupsClient::from_config(&config).unwrap();
        // This thread's default subscriber, set before the call runs, as
        // `grid.rs`'s failed home read sets one, so the line is an observed
        // fact rather than a timing claim.
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let capture = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(capture);
        let error = find_groups(&client, Uuid::nil(), "East").await.unwrap_err();
        assert!(
            matches!(error, GridError::Http(_)),
            "the failed request's error leaves the entry: {error}"
        );
        let logged = String::from_utf8(lines.lock().unwrap().clone()).unwrap();
        assert_eq!(
            logged.matches("groups search failed").count(),
            1,
            "the failed search leaves exactly one line: {logged}"
        );
    }

    /// A refusal by power, on both connectors. The recorded PUTROLE reply
    /// carries `False` and no `REASON`, which is TB410: the pin's own connector
    /// reads `ret["REASON"]` at 324 and throws there, and this answers the
    /// false the refusal branch returns instead. The local connector answers
    /// the same false, so the two agree on the refusal.
    #[tokio::test]
    async fn a_role_refusal_answers_false_on_both_connectors() {
        let east = Uuid::from_u128(10);
        let role = Uuid::from_u128(0x50);
        let outsider = Uuid::from_u128(7);
        let refused = recorded("putrole add no perms");
        let removed = recorded("removerole no perms still true");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("METHOD=REMOVEROLE") {
                removed.clone()
            } else {
                refused.clone()
            }
        })
        .await;
        assert!(
            !client
                .add_group_role(outsider, east, role, "No perms", "d", "t", 8)
                .await
                .unwrap()
        );
        // The delete answers nothing whatever the service did (356-363), and
        // `HandleRemoveRole` writes `"true"` even for a refused one (526).
        client
            .remove_group_role(outsider, east, role)
            .await
            .unwrap();
        // The guard is dropped inside the block: the local half below awaits,
        // and a `MutexGuard` held across an await is this crate's own lint.
        {
            let posts = posts.lock().unwrap();
            assert_eq!(posts.len(), 2);
            assert_eq!(
                posts[0],
                format!(
                    "GroupID={east}&RoleID={role}&Name=No+perms&Description=d&Title=t&Powers=8&RequestingAgentID={outsider}&OP=ADD&METHOD=PUTROLE"
                )
            );
            assert_eq!(
                posts[1],
                format!(
                    "GroupID={east}&RoleID={role}&RequestingAgentID={outsider}&METHOD=REMOVEROLE"
                )
            );
        }
        task.abort();

        // The local side, over the seed: agent seven holds no role in East, so
        // `GroupsService.AddGroupRole` (385-398) refuses it for want of
        // `CreateRole`, and the module passes that false through (187-190).
        let (_scratch, _db, local) = seeded_local().await;
        assert!(
            !local
                .add_group_role(outsider, east, role, "No perms", "d", "t", 8)
                .await
                .unwrap()
        );
        local.close().await;
    }

    /// The update arm of PUTROLE on its own. `AddGroupRole` (301-329) and
    /// `UpdateGroupRole` (331-354) post the same eight keys and differ only in
    /// the `OP` at 341, and the refusal test above asserts the add's body, so
    /// no other test reads the update's: one arm's assertion cannot see the
    /// other's literal. The two rounds are the recorded success and the
    /// recorded refusal, dispatched on the role id and never on `OP`, so the
    /// operation the connector posts cannot choose the reply it is answered
    /// with. The success carries `True` as the service spells it, the text
    /// `role_result` compares case-insensitively where the pin lowercases at
    /// 350, and the refusal is the `False` the missing role answers (350-351).
    #[tokio::test]
    async fn the_update_role_posts_the_update_operation_and_reads_both_replies() {
        let east = pin_id(10);
        let owners = pin_id(0x20);
        let missing = pin_id(0xd9);
        let founder = pin_id(2);
        let wrote = recorded("putrole update owners role");
        let refused = recorded("putrole update missing role");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains(&format!("RoleID={owners}")) {
                wrote.clone()
            } else {
                refused.clone()
            }
        })
        .await;
        assert!(
            client
                .update_group_role(founder, east, owners, "NotOwners", "x", "x", 999)
                .await
                .unwrap()
        );
        assert!(
            !client
                .update_group_role(founder, east, missing, "x", "x", "x", 0)
                .await
                .unwrap()
        );
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert_eq!(
            posts[0],
            format!(
                "GroupID={east}&RoleID={owners}&Name=NotOwners&Description=x&Title=x&Powers=999&RequestingAgentID={founder}&OP=UPDATE&METHOD=PUTROLE"
            )
        );
        assert_eq!(
            posts[1],
            format!(
                "GroupID={east}&RoleID={missing}&Name=x&Description=x&Title=x&Powers=0&RequestingAgentID={founder}&OP=UPDATE&METHOD=PUTROLE"
            )
        );
        task.abort();
    }

    /// PUTGROUP on both sides. The create's refusal carries the reason
    /// `HandleAddOrUpdateGroup`'s `NullResult` wrote (288, 931-935) and its
    /// success answers the created id; a group with no row answers false
    /// because the handler re-reads the record and writes
    /// `NullResult("Internal Error")` (279-288); the update's success answers
    /// true. The create step's own reply is not replayable — its three random
    /// ids are normalized to the placeholders `<group>` and `<owner-role>`
    /// (`fixtures/groups/README.md`) — so the success round is answered with
    /// the update step's recorded record, the same fifteen-key form the
    /// connector parses at 109, and must return that record's `GroupID` with
    /// an empty reason.
    #[tokio::test]
    async fn the_create_and_update_replies_answer_the_id_and_the_bool() {
        let east = pin_id(10);
        let missing = Uuid::from_u128(99);
        let founder = pin_id(2);
        let insignia = pin_id(0xb2);
        let duplicate = recorded("putgroup add duplicate name");
        let updated = recorded("putgroup update identity and enrollment");
        let gone = recorded("putgroup update missing group");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("OP=ADD") {
                if body.contains("GroupName=Created+Group") {
                    updated.clone()
                } else {
                    duplicate.clone()
                }
            } else if body.contains(&format!("GroupID={missing}&")) {
                gone.clone()
            } else {
                updated.clone()
            }
        })
        .await;
        assert_eq!(
            client
                .create_group(
                    founder,
                    "New Group",
                    "The new charter",
                    true,
                    insignia,
                    250,
                    true,
                    false,
                    false,
                    founder,
                )
                .await
                .unwrap(),
            (
                Uuid::nil(),
                "A group with that name already exists".to_owned()
            )
        );
        // The create's success round. The create step's own reply is not
        // replayable, so this `OP=ADD` body is answered with the update step's
        // recorded record, and the connector returns that record's `GroupID`
        // — East's — with an empty reason.
        assert_eq!(
            client
                .create_group(
                    founder,
                    "Created Group",
                    "The new charter",
                    true,
                    insignia,
                    250,
                    true,
                    false,
                    false,
                    founder,
                )
                .await
                .unwrap(),
            (east, String::new())
        );
        assert!(
            !client
                .update_group(
                    founder,
                    missing,
                    "x",
                    false,
                    Uuid::nil(),
                    0,
                    true,
                    true,
                    true,
                )
                .await
                .unwrap()
        );
        assert!(
            client
                .update_group(
                    founder,
                    east,
                    "East charter v2",
                    false,
                    pin_id(0xb3),
                    750,
                    false,
                    true,
                    true,
                )
                .await
                .unwrap()
        );
        let nil = Uuid::nil();
        // A nil id is the zero text, which is not empty, so it takes an `=`;
        // only the two strings the connector leaves null render bare.
        let zero = nil.to_string();
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 4);
        assert_eq!(
            posts[0],
            format!(
                "AllowPublish=False&Charter=The+new+charter&FounderID={founder}&FounderUUI&GroupID={zero}&GroupName=New+Group&InsigniaID={insignia}&MaturePublish=False&MembershipFee=250&OpenEnrollment=True&OwnerRoleID={zero}&ServiceLocation&ShownInList=True&MemberCount=0&RoleCount=0&RequestingAgentID={founder}&OP=ADD&METHOD=PUTGROUP"
            )
        );
        assert_eq!(
            posts[1],
            format!(
                "AllowPublish=False&Charter=The+new+charter&FounderID={founder}&FounderUUI&GroupID={zero}&GroupName=Created+Group&InsigniaID={insignia}&MaturePublish=False&MembershipFee=250&OpenEnrollment=True&OwnerRoleID={zero}&ServiceLocation&ShownInList=True&MemberCount=0&RoleCount=0&RequestingAgentID={founder}&OP=ADD&METHOD=PUTGROUP"
            )
        );
        assert_eq!(
            posts[2],
            format!(
                "AllowPublish=True&Charter=x&FounderID={nil}&FounderUUI&GroupID={missing}&GroupName&InsigniaID={nil}&MaturePublish=True&MembershipFee=0&OpenEnrollment=True&OwnerRoleID={nil}&ServiceLocation&ShownInList=False&MemberCount=0&RoleCount=0&RequestingAgentID={founder}&OP=UPDATE&METHOD=PUTGROUP"
            )
        );
        assert_eq!(
            posts[3],
            format!(
                "AllowPublish=True&Charter=East+charter+v2&FounderID={nil}&FounderUUI&GroupID={east}&GroupName&InsigniaID={}&MaturePublish=True&MembershipFee=750&OpenEnrollment=False&OwnerRoleID={nil}&ServiceLocation&ShownInList=False&MemberCount=0&RoleCount=0&RequestingAgentID={founder}&OP=UPDATE&METHOD=PUTGROUP",
                pin_id(0xb3)
            )
        );
        task.abort();
    }

    /// A 200 whose body is empty is the connector's null, reached before
    /// `ParseXmlResponse`: `SynchronousRestFormsRequester` leaves the reply
    /// empty when `ContentLength` is absent or zero (`WebUtil.cs` 1280-1286,
    /// 1312) and `MakeRequest` answers that null
    /// (`GroupsServiceRemoteConnector.cs` 720-721). `CreateGroup`'s null
    /// branch leaves the reason empty (100-101), the wrapper answers
    /// `UUID.Zero` (`RemoteConnectorCacheWrapper.cs` 156-157) and
    /// `GroupsModule.CreateGroup` sends the zero id with the empty reason
    /// (`GroupsModule.cs` 1004-1019). The form is still posted: an empty body
    /// is a reply condition, not a call the connector never made.
    #[tokio::test]
    async fn the_create_of_an_empty_body_answers_the_zero_id() {
        let founder = pin_id(2);
        let insignia = pin_id(0xb2);
        let (client, posts, task) = stub_robust(|_| String::new()).await;
        assert_eq!(
            client
                .create_group(
                    founder,
                    "Empty Body Group",
                    "The new charter",
                    true,
                    insignia,
                    250,
                    true,
                    false,
                    false,
                    founder,
                )
                .await
                .unwrap(),
            (Uuid::nil(), String::new())
        );
        let nil = Uuid::nil();
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(
            posts[0],
            format!(
                "AllowPublish=False&Charter=The+new+charter&FounderID={founder}&FounderUUI&GroupID={nil}&GroupName=Empty+Body+Group&InsigniaID={insignia}&MaturePublish=False&MembershipFee=250&OpenEnrollment=True&OwnerRoleID={nil}&ServiceLocation&ShownInList=True&MemberCount=0&RoleCount=0&RequestingAgentID={founder}&OP=ADD&METHOD=PUTGROUP"
            )
        );
        task.abort();
    }

    /// A parsed reply with no `RESULT` refuses, and the refusal is not the
    /// zero id: `ParseXmlResponse` answers an empty dictionary for a document
    /// that carries no `ServerResponse` and for unreadable XML it catches
    /// (`ServerUtils.cs` 509-526), and `CreateGroup`'s unguarded index at 103
    /// throws on both. The bare reply is the shape the pin's own handler wrote
    /// on the two recorded steps that carry no `RESULT` — `setactive role no
    /// key` and `setactive op unknown` both answer `<ServerResponse />`, which
    /// parses to a map with no `RESULT` — and the garbage body is the second
    /// case, no `ServerResponse` at all. Treating every absent `RESULT` as the
    /// zero id would hide the throw, so both answer [`GridError::InvalidReply`]
    /// and neither is the empty body above.
    #[tokio::test]
    async fn a_create_reply_with_no_result_refuses() {
        let founder = pin_id(2);
        let insignia = pin_id(0xb2);
        let bare = recorded("setactive op unknown");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("GroupName=Garbage+Group") {
                "not xml at all".to_owned()
            } else {
                bare.clone()
            }
        })
        .await;
        for name in ["Bare Reply Group", "Garbage Group"] {
            let result = client
                .create_group(
                    founder,
                    name,
                    "The new charter",
                    true,
                    insignia,
                    250,
                    true,
                    false,
                    false,
                    founder,
                )
                .await;
            assert!(matches!(result, Err(GridError::InvalidReply)), "{name}");
        }
        assert_eq!(posts.lock().unwrap().len(), 2);
        task.abort();
    }

    /// The local calls over the committed seed: the record by id and by name,
    /// the roles and their holders, and the search's visibility and location
    /// rules. The expectations are the seed's own rows read through the
    /// mappings the pin cites — `_GroupDataToRecord` (1164-1186),
    /// `FindGroups` (264-300) over `RetrieveGroups`
    /// (`SQLiteGroupsData.cs` 74-82) and `_GetGroupRoleMembers` (1099-1136).
    #[tokio::test]
    async fn the_local_calls_read_the_seeded_store() {
        let (scratch, db, client) = seeded_local().await;
        let east = Uuid::from_u128(10);
        let west = Uuid::from_u128(11);
        let founder = Uuid::from_u128(2);
        let member = Uuid::from_u128(1);
        let outsider = Uuid::from_u128(7);

        // The record by id and by name is the same row either way (160-168),
        // and a zero id with no name answers none without asking.
        let by_id = client
            .group_record(Uuid::nil(), east, None)
            .await
            .unwrap()
            .unwrap();
        let by_name = client
            .group_record(Uuid::nil(), Uuid::nil(), Some("East"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(by_id, by_name);
        assert_eq!(by_id.group_name, "East");
        assert_eq!(by_id.founder_id, founder);
        assert_eq!(by_id.owner_role_id, Uuid::from_u128(0x20));
        assert_eq!(by_id.member_count, 2, "the seed holds two memberships");
        assert_eq!(by_id.role_count, 3);
        // The seeded rows name no flag cells, so the schema's defaults answer
        // false and an empty `Location`, which is what keeps them out of the
        // search until a test lists them.
        assert!(!by_id.show_in_list);
        assert!(!by_id.allow_publish);
        assert!(by_id.service_location.is_empty());
        assert!(by_id.founder_uui.is_empty());
        assert!(
            client
                .group_record(Uuid::nil(), Uuid::nil(), Some("NoSuchGroup"))
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            client
                .group_record(Uuid::nil(), Uuid::nil(), None)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            client
                .group_record(Uuid::nil(), west, None)
                .await
                .unwrap()
                .unwrap()
                .group_name
                .eq("West")
        );

        // The three seeded roles, with the powers and holders the seed carries.
        let roles = client.group_roles(Uuid::nil(), east).await.unwrap();
        let mut names: Vec<&str> = roles.iter().map(|role| role.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["Everyone", "Land", "Owners"]);
        for role in &roles {
            assert_eq!(
                role.members, 1,
                "{} holds one member in the seed",
                role.name
            );
            assert!(role.description.is_empty());
            match role.name.as_str() {
                "Everyone" => assert_eq!(role.powers, 8),
                "Land" => assert_eq!(role.powers, 33_554_432),
                "Owners" => assert_eq!(role.powers, 0),
                other => panic!("unexpected role {other}"),
            }
        }

        // A member reads every holder; an outsider reads only the members of a
        // visible role, and none of the seed's three carries `MemberVisible`,
        // so it reads none (472-482, 554-567).
        let mut pairs: Vec<(Uuid, String)> = client
            .group_role_members(member, east)
            .await
            .unwrap()
            .into_iter()
            .map(|pair| (pair.role_id, pair.member_id))
            .collect();
        pairs.sort_unstable();
        assert_eq!(pairs.len(), 3);
        assert!(pairs.contains(&(Uuid::nil(), member.to_string())));
        assert!(pairs.contains(&(Uuid::from_u128(0x20), founder.to_string())));
        assert!(
            client
                .group_role_members(outsider, east)
                .await
                .unwrap()
                .is_empty()
        );

        // The search. `ShowInList = 1` is in every statement the store builds,
        // so the seed's two unlisted groups are never found, and an empty query
        // lists every shown group with a member rather than sending nothing.
        assert!(
            client
                .find_groups(Uuid::nil(), "East")
                .await
                .unwrap()
                .is_empty()
        );
        apply_sql(&db, "UPDATE os_groups_groups SET ShowInList=1").await;
        // A proxy, a memberless group and a group whose name carries the two
        // LIKE metacharacters, as the fixture's seed carries them
        // (`fixtures/groups/README.md`).
        apply_sql(
            &db,
            "INSERT INTO os_groups_groups(GroupID,Name,Location,ShowInList,FounderID,InsigniaID,OwnerRoleID) VALUES
               ('00000000-0000-0000-0000-00000000000c','Proxy Group','grid.example',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000'),
               ('00000000-0000-0000-0000-00000000000d','Bare Group','',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000'),
               ('00000000-0000-0000-0000-00000000000e','Sale 100% _off','',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000');
             INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID)
             VALUES ('00000000-0000-0000-0000-00000000000e','00000000-0000-0000-0000-000000000003','00000000-0000-0000-0000-000000000000');",
        )
        .await;
        let mut found: Vec<(String, i32)> = client
            .find_groups(Uuid::nil(), "")
            .await
            .unwrap()
            .into_iter()
            .map(|hit| (hit.group_name, hit.members))
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                ("East".to_owned(), 2),
                ("Sale 100% _off".to_owned(), 1),
                ("West".to_owned(), 1),
            ],
            "the proxy and the memberless group are dropped, and the empty \
             query lists every shown group"
        );
        // The metacharacters are escaped, so a query carrying one matches the
        // text and not the pattern, and the match is case-insensitive.
        assert_eq!(
            client.find_groups(Uuid::nil(), "100%").await.unwrap().len(),
            1
        );
        assert_eq!(
            client.find_groups(Uuid::nil(), "_off").await.unwrap().len(),
            1
        );
        assert_eq!(
            client.find_groups(Uuid::nil(), "east").await.unwrap()[0].group_name,
            "East"
        );
        assert!(
            client
                .find_groups(Uuid::nil(), "Proxy")
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            client
                .find_groups(Uuid::nil(), "Bare")
                .await
                .unwrap()
                .is_empty()
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// The writes over the seeded store: the create and its three roles, the
    /// update, and the three role calls with their refusals by power. The
    /// expectations are `CreateGroup` (169-215) with the powers constants the
    /// service carries, `UpdateGroup` (217-248) and `AddGroupRole` /
    /// `UpdateGroupRole` / `RemoveGroupRole` (385-464). TB331 is why the
    /// founder holds Everyone and Owners and not Officers: the pin's second
    /// membership call is dead.
    #[tokio::test]
    async fn the_local_create_update_and_role_calls_follow_the_pin() {
        use ferroan_services::groups::{DEFAULT_EVERYONE_POWERS, OFFICERS_POWERS, OWNER_POWERS};
        let (scratch, _db, client) = seeded_local().await;
        let founder = Uuid::from_u128(2);
        let outsider = Uuid::from_u128(7);
        let new_role = Uuid::from_u128(0x50);

        let (created, reason) = client
            .create_group(
                founder,
                "New Group",
                "The new charter",
                true,
                Uuid::nil(),
                250,
                true,
                false,
                false,
                founder,
            )
            .await
            .unwrap();
        assert_eq!(reason, "");
        assert!(!created.is_nil());
        // A name that already exists answers the zero id and the reason the
        // service writes (811-817), which is the text the pin's own
        // `NullResult` carries back over the wire.
        assert_eq!(
            client
                .create_group(
                    founder,
                    "New Group",
                    "again",
                    true,
                    Uuid::nil(),
                    0,
                    true,
                    false,
                    false,
                    founder,
                )
                .await
                .unwrap(),
            (
                Uuid::nil(),
                "A group with that name already exists".to_owned()
            )
        );

        // The three roles, and the founder holds two of them.
        let roles = client.group_roles(Uuid::nil(), created).await.unwrap();
        let mut names: Vec<&str> = roles.iter().map(|role| role.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["Everyone", "Officers", "Owners"]);
        for role in &roles {
            let powers = match role.name.as_str() {
                "Everyone" => DEFAULT_EVERYONE_POWERS,
                "Officers" => OFFICERS_POWERS,
                "Owners" => OWNER_POWERS,
                other => panic!("unexpected role {other}"),
            };
            assert_eq!(role.powers, powers, "{}'s powers", role.name);
            // The titles `CreateGroup` builds (866, 879 and 892).
            let title = match role.name.as_str() {
                "Everyone" => "Member of New Group",
                "Officers" => "Officer of New Group",
                _ => "Owner of New Group",
            };
            assert_eq!(role.title, title, "{}'s title", role.name);
            assert_eq!(
                role.description,
                match role.name.as_str() {
                    "Everyone" => "Everyone in the group is in the everyone role.",
                    "Officers" =>
                        "The officers of the group, with more powers than regular members.",
                    _ => "Owners of the group",
                },
                "{}'s description",
                role.name
            );
        }
        let mut held: Vec<Uuid> = client
            .group_role_members(founder, created)
            .await
            .unwrap()
            .into_iter()
            .map(|pair| pair.role_id)
            .collect();
        held.sort_unstable();
        let owners = roles
            .iter()
            .find(|role| role.name == "Owners")
            .unwrap()
            .role_id;
        let everyone = Uuid::nil();
        assert_eq!(
            held,
            vec![everyone, owners],
            "TB331: the dead second membership call leaves the founder out of Officers"
        );

        // The update, by the group's owner, changes the settings it may.
        assert!(
            client
                .update_group(
                    founder,
                    created,
                    "Updated charter",
                    false,
                    Uuid::from_u128(0xb3),
                    100,
                    false,
                    true,
                    true,
                )
                .await
                .unwrap()
        );
        let after = client
            .group_record(Uuid::nil(), created, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after.charter, "Updated charter");
        assert_eq!(after.membership_fee, 100);
        assert!(!after.show_in_list);
        assert!(!after.open_enrollment);
        assert_eq!(after.group_picture, Uuid::from_u128(0xb3));
        // A group with no row: the local module answers true whatever the
        // service did (152-158), and the remote connector answers false.
        assert!(
            client
                .update_group(
                    founder,
                    Uuid::from_u128(99),
                    "x",
                    false,
                    Uuid::nil(),
                    0,
                    true,
                    true,
                    true,
                )
                .await
                .unwrap()
        );

        // A role by the owner's hand, then a refusal by an outsider's.
        assert!(
            client
                .add_group_role(founder, created, new_role, "Helpers", "d", "Helper", 8)
                .await
                .unwrap()
        );
        assert!(
            !client
                .add_group_role(
                    outsider,
                    created,
                    Uuid::from_u128(0x51),
                    "Sneaky",
                    "d",
                    "t",
                    8
                )
                .await
                .unwrap()
        );
        assert!(
            client
                .update_group_role(
                    founder,
                    created,
                    new_role,
                    "Helpers renamed",
                    "d2",
                    "Helper",
                    16
                )
                .await
                .unwrap()
        );
        let helpers = client
            .group_roles(Uuid::nil(), created)
            .await
            .unwrap()
            .into_iter()
            .find(|role| role.role_id == new_role)
            .unwrap();
        assert_eq!(helpers.name, "Helpers renamed");
        assert_eq!(helpers.powers, 16);
        assert_eq!(helpers.members, 0, "nobody holds the new role");
        client
            .remove_group_role(founder, created, new_role)
            .await
            .unwrap();
        assert!(
            client
                .group_roles(Uuid::nil(), created)
                .await
                .unwrap()
                .iter()
                .all(|role| role.role_id != new_role)
        );
        // Everyone and the group's own owners role cannot be deleted, and a
        // requester without `DeleteRole` is refused; both are silent
        // (434-464), and so is a delete of a role that is not there.
        client
            .remove_group_role(founder, created, Uuid::nil())
            .await
            .unwrap();
        client
            .remove_group_role(outsider, created, owners)
            .await
            .unwrap();
        assert_eq!(
            client
                .group_roles(Uuid::nil(), created)
                .await
                .unwrap()
                .len(),
            3,
            "the two refusals deleted nothing"
        );
        client.close().await;
        scratch.dir.assert_removed();
    }

    /// A reply the pin's own parses throw on is refused, not defaulted. The
    /// rows are the fixture's with one key each spoiled, and the spoiling is
    /// inside the C# parse's own domain: `Int32.Parse` (170), `bool.Parse`
    /// (184), `UUID.Parse` (156), `UInt64.Parse` (392) and the unguarded
    /// `dict["SearchOrder"]` (531).
    #[test]
    fn a_spoiled_reply_is_refused_not_defaulted() {
        let rows = |xml: &str| match ferroan_http::parse_xml_response(xml).unwrap().get("RESULT") {
            Some(Field::Map(rows)) => rows.clone(),
            other => panic!("the reply carries no record: {other:?}"),
        };
        let plain = recorded("getgroup by id");
        assert!(parse_group_record(&rows(&plain)).is_ok());
        for (name, spoiled) in [
            (
                "a fee that is not a fee",
                plain.replace(
                    "<MembershipFee>500</MembershipFee>",
                    "<MembershipFee>abc</MembershipFee>",
                ),
            ),
            (
                "a flag that is not a flag",
                plain.replace(
                    "<ShownInList>True</ShownInList>",
                    "<ShownInList>1</ShownInList>",
                ),
            ),
            (
                "an id that is not an id",
                plain.replace(
                    &format!("<GroupID>{}</GroupID>", pin_id(10)),
                    "<GroupID>broken</GroupID>",
                ),
            ),
        ] {
            let spoiled = rows(&spoiled);
            assert!(
                parse_group_record(&spoiled).is_err(),
                "{name} was read as a default"
            );
        }
        let roles = recorded("roles");
        assert!(parse_roles(&rows(&roles)).is_ok());
        let spoiled = roles.replace(
            "<Powers>8</Powers>",
            "<Powers>18446744073709551616</Powers>",
        );
        assert!(
            parse_roles(&rows(&spoiled)).is_err(),
            "a mask past u64 was read as a default"
        );
        let hits = recorded("find groups by name");
        assert!(parse_find_hits(&rows(&hits)).is_ok());
        let spoiled = hits.replace("<SearchOrder>0</SearchOrder>", "");
        assert!(
            parse_find_hits(&rows(&spoiled)).is_err(),
            "a hit with no SearchOrder was read as a default"
        );
        // `NMembers` is a `TryParse` (530), so a text it refuses is zero and
        // not a refusal — the one key of the four whose failure is not a throw.
        let spoiled = hits.replace("<NMembers>5</NMembers>", "<NMembers>abc</NMembers>");
        assert_eq!(parse_find_hits(&rows(&spoiled)).unwrap()[0].members, 0);
        // A `RESULT` that is neither a record nor the text `NULL` is the cast
        // at 109, 133, 154, 178, 417 or 444 throwing.
        let other = ferroan_http::parse_xml_response(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>OK</RESULT></ServerResponse>",
        )
        .unwrap();
        assert!(matches!(result_rows(&other), Err(GridError::InvalidReply)));
        let absent = FieldMap::new();
        assert!(matches!(result_rows(&absent), Ok(None)));
    }
    // The five calls Q750 adds, on both arms. The recorded replies are the
    // `bans *`, `notices *`, `addnotice *` and the two `readback` steps of
    // `fixtures/groups/service.json`; the expected bodies are the connector's
    // own insertion order (`GroupsServiceRemoteConnector.cs` 368-370,
    // 391-395, 631-646, 663-666 and 685-687, with `MakeRequest`'s `METHOD`
    // last at 711) as `ServerUtils.BuildQueryString` (355-414) renders it.
    // That is neither the fixture's order nor its encoding: the recording
    // harness built those bodies, and it writes a space as `%20` where
    // `HttpUtility.UrlEncode` writes `+` (step `addnotice plain`). The local
    // reads are the committed seed over a copy of
    // `fixtures/db/sqlite/os_groups_Store.db`, with the rows the seed does not
    // carry added by the test.

    /// `GETBANS` on the remote arm over the four shapes: the list, the refusal,
    /// the empty group and an `OK` that carries no `BANS` key. The steps differ
    /// only in the two keys the connector posts, so one stub keys its reply on
    /// them.
    #[tokio::test]
    async fn the_ban_list_reply_reads_the_pins_two_keys_and_its_four_shapes() {
        let east = pin_id(10);
        let west = pin_id(11);
        let north = pin_id(12);
        let owner = pin_id(2);
        let member = pin_id(1);
        let listed = recorded("bans owner");
        let denied = recorded("bans member denied");
        let empty = recorded("bans empty group");
        // 377 is a `TryGetValue` and an `is`, so an `OK` with no `BANS` key at
        // all falls through to 385's list and not to 374's null. No recorded
        // step answers that shape, because the pin's handler writes `BANS`
        // beside every `OK`, so the case is the recorded empty-group reply with
        // its one element taken out and the expectation is 385's, not the
        // reply's.
        let keyless = empty.replace("<BANS type=\"List\" />", "");
        assert_ne!(keyless, empty, "the substitution took nothing out");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains(&format!("GroupID={north}")) {
                keyless.clone()
            } else if body.contains(&format!("GroupID={west}")) {
                empty.clone()
            } else if body.contains(&format!("RequestingAgentID={member}")) {
                denied.clone()
            } else {
                listed.clone()
            }
        })
        .await;

        assert_eq!(
            client.group_bans(owner, east).await.unwrap(),
            Some(vec![
                BanEntry {
                    agent_id: pin_id(5).to_string(),
                    ban_time: 1_700_000_123,
                },
                BanEntry {
                    agent_id: pin_id(6).to_string(),
                    ban_time: 0,
                },
            ])
        );
        // 373-374: a `RESULT` that is not the text `OK` is no answer at all, so
        // the refusal carries no list rather than an empty one — the difference
        // between "may not see them" and "there are none".
        assert!(client.group_bans(member, east).await.unwrap().is_none());
        // `<BANS type="List" />` is the empty dictionary, which 377's `is`
        // guard accepts and the loop finds nothing in.
        assert_eq!(
            client.group_bans(owner, west).await.unwrap(),
            Some(Vec::new())
        );
        // An `OK` with the key absent entirely is the same answer as the empty
        // dictionary: 377's guard declines and 385's list is returned, so the
        // difference between the two is in the reply, not in the reading.
        assert_eq!(
            client.group_bans(owner, north).await.unwrap(),
            Some(Vec::new())
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 4);
        assert_eq!(
            posts[0],
            format!("GroupID={east}&RequestingAgentID={owner}&METHOD=GETBANS")
        );
        assert_eq!(
            posts[1],
            format!("GroupID={east}&RequestingAgentID={member}&METHOD=GETBANS")
        );
        assert_eq!(
            posts[2],
            format!("GroupID={west}&RequestingAgentID={owner}&METHOD=GETBANS")
        );
        assert_eq!(
            posts[3],
            format!("GroupID={north}&RequestingAgentID={owner}&METHOD=GETBANS")
        );
        task.abort();
    }

    /// An entry that is not a dictionary is skipped and not refused, as 379's
    /// `is` guard skips it; an `AgentID` whose shape is not text refuses, as
    /// `guarded_text` refuses one and the list readers below do. Both
    /// replies are synthetic: no recorded step carries either shape, because
    /// `BuildXmlResponse` never writes one.
    #[tokio::test]
    async fn a_ban_entry_that_is_not_a_record_is_skipped_and_one_that_is_not_text_refuses() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let skipped = "<?xml version=\"1.0\"?><ServerResponse><RESULT>OK</RESULT><BANS type=\"List\"><b-0>text</b-0></BANS></ServerResponse>";
        let (client, _posts, task) = stub_robust(move |_| skipped.to_owned()).await;
        assert_eq!(
            client.group_bans(owner, east).await.unwrap(),
            Some(Vec::new()),
            "the entry that is not a record was read as one"
        );
        task.abort();

        let not_text = "<?xml version=\"1.0\"?><ServerResponse><RESULT>OK</RESULT><BANS type=\"List\"><b-0 type=\"List\"><AgentID type=\"List\" /></b-0></BANS></ServerResponse>";
        let (client, _posts, task) = stub_robust(move |_| not_text.to_owned()).await;
        assert!(matches!(
            client.group_bans(owner, east).await.unwrap_err(),
            GridError::InvalidReply
        ));
        task.abort();
    }

    /// The readback of the ban list the write steps left
    /// (`fixtures/groups/README.md` 24): five rows, the first with the stored
    /// `0` and the other four carrying `<stamp>`, the placeholder the recording
    /// substituted for a stamp inside the run's own clock. The placeholder is
    /// not well-formed XML on its own — `<BanTime><stamp></BanTime>` leaves the
    /// inner element open — so a verbatim replay is a document no parser reads:
    /// this crate's answers an empty map for one (ferroan-http xml.rs 82-87),
    /// which the connector's `RESULT` guard then reads as no answer at all.
    /// Both readings here put a text back in that slot — a number in one, so
    /// every row reads its own second, and one `int.TryParse` refuses in the
    /// other, so 383 answers zero for all four — and the two differ exactly
    /// where the parse does.
    #[tokio::test]
    async fn a_ban_list_readback_reads_the_stamp_and_a_refused_text_as_zero() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let numbered = recorded("readback bans").replace("<stamp>", "1700000999");
        let unparseable = recorded("readback bans").replace("<stamp>", "not a number");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains(&format!("RequestingAgentID={owner}")) {
                unparseable.clone()
            } else {
                numbered.clone()
            }
        })
        .await;

        // Both readings answer `RESULT` OK; they differ only in the text the
        // four stamped rows carry.
        let numbered = client.group_bans(pin_id(3), east).await.unwrap().unwrap();
        assert_eq!(
            numbered,
            vec![
                BanEntry {
                    agent_id: pin_id(6).to_string(),
                    ban_time: 0,
                },
                BanEntry {
                    agent_id: pin_id(0xc4).to_string(),
                    ban_time: 1_700_000_999,
                },
                BanEntry {
                    agent_id: pin_id(0xc5).to_string(),
                    ban_time: 1_700_000_999,
                },
                BanEntry {
                    agent_id: pin_id(0xc6).to_string(),
                    ban_time: 1_700_000_999,
                },
                BanEntry {
                    agent_id: pin_id(0xc7).to_string(),
                    ban_time: 1_700_000_999,
                },
            ]
        );
        let refused = client.group_bans(owner, east).await.unwrap().unwrap();
        assert_eq!(
            refused.iter().map(|ban| ban.ban_time).collect::<Vec<i32>>(),
            vec![0, 0, 0, 0, 0],
            "a BanTime the parse refuses was read as its own number"
        );
        assert_eq!(
            refused
                .iter()
                .map(|ban| ban.agent_id.clone())
                .collect::<Vec<String>>(),
            numbered
                .iter()
                .map(|ban| ban.agent_id.clone())
                .collect::<Vec<String>>(),
            "the two readings disagree about who is banned"
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert_eq!(
            posts[0],
            format!(
                "GroupID={east}&RequestingAgentID={}&METHOD=GETBANS",
                pin_id(3)
            )
        );
        assert_eq!(
            posts[1],
            format!("GroupID={east}&RequestingAgentID={owner}&METHOD=GETBANS")
        );
        task.abort();
    }

    /// `ChangeGroupBans` on the remote arm: the four keys and `METHOD=BAN`, the
    /// flag as `OP`, and the reply read at 396 — which is case-sensitive, where
    /// `AddGroupNotice`'s at 654 lower-cases first. `HandleBan` writes
    /// `done.ToString().ToLowerInvariant()` (575), so the capitol `True` is a
    /// shape no handler answers and a reader that ignored the case would still
    /// pass every recorded step.
    #[tokio::test]
    async fn the_ban_write_posts_the_four_keys_and_answers_only_a_lower_case_true() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let member = pin_id(1);
        let spoiler = pin_id(7);
        let target = pin_id(5);
        let banned = recorded("ban withdraws invite");
        let unbanned = recorded("ban op unknown unbans");
        let refused = recorded("ban no perms");
        let no_agents = recorded("ban no agentids");
        let capitol = banned.replace("<RESULT>true</RESULT>", "<RESULT>True</RESULT>");
        assert_ne!(capitol, banned, "the capitol reply is not the recorded one");
        let (client, posts, task) = stub_robust(move |body| {
            if !body.contains("AgentIDs=") {
                no_agents.clone()
            } else if body.contains("OP=DELETE") {
                unbanned.clone()
            } else if body.contains(&format!("RequestingAgentID={member}")) {
                refused.clone()
            } else if body.contains(&format!("RequestingAgentID={spoiler}")) {
                capitol.clone()
            } else {
                banned.clone()
            }
        })
        .await;

        assert!(
            client
                .change_group_bans(owner, east, true, &[target.to_string()])
                .await
                .unwrap()
        );
        assert!(
            client
                .change_group_bans(owner, east, false, &[target.to_string()])
                .await
                .unwrap()
        );
        assert!(
            !client
                .change_group_bans(member, east, true, &[pin_id(6).to_string()])
                .await
                .unwrap()
        );
        assert!(
            !client
                .change_group_bans(spoiler, east, true, &[target.to_string()])
                .await
                .unwrap()
        );
        // An empty list joins to the empty text, which `BuildQueryString`
        // (405-409) renders as the bare key, and which `HandleBan` answers
        // `NullResult("Bad network data")` for (564-566) — the step
        // `ban no agentids`, whose reply the connector reads as a false.
        assert!(
            !client
                .change_group_bans(owner, east, true, &[])
                .await
                .unwrap()
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 5);
        assert_eq!(
            posts[0],
            format!("GroupID={east}&RequestingAgentID={owner}&OP=ADD&AgentIDs={target}&METHOD=BAN")
        );
        assert_eq!(
            posts[1],
            format!(
                "GroupID={east}&RequestingAgentID={owner}&OP=DELETE&AgentIDs={target}&METHOD=BAN"
            )
        );
        assert_eq!(
            posts[2],
            format!(
                "GroupID={east}&RequestingAgentID={member}&OP=ADD&AgentIDs={}&METHOD=BAN",
                pin_id(6)
            )
        );
        assert_eq!(
            posts[3],
            format!(
                "GroupID={east}&RequestingAgentID={spoiler}&OP=ADD&AgentIDs={target}&METHOD=BAN"
            )
        );
        assert_eq!(
            posts[4],
            format!("GroupID={east}&RequestingAgentID={owner}&OP=ADD&AgentIDs&METHOD=BAN")
        );
        task.abort();
    }

    /// Several agents in one `BAN`, which the tests above never send: every one
    /// of them names a single avatar or none. `GroupsServiceRemoteConnector.ChangeGroupBans`
    /// (394) joins the array with `string.Join(",", AgentIDs ?? [])` and
    /// filters nothing, and `BuildQueryString` then encodes the value, so each
    /// comma of the join arrives as `%2c` — the encoding a captured form body
    /// shows on the wire at `fixtures/region-parity/exchanges.json`'s
    /// `griduser-loggedout` request. The groups fixture cannot show it: its
    /// bodies are the oracle's own literal text
    /// (`tools/groups-oracle/GroupsServiceCases.cs` 876-892) posted straight to
    /// the handler, so the two steps that carry more than one entry —
    /// `ban case distinct` and `ban whitespace entries` — pin the *service's*
    /// split at `HandleBan` 571, not this join. This is the case that tells the
    /// join apart from a space, an ampersand or a filtered one, in both
    /// directions and with an empty entry the sender keeps and only the
    /// receiver drops.
    #[tokio::test]
    async fn the_ban_write_joins_several_agents_with_one_comma() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let first = pin_id(0xc4);
        let second = pin_id(0xc5);
        let third = pin_id(0xc6);
        let joined = recorded("ban case distinct");
        let (client, posts, task) = stub_robust(move |_| joined.clone()).await;
        let three = [first.to_string(), second.to_string(), third.to_string()];

        assert!(
            client
                .change_group_bans(owner, east, true, &three)
                .await
                .unwrap()
        );
        assert!(
            client
                .change_group_bans(owner, east, false, &three)
                .await
                .unwrap()
        );
        assert!(
            client
                .change_group_bans(
                    owner,
                    east,
                    true,
                    &[first.to_string(), String::new(), second.to_string()]
                )
                .await
                .unwrap()
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 3);
        let head = format!("GroupID={east}&RequestingAgentID={owner}&");
        assert_eq!(
            posts[0],
            format!("{head}OP=ADD&AgentIDs={first}%2c{second}%2c{third}&METHOD=BAN")
        );
        assert_eq!(
            posts[1],
            format!("{head}OP=DELETE&AgentIDs={first}%2c{second}%2c{third}&METHOD=BAN")
        );
        assert_eq!(
            posts[2],
            format!("{head}OP=ADD&AgentIDs={first}%2c%2c{second}&METHOD=BAN")
        );
        task.abort();
    }

    /// `GETNOTICES` for one notice: the eleven keys of
    /// `GroupsDataUtils.GroupNoticeInfo` (501-510) — the nine of
    /// `GroupNoticeData` (471-489) plus `GroupID` and `Message` — and the
    /// recorded `NullResult` for an id no row carries.
    #[tokio::test]
    async fn the_notice_reply_reads_the_eleven_keys_and_a_missing_one_is_none() {
        let east = pin_id(10);
        let requester = pin_id(0xffff_ffff_ffff);
        let plain = recorded("notices one");
        let attached = recorded("notices one with attachment");
        let missing = recorded("notices one missing");
        let first = pin_id(0xa1);
        let second = pin_id(0xa2);
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains(&format!("NoticeID={first}&")) {
                plain.clone()
            } else if body.contains(&format!("NoticeID={second}&")) {
                attached.clone()
            } else {
                missing.clone()
            }
        })
        .await;

        assert_eq!(
            client.group_notice(requester, first).await.unwrap(),
            Some(NoticeInfo {
                record: NoticeRecord {
                    notice_id: first,
                    timestamp: 1_700_000_000,
                    from_name: "Ann".to_owned(),
                    subject: "Hello & <bye>".to_owned(),
                    has_attachment: false,
                    attachment_item_id: Uuid::nil(),
                    attachment_name: String::new(),
                    attachment_type: 0,
                    attachment_owner_id: String::new(),
                },
                group_id: east,
                message: "first line\nsecond line".to_owned(),
            })
        );
        assert_eq!(
            client.group_notice(requester, second).await.unwrap(),
            Some(NoticeInfo {
                record: NoticeRecord {
                    notice_id: second,
                    timestamp: 1_700_000_123,
                    from_name: "Bob".to_owned(),
                    subject: "With a file".to_owned(),
                    has_attachment: true,
                    attachment_item_id: pin_id(0xb2),
                    attachment_name: "notes.txt".to_owned(),
                    attachment_type: 3,
                    attachment_owner_id: pin_id(1).to_string(),
                },
                group_id: east,
                message: "see attached".to_owned(),
            })
        );
        assert!(
            client
                .group_notice(requester, pin_id(0xffff_ffff_ffff))
                .await
                .unwrap()
                .is_none()
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 3);
        assert_eq!(
            posts[0],
            format!("NoticeID={first}&RequestingAgentID={requester}&METHOD=GETNOTICES")
        );
        assert_eq!(
            posts[1],
            format!("NoticeID={second}&RequestingAgentID={requester}&METHOD=GETNOTICES")
        );
        assert_eq!(
            posts[2],
            format!(
                "NoticeID={}&RequestingAgentID={requester}&METHOD=GETNOTICES",
                pin_id(0xffff_ffff_ffff)
            )
        );
        task.abort();
    }

    /// `GETNOTICES` for a group: the nine keys of each entry and no message,
    /// which `ExtendedGroupNoticeData` (75-99) has no field for, and the
    /// recorded `NullResult("No notices")` as an empty list.
    #[tokio::test]
    async fn the_notice_list_reply_reads_the_nine_keys_and_an_empty_group_is_empty() {
        let east = pin_id(10);
        let bare = pin_id(13);
        let requester = pin_id(0xffff_ffff_ffff);
        let listed = recorded("notices group");
        let empty = recorded("notices group empty");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains(&format!("GroupID={bare}")) {
                empty.clone()
            } else {
                listed.clone()
            }
        })
        .await;

        let notices = client.group_notices(requester, east).await.unwrap();
        assert_eq!(
            notices,
            vec![
                NoticeRecord {
                    notice_id: pin_id(0xa1),
                    timestamp: 1_700_000_000,
                    from_name: "Ann".to_owned(),
                    subject: "Hello & <bye>".to_owned(),
                    has_attachment: false,
                    attachment_item_id: Uuid::nil(),
                    attachment_name: String::new(),
                    attachment_type: 0,
                    attachment_owner_id: String::new(),
                },
                NoticeRecord {
                    notice_id: pin_id(0xa2),
                    timestamp: 1_700_000_123,
                    from_name: "Bob".to_owned(),
                    subject: "With a file".to_owned(),
                    has_attachment: true,
                    attachment_item_id: pin_id(0xb2),
                    attachment_name: "notes.txt".to_owned(),
                    attachment_type: 3,
                    attachment_owner_id: pin_id(1).to_string(),
                },
            ]
        );
        assert!(
            client
                .group_notices(requester, bare)
                .await
                .unwrap()
                .is_empty()
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert_eq!(
            posts[0],
            format!("GroupID={east}&RequestingAgentID={requester}&METHOD=GETNOTICES")
        );
        assert_eq!(
            posts[1],
            format!("GroupID={bare}&RequestingAgentID={requester}&METHOD=GETNOTICES")
        );
        task.abort();
    }

    /// `ADDNOTICE` on the remote arm: the six keys, the four attachment keys
    /// only when the flag is set (637-643), then `RequestingAgentID` and
    /// `METHOD=ADDNOTICE`. The flag is `bool.ToString()`, so `True` and
    /// `False` and not Rust's lower case, and the reply is read at 654 with a
    /// lower case compare, so `HandleAddNotice`'s `success.ToString()` (852)
    /// answers either way.
    #[tokio::test]
    async fn the_notice_write_posts_the_six_keys_and_the_four_with_one() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let member = pin_id(1);
        let plain_id = pin_id(0xf1);
        let attached_id = pin_id(0xf2);
        let refused_id = pin_id(0xf3);
        let item = pin_id(0xb2);
        let holder = pin_id(1);
        let stored = recorded("addnotice plain");
        let with_file = recorded("addnotice attachment");
        let refused = recorded("addnotice no perms");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains(&format!("NoticeID={refused_id}&")) {
                refused.clone()
            } else if body.contains(&format!("NoticeID={attached_id}&")) {
                with_file.clone()
            } else {
                stored.clone()
            }
        })
        .await;

        assert!(
            client
                .add_group_notice(
                    owner,
                    east,
                    plain_id,
                    "Ann",
                    "New notice",
                    "first line\nsecond",
                    false,
                    0,
                    "",
                    Uuid::nil(),
                    "",
                )
                .await
                .unwrap()
        );
        assert!(
            client
                .add_group_notice(
                    owner,
                    east,
                    attached_id,
                    "Bob",
                    "With a file",
                    "see attached",
                    true,
                    3,
                    "notes.txt",
                    item,
                    &holder.to_string(),
                )
                .await
                .unwrap()
        );
        assert!(
            !client
                .add_group_notice(
                    member,
                    east,
                    refused_id,
                    "Eve",
                    "x",
                    "x",
                    false,
                    0,
                    "",
                    Uuid::nil(),
                    "",
                )
                .await
                .unwrap()
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 3);
        assert_eq!(
            posts[0],
            format!(
                "GroupID={east}&NoticeID={plain_id}&FromName=Ann&Subject=New+notice&Message=first+line%0asecond&HasAttachment=False&RequestingAgentID={owner}&METHOD=ADDNOTICE"
            )
        );
        assert_eq!(
            posts[1],
            format!(
                "GroupID={east}&NoticeID={attached_id}&FromName=Bob&Subject=With+a+file&Message=see+attached&HasAttachment=True&AttachmentType=3&AttachmentName=notes.txt&AttachmentItemID={item}&AttachmentOwnerID={holder}&RequestingAgentID={owner}&METHOD=ADDNOTICE"
            )
        );
        assert_eq!(
            posts[2],
            format!(
                "GroupID={east}&NoticeID={refused_id}&FromName=Eve&Subject=x&Message=x&HasAttachment=False&RequestingAgentID={member}&METHOD=ADDNOTICE"
            )
        );
        task.abort();
    }

    /// A notice reply the pin's own parses throw on is refused, not defaulted.
    /// The nine and eleven indexes of `GroupNoticeData` (471-489) and
    /// `GroupNoticeInfo` (501-510) are unguarded, so an absent key is a
    /// `KeyNotFoundException` and a text a parse refuses is a throw; both leave
    /// the whole read unread here. The spoiling is inside each parse's own
    /// domain: `UInt32.Parse` (479), `bool.Parse` (482), `new UUID` (478, 483)
    /// and `byte.Parse` (485).
    #[test]
    fn a_notice_reply_the_pins_parses_refuse_is_refused() {
        let rows = |xml: &str| match ferroan_http::parse_xml_response(xml).unwrap().get("RESULT") {
            Some(Field::Map(rows)) => rows.clone(),
            other => panic!("the reply carries no record: {other:?}"),
        };
        let east = pin_id(10);
        let one = recorded("notices one");
        assert!(parse_notice_info(&rows(&one)).is_ok());
        for (name, spoiled) in [
            (
                "a timestamp that is not a number",
                one.replace(
                    "<Timestamp>1700000000</Timestamp>",
                    "<Timestamp>4294967296</Timestamp>",
                ),
            ),
            (
                "a flag that is not a flag",
                one.replace(
                    "<HasAttachment>False</HasAttachment>",
                    "<HasAttachment>1</HasAttachment>",
                ),
            ),
            (
                "an id that is not an id",
                one.replace(
                    &format!("<NoticeID>{}</NoticeID>", pin_id(0xa1)),
                    "<NoticeID>broken</NoticeID>",
                ),
            ),
            (
                "a byte past a byte",
                one.replace(
                    "<AttachmentType>0</AttachmentType>",
                    "<AttachmentType>256</AttachmentType>",
                ),
            ),
            (
                "a notice name that is not there",
                one.replace("<AttachmentName></AttachmentName>", ""),
            ),
            (
                "a group that is not there",
                one.replace(&format!("<GroupID>{east}</GroupID>"), ""),
            ),
        ] {
            assert!(
                parse_notice_info(&rows(&spoiled)).is_err(),
                "{name} was read as a default"
            );
        }

        let group = recorded("notices group");
        let entries = rows(&group);
        assert_eq!(parse_notice_rows(&entries).unwrap().len(), 2);
        // 700's cast of an entry that is not a dictionary. No recorded step
        // carries one, because `BuildXmlResponse` never writes one, so the
        // reply is synthetic and the shape is the parser's own.
        let cast = ferroan_http::parse_xml_response(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"><n-0>text</n-0></RESULT></ServerResponse>",
        )
        .unwrap();
        let Some(Field::Map(cast_rows)) = cast.get("RESULT") else {
            panic!("the synthetic reply carries no record");
        };
        assert!(matches!(
            parse_notice_rows(cast_rows),
            Err(GridError::InvalidReply)
        ));
        // One key missing from an entry that is a dictionary.
        let mut spoiled = entries.clone();
        if let Some(Field::Map(row)) = spoiled.get_mut("n-1") {
            row.shift_remove("AttachmentType");
        }
        assert!(
            matches!(parse_notice_rows(&spoiled), Err(GridError::InvalidReply)),
            "an entry with no AttachmentType was read as a default"
        );
    }

    /// The wall-clock second, as `Util.UnixTimeSinceEpoch` gives it.
    fn clock() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    /// The rows one statement matches, read over a second connection so the
    /// read cannot consume them, as `hg_arrival.rs`'s probe does.
    async fn stored_count(db: &std::path::Path, sql: &str) -> i64 {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(db)
                    .create_if_missing(false),
            )
            .await
            .unwrap();
        let (count,) = sqlx::query_as::<_, (i64,)>(sql)
            .fetch_one(&pool)
            .await
            .unwrap();
        ferroan_db::close_sqlx_pool(&pool).await;
        count
    }

    /// Q751's three list reads on the remote arm, each against the recorded
    /// reply of the step named in its comment: the member list from
    /// `members member requester`, the roles an avatar holds from `agent roles`
    /// and one member's view of one group from `membership one`. The
    /// expectations are transcribed from `fixtures/groups/service.json`, whose
    /// ids and texts are the seed's, and not from a Ferroan round trip. The
    /// bodies are the connector's own field order with `METHOD` last
    /// (`GroupsServiceRemoteConnector.cs` 273-299, 499-525 and 224-243), which
    /// is not the order the oracle posts: its cases are the handler's inputs and
    /// are hand-written with `METHOD` first.
    ///
    /// The visibility rule at `GroupsService.cs` 326-330 is the service's and
    /// `members outsider` records its answer — the same five rows with every
    /// title blank — so this asserts only that the region reads the nine fields
    /// a reply carries. The third row's negative contribution and the fifth's
    /// powers mask above `u32` are the two a narrowing read would lose.
    #[tokio::test]
    async fn the_member_list_and_the_two_role_reads_post_their_keys() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let member = pin_id(1);
        let members = recorded("members member requester");
        let roles = recorded("agent roles");
        let membership = recorded("membership one");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("GETGROUPMEMBERS") {
                members.clone()
            } else if body.contains("GETAGENTROLES") {
                roles.clone()
            } else {
                membership.clone()
            }
        })
        .await;

        let listed = client.group_members(member, east).await.unwrap();
        assert_eq!(listed.len(), 5);
        assert_eq!(
            listed[0],
            MemberRecord {
                accept_notices: true,
                access_token: String::new(),
                agent_id: member.to_string(),
                agent_powers: 140737521909768,
                contribution: 5,
                is_owner: false,
                list_in_profile: true,
                online_status: "Online".to_owned(),
                title: "Member".to_owned(),
            }
        );
        assert_eq!(
            listed[1],
            MemberRecord {
                accept_notices: true,
                access_token: String::new(),
                agent_id: owner.to_string(),
                agent_powers: u64::MAX,
                contribution: 0,
                is_owner: true,
                list_in_profile: false,
                online_status: "unknown".to_owned(),
                title: "Owner".to_owned(),
            }
        );
        assert_eq!(listed[2].contribution, -3);
        assert_eq!(listed[2].online_status, "11/14/2023");
        assert_eq!(listed[2].title, "Officer");
        assert_eq!(listed[4].agent_powers, 2251799813685256);
        assert_eq!(listed[4].title, "Ban manager");

        let held = client
            .agent_group_roles(member, &member.to_string(), east)
            .await
            .unwrap();
        assert_eq!(held.len(), 3);
        assert_eq!(
            held[0],
            RoleRecord {
                description: String::new(),
                members: 0,
                name: "Everyone".to_owned(),
                powers: 8,
                role_id: Uuid::nil(),
                title: "Member".to_owned(),
            }
        );
        assert_eq!(held[1].name, "Land");
        assert_eq!(held[2].name, "Public");
        assert_eq!(held[2].powers, 140737488355328);
        assert_eq!(held[2].role_id, pin_id(0x30));

        let one = client
            .group_membership(member, &member.to_string(), east)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            one,
            MembershipRecord {
                accept_notices: true,
                access_token: String::new(),
                active: true,
                active_role: Uuid::nil(),
                allow_publish: false,
                charter: "The East charter".to_owned(),
                contribution: 5,
                founder_id: owner,
                group_id: east,
                group_name: "East".to_owned(),
                group_picture: pin_id(0xb2),
                group_powers: 140737521909768,
                group_title: "Member".to_owned(),
                list_in_profile: true,
                mature_publish: false,
                membership_fee: 500,
                open_enrollment: true,
                show_in_list: true,
            }
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 3);
        assert_eq!(
            posts[0],
            format!("GroupID={east}&RequestingAgentID={member}&METHOD=GETGROUPMEMBERS")
        );
        assert_eq!(
            posts[1],
            format!(
                "AgentID={member}&GroupID={east}&RequestingAgentID={member}&METHOD=GETAGENTROLES"
            )
        );
        assert_eq!(
            posts[2],
            format!(
                "AgentID={member}&GroupID={east}&RequestingAgentID={member}&METHOD=GETMEMBERSHIP"
            )
        );
        task.abort();
    }

    /// The one key `GetMembership` inserts conditionally: `GroupID` is posted
    /// only when it is not the zero id
    /// (`GroupsServiceRemoteConnector.cs` 228-229), so a nil group posts no
    /// `GroupID` key at all rather than an empty one last, and
    /// `HandleGetMembership` then answers the active membership (407-414) — the
    /// read `active_membership` makes with `ALL` absent. The two replies below
    /// are recorded: `membership none` for an id no row carries, whose
    /// `NullResult` names the miss, and `membership bad group`, which is the
    /// dispatcher's `catch` (188) answering `new UUID("nope")` throwing at 399
    /// as `REASON=Unknown method`. The region posts a `Uuid` and so cannot post
    /// that text, but it reads that reply the way the pin's connector reads it —
    /// `ret["RESULT"].ToString() == "NULL"` at 239-240 — as no membership and
    /// not as an error.
    #[tokio::test]
    async fn a_nil_group_posts_no_group_id_and_an_unknown_method_is_no_membership() {
        let member = pin_id(1);
        let east = pin_id(10);
        let requester = pin_id(0xff_ffff);
        let none = recorded("membership none");
        let unknown = recorded("membership bad group");
        // The two posts differ by the one conditional key, so the body alone
        // tells them apart and the closure needs no state of its own.
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("GroupID=") {
                unknown.clone()
            } else {
                none.clone()
            }
        })
        .await;

        let member_text = member.to_string();
        assert!(
            client
                .group_membership(requester, &member_text, Uuid::nil())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            client
                .group_membership(requester, &member_text, east)
                .await
                .unwrap()
                .is_none()
        );

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 2);
        assert_eq!(
            posts[0],
            format!("AgentID={member}&RequestingAgentID={requester}&METHOD=GETMEMBERSHIP")
        );
        assert!(
            !posts[0].contains("GroupID"),
            "a nil group posts no GroupID key: {}",
            posts[0]
        );
        assert_eq!(
            posts[1],
            format!(
                "AgentID={member}&GroupID={east}&RequestingAgentID={requester}&METHOD=GETMEMBERSHIP"
            )
        );
        task.abort();
    }

    /// `AddAgentToGroup` on the remote arm, whose four reply shapes are not the
    /// three `result_rows` merges. The first three are recorded: the membership
    /// map of `addagent owner adds newbie with role and token`, which the pin
    /// parses at 211 and the cache wrapper turns into the contract's true
    /// (`RemoteConnectorCacheWrapper.cs` 241-243); the `NULL` and `REASON` of
    /// `addagent banned`, the service's own text at `GroupsService.cs` 505,
    /// read by the unguarded index at 207; and the `<ServerResponse />` of
    /// `setactive role no key`, which carries no `RESULT` key and so answers the
    /// second null at 202-203 with no reason. The fourth is synthetic: a
    /// `RESULT` that is neither a map nor `NULL` is the cast at 211, which the
    /// pin throws, and no recorded step carries one because every refusal the
    /// handler answers goes through `NullResult` (931-935) and writes both keys.
    /// The region refuses it rather than answering false.
    #[tokio::test]
    async fn the_add_reads_the_four_reply_shapes_and_posts_the_five_keys() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let role = pin_id(0x10);
        let token = pin_id(0xbb);
        // The four calls differ by the agent alone, so the body tells the stub
        // which of the four replies to answer and the stub keeps no state. The
        // first two are the recorded steps' own ids.
        let newbie = pin_id(0xc1);
        let banned_agent = pin_id(5);
        let hollow = pin_id(0xc8);
        let stranger = pin_id(0xcb);
        let stored = recorded("addagent owner adds newbie with role and token");
        let refused = recorded("addagent banned");
        let empty = "<?xml version=\"1.0\"?><ServerResponse />".to_owned();
        let not_a_membership =
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>true</RESULT></ServerResponse>"
                .to_owned();
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains(&newbie.to_string()) {
                stored.clone()
            } else if body.contains(&banned_agent.to_string()) {
                refused.clone()
            } else if body.contains(&hollow.to_string()) {
                empty.clone()
            } else {
                not_a_membership.clone()
            }
        })
        .await;

        // 211: the map the pin parses into a `GroupMembershipData`, which the
        // cache wrapper turns into the contract's true.
        assert_eq!(
            client
                .add_agent_to_group(owner, &newbie.to_string(), east, role, &token.to_string())
                .await
                .unwrap(),
            (true, String::new())
        );
        // 205-209: a `RESULT` that is `NULL` is false and the `REASON` beside
        // it, read by the unguarded index at 207.
        assert_eq!(
            client
                .add_agent_to_group(owner, &banned_agent.to_string(), east, role, "")
                .await
                .unwrap(),
            (false, "You are banned from this group".to_owned())
        );
        // 202-203: a reply with no `RESULT` key at all — the recorded
        // `setactive role no key` shape, `<ServerResponse />` — is false and no
        // reason, a different null from the one above, which is why this call
        // does not go through `result_rows`. A zero-length body is the pin's
        // `ret == null` (720-721) and the region's parser answers it the same
        // empty map (`xml.rs` 82-84), so both nulls land on this one arm.
        assert_eq!(
            client
                .add_agent_to_group(owner, &hollow.to_string(), east, role, "")
                .await
                .unwrap(),
            (false, String::new())
        );
        // 211 again: a `RESULT` that is neither a map nor `NULL` is the cast the
        // pin throws, and the region refuses it rather than answering false.
        assert!(matches!(
            client
                .add_agent_to_group(owner, &stranger.to_string(), east, role, "")
                .await,
            Err(GridError::InvalidReply)
        ));

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 4);
        assert_eq!(
            posts[0],
            format!(
                "AgentID={newbie}&GroupID={east}&RoleID={role}&RequestingAgentID={owner}&AccessToken={token}&METHOD=ADDAGENTTOGROUP"
            )
        );
        // The optional `AccessToken` key is posted whichever way it goes, and
        // an empty text takes no `=` (`query.rs` 391-394, the pin's 405-409).
        assert_eq!(
            posts[1],
            format!(
                "AgentID={banned_agent}&GroupID={east}&RoleID={role}&RequestingAgentID={owner}&AccessToken&METHOD=ADDAGENTTOGROUP"
            )
        );
        assert!(posts[2].starts_with(&format!("AgentID={hollow}&")));
        assert!(posts[3].starts_with(&format!("AgentID={stranger}&")));
        task.abort();
    }

    /// The acted-on agent goes to the wire as the text it was handed and not as
    /// a `Uuid`, which is what lets the region post a principal id:
    /// `GroupsServiceRemoteConnector.cs` 192, 218, 227, 456, 504, 530, 552,
    /// 564, 578, 600 and 621 each add `AgentID` or the principal to the request
    /// without parsing it, and the handler's own `new UUID` (399) is the only
    /// place that reads it back as one. `invite uui add` records the shape —
    /// an id, a realm url and a credential separated by semicolons — and the
    /// region posts it url-encoded whole, as the pin's `UrlEncode` would.
    #[tokio::test]
    async fn the_acted_on_agent_is_posted_as_the_text_it_was_handed() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let role = pin_id(0x10);
        // The text `invite uui add` posts as `AgentID`, verbatim from the fixture.
        let uui = "00000000-0000-4000-8000-0000000000ca;http://grid.example/;CA";
        // The reply only has to be the membership map, so this reuses the
        // recorded one and the assertion below is about the body alone.
        let stored = recorded("addagent owner adds newbie with role and token");
        let (client, posts, task) = stub_robust(move |_| stored.clone()).await;

        assert_eq!(
            client
                .add_agent_to_group(owner, uui, east, role, "")
                .await
                .unwrap(),
            (true, String::new())
        );
        let posts = posts.lock().unwrap();
        assert_eq!(
            posts[0],
            "AgentID=00000000-0000-4000-8000-0000000000ca%3bhttp%3a%2f%2fgrid.example%2f%3bCA\
             &GroupID=00000000-0000-4000-8000-00000000000a&RoleID=00000000-0000-4000-8000-000000000010\
             &RequestingAgentID=00000000-0000-4000-8000-000000000002&AccessToken&METHOD=ADDAGENTTOGROUP"
        );
        task.abort();
    }

    /// The seven calls whose reply the pin's connector discards, on the remote
    /// arm: `RemoveAgentFromGroup` (215-222), the two role writes (453-474,
    /// 476-497), the two active-group writes (527-547, 549-559),
    /// `UpdateMembership` (561-570) and `RemoveAgentToGroupInvite` (617-625).
    /// Each posts the connector's own field order with `METHOD` last, and each
    /// answers nothing, because the interface is void for all seven
    /// (`IGroupsServicesConnector.cs` 50, 61-62, 65, 68-69) and both modules
    /// drop what the connector returns. So the stub answers one recorded
    /// refusal to every one and the assertion is that all seven still answer
    /// `Ok`: a call that read the reply would refuse here, and reading one
    /// would make the region stricter than the pin on a refusal the wire cannot
    /// express — `HandleAgentRole` always writes `success.ToString()` (667) and
    /// never a `NullResult`, and `HandleSetActive` answers a refusal
    /// `NullResult("Internal error")` (731) while an unknown `OP` answers an
    /// empty `<ServerResponse />` (748), neither of which the void contract can
    /// carry. The two flags go as `bool.ToString()`, which is capitol-case
    /// `True` and `False` and not Rust's lower case (566-567).
    #[tokio::test]
    async fn the_seven_writes_post_their_keys_and_read_no_reply() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let member = pin_id(1);
        let role = pin_id(0x10);
        let invite = pin_id(0xe6);
        let refusal = recorded("addagent banned");
        let (client, posts, task) = stub_robust(move |_| refusal.clone()).await;
        let agent = member.to_string();

        // Each `unwrap` is the assertion: the reply is a refusal and the call
        // answers `Ok(())` whatever it says.
        client
            .remove_agent_from_group(owner, &agent, east)
            .await
            .unwrap();
        client
            .add_agent_to_group_role(owner, &agent, east, role)
            .await
            .unwrap();
        client
            .remove_agent_from_group_role(owner, &agent, east, role)
            .await
            .unwrap();
        client
            .set_agent_active_group(owner, &agent, east)
            .await
            .unwrap();
        client
            .set_agent_active_group_role(owner, &agent, east, role)
            .await
            .unwrap();
        client
            .update_membership(owner, &agent, east, true, false)
            .await
            .unwrap();
        client
            .remove_agent_to_group_invite(owner, invite)
            .await
            .unwrap();

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 7);
        assert_eq!(
            posts[0],
            format!(
                "AgentID={member}&GroupID={east}&RequestingAgentID={owner}&METHOD=REMOVEAGENTFROMGROUP"
            )
        );
        assert_eq!(
            posts[1],
            format!(
                "AgentID={member}&GroupID={east}&RoleID={role}&RequestingAgentID={owner}&OP=ADD&METHOD=AGENTROLE"
            )
        );
        assert_eq!(
            posts[2],
            format!(
                "AgentID={member}&GroupID={east}&RoleID={role}&RequestingAgentID={owner}&OP=DELETE&METHOD=AGENTROLE"
            )
        );
        assert_eq!(
            posts[3],
            format!(
                "AgentID={member}&GroupID={east}&RequestingAgentID={owner}&OP=GROUP&METHOD=SETACTIVE"
            )
        );
        assert_eq!(
            posts[4],
            format!(
                "AgentID={member}&GroupID={east}&RoleID={role}&RequestingAgentID={owner}&OP=ROLE&METHOD=SETACTIVE"
            )
        );
        assert_eq!(
            posts[5],
            format!(
                "AgentID={member}&GroupID={east}&AcceptNotices=True&ListInProfile=False&RequestingAgentID={owner}&METHOD=UPDATEMEMBERSHIP"
            )
        );
        assert_eq!(
            posts[6],
            format!("InviteID={invite}&RequestingAgentID={owner}&OP=DELETE&METHOD=INVITE")
        );
        task.abort();
    }

    /// The three `INVITE` calls, which are the only three that share one
    /// `METHOD` and are told apart by `OP`. `AddAgentToGroupInvite` (572-594)
    /// is the one read whose comparison is case-insensitive — `.ToLower() !=
    /// "true"` at 590, under the connector's own comment that the `RESULT` "may
    /// return NULL" — and the recorded reply is capitol-case `True`, so the two
    /// recorded answers `True` and `False` already prove the lower-casing.
    /// `GetAgentToGroupInvite` (596-615) reads the four keys
    /// `GroupsDataUtils.GroupInviteInfo` takes unguarded (439-452), and
    /// `HandleInvite` answers a miss with a bare `RESULT="NULL"` and no
    /// `REASON` (811), unlike the `NullResult` every other refusal carries.
    /// `RemoveAgentToGroupInvite` posts `OP=DELETE` and reads nothing, and
    /// `HandleInvite` answers a delete `RESULT="true"` whatever the withdraw did
    /// (800), so the invite's standing is read back through the middle call.
    #[tokio::test]
    async fn the_invite_trio_posts_its_keys_and_reads_the_four_key_row() {
        let east = pin_id(10);
        let owner = pin_id(2);
        let invitee = pin_id(0xc2);
        // The role `invite get` records for the invite it answers, so the write
        // and the read-back are one story.
        let role = pin_id(0x30);
        let first = pin_id(0xe1);
        let second = pin_id(0xe3);
        let held = pin_id(0xe6);
        let gone = pin_id(0xe9);
        let first_text = first.to_string();
        let gone_text = gone.to_string();
        let stored = recorded("invite get");
        let absent = recorded("invite get missing");
        let accepted = recorded("invite add by owner");
        let refused = recorded("invite add banned");
        let (client, posts, task) = stub_robust(move |body| {
            if body.contains("OP=ADD") {
                if body.contains(&first_text) {
                    accepted.clone()
                } else {
                    refused.clone()
                }
            } else if body.contains(&gone_text) {
                absent.clone()
            } else {
                stored.clone()
            }
        })
        .await;
        let invitee_text = invitee.to_string();

        assert!(
            client
                .add_agent_to_group_invite(owner, first, east, role, &invitee_text)
                .await
                .unwrap()
        );
        assert!(
            !client
                .add_agent_to_group_invite(owner, second, east, role, &invitee_text)
                .await
                .unwrap()
        );
        assert_eq!(
            client.agent_to_group_invite(owner, held).await.unwrap(),
            Some(InviteInfo {
                invite_id: held,
                group_id: east,
                role_id: role,
                agent_id: invitee_text,
            })
        );
        assert!(
            client
                .agent_to_group_invite(owner, gone)
                .await
                .unwrap()
                .is_none()
        );
        client
            .remove_agent_to_group_invite(owner, held)
            .await
            .unwrap();

        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 5);
        assert_eq!(
            posts[0],
            format!(
                "InviteID={first}&GroupID={east}&RoleID={role}&AgentID={invitee}&RequestingAgentID={owner}&OP=ADD&METHOD=INVITE"
            )
        );
        assert_eq!(
            posts[1],
            format!(
                "InviteID={second}&GroupID={east}&RoleID={role}&AgentID={invitee}&RequestingAgentID={owner}&OP=ADD&METHOD=INVITE"
            )
        );
        assert_eq!(
            posts[2],
            format!("InviteID={held}&RequestingAgentID={owner}&OP=GET&METHOD=INVITE")
        );
        assert_eq!(
            posts[3],
            format!("InviteID={gone}&RequestingAgentID={owner}&OP=GET&METHOD=INVITE")
        );
        assert_eq!(
            posts[4],
            format!("InviteID={held}&RequestingAgentID={owner}&OP=DELETE&METHOD=INVITE")
        );
        task.abort();
    }

    /// The ban and the notice calls over the seeded store, on the local arm.
    /// The seed carries neither a ban nor a notice, so the test adds the rows
    /// it needs: a role whose only bit is `GroupBanAccess` held by an agent who
    /// owns nothing, a member to ban and to keep, and a pending invitation for
    /// that member. The expectations are `GetGroupBans` (1269-1277),
    /// `BanAgents` (1284-1325), `UnbanAgents` (1328-1339), `AddGroupNotice`
    /// (884-895) through `_AddNotice` (1138-1159), `GetGroupNotice` (897-905)
    /// and `GetGroupNotices` (907-922), each read through the module that
    /// passes it (`GroupsServiceLocalConnectorModule.cs` 235-246, 303-329).
    #[tokio::test]
    async fn the_local_ban_and_notice_calls_follow_the_pin() {
        use ferroan_services::groups::GROUP_BAN_ACCESS;
        let (scratch, db, client) = seeded_local().await;
        let east = Uuid::from_u128(10);
        let west = Uuid::from_u128(11);
        let owner = Uuid::from_u128(2);
        let member = Uuid::from_u128(1);
        let manager = Uuid::from_u128(7);
        let target = Uuid::from_u128(5);
        let invite = Uuid::from_u128(0xe8);
        let everyone = Uuid::nil();
        let managers = Uuid::from_u128(0x30);
        let plain = Uuid::from_u128(0xf1);
        let attached = Uuid::from_u128(0xf2);
        let item = Uuid::from_u128(0xb2);
        let holder = Uuid::from_u128(0xc1);

        apply_sql(
            &db,
            &format!(
                "INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers) VALUES
                   ('{east}','{managers}','Managers','Ban Managers',{GROUP_BAN_ACCESS});
                 INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID) VALUES
                   ('{east}','{manager}','{managers}'),
                   ('{east}','{target}','{everyone}');
                 INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) VALUES
                   ('{east}','{managers}','{manager}'),
                   ('{east}','{everyone}','{target}');
                 INSERT INTO os_groups_invites(InviteID,GroupID,RoleID,PrincipalID) VALUES
                   ('{invite}','{east}','{everyone}','{target}');"
            ),
        )
        .await;

        // The list is null for one who may not manage bans and empty for one who
        // may, over a group that holds none (1269-1277).
        assert!(client.group_bans(member, east).await.unwrap().is_none());
        assert_eq!(
            client.group_bans(owner, east).await.unwrap(),
            Some(Vec::new())
        );
        assert_eq!(
            client.group_bans(manager, east).await.unwrap(),
            Some(Vec::new())
        );

        // A refusal by power answers false and stores nothing (1288-1293).
        assert!(
            !client
                .change_group_bans(member, east, true, &[target.to_string()])
                .await
                .unwrap()
        );
        assert_eq!(
            client.group_bans(owner, east).await.unwrap(),
            Some(Vec::new())
        );
        // Never oneself, never an owner (1297-1302): the owner cannot ban the
        // founder who is the owner, and the manager — who holds the bit and
        // owns nothing — cannot ban the owner either.
        assert!(
            !client
                .change_group_bans(owner, east, true, &[owner.to_string()])
                .await
                .unwrap()
        );
        assert!(
            !client
                .change_group_bans(manager, east, true, &[owner.to_string()])
                .await
                .unwrap()
        );

        let before = clock();
        assert!(
            client
                .change_group_bans(manager, east, true, &[target.to_string()])
                .await
                .unwrap()
        );
        let after = clock();
        let bans = client.group_bans(owner, east).await.unwrap().unwrap();
        assert_eq!(bans.len(), 1);
        assert_eq!(bans[0].agent_id, target.to_string());
        let stored = u64::try_from(bans[0].ban_time).expect("the stored second");
        assert!(
            (before..=after).contains(&stored),
            "the ban carries the wall-clock second, not {stored}"
        );

        // A second ban of the same avatar changes nothing (1301-1302). The
        // pin's fold is inside one call — `Distinct(StringComparer.OrdinalIgnoreCase)`
        // (1297) keeps the first spelling — and the fixture's `ban case distinct`
        // step records it, its ban dump compared row for row by
        // `sqlite_groups_http_matches_pin10`. Across calls nothing folds:
        // `Distinct` runs per call, and the store compares `PrincipalID` as the
        // text it is (`SQLiteGroupsData.cs` 192-196), so a differently spelled
        // id is a different avatar to a second call.
        assert!(
            !client
                .change_group_bans(manager, east, true, &[target.to_string()])
                .await
                .unwrap()
        );
        assert_eq!(
            client.group_bans(owner, east).await.unwrap().unwrap().len(),
            1
        );

        // The ban withdrew the pending invitation (1320-1322). No read of the
        // region's carries an invitation, so the row is the witness.
        assert_eq!(
            stored_count(
                &db,
                &format!(
                    "SELECT COUNT(*) FROM os_groups_invites WHERE GroupID='{east}' AND InviteID='{invite}'"
                ),
            )
            .await,
            0,
            "the ban left the pending invitation in place"
        );

        // A banned member stays a member until the viewer ejects it: the
        // membership row, the role row it holds and the membership the region
        // reads all survive the ban. What refuses is the join, which is
        // `AddAgentToGroup` and not this row (step `addagent banned`).
        let stayed = client.memberships(target).await.unwrap();
        assert_eq!(stayed, BTreeMap::from([(east, 8)]));
        assert_eq!(
            stored_count(
                &db,
                &format!(
                    "SELECT COUNT(*) FROM os_groups_membership WHERE GroupID='{east}' AND PrincipalID='{target}'"
                ),
            )
            .await,
            1
        );
        assert_eq!(
            stored_count(
                &db,
                &format!(
                    "SELECT COUNT(*) FROM os_groups_rolemembership WHERE GroupID='{east}' AND PrincipalID='{target}'"
                ),
            )
            .await,
            1
        );

        // The lift. Every named agent is lifted, with no distinct pass and no
        // owner test (1328-1339), so lifting one who is not banned answers
        // false, and the member is still a member afterwards.
        assert!(
            client
                .change_group_bans(manager, east, false, &[target.to_string()])
                .await
                .unwrap()
        );
        assert!(
            !client
                .change_group_bans(manager, east, false, &[target.to_string()])
                .await
                .unwrap()
        );
        assert_eq!(
            client.group_bans(owner, east).await.unwrap(),
            Some(Vec::new())
        );
        assert_eq!(client.memberships(target).await.unwrap(), stayed);

        // The notice. A member holds no `SendNotices` and is refused
        // (884-895); the owner holds every power and stores it.
        assert!(
            !client
                .add_group_notice(
                    member,
                    east,
                    plain,
                    "Ann",
                    "New notice",
                    "first line\nsecond",
                    false,
                    0,
                    "",
                    Uuid::nil(),
                    "",
                )
                .await
                .unwrap()
        );
        assert!(client.group_notices(member, east).await.unwrap().is_empty());

        let before = clock();
        assert!(
            client
                .add_group_notice(
                    owner,
                    east,
                    plain,
                    "Ann",
                    "New notice",
                    "first line\nsecond",
                    false,
                    0,
                    "",
                    Uuid::nil(),
                    "",
                )
                .await
                .unwrap()
        );
        let after = clock();
        // `GetGroupNotice` has no permission test at all (897-905), so the
        // member reads it back, and the message is on this read alone.
        let read = client.group_notice(member, plain).await.unwrap().unwrap();
        assert_eq!(read.group_id, east);
        assert_eq!(read.message, "first line\nsecond");
        assert_eq!(read.record.notice_id, plain);
        assert_eq!(read.record.from_name, "Ann");
        assert_eq!(read.record.subject, "New notice");
        assert!(!read.record.has_attachment);
        assert_eq!(read.record.attachment_item_id, Uuid::nil());
        assert!(read.record.attachment_name.is_empty());
        assert_eq!(read.record.attachment_type, 0);
        assert!(read.record.attachment_owner_id.is_empty());
        let timestamp = u64::from(read.record.timestamp);
        assert!(
            (before..=after).contains(&timestamp),
            "the notice carries the wall-clock second, not {timestamp}"
        );
        assert!(
            client
                .group_notice(member, Uuid::from_u128(99))
                .await
                .unwrap()
                .is_none()
        );

        // The list carries the nine fields and no message (1198-1216), and a
        // group with no notice is an empty list (907-922).
        let listed = client.group_notices(member, east).await.unwrap();
        assert_eq!(listed, vec![read.record.clone()]);
        assert!(client.group_notices(member, west).await.unwrap().is_empty());

        // The attachment. The four fields are stored and read back only when
        // the notice has one (1149-1155, 1206-1212), and the defaults survive
        // on the one that does not.
        assert!(
            client
                .add_group_notice(
                    owner,
                    east,
                    attached,
                    "Bob",
                    "With a file",
                    "see attached",
                    true,
                    3,
                    "notes.txt",
                    item,
                    &holder.to_string(),
                )
                .await
                .unwrap()
        );
        let read = client.group_notice(owner, attached).await.unwrap().unwrap();
        assert!(read.record.has_attachment);
        assert_eq!(read.record.attachment_item_id, item);
        assert_eq!(read.record.attachment_name, "notes.txt");
        assert_eq!(read.record.attachment_type, 3);
        assert_eq!(read.record.attachment_owner_id, holder.to_string());
        assert_eq!(read.message, "see attached");
        let mut listed = client.group_notices(owner, east).await.unwrap();
        assert_eq!(listed.len(), 2);
        listed.sort_by_key(|record| record.notice_id);
        assert_eq!(listed[0].notice_id, plain);
        assert!(!listed[0].has_attachment);
        assert_eq!(listed[0].attachment_item_id, Uuid::nil());
        assert_eq!(listed[1].notice_id, attached);
        assert!(listed[1].has_attachment);
        assert_eq!(listed[1].attachment_item_id, item);
        assert_eq!(listed[1].attachment_name, "notes.txt");
        assert_eq!(listed[1].attachment_type, 3);
        assert_eq!(listed[1].attachment_owner_id, holder.to_string());

        client.close().await;
        scratch.dir.assert_removed();
    }

    /// The five calls with no connector answer the empty shape the pin's own
    /// reads answer for a reply with no body: no list, a false, no notice and
    /// no notices. A call that fails outright is not that case — the pin's
    /// `MakeRequest` throws on a failure (`GroupsServiceRemoteConnector.cs`
    /// 709-727, `WebUtil.cs` 1278), and all five propagate the error here —
    /// so neither answers a failure with an empty shape. An unopened local
    /// service is the one case that must not pretend to have called, and
    /// `a_read_before_the_open_answers_loudly` carries it.
    #[tokio::test]
    async fn the_five_new_calls_answer_the_empty_shape_with_no_connector() {
        let client = GroupsClient::default();
        assert!(
            client
                .group_bans(Uuid::nil(), Uuid::nil())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            !client
                .change_group_bans(Uuid::nil(), Uuid::nil(), true, &["x".to_owned()])
                .await
                .unwrap()
        );
        assert!(
            !client
                .add_group_notice(
                    Uuid::nil(),
                    Uuid::nil(),
                    Uuid::nil(),
                    "",
                    "",
                    "",
                    false,
                    0,
                    "",
                    Uuid::nil(),
                    "",
                )
                .await
                .unwrap()
        );
        assert!(
            client
                .group_notice(Uuid::nil(), Uuid::nil())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            client
                .group_notices(Uuid::nil(), Uuid::nil())
                .await
                .unwrap()
                .is_empty()
        );
    }

    /// Q751's thirteen over the seeded store, on the local arm, in the
    /// interface's own order. The seed (`fixtures/group-memberships/seed.sql`)
    /// carries East and West, three roles in East and one in West, two members
    /// in East and one in West, and no ban and no invitation; the membership
    /// rows name neither flag, so both carry the pin's DDL default of `'1'`. The
    /// test adds the one role and the one invitation it needs, and takes the
    /// stored row as the witness for the seven writes the
    /// interface declares `void`, as `the_local_ban_and_notice_calls_follow_the_pin`
    /// does. The six refusals by power the row asks for are an add (1193-1205),
    /// an invite (1272-1284), a role assignment (1366-1375), a role removal
    /// (1412-1421), an eject (1227-1234) and an invitation withdrawal
    /// (1336-1347); beside them are the four the seed reaches without a power —
    /// no such group (1155-1157), no such role (1159-1161), a closed enrollment
    /// (1179-1192) and an invitee already a member (1260-1268).
    ///
    /// The expectations are `GetGroupMembers` (302-380), `AddAgentToGroup`
    /// (484-535), `RemoveAgentFromGroup` (537-553), `AddAgentToGroupInvite`
    /// (555-589), `GetAgentToGroupInvite` (591-605), `RemoveAgentToGroupInvite`
    /// (607-620), `AddAgentToGroupRole` (631-652), `RemoveAgentFromGroupRole`
    /// (654-697), `GetAgentGroupRoles` (699-724), `SetAgentActiveGroup`
    /// (726-746), `SetAgentActiveGroupRole` (845-863), `UpdateMembership`
    /// (865-882) and `GetAgentGroupMembership` (758-780), each passed through by
    /// the module that answers the contract
    /// (`GroupsServiceLocalConnectorModule.cs` 175-185, 220-233, 248-276 and
    /// 283-296). The group's own defaults — an empty `Charter`, a zero fee and
    /// every flag zero — are the pin's DDL
    /// (`Source/OpenSim.Data.SQLite/Resources/os_groups_Store.migrations` 8-23)
    /// and not a value read back from this store.
    #[tokio::test]
    async fn the_thirteen_calls_follow_the_pin() {
        let (scratch, db, client) = seeded_local().await;
        let east = Uuid::from_u128(10);
        let west = Uuid::from_u128(11);
        let owner = Uuid::from_u128(2);
        let member = Uuid::from_u128(1);
        let outsider = Uuid::from_u128(0xc8);
        let newbie = Uuid::from_u128(0xc1);
        let invitee = Uuid::from_u128(0xc2);
        let land = Uuid::from_u128(0x10);
        let managers = Uuid::from_u128(0xd0);
        let everyone = Uuid::nil();
        let invite = Uuid::from_u128(0xea);
        let absent = Uuid::from_u128(0xe9);
        let no_such_role = Uuid::from_u128(0xd9);
        let no_such_group = Uuid::from_u128(0xff);
        let token = Uuid::from_u128(0xbb).to_string();
        let (owner_text, member_text, outsider_text, newbie_text, invitee_text) = (
            owner.to_string(),
            member.to_string(),
            outsider.to_string(),
            newbie.to_string(),
            invitee.to_string(),
        );

        // The one role the seed does not carry, which no power in the seed holds
        // and which no one holds until step 8 gives it to the newbie.
        apply_sql(
            &db,
            &format!(
                "INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers)
                 VALUES ('{east}','{managers}','Managers','Managers',0);"
            ),
        )
        .await;

        // 1. `GetGroupMembers` (302-380). East holds two members: the owner
        // holds the role the group names, so `powers_of` (150-164) answers
        // every power and `is_owner` is true, and the member holds Everyone and
        // Land, whose powers are 8 and 1<<25. The seed names neither flag in its
        // membership rows, so both carry the pin's DDL default of `'1'`
        // (`os_groups_Store.migrations` 30-31) and both answer true (485-493);
        // the method never assigns an access token.
        let listed = client.group_members(member, east).await.unwrap();
        assert_eq!(listed.len(), 2);
        let row = |id: &str| {
            listed
                .iter()
                .find(|entry| entry.agent_id == id)
                .expect("the seeded row")
        };
        assert_eq!(row(&owner_text).title, "Owner");
        assert_eq!(row(&owner_text).agent_powers, u64::MAX);
        assert!(row(&owner_text).is_owner);
        assert_eq!(row(&member_text).title, "Member");
        assert_eq!(row(&member_text).agent_powers, 8 | (1 << 25));
        assert!(!row(&member_text).is_owner);
        assert!(row(&owner_text).accept_notices);
        assert!(row(&owner_text).list_in_profile);
        assert!(listed.iter().all(|entry| entry.access_token.is_empty()));

        // An outsider's request filters the titles (326-330 through 429-437):
        // no role in the seed carries `MEMBER_VISIBLE` (1<<47), so every title
        // blanks and neither the powers nor the owner flag does — the step
        // `members outsider` records. A group with no row answers an empty list
        // (308-310).
        let seen = client.group_members(outsider, east).await.unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen.iter().all(|entry| entry.title.is_empty()));
        assert!(seen.iter().any(|entry| entry.is_owner));
        assert_eq!(
            seen.iter()
                .find(|entry| entry.agent_id == owner_text)
                .map(|entry| entry.agent_powers),
            Some(u64::MAX)
        );
        assert!(
            client
                .group_members(member, no_such_group)
                .await
                .unwrap()
                .is_empty()
        );

        // 2. `AddAgentToGroup` (484-535): the four refusals the seed reaches,
        // then the one the owner may make. The member of East holds bits 3 and
        // 25 and neither `INVITE` (1<<1) nor `ASSIGN_MEMBER` (1<<8).
        assert_eq!(
            client
                .add_agent_to_group(owner, &outsider_text, no_such_group, everyone, "")
                .await
                .unwrap(),
            (false, "No such group".to_owned())
        );
        assert_eq!(
            client
                .add_agent_to_group(owner, &outsider_text, east, no_such_role, "")
                .await
                .unwrap(),
            (false, "No such role".to_owned())
        );
        assert_eq!(
            client
                .add_agent_to_group(member, &outsider_text, east, everyone, "")
                .await
                .unwrap(),
            (false, "Insufficient permission".to_owned())
        );
        assert_eq!(
            client
                .add_agent_to_group(outsider, &outsider_text, east, everyone, "")
                .await
                .unwrap(),
            (false, "This group is not open to enrollment".to_owned())
        );
        // Nothing was stored by a refusal: East still holds the two seeded
        // members and the outsider is still outside it.
        let refused = client.group_members(member, east).await.unwrap();
        assert_eq!(refused.len(), 2);
        assert!(refused.iter().all(|entry| entry.agent_id != outsider_text));

        assert_eq!(
            client
                .add_agent_to_group(owner, &newbie_text, east, land, &token)
                .await
                .unwrap(),
            (true, String::new())
        );
        assert_eq!(client.group_members(member, east).await.unwrap().len(), 3);

        // 13. `GetAgentGroupMembership` (758-780) over the row just stored.
        // `_AddAgentToGroup` (970-1003) writes both flags to `1`, the token it
        // was handed, Everyone and then the named role as held roles with the
        // named one selected last, and makes the group active (1803-1809 of the
        // service, the pin's 984-1001). The powers are the two held roles —
        // East's Everyone carries 8 and Land 1<<25 — and the title the selected
        // one shows.
        let joined = client
            .group_membership(owner, &newbie_text, east)
            .await
            .unwrap()
            .expect("the stored membership");
        assert_eq!(
            joined,
            MembershipRecord {
                accept_notices: true,
                access_token: token.clone(),
                active: true,
                active_role: land,
                allow_publish: false,
                charter: String::new(),
                contribution: 0,
                founder_id: owner,
                group_id: east,
                group_name: "East".to_owned(),
                group_picture: Uuid::nil(),
                group_powers: 8 | (1 << 25),
                group_title: "Officer".to_owned(),
                list_in_profile: true,
                mature_publish: false,
                membership_fee: 0,
                open_enrollment: false,
                show_in_list: false,
            }
        );
        assert!(
            client
                .group_membership(owner, &outsider_text, east)
                .await
                .unwrap()
                .is_none()
        );

        // 9. `GetAgentGroupRoles` (699-724), which carries the pin's
        // `// TODO: check permissions` at 702: the requester is read by no arm,
        // so an outsider asking for the member's roles gets the member's.
        // `description` and the member count are the C# struct's defaults
        // (699-724 fills four of the six).
        let held = client
            .agent_group_roles(member, &member_text, east)
            .await
            .unwrap();
        assert_eq!(held.len(), 2);
        let by_name = |name: &str| -> &RoleRecord {
            held.iter()
                .find(|role| role.name == name)
                .unwrap_or_else(|| panic!("no {name} role"))
        };
        assert_eq!(
            by_name("Everyone"),
            &RoleRecord {
                description: String::new(),
                members: 0,
                name: "Everyone".to_owned(),
                powers: 8,
                role_id: Uuid::nil(),
                title: "Member".to_owned(),
            }
        );
        assert_eq!(by_name("Land").powers, 1 << 25);
        assert_eq!(by_name("Land").title, "Officer");
        assert_eq!(
            client
                .agent_group_roles(outsider, &member_text, east)
                .await
                .unwrap()
                .len(),
            2
        );

        // 4. `AddAgentToGroupInvite` (555-589): a refusal by power, then a
        // refusal for an invitee already a member, then the owner's.
        assert!(
            !client
                .add_agent_to_group_invite(member, invite, east, land, &invitee_text)
                .await
                .unwrap()
        );
        assert!(
            !client
                .add_agent_to_group_invite(owner, invite, east, land, &member_text)
                .await
                .unwrap()
        );
        assert!(
            client
                .add_agent_to_group_invite(owner, invite, east, land, &invitee_text)
                .await
                .unwrap()
        );

        // 5. `GetAgentToGroupInvite` (591-605), which never reads the
        // requester: an outsider asking for the stored id gets the same row. An
        // id no row carries answers none.
        let stored_invite = client
            .agent_to_group_invite(owner, invite)
            .await
            .unwrap()
            .expect("the stored invitation");
        assert_eq!(
            stored_invite,
            InviteInfo {
                invite_id: invite,
                group_id: east,
                role_id: land,
                agent_id: invitee_text.clone(),
            }
        );
        assert_eq!(
            client
                .agent_to_group_invite(outsider, invite)
                .await
                .unwrap(),
            Some(stored_invite)
        );
        assert!(
            client
                .agent_to_group_invite(owner, absent)
                .await
                .unwrap()
                .is_none()
        );

        // 6. `RemoveAgentToGroupInvite` (607-620): someone who is neither the
        // invitee nor able to invite leaves the row alone, and the invitee
        // withdraws their own. The row is the witness, since the call is void.
        client
            .remove_agent_to_group_invite(outsider, invite)
            .await
            .unwrap();
        assert_eq!(
            stored_count(
                &db,
                &format!("SELECT COUNT(*) FROM os_groups_invites WHERE InviteID='{invite}'"),
            )
            .await,
            1,
            "a withdrawal by powerless hands removed the invitation"
        );
        client
            .remove_agent_to_group_invite(invitee, invite)
            .await
            .unwrap();
        assert_eq!(
            stored_count(
                &db,
                &format!("SELECT COUNT(*) FROM os_groups_invites WHERE InviteID='{invite}'"),
            )
            .await,
            0,
            "the invitee's own withdrawal left the invitation"
        );
        assert!(
            client
                .agent_to_group_invite(invitee, invite)
                .await
                .unwrap()
                .is_none()
        );

        // 7. `AddAgentToGroupRole` (631-652): a refusal by power, then the
        // owner's. The new role does not change the title the member shows
        // (`select: false`, the pin's 649), so the membership read still names
        // Land.
        let held_rows = |role: Uuid, id: &str| {
            format!(
                "SELECT COUNT(*) FROM os_groups_rolemembership
                 WHERE GroupID='{east}' AND RoleID='{role}' AND PrincipalID='{id}'"
            )
        };
        client
            .add_agent_to_group_role(member, &newbie_text, east, managers)
            .await
            .unwrap();
        assert_eq!(
            stored_count(&db, &held_rows(managers, &newbie_text)).await,
            0,
            "the refused assignment stored a role row"
        );
        client
            .add_agent_to_group_role(owner, &newbie_text, east, managers)
            .await
            .unwrap();
        assert_eq!(
            stored_count(&db, &held_rows(managers, &newbie_text)).await,
            1,
            "the owner's assignment stored no role row"
        );
        assert_eq!(
            client
                .group_membership(owner, &newbie_text, east)
                .await
                .unwrap()
                .expect("the membership")
                .group_title,
            "Officer",
            "assigning a role changed the title the member shows, which the pin's false select \
             leaves at Land's"
        );

        // 8. `RemoveAgentFromGroupRole` (654-697): Everyone is refused before
        // any power is read (1404-1406), a member without `REMOVE_MEMBER`
        // (1<<9) is refused (1412-1421), and the owner's removes the row. The
        // selected role is Land and not this one, so no reselection follows
        // (1435-1456).
        client
            .remove_agent_from_group_role(owner, &newbie_text, east, everyone)
            .await
            .unwrap();
        assert_eq!(
            stored_count(&db, &held_rows(everyone, &newbie_text)).await,
            1,
            "the refused Everyone removal removed the row"
        );
        client
            .remove_agent_from_group_role(member, &newbie_text, east, managers)
            .await
            .unwrap();
        assert_eq!(
            stored_count(&db, &held_rows(managers, &newbie_text)).await,
            1,
            "the refused removal by power removed the row"
        );
        client
            .remove_agent_from_group_role(owner, &newbie_text, east, managers)
            .await
            .unwrap();
        assert_eq!(
            stored_count(&db, &held_rows(managers, &newbie_text)).await,
            0,
            "the owner's removal left the row"
        );

        // 12. `UpdateMembership` (865-882): the two flags are the member's own
        // to choose, so another avatar's call stores nothing and the member's
        // own does. Both start at the DDL default of `1`, so turning each off is
        // the witness; the read-back proves it, the call being void.
        client
            .update_membership(owner, &member_text, east, false, false)
            .await
            .unwrap();
        let unchanged = client
            .group_membership(member, &member_text, east)
            .await
            .unwrap()
            .expect("the seeded membership");
        assert!(unchanged.accept_notices);
        assert!(unchanged.list_in_profile);
        client
            .update_membership(member, &member_text, east, false, false)
            .await
            .unwrap();
        let changed = client
            .group_membership(member, &member_text, east)
            .await
            .unwrap()
            .expect("the membership");
        assert!(!changed.accept_notices);
        assert!(!changed.list_in_profile);

        // 11. `SetAgentActiveGroupRole` (845-863): a title from the roles the
        // member holds. Not their own call, and a role they do not hold, both
        // store nothing (1514-1534); Land does, and the title follows it.
        client
            .set_agent_active_group_role(owner, &member_text, east, land)
            .await
            .unwrap();
        client
            .set_agent_active_group_role(member, &member_text, east, managers)
            .await
            .unwrap();
        assert_eq!(
            client
                .group_membership(member, &member_text, east)
                .await
                .unwrap()
                .expect("the membership")
                .group_title,
            "Member",
            "a title the member does not hold was selected"
        );
        client
            .set_agent_active_group_role(member, &member_text, east, land)
            .await
            .unwrap();
        assert_eq!(
            client.active_membership(member).await.unwrap(),
            Some(ActiveMembership {
                group_id: east,
                group_name: "East".to_owned(),
                group_title: "Officer".to_owned(),
                group_powers: 8 | (1 << 25),
            })
        );

        // 10. `SetAgentActiveGroup` (726-746): an avatar chooses its own active
        // group among the ones it is in. Another avatar's call stores nothing,
        // and the member's own moves it to West, where they hold only Everyone.
        client
            .set_agent_active_group(owner, &member_text, west)
            .await
            .unwrap();
        assert_eq!(
            client
                .active_membership(member)
                .await
                .unwrap()
                .map(|row| row.group_id),
            Some(east),
            "another avatar changed the active group"
        );
        client
            .set_agent_active_group(member, &member_text, west)
            .await
            .unwrap();
        assert_eq!(
            client.active_membership(member).await.unwrap(),
            Some(ActiveMembership {
                group_id: west,
                group_name: "West".to_owned(),
                group_title: "Member".to_owned(),
                group_powers: 0,
            })
        );

        // 3. `RemoveAgentFromGroup` (537-553): an eject by power is refused and
        // leaves the member, and the owner's eject removes the membership,
        // every role row and the active group it made (`_RemoveAgentFromGroup`
        // 953-968, the service's 1822-1836).
        client
            .remove_agent_from_group(member, &owner_text, east)
            .await
            .unwrap();
        // East still holds three: the member, the owner and the newbie. An
        // eject by power is refused and stores nothing.
        let refused_eject = client.group_members(member, east).await.unwrap();
        assert_eq!(refused_eject.len(), 3);
        assert!(
            refused_eject
                .iter()
                .any(|entry| entry.agent_id == owner_text)
        );
        client
            .remove_agent_from_group(owner, &newbie_text, east)
            .await
            .unwrap();
        let after = client.group_members(member, east).await.unwrap();
        assert_eq!(after.len(), 2);
        assert!(after.iter().all(|entry| entry.agent_id != newbie_text));
        assert!(client.active_membership(newbie).await.unwrap().is_none());
        assert!(
            client
                .group_membership(owner, &newbie_text, east)
                .await
                .unwrap()
                .is_none()
        );

        client.close().await;
        scratch.dir.assert_removed();
    }

    /// Q751's thirteen with no connector answer the empty shape the pin's own
    /// reads answer for a reply with no body: no member list, the add's false
    /// and empty reason, no invite, no roles and no membership. The seven the
    /// interface declares `void` answer `Ok(())`, which is the same nothing the
    /// pin's modules answer and carries no value to compare — what they did is
    /// read back through the reads beside them, and `the_thirteen_calls_follow_the_pin`
    /// carries that. A call that fails outright is not this case: the pin's
    /// `MakeRequest` throws on a failure (`GroupsServiceRemoteConnector.cs`
    /// 709-727, `WebUtil.cs` 1278) and all thirteen propagate the error here, so
    /// none answers a failure with an empty shape. An unopened local service is
    /// the one case that must not pretend to have called, and
    /// `a_read_before_the_open_answers_loudly` carries it.
    #[tokio::test]
    async fn the_thirteen_new_calls_answer_the_empty_shape_with_no_connector() {
        let client = GroupsClient::default();
        // The requester is the id every other call of this client takes, and
        // the agent acted on is the text the pin's connectors post unchanged.
        let (n, role, invite) = (Uuid::nil(), Uuid::nil(), Uuid::nil());
        assert!(client.group_members(n, n).await.unwrap().is_empty());
        assert_eq!(
            client.add_agent_to_group(n, "", n, role, "").await.unwrap(),
            (false, String::new())
        );
        assert!(client.remove_agent_from_group(n, "", n).await.is_ok());
        assert!(
            !client
                .add_agent_to_group_invite(n, invite, n, role, "")
                .await
                .unwrap()
        );
        assert!(
            client
                .agent_to_group_invite(n, invite)
                .await
                .unwrap()
                .is_none()
        );
        assert!(client.remove_agent_to_group_invite(n, invite).await.is_ok());
        assert!(client.add_agent_to_group_role(n, "", n, role).await.is_ok());
        assert!(
            client
                .remove_agent_from_group_role(n, "", n, role)
                .await
                .is_ok()
        );
        assert!(client.agent_group_roles(n, "", n).await.unwrap().is_empty());
        assert!(client.set_agent_active_group(n, "", n).await.is_ok());
        assert!(
            client
                .set_agent_active_group_role(n, "", n, role)
                .await
                .is_ok()
        );
        assert!(client.update_membership(n, "", n, true, true).await.is_ok());
        assert!(client.group_membership(n, "", n).await.unwrap().is_none());
    }

    /// The two rows the member of `fixtures/group-memberships/seed.sql` holds,
    /// as `fixtures/group-memberships/member.xml` — the pin's own
    /// `GETMEMBERSHIP` `ALL` body over that seed — carries them. East comes
    /// first because the seed inserts its membership row first, and neither the
    /// pin's statement (`SQLiteGroupsData.cs` 95, one column and no `ORDER BY`)
    /// nor the store behind it promises that order. The masks are the roles the
    /// member holds in each group: East's Everyone (8) and Land (`1 << 25`),
    /// and West's Everyone alone, whose `Powers` is 0
    /// (`GroupsService.MembershipOf` 807). Every flag is a seed column or a
    /// schema default — `AcceptNotices` and `ListInProfile` default to `1`, the
    /// four group flags to `0`, `Charter` and `AccessToken` to the empty text,
    /// `MembershipFee` and `Contribution` to zero — and `Active` is true on both
    /// because `MembershipOf` assigns it (795) whatever the principal's active
    /// group is.
    fn seeded_member_rows() -> Vec<MembershipRecord> {
        let row = |group_id: u128, name: &str, powers: u64| MembershipRecord {
            accept_notices: true,
            access_token: String::new(),
            active: true,
            active_role: Uuid::nil(),
            allow_publish: false,
            charter: String::new(),
            contribution: 0,
            founder_id: Uuid::from_u128(2),
            group_id: Uuid::from_u128(group_id),
            group_name: name.to_owned(),
            group_picture: Uuid::nil(),
            group_powers: powers,
            group_title: "Member".to_owned(),
            list_in_profile: true,
            mature_publish: false,
            membership_fee: 0,
            open_enrollment: false,
            show_in_list: false,
        };
        vec![row(10, "East", 33554440), row(11, "West", 0)]
    }

    /// The owner's one row: East, whose `OwnerRoleID` the seed names and whose
    /// `Owners` role the principal holds, so `PowersOf` answers every bit (807)
    /// and the title is the role's own. `owner.xml` carries the same
    /// `18446744073709551615` and the same selected role.
    fn seeded_owner_rows() -> Vec<MembershipRecord> {
        vec![MembershipRecord {
            accept_notices: true,
            access_token: String::new(),
            active: true,
            active_role: Uuid::from_u128(0x20),
            allow_publish: false,
            charter: String::new(),
            contribution: 0,
            founder_id: Uuid::from_u128(2),
            group_id: Uuid::from_u128(10),
            group_name: "East".to_owned(),
            group_picture: Uuid::nil(),
            group_powers: u64::MAX,
            group_title: "Owner".to_owned(),
            list_in_profile: true,
            mature_publish: false,
            membership_fee: 0,
            open_enrollment: false,
            show_in_list: false,
        }]
    }

    /// The remote arm over the pin's three `GETMEMBERSHIP` bodies for
    /// `fixtures/group-memberships/seed.sql`, the expectations transcribed from
    /// those bodies and not from a Ferroan round trip. The posted form is the
    /// connector's own: `AgentID` (250), `ALL` = `true` (251), the real
    /// `RequestingAgentID` (252) and `METHOD` last (`MakeRequest` 711) — the one
    /// difference from [`remote_memberships`]'s form, which posts `UUID.Zero` as
    /// the requester, is the remote module handing the connector its own
    /// parameter (251 of `GroupsServiceRemoteConnectorModule.cs`). An outsider
    /// is answered the member's rows unfiltered: the `ListInProfile` predicate
    /// is `GroupsModule.GetProfileListedGroupMemberships`'s (1580-1588) and not
    /// this call's.
    #[tokio::test]
    async fn the_membership_list_posts_the_four_keys_and_reads_the_pins_rows() {
        let member = Uuid::from_u128(1);
        let owner = Uuid::from_u128(2);
        let outsider = Uuid::from_u128(7);
        let (client, posts, task) = stub_robust(move |body| {
            if body.starts_with(&format!("AgentID={member}&")) {
                MEMBER.to_owned()
            } else if body.starts_with(&format!("AgentID={owner}&")) {
                OWNER.to_owned()
            } else {
                NONMEMBER.to_owned()
            }
        })
        .await;
        assert_eq!(
            client
                .agent_group_memberships(outsider, member)
                .await
                .unwrap(),
            seeded_member_rows()
        );
        assert_eq!(
            client
                .agent_group_memberships(outsider, owner)
                .await
                .unwrap(),
            seeded_owner_rows()
        );
        // `NullResult`'s `RESULT=NULL` beside the `REASON` this reader drops,
        // which is the interface's own answer for an agent with no groups
        // (`IGroupsServicesConnector.cs` 87-90).
        assert!(
            client
                .agent_group_memberships(outsider, outsider)
                .await
                .unwrap()
                .is_empty()
        );
        {
            let posts = posts.lock().unwrap();
            assert_eq!(posts.len(), 3);
            for (post, agent) in posts.iter().zip([member, owner, outsider]) {
                assert_eq!(
                    post,
                    &format!(
                        "AgentID={agent}&ALL=true&RequestingAgentID={outsider}&METHOD=GETMEMBERSHIP"
                    )
                );
            }
        }
        task.abort();
    }

    /// Both arms over one fixture. The remote half reads the pin's recorded body
    /// for the member and the local half reads a store seeded from the same
    /// `seed.sql`, so the comparison is between the pin's wire bytes and the
    /// Rust store read of the rows those bytes were captured from — the shape
    /// `local_memberships_match_the_pin8_store` makes with the two-power map and
    /// `a_role_refusal_answers_false_on_both_connectors` makes across the two
    /// connectors in a test. The two answers are equal row for row, and the
    /// local list keeps the store's order, East before West.
    #[tokio::test]
    async fn the_two_arms_answer_the_same_rows_over_the_seeded_store() {
        let member = Uuid::from_u128(1);
        let owner = Uuid::from_u128(2);
        let outsider = Uuid::from_u128(7);
        let (client, _posts, task) = stub_robust(|_| MEMBER.to_owned()).await;
        let remote = client
            .agent_group_memberships(outsider, member)
            .await
            .unwrap();
        task.abort();

        let (_scratch, _db, local) = seeded_local().await;
        let seeded = local
            .agent_group_memberships(outsider, member)
            .await
            .unwrap();
        assert_eq!(seeded, remote);
        assert_eq!(
            seeded.iter().map(|row| row.group_id).collect::<Vec<_>>(),
            vec![Uuid::from_u128(10), Uuid::from_u128(11)]
        );
        assert_eq!(
            local
                .agent_group_memberships(outsider, owner)
                .await
                .unwrap(),
            seeded_owner_rows()
        );
        assert!(
            local
                .agent_group_memberships(outsider, outsider)
                .await
                .unwrap()
                .is_empty()
        );
        local.close().await;
    }

    /// The shapes `GetMemberships` answers an empty list for: the null reply
    /// (255-256), an absent `RESULT` (258-259), the text `NULL` (261-262) —
    /// `NullResult`'s, which `nonmember.xml` carries — and an empty list. A
    /// zero-length body reaches the reader the same way, as an empty map:
    /// `MakeRequest` returns null before parsing when the reply is empty
    /// (720-721), and `parse_xml_response` answers an empty document with an
    /// empty map. A `RESULT` that is none of those is the cast at 264 throwing.
    #[test]
    fn the_membership_list_answers_empty_on_the_pins_no_answer_shapes() {
        let parsed = ferroan_http::parse_xml_response(NONMEMBER).unwrap();
        assert!(agent_group_memberships(&parsed).unwrap().is_empty());
        let empty = ferroan_http::parse_xml_response("").unwrap();
        assert!(empty.is_empty());
        assert!(agent_group_memberships(&empty).unwrap().is_empty());
        let none = ferroan_http::parse_xml_response(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"/></ServerResponse>",
        )
        .unwrap();
        assert!(agent_group_memberships(&none).unwrap().is_empty());
        let other = ferroan_http::parse_xml_response(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>OK</RESULT></ServerResponse>",
        )
        .unwrap();
        assert!(matches!(
            agent_group_memberships(&other),
            Err(GridError::InvalidReply)
        ));
    }

    /// A reply the pin's own parses throw on is refused, not defaulted, on the
    /// list: `UUID.Parse` (242, 256, 259, 267), `UInt64.Parse` (270),
    /// `Int32.Parse` (253, 284) and `bool.Parse` (231, 239, 245, 278, 281, 287,
    /// 290), each of which throws on a text it refuses, and 266's cast of an
    /// entry that is not a dictionary. The parse lines are
    /// `GroupsExtendedData.cs` 230-290 and the cast is
    /// `GroupsServiceRemoteConnector.cs` 266; the initializers are
    /// `GroupData.cs` 48-70. The opposite case is asserted with it: a key the
    /// row omits keeps `GroupMembershipData`'s own initializer, so the five
    /// flags that start true stay true and the two texts the parse assigns an
    /// `else` for (247-250, 272-275) come back empty.
    #[test]
    fn a_spoiled_membership_list_is_refused_not_defaulted() {
        let plain = MEMBER;
        let parsed = ferroan_http::parse_xml_response(plain).unwrap();
        assert_eq!(
            agent_group_memberships(&parsed).unwrap(),
            seeded_member_rows()
        );
        for (name, spoiled) in [
            (
                "a group id that is not an id",
                plain.replace(
                    &format!("<GroupID>{}</GroupID>", Uuid::from_u128(10)),
                    "<GroupID>broken</GroupID>",
                ),
            ),
            (
                "a mask past u64",
                plain.replace(
                    "<GroupPowers>33554440</GroupPowers>",
                    "<GroupPowers>18446744073709551616</GroupPowers>",
                ),
            ),
            (
                "an active role that is not a role",
                plain.replace(
                    "<ActiveRole>00000000-0000-0000-0000-000000000000</ActiveRole>",
                    "<ActiveRole>broken</ActiveRole>",
                ),
            ),
            (
                "a contribution that is not a number",
                plain.replace(
                    "<Contribution>0</Contribution>",
                    "<Contribution>abc</Contribution>",
                ),
            ),
            (
                "a flag that is not a flag",
                plain.replace(
                    "<ShowInList>False</ShowInList>",
                    "<ShowInList>1</ShowInList>",
                ),
            ),
        ] {
            let spoiled = ferroan_http::parse_xml_response(&spoiled).unwrap();
            assert!(
                agent_group_memberships(&spoiled).is_err(),
                "{name} was read as a default"
            );
        }
        // 266's cast of an entry that is not a dictionary. No recorded step
        // carries one, because `BuildXmlResponse` never writes one, so the
        // reply is synthetic and the shape is the parser's own.
        let cast = ferroan_http::parse_xml_response(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"><m-0>text</m-0></RESULT></ServerResponse>",
        )
        .unwrap();
        assert!(matches!(
            agent_group_memberships(&cast),
            Err(GridError::InvalidReply)
        ));
        // Four keys taken off the first row: the two texts the parse defaults
        // (`Charter`, `GroupTitle`) and the two flags whose initializers differ,
        // `AcceptNotices` true and `Active` false.
        let mut rows = match parsed.get("RESULT") {
            Some(Field::Map(rows)) => rows.clone(),
            other => panic!("the captured reply carries no list: {other:?}"),
        };
        if let Some(Field::Map(row)) = rows.get_mut("m-0") {
            for key in ["GroupTitle", "Charter", "AcceptNotices", "Active"] {
                row.shift_remove(key);
            }
        }
        let mut response = FieldMap::new();
        response.insert("RESULT".to_owned(), Field::Map(rows));
        let read = agent_group_memberships(&response).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].group_title, String::new());
        assert_eq!(read[0].charter, String::new());
        assert!(read[0].accept_notices);
        assert!(!read[0].active);
        // The second row is untouched, so the first row's defaults are the
        // row's own and not a read that stopped early.
        assert_eq!(read[1], seeded_member_rows()[1]);
    }

    /// The `None` source answers the empty list, as the interface's contract
    /// puts it (`IGroupsServicesConnector.cs` 87-90) and as
    /// `the_thirteen_new_calls_answer_the_empty_shape_with_no_connector`
    /// records for the calls that answer a value on success. An unopened local
    /// service is the one case that must not pretend to have called, and
    /// `a_read_before_the_open_answers_loudly` carries it.
    #[tokio::test]
    async fn the_membership_list_answers_empty_with_no_connector() {
        let client = GroupsClient::default();
        assert!(
            client
                .agent_group_memberships(Uuid::from_u128(7), Uuid::from_u128(1))
                .await
                .unwrap()
                .is_empty()
        );
    }

    /// [`member_agent_id`] is the one output of `Util.ParseUniversalUserIdentifier`
    /// (3928-4009) a principal read uses, and both doors — the cap's member map
    /// and the (366)'s block rows — narrow every row through it. The four
    /// branches below are the pin's own: a bare 36-unit id is the whole text
    /// (3932-3938), a text shorter than 38 units answers the nil (3940-3947), a
    /// head that is not an id answers it whatever follows (3949-3955), and a
    /// readable head with fewer than two `;` separators answers the nil and **not**
    /// the head (3965-3972). That last one is the branch Q762 corrected: the port
    /// kept the head until the (366) needed the id, and `hg.rs`'s own caller reads
    /// only the name and the url, so nothing here witnessed it before. The row is
    /// kept either way — `ConvertGroupMembersData` (40-57, the parse at 52) drops
    /// nothing — which is why a `MemberCount` of the whole list (11967) is still
    /// truthful while every row carries the narrowed id.
    #[test]
    fn the_narrowing_answers_the_nil_where_the_pin_writes_uuid_zero() {
        const DASHED: &str = "00000000-0000-4000-8000-00000000000a";
        let head = DASHED.parse::<Uuid>().expect("a dashed uuid parses");

        assert_eq!(member_agent_id(DASHED), head);
        assert_eq!(member_agent_id(&DASHED.replace('-', "")), Uuid::nil());
        assert_eq!(
            member_agent_id("zzzzzzzz-zzzz-4000-8000-00000000000a;u;Ada"),
            Uuid::nil()
        );
        assert_eq!(member_agent_id(&format!("{DASHED};Resident")), Uuid::nil());
        assert_eq!(
            member_agent_id(&format!("{DASHED}; Grid.example/ ;Ada Lovelace")),
            head
        );
    }
}
