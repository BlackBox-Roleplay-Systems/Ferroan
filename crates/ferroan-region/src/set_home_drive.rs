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
#[cfg(test)]
use std::sync::atomic::AtomicU32;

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
    // 2657, gathered before the chain. The frame freezes the parcel's group id
    // whenever it is not the pin's zero id, so `None` is a parcel no group owns
    // and no membership row answers it: the read is skipped and the powers are
    // zero — what the pin's dictionary lookup answers for a key it does not
    // hold (8478-8481).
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

    use ferroan_scene::{
        AvatarLook, AvatarPacket, DeleteRights, SetHomeLand, ViewerLink,
        parcels::set_home::{HOME_POSITION_SET, SET_HOME_FAILED, SET_HOME_NOT_ALLOWED},
        terse::ViewerFeed,
    };
    use std::sync::{
        Mutex,
        atomic::Ordering,
        atomic::{AtomicBool, AtomicUsize},
    };
    use tokio::sync::mpsc;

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

    // The composition, driven through [`spawn`] over a loopback stub for the two
    // services the worker reads. The tests above carry the two reads on their
    // own; nothing carried their composition — the account read answering both
    // 1326 and the identifier's cache hit, the `local_grid_user` derivation at
    // 1323-1324, the identifier read happening only inside the chain's allow,
    // the write at 2684 carrying the region and the two vectors the job froze,
    // and the alert owed to the viewer who asked. [`spawn`] is the entry point
    // the region's startup calls, so the services are the ones `RegionConfig`
    // wires and not ones the test assembles.

    /// The viewer who asks, and one who does not. The alert owes the asker's
    /// feed and nothing else, so the bystander is what catches an alert posted
    /// to the wrong agent.
    const ASKER: Uuid = Uuid::from_u128(0x658b_0001);
    const BYSTANDER: Uuid = Uuid::from_u128(0x658b_0002);
    /// An agent that is not the parcel's owner, which the stranger below is.
    const OTHER: Uuid = Uuid::from_u128(0x658b_0003);
    /// The region the parcel belongs to, which 2684 names as the home. It is
    /// neither the region config's nor the frame's, so a write carrying either
    /// other reads wrong here.
    const REGION: Uuid = Uuid::from_u128(0x658b_0004);
    /// The region's scope id, which the locality read posts as `ScopeID`.
    const SCOPE: Uuid = Uuid::from_u128(0x658b_0005);
    /// The group the parcel is tagged to without being deeded to: the shape the
    /// fixture's `allow-group-power` case builds, where `GroupID` is set and
    /// `IsGroupOwned` stays false (`LandData.cs` 350 and 365 are separate
    /// fields and 2657 reads only the former).
    const GROUP: Uuid = Uuid::from_u128(0x658b_0006);
    /// 268435456, the pin's `AllowSetHome` bit (2671, `1 << 28`), which the
    /// chain's group arm tests as a subset and which the membership row below
    /// carries.
    const ALLOW_SET_HOME: u64 = 268_435_456;
    /// The job's own vectors, distinct from one another so a swapped pair cannot
    /// read as either.
    const POSITION: [f32; 3] = [128.0, 128.0, 22.0];
    const LOOK_AT: [f32; 3] = [64.0, 72.0, 1.57];
    /// Those two as the connector's shared `Set` encodes them
    /// (`GridUserServicesConnector.cs` 165-170), which is what the write's cells
    /// are compared against.
    const POSITION_CELL: &str = "Position=%3c128%2c+128%2c+22%3e";
    const LOOK_AT_CELL: &str = "LookAt=%3c64%2c+72%2c+1.57%3e";
    /// A locality read that answered: `result` as a map, the one shape
    /// `get_account` keeps, carrying the two names `account_name` reads. A last
    /// name without the pin's `@` is what makes
    /// [`user_identifier`] answer the resident's bare uuid (981).
    const ACCOUNT_ANSWERED: (u16, &str) = (
        200,
        "<ServerResponse><result type=\"List\"><FirstName>Ann</FirstName>\
         <LastName>Smith</LastName></result></ServerResponse>",
    );
    /// A write the service accepted, the reply shape the HTTP oracle captured for
    /// the connector's sibling call.
    const WRITE_ACCEPTED: (u16, &str) = (
        200,
        "<ServerResponse><result>Success</result></ServerResponse>",
    );
    /// A write the service refused, which the connector's `Set` catches and
    /// answers false and which `set_home_written` turns into 2691's alert.
    const WRITE_REFUSED: (u16, &str) = (
        200,
        "<ServerResponse><result>Failure</result></ServerResponse>",
    );

    /// One loopback responder for the three services, recording every request's
    /// path and body in arrival order. The three answers cannot be one body:
    /// the group read wants a membership list, the locality read a `result` cell
    /// that is a map, and the write one that is the string `Success`, so the
    /// fallback dispatches on the path. The groups answer is a `String` because
    /// the membership row carries the group's uuid, which is built rather than
    /// static; the other two stay `&'static str` and are cloned into the reply.
    ///
    /// Bind before serve, as `grid.rs`'s form test does: the listener reserves
    /// the port and creates the backlog before `axum::serve` is spawned, so an
    /// early connect queues rather than being refused, and the test needs no
    /// readiness poll and no sleep.
    async fn stub(
        account: (u16, &'static str),
        write: (u16, &'static str),
        groups: (u16, String),
    ) -> (
        String,
        Arc<Mutex<Vec<(String, String)>>>,
        tokio::task::JoinHandle<()>,
    ) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            seen.lock().unwrap().push((uri.path().to_owned(), body));
            let answer = if uri.path() == "/accounts" {
                (account.0, account.1.to_owned())
            } else if uri.path() == "/groups" {
                (groups.0, groups.1.clone())
            } else {
                (write.0, write.1.to_owned())
            };
            async move {
                (
                    axum::http::StatusCode::from_u16(answer.0).unwrap(),
                    answer.1,
                )
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (base, requests, serving)
    }

    /// The membership answer the existing composition tests never read: their
    /// jobs carry no group, so `group_powers` skips the read and `/groups` is
    /// never posted. An empty list is what the no-connector client answers, so a
    /// stray read here would refuse rather than admit — the honest failure.
    fn no_memberships() -> (u16, String) {
        (
            200,
            "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"/></ServerResponse>"
                .to_owned(),
        )
    }

    /// The membership row the fixture's `allow-group-power` case answers: the
    /// agent holds `group` with `powers`, over the LLSD XML list shape
    /// `remote_memberships` parses and `memberships` reads — `member.xml`'s
    /// `<m-0>` row, narrowed to the two keys the reader takes.
    fn memberships_with(group: Uuid, powers: u64) -> (u16, String) {
        (
            200,
            format!(
                "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\">\
                 <m-0 type=\"List\"><GroupID>{group}</GroupID><GroupName>Tagged</GroupName>\
                 <GroupTitle>Member</GroupTitle><GroupPowers>{powers}</GroupPowers></m-0>\
                 </RESULT></ServerResponse>"
            ),
        )
    }

    /// The stock region [`spawn`] reads its services from: both service URIs on
    /// the stub, a scope id, and no estate owner. Under the default
    /// `serverside_object_permissions` (true, which is `Enforce`) the gate then
    /// answers no for an agent that is neither the estate owner nor a grid god
    /// (`StaffGate::is_god`), so the chain below admits through `land_owner` and
    /// refuses through `local_grid_user`, and not through either staff arm.
    fn config(base: &str) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.2\nhttp_listener_port=9100\n\
             [GridService]\nGridServerURI={base}\n\
             [PresenceService]\nPresenceServerURI={base}\n\
             [GridUserService]\nGridUserServerURI={base}\n\
             [UserAccountService]\nUserAccountServerURI={base}\n\
             [Map]\nGenerateMaptiles=false\n"
        ))
        .expect("the stub's server config parses");
        let regions = ferroan_config::Config::parse(&format!(
            "[Fixture Region]\nRegionUUID={REGION}\nScopeID={SCOPE}\n\
             Location=1000,1000\nInternalAddress=127.0.0.2\nInternalPort=9100\n\
             ExternalHostName=127.0.0.2\n"
        ))
        .expect("the fixture region config parses");
        RegionConfig::from_configs(&server, &regions).expect("the region config builds")
    }

    /// [`config`] with the `[Groups]` section the worker's membership read
    /// needs: the remote connector at the stub, so `GroupsClient::from_config`
    /// builds a `Source::Remote` (`groups.rs` 129, 206-210) and `memberships`
    /// posts to `/groups`. The stock tests keep the no-source client, because
    /// their jobs carry no group and the read is skipped.
    fn config_with_groups(base: &str) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.2\nhttp_listener_port=9100\n\
             [GridService]\nGridServerURI={base}\n\
             [PresenceService]\nPresenceServerURI={base}\n\
             [GridUserService]\nGridUserServerURI={base}\n\
             [UserAccountService]\nUserAccountServerURI={base}\n\
             [Groups]\nEnabled=true\nModule=Groups Module V2\n\
             ServicesConnectorModule=Groups Remote Service Connector\n\
             GroupsServerURI={base}\n\
             [Map]\nGenerateMaptiles=false\n"
        ))
        .expect("the stub's server config parses");
        let regions = ferroan_config::Config::parse(&format!(
            "[Fixture Region]\nRegionUUID={REGION}\nScopeID={SCOPE}\n\
             Location=1000,1000\nInternalAddress=127.0.0.2\nInternalPort=9100\n\
             ExternalHostName=127.0.0.2\n"
        ))
        .expect("the fixture region config parses");
        RegionConfig::from_configs(&server, &regions).expect("the region config builds")
    }

    /// Seat one viewer the way the login flow leaves it, and hand back its feed.
    /// `attach` is what puts the agent in the scene's viewer map, which
    /// `Scene::send` reads, so a feed that was never attached receives nothing.
    /// No presence is seated: [`TerrainFrame::set_home_alert`] reads none.
    async fn seated(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Set".to_owned(),
                last_name: "Home".to_owned(),
                title: String::new(),
                visual_params: Vec::new(),
                texture: Vec::new(),
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        };
        frame
            .attach(agent, link)
            .expect("the viewer attaches")
            .wait()
            .await
            .expect("the attach answers");
        feed
    }

    /// The plain alerts one feed holds. Every set-home answer is one
    /// (`AvatarPacket::AgentAlert`), so anything else on the feed is a packet
    /// this worker has no business sending — the reader
    /// `crates/ferroan-scene/src/frame/tests/set_home.rs` uses.
    fn alerts(feed: &ViewerFeed) -> Vec<String> {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .map(|packet| match packet {
                AvatarPacket::AgentAlert(text) => text,
                _ => panic!("a set-home answer is a plain alert and nothing else"),
            })
            .collect()
    }

    /// The alert owes no reply, so [`answer`] returning does not mean the frame
    /// thread has delivered it. A `Pending`-bearing request issued after it is a
    /// FIFO fence on the one channel `TerrainFrame::request` sends, and the run
    /// loop takes a single request at a time; `presence` reads the scene without
    /// changing it.
    async fn delivered(frame: &TerrainFrame, agent: Uuid) {
        frame
            .presence(agent)
            .expect("the frame reads")
            .wait()
            .await
            .expect("the read answers");
    }

    /// Start the worker over a queue of the test's own, as the frame's queue is
    /// of the frame's. [`drive`] raises the slot counter as the frame raises it
    /// when it queues, so the worker taking the job back is what proves the slot
    /// was freed.
    fn worker(
        config: &RegionConfig,
        frame: Arc<TerrainFrame>,
    ) -> (
        mpsc::Sender<SetHomeJob>,
        tokio::task::JoinHandle<()>,
        Arc<AtomicUsize>,
    ) {
        let (tx, rx) = mpsc::channel(4);
        let waiting = Arc::new(AtomicUsize::new(0));
        let inbox = SetHomeInbox::new(rx, Arc::clone(&waiting));
        let handle = spawn(
            inbox,
            Arc::clone(&frame),
            config,
            StaffGate::from_config(config),
        );
        (tx, handle, waiting)
    }

    /// Queue one job, end the channel and join the worker. Dropping the sender is
    /// what ends [`run`]'s loop, so the join handle is the worker's own completion
    /// signal and nothing is polled.
    async fn drive(
        tx: mpsc::Sender<SetHomeJob>,
        handle: tokio::task::JoinHandle<()>,
        waiting: &AtomicUsize,
        job: SetHomeJob,
    ) {
        waiting.fetch_add(1, Ordering::SeqCst);
        tx.send(job).await.expect("the worker takes the job");
        drop(tx);
        handle.await.expect("the worker finishes");
        assert_eq!(
            waiting.load(Ordering::SeqCst),
            0,
            "the inbox freed the slot the frame reserved"
        );
    }

    /// One admitted request for `owner`'s parcel, with the facts the frame froze.
    /// The parcel has no group, which is the skip `group_powers` makes and keeps
    /// the group client out of the picture: `GroupsClient::default` has no
    /// connector, as the test above relies on.
    fn job(agent: Uuid, owner: Uuid) -> SetHomeJob {
        SetHomeJob {
            agent,
            land: SetHomeLand {
                owner,
                group: None,
                region: REGION,
            },
            telehub_here: false,
            position: POSITION,
            look_at: LOOK_AT,
        }
    }

    /// The region's one cover parcel tagged to `group` but not deeded to it:
    /// `group_owned` stays false while `group` is non-nil, the shape the
    /// fixture's `allow-group-power` case builds and the store loads
    /// `OwnerUUID` and `GroupUUID` separately (`parcels.rs` 1892 and 1898). The
    /// owner is `OTHER`, so the asker is not the land owner and the chain can
    /// only admit through the group arm.
    fn tagged_cover(group: Uuid) -> ferroan_scene::parcels::ParcelMap {
        let map = ferroan_scene::parcels::test_parcel_cover(OTHER, 0);
        let mut parcel = map.parcels()[0].clone();
        parcel.group = group;
        let mut tagged = map
            .replaced(parcel.local_id, parcel)
            .expect("the seeded parcel");
        tagged.update_geometry(None);
        tagged
    }

    /// Every request's path, in arrival order.
    fn paths(requests: &Arc<Mutex<Vec<(String, String)>>>) -> Vec<String> {
        requests
            .lock()
            .unwrap()
            .iter()
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// 2664 through 2691 on the admitted path: the locality read answers a
    /// resident, the chain allows through `land_owner` (2669), the identifier is
    /// the bare uuid 981 answers, the write at 2684 carries the region and the
    /// two vectors the job froze, and the alert 2691 speaks reaches the viewer
    /// who asked and no other.
    #[tokio::test]
    async fn the_admitted_request_writes_the_jobs_home_and_answers_the_asker() {
        let (base, requests, serving) =
            stub(ACCOUNT_ANSWERED, WRITE_ACCEPTED, no_memberships()).await;
        let frame = Arc::new(TerrainFrame::start_without_map().expect("the frame starts"));
        let asker = seated(&frame, ASKER).await;
        let bystander = seated(&frame, BYSTANDER).await;
        let config = config(&base);
        let (tx, handle, waiting) = worker(&config, Arc::clone(&frame));
        drive(tx, handle, &waiting, job(ASKER, ASKER)).await;
        delivered(&frame, ASKER).await;
        serving.abort();

        assert_eq!(alerts(&asker), vec![HOME_POSITION_SET.to_owned()]);
        assert!(
            alerts(&bystander).is_empty(),
            "the alert went to a viewer that did not ask"
        );

        assert_eq!(
            paths(&requests),
            vec!["/accounts".to_owned(), "/griduser".to_owned()],
            "the locality read at 1326 before the write at 2684, and no read the pin's cache made free"
        );
        let bodies = requests.lock().unwrap().clone();
        assert_eq!(
            bodies[0].1,
            format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getaccount&ScopeID={SCOPE}&UserID={ASKER}"),
            "the locality read is the pin's own getaccount post"
        );
        let cells: Vec<&str> = bodies[1].1.split('&').collect();
        let has = |expected: String| cells.iter().any(|cell| *cell == expected);
        assert_eq!(
            cells.len(),
            7,
            "the connector's three fields and the shared Set's four, and nothing invented: {cells:?}"
        );
        assert!(
            has("METHOD=sethome".to_owned()),
            "the method cell: {cells:?}"
        );
        assert!(
            has(format!("UserID={ASKER}")),
            "the write names the resident's bare uuid, 981: {cells:?}"
        );
        assert!(
            has(format!("RegionID={REGION}")),
            "the write names the region the job carries, 2684: {cells:?}"
        );
        assert!(
            has(POSITION_CELL.to_owned()),
            "the write carries the job's position: {cells:?}"
        );
        assert!(
            has(LOOK_AT_CELL.to_owned()),
            "the write carries the job's look-at: {cells:?}"
        );
    }

    /// 2671's refusal on a parcel the asker does not own. The locality read
    /// answered, so `local_grid_user` is true and the chain is free to refuse on
    /// the powers arm alone, and 2678's text reaches the asker. Nothing is
    /// written and 2675 is not reached: the pin asks the identifier inside the
    /// allow branch.
    #[tokio::test]
    async fn a_stranger_on_someone_elses_parcel_is_refused_and_nothing_is_written() {
        let (base, requests, serving) =
            stub(ACCOUNT_ANSWERED, WRITE_ACCEPTED, no_memberships()).await;
        let frame = Arc::new(TerrainFrame::start_without_map().expect("the frame starts"));
        let asker = seated(&frame, ASKER).await;
        let bystander = seated(&frame, BYSTANDER).await;
        let config = config(&base);
        let (tx, handle, waiting) = worker(&config, Arc::clone(&frame));
        drive(tx, handle, &waiting, job(ASKER, OTHER)).await;
        delivered(&frame, ASKER).await;
        serving.abort();

        assert_eq!(alerts(&asker), vec![SET_HOME_NOT_ALLOWED.to_owned()]);
        assert!(
            alerts(&bystander).is_empty(),
            "the refusal went to the wrong viewer"
        );
        assert_eq!(
            paths(&requests),
            vec!["/accounts".to_owned()],
            "the locality read and nothing else: no identifier read and no write"
        );
    }

    /// 1326's failed read answered as a stranger's, which is what the pin's own
    /// connector leaves: a non-2xx throws, the connector catches at 383-386,
    /// `GetUserAccount` returns null, 1327-1328 answer a stranger and 1323's
    /// `IsLocalGridUser` is false. The job is the asker's own parcel, so the
    /// refusal can only have come from the locality arm. This is also the test
    /// that catches an unconditional identifier read: with no account row
    /// [`identifier`] falls through to `GetGridUserInfo`, which would post a
    /// second request this one must not carry.
    #[tokio::test]
    async fn a_failed_account_read_answers_the_stranger_refusal_and_reads_no_identifier() {
        let (base, requests, serving) =
            stub((500, "<ServerResponse/>"), WRITE_ACCEPTED, no_memberships()).await;
        let frame = Arc::new(TerrainFrame::start_without_map().expect("the frame starts"));
        let asker = seated(&frame, ASKER).await;
        let config = config(&base);
        let (tx, handle, waiting) = worker(&config, Arc::clone(&frame));
        drive(tx, handle, &waiting, job(ASKER, ASKER)).await;
        delivered(&frame, ASKER).await;
        serving.abort();

        assert_eq!(alerts(&asker), vec![SET_HOME_NOT_ALLOWED.to_owned()]);
        assert_eq!(
            paths(&requests),
            vec!["/accounts".to_owned()],
            "the read was made and failed, and 2675 was not reached"
        );
    }

    /// 2684's write answered false, which 2691 speaks: the service refused the
    /// row, so the alert is [`SET_HOME_FAILED`] and the request still went out.
    /// The pin's `Set` catches every failure and answers false, and
    /// `GridUserClient::set_home` reports a refused result the same way.
    #[tokio::test]
    async fn a_write_the_service_refuses_answers_the_failure_alert() {
        let (base, requests, serving) =
            stub(ACCOUNT_ANSWERED, WRITE_REFUSED, no_memberships()).await;
        let frame = Arc::new(TerrainFrame::start_without_map().expect("the frame starts"));
        let asker = seated(&frame, ASKER).await;
        let config = config(&base);
        let (tx, handle, waiting) = worker(&config, Arc::clone(&frame));
        drive(tx, handle, &waiting, job(ASKER, ASKER)).await;
        delivered(&frame, ASKER).await;
        serving.abort();

        assert_eq!(alerts(&asker), vec![SET_HOME_FAILED.to_owned()]);
        assert_eq!(
            paths(&requests),
            vec!["/accounts".to_owned(), "/griduser".to_owned()],
            "the refusal is the answer to a write that went out, not to one that was skipped"
        );
    }

    /// 2671's allow through a group the parcel is tagged to but not deeded to,
    /// end to end through the frame's own queue. The pin gathers powers with
    /// `GetGroupPowers(land.LandData.GroupID)` (2657) and never consults
    /// `IsGroupOwned`, and the fixture's `allow-group-power` case tags a parcel
    /// to a group with `IsGroupOwned` left false and the actor a member holding
    /// 268435456, answering `Home position set.` So the frame freezes that
    /// group whatever the deed flag says, this worker reads the membership, the
    /// chain admits through the power, and the write at 2684 goes out. The
    /// parcel is `OTHER`'s and the asker is not, so the admit can only have come
    /// through the group arm — [`a_stranger_on_someone_elses_parcel_is_refused_and_nothing_is_written`]
    /// is the same shape refused for want of the bit. This is also the test that
    /// reddens on the frame's old `group_owned.then_some` gate: a tagged parcel
    /// would freeze `None`, the read would be skipped, and the powers zero would
    /// refuse it.
    #[tokio::test]
    async fn a_group_tagged_parcel_admits_the_member_holding_the_power() {
        let (base, requests, serving) = stub(
            ACCOUNT_ANSWERED,
            WRITE_ACCEPTED,
            memberships_with(GROUP, ALLOW_SET_HOME),
        )
        .await;
        let config = config_with_groups(&base);
        // A frame carrying the region's one parcel, tagged to `GROUP` and not
        // deeded to it, so the request's position finds it and the job freezes
        // its group.
        let frame = Arc::new(
            TerrainFrame::start_region(None, Some(tagged_cover(GROUP)))
                .expect("the frame starts with the tagged parcel"),
        );
        let asker = seated(&frame, ASKER).await;
        // Clear whatever the attach queued, so the poll below reads only the
        // alert the worker owes.
        asker.take_avatar_packets(usize::MAX);
        let inbox = frame
            .set_home_inbox()
            .expect("the region takes the queue once");
        let handle = spawn(
            inbox,
            Arc::clone(&frame),
            &config,
            StaffGate::from_config(&config),
        );

        frame
            .set_home(ASKER, POSITION, LOOK_AT)
            .expect("the frame takes the request");

        // The worker answers off the frame's own queue, and the frame holds the
        // channel's sender for its lifetime, so there is no sender to drop and no
        // join to await: the alert is polled to a deadline the way `region_stop`'s
        // waits do, on `tokio::time::sleep` so the runtime runs the worker and the
        // stub between polls — a blocking sleep would stall the very task being
        // waited on. The feed is not this test's alone: attaching to a region
        // carrying a parcel map queues the viewer the agent-tracking packet the
        // frame sends, so the poll takes the first `AgentAlert` and leaves the
        // rest, rather than the `alerts` reader that panics on anything but an
        // alert.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        let mut alert = None;
        while alert.is_none() {
            assert!(
                std::time::Instant::now() < deadline,
                "the worker never answered the tagged parcel; the viewer was left waiting"
            );
            for packet in asker.take_avatar_packets(usize::MAX) {
                if let AvatarPacket::AgentAlert(text) = packet {
                    alert = Some(text);
                    break;
                }
            }
            if alert.is_none() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }
        serving.abort();
        handle.abort();

        assert_eq!(alert.as_deref(), Some(HOME_POSITION_SET));
        assert_eq!(
            paths(&requests),
            vec![
                "/groups".to_owned(),
                "/accounts".to_owned(),
                "/griduser".to_owned()
            ],
            "the group read at 2657 before the locality read at 2664 and the write at 2684"
        );
    }
}
