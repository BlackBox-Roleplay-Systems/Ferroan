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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (ClientOnSetHome 2646-2696: the gathered data 2656-2660 and the four
//     outcomes after the chain 2675-2692, the half the decision module does
//     not hold)
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/
//     UserManagementModule.cs
//     (IsLocalGridUser 1312-1335, GetUserUUI 968-987, GetUser 995-1082)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (GetGroupPowers 8474-8482, RefreshGroupMembership 13198-13239)
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//     (GetMembershipData 926-931, the rows the client's powers dictionary is
//     filled from; the deprecated Flotsam XmlRpcGroups module answers the same
//     shape at its own 977-982, and `[Groups] Module` chooses between them)
//   Source/OpenSim.Services.Connectors/GridUser/GridUserServicesConnector.cs
//     (SetHome 128-137, through `GridUserClient::set_home`)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's set-home worker for the frame's admitted requests
//! (Q658b, P5.9b). One task drains the set-home channel: it answers the
//! locality read and the user identifier `ClientOnSetHome`
//! (`LandManagementModule.cs` 2664 and 2675) makes through the account and
//! grid user services, makes the write at 2684, and posts the alert the
//! handler owes the viewer back through [`TerrainFrame::set_home_alert`].
//!
//! The decision is not here. [`set_home_step`] and [`set_home_written`] in
//! `ferroan-scene` are the pin's handler and this worker is the three reads it
//! cannot make on the frame thread, so the two halves cannot drift: one
//! function decides what the viewer is told and this file only answers the
//! facts it is handed. The frame froze the parcel, the telehub and the
//! position before it queued the job, so nothing below re-reads the scene.
//!
//! The pin runs all of this on the viewer's own thread, inside the handler,
//! and reads two of them from caches the frame has no counterpart for:
//! `IsLocalGridUser` and `GetUser` both call `GetUserAccount` (1326 and 1024)
//! and `AddUser` (1331) makes the second call free, while `GetGroupPowers`
//! (2657) reads a dictionary `RefreshGroupMembership` filled at login. Ferroan
//! has neither cache, so this worker makes the reads itself: the account is
//! read **once** and answers both calls, as the pin's cache made it, and the
//! group powers are read from the group service the dictionary came from.
//! Both are made in the pin's line order — 2657 before 2664 — and the account
//! read is therefore made for every admitted request, including one the chain
//! refuses, which is what the pin's own order does.
//!
//! The identifier is the one read that is *not* made unconditionally. The pin
//! asks `GetUserUUI` inside the allow branch (2675), and there the answer
//! costs a service call the pin's cache makes free, so the worker asks
//! [`set_home_chain`] first and reads the identifier only where the pin reads
//! it. [`docs/found/Q658b.md`](../../../docs/found/Q658b.md) records the two
//! places this diverges from the pin's own behaviour and why: a region with no
//! account service, where the pin raises `NullReferenceException` out of the
//! unguarded read at 1024 and answers the viewer nothing, and the
//! `m_Scenes.Count <= 0` branch at 997, which a region this module is
//! registered on cannot reach.

use std::sync::Arc;

use ferroan_scene::{
    SetHomeInbox, SetHomeJob, TerrainFrame,
    parcels::set_home::{
        SetHomeFacts, SetHomeStep, UserIdentifier, set_home_chain, set_home_step, set_home_written,
    },
};
use uuid::Uuid;

use crate::config::RegionConfig;
use crate::grid::{self, GridUserClient};
use crate::groups::GroupsClient;
use crate::names::GridHome;
use crate::staff::StaffGate;

/// Spawn the one set-home worker. The inbox comes from
/// `TerrainFrame::set_home_inbox` and carries the frame's
/// `region.set-home-jobs` slot counter: taking a job back frees its slot, so
/// the frame's reservations keep counting the jobs accepted and untaken.
/// `frame` carries the alert each job owes its viewer to the scene thread.
/// `config` supplies the four services the chain reads — the grid user client
/// for the identifier and the write, the account service for the locality read,
/// the region's scope id for both, the gatekeeper for the identifier's host
/// test and the group client for the powers at 2657. `gate` is the region's
/// staff gate, cloned as the estate and experience caps clone it.
///
/// Shutdown aborts the task, as it aborts the buy worker: a write in flight is
/// abandoned the way the pin's synchronous call would die with the process, and
/// the viewer whose request was in flight is told nothing, which is what the
/// pin's own crash leaves.
pub fn spawn(
    inbox: SetHomeInbox,
    frame: Arc<TerrainFrame>,
    config: &RegionConfig,
    gate: StaffGate,
) -> tokio::task::JoinHandle<()> {
    let services = Services {
        frame,
        grid_user: GridUserClient::new(&config.grid_user_server_uri),
        home: config.grid_home.clone(),
        account_uri: config.user_account_server_uri.clone(),
        scope_id: config.scope_id,
        gate,
        groups: config.groups.clone(),
    };
    tokio::spawn(async move { run(inbox, services).await })
}

/// What one job is answered with, held for the life of the task.
struct Services {
    frame: Arc<TerrainFrame>,
    grid_user: GridUserClient,
    home: GridHome,
    account_uri: String,
    scope_id: Uuid,
    gate: StaffGate,
    groups: GroupsClient,
}

async fn run(mut inbox: SetHomeInbox, services: Services) {
    while let Some(job) = inbox.recv().await {
        answer(&job, &services).await;
    }
}

/// One admitted request: the four reads 2657, 2664, 2666-2667 and 2675, the
/// chain, the write at 2684 and the alert the outcome owes.
async fn answer(job: &SetHomeJob, services: &Services) {
    // 2657, gathered before the chain. A parcel no group owns carries the zero
    // id the pin's `GroupID` does, and no membership row answers it, so the
    // read is skipped and the powers are zero — what the pin's dictionary
    // lookup answers for a key it does not hold (8478-8481).
    let powers = group_powers(&services.groups, job.agent, job.land.group).await;
    // 1326, and the read 1024 would make. The pin's second read is free: 1331's
    // `AddUser` caches the row under `account.PrincipalID` with
    // `HasGridUserTried` true (1095) and `HomeURL` the empty string (1093), so
    // `GetUserUUI` at 2675 takes the cache hit's early return (1004-1006) and
    // answers those three fields. Ferroan has no cache, so one read answers
    // both and `identifier` below is built from the same row the pin's cache
    // would have held.
    let account = match grid::account_name(&services.account_uri, services.scope_id, job.agent)
        .await
    {
        Ok(account) => account,
        // A failed call reads as no row, as the pin's own connector reads it:
        // `SendAndGetReply` (`UserAccountServicesConnector.cs` 364-398) catches
        // at 383-386 and falls through to a null account, and an empty reply
        // returns null at 377-380. 1327-1328 then answers a stranger, `u` being
        // null on the cache miss the pin's own `AddUser` has not run yet, so
        // `IsResidentAwaitingAccount` has nothing to test.
        Err(error) => {
            tracing::error!(
                "ferroan-region: the account read for {} failed; the request is answered as a stranger's: {error}",
                job.agent
            );
            None
        }
    };
    // 1323-1324: no account service at all, and every agent is local. An empty
    // `[UserAccountService] UserAccountServerURI` is that region here — the
    // pin's own connector refuses to initialise without one
    // (`UserAccountServicesConnector.cs` 71-75), so a C# region with no service
    // has no module and a null field.
    let local_grid_user = services.account_uri.is_empty() || account.is_some();
    // 2666-2667: one read answers both arms. `Scene.Permissions.IsAdministrator`
    // and `IsGod` raise the same event at this pin
    // (`Scene.Permissions.cs` 883-895 and 911-923, subscribed once at
    // `PermissionsModule.cs` 257), so they cannot disagree.
    let staff = services.gate.is_scene_administrator(job.agent);
    let mut facts = SetHomeFacts {
        // 2649 and 2650: the frame answered both refusals itself and never
        // queues a job without a parcel, and the grid user service is required
        // in Ferroan, so neither field is ever false here. The fixture drives
        // them through the decision because the pin speaks both from the
        // handler.
        land: true,
        grid_user_service: true,
        local_grid_user,
        administrator: staff,
        god: staff,
        // 2669, and 2673's telehub, which the frame froze.
        land_owner: job.agent == job.land.owner,
        group_powers: powers,
        telehub_here: job.telehub_here,
        // The chain decides before 2675 runs, so this is never read unless the
        // read below happens. `Lookup` is the pin's own value for a lookup that
        // answered nothing (985-986), which is what a request refused here has.
        identifier: UserIdentifier::Lookup,
    };
    if set_home_chain(&facts) {
        facts.identifier = identifier(job.agent, account.as_ref(), services).await;
    }
    let text = match set_home_step(&facts) {
        SetHomeStep::Alert(text) => text.to_owned(),
        // 2684: the write. The pin's `Set` catches every failure and answers
        // false, and `GridUserClient::set_home` reports every failure the same
        // way, so an error here is the write having failed and the alert 2691
        // speaks.
        SetHomeStep::Write { user_id } => {
            let wrote = match services
                .grid_user
                .set_home(&user_id, job.land.region, job.position, job.look_at)
                .await
            {
                Ok(()) => true,
                Err(error) => {
                    tracing::error!(
                        "ferroan-region: the home write for {} failed: {error}",
                        job.agent
                    );
                    false
                }
            };
            set_home_written(wrote).to_owned()
        }
    };
    // 2652, 2678, 2682, 2687, 2691 and 2695, through `SendAlertToUser`. The
    // frame delivers it to that viewer; a viewer gone drops it, as an
    // `OutPacket` to a closed client does.
    if let Err(error) = services.frame.set_home_alert(job.agent, text) {
        tracing::error!(
            "ferroan-region: the set-home alert for {} was not posted: {error}",
            job.agent
        );
    }
}

/// 2657 over the rows the pin's dictionary was filled from
/// (`LLClientView.cs` 13205-13215 over the Addons `GroupsModule.cs` 926-931):
/// the agent's powers in the parcel's group, zero where no membership row
/// answers. A failed call is zero, as the pin's connector catch leaves the
/// dictionary without the group. The pin fills its dictionary when the viewer's
/// presence is built (`ScenePresence.cs` 1253; the call inside
/// `LLClientView.Start()` is commented out at 821) and pushes it afterwards
/// only through `UpdateGroupMembership` (13241), which `SendGroupMembership`
/// (3526-3531) and the groups module's `SendAgentGroupDataUpdate` drive when
/// membership changes; this worker asks the group service per request, which is
/// at least as current as that dictionary and never null
/// (`docs/found/Q658b.md`).
async fn group_powers(groups: &GroupsClient, agent: Uuid, group: Option<Uuid>) -> u64 {
    let Some(group) = group else {
        // The pin's `GroupID` for a parcel no group owns is `UUID.Zero`, and
        // `RefreshGroupMembership` fills the dictionary from membership rows,
        // none of which carries it, so 8478's `ContainsKey` answers false.
        return 0;
    };
    match groups.memberships(agent).await {
        Ok(memberships) => memberships.get(&group).copied().unwrap_or(0),
        Err(error) => {
            tracing::error!(
                "ferroan-region: the group read for {} failed; the powers arm reads zero: {error}",
                agent
            );
            0
        }
    }
}

/// The three `UserData` fields `GetUserUUI` (972-981) reads, and whether
/// `GetUser` answered at all (1081, `!IsUnknownUser`).
#[derive(Debug, PartialEq, Eq)]
struct UserRow {
    /// `GetUser` returned true, so the three below are the pin's data and not
    /// the fresh `UserData` 1010-1018 made.
    known: bool,
    first: String,
    last: String,
    home_url: String,
}

/// 2675: `GetUserUUI(remoteClient.AgentId, out userId)`, over the row the
/// account read or the grid user branch answered.
async fn identifier(
    agent: Uuid,
    account: Option<&(String, String)>,
    services: &Services,
) -> UserIdentifier {
    let row = match account {
        // 1025-1034: the account answered, so the names are the account's,
        // `HomeURL` is the empty string (1029) and `IsUnknownUser` is false
        // (1030), which 1081 answers as true.
        Some((first, last)) => UserRow {
            known: true,
            first: first.clone(),
            last: last.clone(),
            home_url: String::new(),
        },
        // No account row. With an account service configured this means the
        // chain refused above and 1024 was never reached — `local_grid_user` is
        // false whenever the service answered nothing — so this arm runs only
        // where the service is absent, and 1024's unguarded read is the
        // divergence `docs/found/Q658b.md` records. The pin's own guard at 1043
        // is what this skips: `m_gridUserService` is required in Ferroan, so
        // the branch below runs.
        None => grid_user_row(agent, services).await,
    };
    user_identifier(agent, &row)
}

/// `GetUser`'s grid user branch (1040-1077): `GetGridUserInfo`'s universal
/// identifier, parsed and checked, answering the three fields `GetUserUUI`
/// reads. `known: false` is the pin's `IsUnknownUser` left true — no row
/// (1047), a call the connector caught, an identifier that does not parse
/// (1049, logged at 1073-1074) or a url that is not a valid host
/// (1051-1053).
async fn grid_user_row(agent: Uuid, services: &Services) -> UserRow {
    let unknown = || UserRow {
        known: false,
        first: String::new(),
        last: String::new(),
        home_url: String::new(),
    };
    let text = match services.grid_user.user_id(agent).await {
        Ok(Some(text)) => text,
        Ok(None) => return unknown(),
        Err(error) => {
            tracing::error!(
                "ferroan-region: the grid user read for {} failed; the identifier is unknown: {error}",
                agent
            );
            return unknown();
        }
    };
    // 1049-1072, both reads through `GridHome::grid_user_names`, which answers
    // the branch's three fields and `None` where either read changes nothing.
    match services.home.grid_user_names(&text) {
        Some((first, last, home_url)) => UserRow {
            known: true,
            first,
            last,
            home_url,
        },
        None => unknown(),
    }
}

/// `GetUserUUI` (968-987) over the row `GetUser` left. False is
/// [`UserIdentifier::Lookup`]; a last name the pin's `StartsWith("@")` (972)
/// test finds is a universal user identifier, which the chain's `UUID.TryParse`
/// (2680) refuses, and a last name it does not find is the bare uuid the write
/// takes (981).
fn user_identifier(agent: Uuid, row: &UserRow) -> UserIdentifier {
    if !row.known {
        // 985-986: `GetUser` answered false, so the identifier is the agent's
        // own text and the answer is false.
        return UserIdentifier::Lookup;
    }
    if !row.last.starts_with('@') {
        return UserIdentifier::Resident(agent.to_string());
    }
    // 974-978: `FirstName.Split('.')`, two or more parts taking the first two
    // and fewer taking the whole name. Rust's `split` answers the same parts
    // for the same string, empty ones included, as .NET's does.
    let parts: Vec<&str> = row.first.split('.').collect();
    let names = if parts.len() >= 2 {
        format!("{} {}", parts[0], parts[1])
    } else {
        format!("{} {}", row.first, row.last)
    };
    // The text is not a uuid, so 2680 refuses it. It is carried so the refusal
    // can name what it refused, which is the whole of the difference between
    // this and a bare uuid.
    UserIdentifier::Visitor(format!("{};{};{}", agent, row.home_url, names))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 981: a last name the `StartsWith("@")` test does not find is a resident
    /// of this grid, and the identifier is the bare uuid the write takes.
    #[test]
    fn a_resident_gets_the_bare_uuid() {
        let agent = Uuid::from_u128(1);
        let row = UserRow {
            known: true,
            first: "Ann".to_owned(),
            last: "Smith".to_owned(),
            home_url: String::new(),
        };
        assert_eq!(
            user_identifier(agent, &row),
            UserIdentifier::Resident(agent.to_string())
        );
    }

    /// 974-976: a dotted first name takes its first two parts, and the home url
    /// the branch stored rides between them. This is the foreign-grid row
    /// `GetUser`'s GridUser branch builds at 1065-1067 — `first.last` and
    /// `@host:port` — so the name pair is what the branch left and not what the
    /// universal identifier carried.
    #[test]
    fn a_visitor_gets_a_universal_identifier_of_its_own() {
        let agent = Uuid::from_u128(2);
        let row = UserRow {
            known: true,
            first: "Bob.Jones".to_owned(),
            last: "@other.example:8002".to_owned(),
            home_url: "http://other.example:8002".to_owned(),
        };
        assert_eq!(
            user_identifier(agent, &row),
            UserIdentifier::Visitor(format!("{agent};http://other.example:8002;Bob Jones"))
        );
    }

    /// 977-978: a first name with fewer than two dotted parts takes the whole
    /// name and the last name with it, which is how the account branch's own
    /// `@`-prefixed last name reads — `HomeURL` is the empty string there
    /// (1029), so the identifier carries an empty home grid.
    #[test]
    fn a_visitor_with_one_part_takes_the_whole_name() {
        let agent = Uuid::from_u128(3);
        let row = UserRow {
            known: true,
            first: "Unknown".to_owned(),
            last: "@guest".to_owned(),
            home_url: String::new(),
        };
        assert_eq!(
            user_identifier(agent, &row),
            UserIdentifier::Visitor(format!("{agent};;Unknown @guest"))
        );
    }

    /// 985-986: `GetUser` answered false, so the chain's first refusal after an
    /// allow speaks and no identifier is written.
    #[test]
    fn an_unknown_user_is_the_lookup_failure() {
        let row = UserRow {
            known: false,
            first: String::new(),
            last: Uuid::nil().to_string(),
            home_url: String::new(),
        };
        assert_eq!(user_identifier(Uuid::nil(), &row), UserIdentifier::Lookup);
    }

    /// 2657 with no group: the read the pin's dictionary answers false for.
    #[tokio::test]
    async fn a_parcel_no_group_owns_reads_no_powers() {
        // No connector: `GroupsClient::default` has none, and `memberships`
        // answers an empty map without a call. A group id that is not in it
        // reads zero either way, so this pins the skip and not the service.
        let groups = GroupsClient::default();
        assert_eq!(group_powers(&groups, Uuid::nil(), None).await, 0);
        assert_eq!(
            group_powers(&groups, Uuid::nil(), Some(Uuid::nil())).await,
            0
        );
    }
}
