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
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//     (425-451 with the four write registrations at 436, 442, 446 and 450;
//     828-860; 1352-1383; 1440-1470; 1487-1507; 1918-1934; 1957-1964)
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//     (893-959 and 1312-1335, the two calls 1920 and 1922 make for the sender's
//     locality and endpoint)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (3232-3244,
//     9556-9568, 12323-12329, 12371-12375, 12408-12414)
//   Source/OpenSim.Framework/Constants.cs (84-85)
//   Source/OpenSim.Framework/GridInfo.cs (187-296, the `OSHHTPHost` constructor
//     and its `IsValidHost` — what 1922's `GetUserServerURL` runs a foreign
//     `ProfileServerURI` through at `UserManagementModule.cs` 915-917 and
//     952-954; ported as `ferroan_config::grid_info::HostUri` and reached from
//     here, not re-ported)
//   Source/OpenSim.Services.LLLoginService/LLLoginService.cs (1096-1151),
//     Source/OpenSim.Services.HypergridService/UserAgentService.cs (793-805),
//     Source/OpenSim.Server.Handlers/Hypergrid/UserAgentServerConnector.cs
//     (100 and 353-380) and Source/OpenSim.Services.Connectors/Hypergrid/
//     UserAgentServiceConnector.cs (485-503), read for the one equivalence 1922's
//     answer rests on: the login service puts the account's `ServiceURLs` on the
//     arriving circuit, and the user-agent service the pin fetches over HTTP
//     answers that same dictionary — prefixed and stripped on the way out and
//     back — so the region's arrival book holds the URL 1922 would otherwise have
//     had to ask for
//   Source/OpenSim.Framework/WebUtil.cs (61, 95, 147, 213, 283-302, 511-514, 584
//     and 601), which is where every one of those posts leaves through, on one
//     shared handler set and one redirect policy that name no host
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The four handlers keep the module's branches, their order and their answers,
// every exit included, and every alert they raise is the module's own text: the
// four a `false` return raises (1466-1467, 846-847, 1364-1365 and 1504), the
// root-NPC guard's at 1448 in the notes handler alone, which no `false` return
// raises, and the foreign classified delete's at 836, which is the one modal of
// the four. What is Ferroan's own — the connector's shape, the cache's bound, the
// fact that three of the four answer no packet at all, and the arrival book's
// standing in for 1922's HTTP fetch — is recorded in
// `crates/ferroan-region/entries/profile-writes-q861.md`.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The four profile writes whose whole handler is one JSON-RPC call (Q861, row
//! P5.108): `AvatarNotesUpdate` (177), `ClassifiedDelete` (46), `PickDelete`
//! (186) and `UpdateUserInfo` (401), each reaching
//! `UserProfileModule`'s `NotesUpdate` (1440-1470), `ClassifiedDelete`
//! (828-860), `PickDelete` (1352-1383) and `UpdateUserPreferences`
//! (1487-1507) at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
//!
//! They are four of the row's eight and the split is the shape of the handlers,
//! not a preference. `UserProfileModule.OnNewClient` subscribes all eight write
//! events (429-450) and all eight go to the one `[UserProfiles]
//! ProfileServiceURL`, which is the connector Q860 built and this module shares
//! with `profile_bridge`. The other four need something the connector does not
//! have: `ClassifiedInfoUpdate` (724-817) reads the land channel, the region's
//! name and the sender's current parcel, `PickInfoUpdate` (1230-1341) reads the
//! region's world location, handle and gatekeeper URL beside the twenty-pick
//! cut, and `AvatarPropertiesUpdate` (1759-1786) and `AvatarInterestsUpdate`
//! (1595-1627) both end in `RequestAvatarProperties` (1629-1748), the (169) read
//! with its `ClientsWaitingProps` fan-out. [docs/found/Q861.md](../../../docs/found/Q861.md)
//! proposes those as the rest rather than claiming them.
//!
//! Three of the four answer **no packet at all** when the service takes the call
//! — 1470, 860 and 1507 are the ends of three methods that send nothing — so
//! [`SceneReply::Missing`] is the success answer and not a failure. The fourth,
//! `PickDelete`, always answers a (178) (1379-1382), an empty one when the
//! viewer had no cached list. An alert is the only thing any of the four sends
//! beyond that (178), and it has three sources rather than one: the service's
//! `false` return at 1466-1467, 846-847, 1364-1365 and 1504, the root-NPC
//! guard at 1445-1450, whose alert at 1448 is not on a `false` return, and 836's
//! modal for a foreign classified delete, which is the one of the three that is
//! not `SendAgentAlertMessage(text, false)`.
//!
//! Two guards the pin runs reach the four writes through [`Services`].
//! 1445-1450's `FindPresence(targetID)?.IsNPC` raises "Notes for NPCs not
//! available" and the write is not made, from [`Services::note_target_is_npc`];
//! the target's presence rows are the only per-agent presence fact the frame
//! answers, so the note write asks for the list and filters it. The foreign half
//! of `GetUserProfileServerURI` (1918-1934) reaches them as
//! [`Services::endpoint`]: a sender whose account row the account service does not
//! answer is foreign (1327-1328, and a read that failed is the same answer), and
//! 1922 then resolves a `ProfileServerURI` for them.
//!
//! That URI is read off the sender's arriving circuit and not fetched. The pin
//! asks `GetUserServerURL(agent, "ProfileServerURI", out failed)`
//! (`UserManagementModule.cs` 893-959), which at 928-931 asks the home grid's
//! user-agent service for the account's `ServiceURLs` and runs the answer through
//! `OSHHTPHost` at 915-917; the login service put that same dictionary on the
//! circuit on the way here (`LLLoginService.cs` 1107-1133, `UserAgentService.cs`
//! 793-805), and the region retains it at accept, so
//! [`ferroan_region::simulation::SimulationState::circuit_service_url`] answers
//! what 1922 would have. Two things the pin does and this does not: it reads
//! `userdata.ServerURLs` first when something else already filled it (910-920),
//! and it fetches, so it carries a `LastWebFail` and a `GlobalExpiringBadURLs`
//! (902-908, 936-939, 944-946) and a `recentFail` that blanks a URI it *did*
//! resolve (1923-1924). Ferroan asks nothing and so has neither: its answer is
//! whatever the arrival carried, on every write. [docs/found/Q861.md](../../../docs/found/Q861.md)
//! records both. A circuit that carried no `ProfileServerURI`, or one
//! `OSHHTPHost` refuses, leaves 1924's empty string and 1460-1461, 1355-1358,
//! 1497-1498 and 831-832 return on it as they always have.
//!
//! A foreign sender whose URI resolved is **not** silent in the fourth case, and
//! 1354, 1459 and 1496 discard the `foreign` half while 830's caller is the one
//! that reads it: 834-838 raises the modal "Please change classifieds on your home
//! grid" and returns before 843's service call and before 851-859's flush, because
//! the home grid's service holds the classified and this region's cannot delete
//! it. The other three post to the resolved URI at 1464, 1362 and 1501 and answer
//! exactly as a local sender's does.
//!
//! Every item is `pub(super)`, the visibility a private item of the crate root
//! had before the split: the whole binary, and no one outside it.

use super::profile_bridge::{MR_OPEN_SIM, locked};
use super::*;
use ferroan_client::{SceneAvatarNotes, SceneUserInfo};
use ferroan_config::grid_info::HostUri;
use ferroan_config::grid_info::Parsed;
use ferroan_region::profiles::ProfilesClient;
use ferroan_region::profiles::random_json_id;
use ferroan_services::profiles::wire::Osd;
use ferroan_services::profiles::{UserPreferences, UserProfileNotes};
use std::time::Instant;

/// The `serviceurls` key 1922 asks `GetUserServerURL` for, in the pin's own
/// spelling: `LLLoginService.cs` 1123 strips the `SRV_` prefix off a configured
/// key and writes the stripped name into both the account's `ServiceURLs` and the
/// circuit's, and `UserManagementModule.cs` 912 and 949 look the name up under it.
pub(super) const PROFILE_SERVER_URI: &str = "ProfileServerURI";

/// 1922's foreign half as the region's arrival book answers it: the
/// `ProfileServerURI` text the sender's arriving circuit carried, or `None` when
/// the agent holds no retained root identity or the circuit carried no such key.
///
/// A closure and not a `SimulationState` because [`Services`] is built once per
/// region in `dispatch_circuits`, which holds the book as one of the handles it
/// copies out, and because a test owns a table of its own instead. The production
/// closure in `circuit_dispatch.rs` is
/// [`ferroan_region::simulation::SimulationState::circuit_service_url`] under the
/// key above; the text it answers is raw and [`Services::endpoint`] is what runs
/// it through `OSHHTPHost`.
pub(super) type Arrivals = Arc<dyn Fn(Uuid) -> Option<String> + Send + Sync>;

/// 1918-1934's answer for one sender, and the blank test all four run on it
/// (831-832, 1355-1358, 1460-1461 and 1497-1498).
///
/// Not `Copy` since the foreign arm carries the URI 1922 resolved, which is a
/// `String` and not a unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Endpoint {
    /// 1928-1932: the sender is local and 1930's `ProfileServerUri` is the
    /// region's own `[UserProfiles] ProfileServiceURL`, which
    /// [`ProfilesClient`] already holds and writes through.
    Local,
    /// 1922-1926: the sender is foreign and `GetUserServerURL` answered a
    /// `ProfileServerURI` for them, run through `OSHHTPHost` and so already the
    /// `.URI` 915-917 and 952-954 answer. The three writes post to it
    /// ([`ProfilesClient::request_osd_to`] and `request_members_to`) and classified
    /// deletion raises 834-838's modal instead of posting anywhere.
    Foreign(String),
    /// The empty URI, which is what 1923-1924 blanks a failed resolution to and
    /// what `GetUserServerURL` answers when it found nothing at all
    /// (`UserManagementModule.cs` 896-897, 919 and 958). Either the connector is
    /// unregistered — the section absent or its URI empty, which
    /// [`ProfilesClient::registered`] says — or the sender is foreign and neither
    /// the arrival book nor `OSHHTPHost` had a URI for them. All four return.
    Blank,
}

/// `GridInfo.cs` 228 and 245's `Uri.CheckHostName`, the gate the pin's
/// `OSHHTPHost` runs on the host text it cut out of the URI, read off
/// `ferroan-services`'s port of it. `None` is `Unknown`, the answer 229-230 and
/// 246-247 refuse, and the port has no `Basic` variant because the runtime
/// never answers one, so `is_some` is the constructor keeping the host.
///
/// [`HostUri::parse`]'s own gate is the narrowing `ferroan-config` applies, a
/// second copy of which `names.rs`'s `host_name` carries behind `HttpHost::parse`,
/// and that narrowing refuses two forms the runtime
/// answers `Dns`: an absolute DNS name's empty final label and a label outside
/// ASCII. Both are recorded in `fixtures/grid/host-names.txt`, the first as
/// `name-osgrid-dot` (`osgrid.org.`) and the second as `iri-e9-domain`
/// (`é.example`), and both are hostnames a home grid can really carry — so a
/// stranger whose arriving `ProfileServerURI` spelled one either way lost the
/// three writes at 1464, 1362 and 1501 and 836's modal to 1924's blank, which is
/// the silence this gate removes. The port answers those rows and every other
/// from the recording itself (`the_accept_set_is_the_pins`), and
/// [`HostUri::parse_with_host_gate`] is the seam that lets this crate, which
/// depends on `ferroan-services` and not the other way round, hand the pin's own
/// verdict to a parse that lives below it.
fn pin_host_gate(host: &str) -> bool {
    // `CheckHostName` counts UTF-16 code units, as .NET does, so an astral code
    // point is two of them; the port takes the units and not the bytes.
    ferroan_services::grid::check_host_name(&host.encode_utf16().collect::<Vec<u16>>()).is_some()
}

/// What the four handlers read before the service call, built once per region in
/// `dispatch_circuits` the way [`GodMarkServices`] is and cloned into each write:
/// `profiles` is the connector `profile_bridge` shares, the pin's one `rpc`
/// handle; `account_uri` and `scope` are `[UserAccountService]
/// UserAccountServerURI` and `RegionInfo.ScopeID`, the pair 1920's
/// `IsLocalGridUser` reads the sender's row with; `terrain` is the frame 1445's
/// `FindPresence` asks; and `arrivals` is 1922's foreign half, the sender's
/// arriving circuit's `ProfileServerURI`.
#[derive(Clone)]
pub(super) struct Services {
    profiles: ProfilesClient,
    account_uri: String,
    scope: Uuid,
    terrain: Arc<TerrainFrame>,
    arrivals: Arrivals,
}

impl Services {
    pub(super) fn new(
        profiles: ProfilesClient,
        account_uri: String,
        scope: Uuid,
        terrain: Arc<TerrainFrame>,
        arrivals: Arrivals,
    ) -> Self {
        Self {
            profiles,
            account_uri,
            scope,
            terrain,
            arrivals,
        }
    }

    /// The connector the four writes share.
    pub(super) fn profiles(&self) -> &ProfilesClient {
        &self.profiles
    }

    /// `[UserAccountService] UserAccountServerURI` and `RegionInfo.ScopeID`, the
    /// pair [`Self::endpoint`] decides the sender's locality with.
    ///
    /// Public to the sibling areas for Q921's (169): `UserProfileModule`'s
    /// `ProcessRequest` (128) and `GetUserAccountData`'s local leg (1866-1867)
    /// read the *asked-about avatar's* account through the same
    /// `IUserAccountService` and the same scope, and `avatar_properties.rs` is
    /// the only caller that wants the URI and the scope and not
    /// [`Self::endpoint`]'s answer. An empty URI is the region with no account
    /// service, which is not the same statement as [`Self::endpoint`]'s
    /// "every agent is local" and `avatar_properties.rs` reads it as such.
    pub(super) fn account(&self) -> (&str, Uuid) {
        (&self.account_uri, self.scope)
    }

    /// `GetUserProfileServerURI` (1918-1934) for one sender.
    ///
    /// The locality is 1920's `IsLocalGridUser` (`UserManagementModule.cs`
    /// 1312-1335) read the way `set_home_drive.rs` 183-188 reads it: an empty
    /// `[UserAccountService] UserAccountServerURI` is no account service at all and
    /// 1323-1324 answers every agent local, and otherwise 1326's `GetUserAccount`
    /// decides. A row makes the sender local, because Ferroan keeps no
    /// `m_userCacheByID` and so every write is the pin's first call for that agent,
    /// where 1331's `AddUser` caches the row and 1334 returns true whatever `LocalToGrid` says;
    /// the pin's later calls read the cached `IsLocal` (1319-1320) and are the
    /// divergence [docs/found/Q861.md](../../../docs/found/Q861.md) records. A call
    /// the connector caught is no row too: `UserAccountServicesConnector.cs`
    /// 364-398 catches at 383-386 and falls through to a null account, and
    /// 1327-1328 then answers `u != null && IsResidentAwaitingAccount(u)` with
    /// `u` null — so a miss and a failure both answer false and reach 1922.
    ///
    /// The read is skipped while the connector is unregistered, which the pin would
    /// have made — 1920 runs before the caller's blank test — and no packet, no
    /// alert and no profile-service call differs, while a region with no
    /// `[UserProfiles]` section stops paying for an account row on every write.
    pub(super) async fn endpoint(&self, agent: Uuid) -> Endpoint {
        if !self.profiles.registered() {
            return Endpoint::Blank;
        }
        if self.account_uri.is_empty() {
            return Endpoint::Local;
        }
        match ferroan_region::grid::account_name(&self.account_uri, self.scope, agent).await {
            Ok(Some((_first, _last))) => Endpoint::Local,
            Ok(None) => self.foreign_endpoint(agent),
            Err(error) => {
                // The names are dropped: 1326 tests the account, not its contents.
                tracing::warn!(
                    "ferroan-region: the account read for {} failed; the write is \
                     answered as a stranger's: {error}",
                    agent
                );
                self.foreign_endpoint(agent)
            }
        }
    }

    /// 1922-1926: `GetUserServerURL(agent, "ProfileServerURI", out failed)` and
    /// 1923-1924's blanking of what it could not answer.
    ///
    /// The text is the sender's arriving circuit's own and not a fetch. The pin
    /// asks the home grid's user-agent service for the account's `ServiceURLs`
    /// (`UserManagementModule.cs` 928-931 into `UserAgentService.cs` 793-805);
    /// `LLLoginService.cs` 1107-1133 had already put that dictionary on the circuit,
    /// appending a `/` to every value and stripping the `SRV_` prefix off a
    /// configured key, and `UserAgentServerConnector.cs` 353-380 with
    /// `UserAgentServiceConnector.cs` 485-503 re-prefix and strip again on the way
    /// out and back, so the two name the same URL. `SimulationState` retains the
    /// circuit's list at accept and the session lease removes it, which is why a
    /// write can read it by the agent's id alone.
    ///
    /// The pin's two other answers to a foreign sender are not carried. It reads
    /// `userdata.ServerURLs` first when something else filled it (910-920), and it
    /// fetches, so it keeps a `LastWebFail` and a `GlobalExpiringBadURLs` per agent
    /// (902-908, 936-939, 944-946) and a `recentFail` that blanks a URI it *did*
    /// resolve at 1923-1924. Ferroan keeps no `m_userCacheByID`, asks the book on
    /// every write and never fails a fetch, so neither state exists here. Those are
    /// the divergences [docs/found/Q861.md](../../../docs/found/Q861.md) records for
    /// this half.
    ///
    /// The text runs through the same grammar the pin runs it through at 915-917
    /// and 952-954: [`HostUri::parse_with_host_gate`] under [`pin_host_gate`] is
    /// `new OSHHTPHost(turl)` and its `Valid` arm is `IsValidHost`, so what comes
    /// out is `.URI` — the scheme, the lower-case host and the port, with the
    /// trailing `/` `SetServiceURLs` appended dropped and no path, query or
    /// credentials left to carry. A refusal answers the empty string 919 and 958
    /// return, which is 1924's blank and the silence all four test for.
    fn foreign_endpoint(&self, agent: Uuid) -> Endpoint {
        let Some(text) = (self.arrivals)(agent) else {
            // No retained identity, or a circuit that carried no such key: 1922's
            // `GetUserServerURL` finds no `HomeURL` to ask with and 897 answers the
            // empty string.
            return Endpoint::Blank;
        };
        match HostUri::parse_with_host_gate(&text, pin_host_gate) {
            Parsed::Valid(host) => Endpoint::Foreign(host.uri()),
            // `Empty` is the constructor's 197-198 return with `URI` left empty and
            // `Invalid` is any of its refusals — 230 and 246's `CheckHostName`, 235's
            // port range, or the catch at 273-278 — and all three leave
            // `IsValidHost` clear, so 916-917 falls through to 919.
            Parsed::Empty | Parsed::Invalid => Endpoint::Blank,
        }
    }

    /// 1445-1450's `FindPresence(queryTargetID)?.IsNPC`, which raises "Notes for
    /// NPCs not available" and returns before the model is built at 1452-1457.
    /// `FindPresence` (1957-1964) answers null for a child agent, so the guard is a
    /// **root** NPC. `PresenceRow` carries `ScenePresence.PresenceType` (130-137)
    /// as `kind` and `IsChildAgent` (1001) as `child`, and the region's own agent
    /// list reads the pair the same way (`remote_admin.rs` 1779).
    ///
    /// The whole presence list is the answer's shape. The frame answers no narrower
    /// per-agent NPC question — `presence_rows` is the pin's
    /// `Scene.GetScenePresences()`, and its two single-agent presence gates,
    /// `IarPresent` and `GivePresent`, answer a bool that is not this one — so the
    /// note write asks for the list, which the region's agent capacity bounds, and
    /// filters it. A note is a viewer typing into a profile field, so the round
    /// trip is rare beside the writes it guards.
    ///
    /// A stopped frame refuses the question, which reads as no presence and lets the
    /// write proceed, as 1445's null does.
    pub(super) async fn note_target_is_npc(&self, target: Uuid) -> bool {
        // `None` is the slot this caller does not hold: Q868's `im.grid-inflight`
        // bound counts the round trips the grid instant message handler has
        // outstanding and this write is not one of them, so it posts no bound and
        // the answer carries no permit back (`PresenceRead`'s own `slot` field).
        // The rows are the frame's whole presence list either way.
        let Ok(pending) = self.terrain.presence_rows(None) else {
            return false;
        };
        matches!(
            pending.wait().await,
            Ok(read)
                if read.rows.iter().any(|row| {
                    row.uuid == target
                        && !row.child
                        && matches!(row.kind, ferroan_scene::npc::PresenceType::Npc)
                })
        )
    }
}

/// `UserProfileModule.NotesUpdate` (1440-1470): one note write, answered with
/// nothing on success and non-modal alerts from two sources — the root-NPC guard
/// at 1445-1450 and the service's `false` at 1464-1468.
///
/// The subject is the circuit's agent and not the packet's: 1454 writes
/// `UserId = remoteClient.AgentId`, and the packet's `AgentData.AgentID` never
/// reaches the module. `target` is the packet's `Data.TargetID`, and the note is
/// stored under the sender's own id either way (1454).
pub(super) fn avatar_notes_update(
    services: Services,
    agent: Uuid,
    notes: SceneAvatarNotes,
) -> SceneAnswer {
    // The dispatch gate, ahead of 1442: the pin registers the (177) in
    // `OnNewClient` only from a loaded module (429-450), and a region with no
    // `[UserProfiles]` section, or with its URI empty, has no handler for the
    // packet to reach — `LLClientView.cs` 8985-8986's `Count == 0` return, which
    // Q860's bridge reads the same way. So an unregistered region never reaches
    // 1445's NPC test either, and the note is not refused; that is the one case
    // where the two orders differ, and it is a region the pin would not have
    // dispatched the packet to at all.
    if !services.profiles().registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    // 1442-1443: the library owner's notes are never written, and silently —
    // the one return in this method that raises nothing.
    if notes.target == MR_OPEN_SIM {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        // 1445-1450, ahead of the model at 1452 and the endpoint at 1459: a root
        // NPC target is refused with one non-modal alert and the service is asked
        // nothing, whether or not the region's account service would have called
        // the sender foreign.
        if services.note_target_is_npc(notes.target).await {
            return Ok(SceneReply::Alert {
                message: "Notes for NPCs not available".to_owned(),
                modal: false,
            });
        }
        // 1459-1461: a blank endpoint — 1922's `GetUserServerURL` answered the
        // empty string — returns with no packet and no call, so the note is not
        // written and the viewer is told nothing. A resolved foreign URI is not
        // blank, and 1464 posts to it.
        let target = match services.endpoint(agent).await {
            Endpoint::Local => None,
            Endpoint::Foreign(uri) => Some(uri),
            Endpoint::Blank => return Ok(SceneReply::Missing),
        };
        let note = UserProfileNotes {
            user_id: agent,
            target_id: notes.target,
            notes: Some(notes.notes),
        };
        match services
            .profiles()
            .request_members_to(
                target.as_deref(),
                "avatar_notes_update",
                &note,
                &random_json_id(),
            )
            .await
        {
            // 1470: the method ends and the viewer gets no packet, no ack and no
            // cache invalidation. The pin's success path is silence.
            Ok(_) => Ok(SceneReply::Missing),
            Err(_) => Ok(SceneReply::Alert {
                message: "Error updating note".to_owned(),
                modal: false,
            }),
        }
    })
}

/// `UserProfileModule.ClassifiedDelete` (828-860): one classified delete,
/// answered with nothing on success and one non-modal alert on the service's
/// `false` (844-848).
///
/// 840-841's `UUID.TryParse(queryClassifiedID.ToString(), out classifiedId)`
/// round-trips a `UUID` through text and back and cannot fail, so it is not
/// here; the argument reaches the service as the packet carried it. 830-832's
/// blank test covers both halves of 1918-1934: for a local sender the URI is the
/// module's configured one, which [`ProfilesClient::registered`] answers for ahead
/// of this method, and for a foreign one it is 1922's empty answer. 834-838's
/// foreign branch is the four writes' one modal, so it is the one of the four a
/// foreign sender is not silent in. (`ClassifiedInfoUpdate` 744 raises the same
/// text modally too, and is not one of the four.)
///
/// 851-859 flushes the sender's cached classifieds so the next
/// `avatarclassifiedsrequest` reads the service again, and **both** of the pin's
/// two fields go: 856 nulls `classifiedsLists` and 857 nulls `classifieds`.
/// [`ProfileCache::clear_classifieds`] clears the same pair, the second of them
/// the records behind the list that Q921's (43) answers from
/// (`classified_info.rs` 631-648). Until Q921 carried that field it had no
/// counterpart and only the list was cleared, which left a deleted classified
/// still answering its own (44) out of the cache at 635-643.
pub(super) fn classified_delete(services: Services, agent: Uuid, classified: Uuid) -> SceneAnswer {
    if !services.profiles().registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        // 830-838: the endpoint is this method's first read, and the blank test at
        // 831-832 runs before the foreign branch, so a foreign sender whose URI
        // 1922 resolved to the empty string returns here with no packet and no
        // call. One whose URI resolved does not: 834-838 raises the module's own
        // text modally and makes no service call, which is also why the cache
        // flush at 851-859 is not reached and a foreign sender's classifieds stay
        // in the cache.
        match services.endpoint(agent).await {
            Endpoint::Blank => return Ok(SceneReply::Missing),
            Endpoint::Foreign(_) => {
                return Ok(SceneReply::Alert {
                    message: "Please change classifieds on your home grid".to_owned(),
                    modal: true,
                });
            }
            Endpoint::Local => {}
        }
        // 843: `new OSDMap() { { "classifiedId", OSD.FromUUID(classifiedId) } }`,
        // the raw-OSD overload (2030-2033) and not a model, so the key is the
        // pin's own and the value goes as a UUID the service reads with
        // `AsUUID`.
        let mut params = Osd::map();
        params.insert("classifiedId", Osd::Uuid(classified));
        match services
            .profiles()
            .request_osd("classified_delete", &params, &random_json_id())
            .await
        {
            Ok(_) => {
                flush_classifieds(services.profiles(), agent);
                // 860: the method ends with no packet. The viewer learns the
                // classified is gone the next time it asks.
                Ok(SceneReply::Missing)
            }
            Err(_) => Ok(SceneReply::Alert {
                message: "Error deleting classified".to_owned(),
                modal: false,
            }),
        }
    })
}

/// `UserProfileModule.PickDelete` (1352-1383): one pick delete, and the one of
/// the four that answers a packet when the call lands — a (178) carrying the
/// sender's remaining picks (1379-1382), or an empty one when the viewer had no
/// cached list.
///
/// 1369-1378 removes the id from both cached lists and writes the entry back;
/// the pin's `uce` is null when the lookup misses and the `AddOrUpdate` is then
/// skipped, which is what the `else` here answers with an empty list.
pub(super) fn pick_delete(services: Services, agent: Uuid, pick: Uuid) -> SceneAnswer {
    if !services.profiles().registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    let cache = services.profiles().cache();
    SceneAnswer::wait(async move {
        // 1354-1358: the endpoint is this method's first read and a blank one
        // returns here. The `registered()` test above answers it for a region with
        // no profile service; what is left is a foreign sender 1922 resolved to
        // the empty string. This handler discards the `foreign` half — 1354 takes
        // no `out bool` — so the modal at 834-838 belongs to classified deletion
        // alone, and a foreign sender's resolved URI is posted to at 1362.
        let target = match services.endpoint(agent).await {
            Endpoint::Local => None,
            Endpoint::Foreign(uri) => Some(uri),
            Endpoint::Blank => return Ok(SceneReply::Missing),
        };
        // 1360-1362: the raw-OSD overload, `"pickId"` and nothing else.
        let mut params = Osd::map();
        params.insert("pickId", Osd::Uuid(pick));
        match services
            .profiles()
            .request_osd_to(
                target.as_deref(),
                "picks_delete",
                &params,
                &random_json_id(),
            )
            .await
        {
            Ok(_) => {
                let now = Instant::now();
                let rows = locked(&cache, |cache| {
                    let Some(mut entry) = cache.get(agent, now) else {
                        // 1379: no entry, so `uce` is null and the (178) is the
                        // empty dictionary 1382 builds.
                        return Vec::new();
                    };
                    if let Some(records) = &mut entry.picks {
                        records.remove(&pick);
                    }
                    if let Some(list) = &mut entry.picks_list {
                        list.retain(|(id, _)| *id != pick);
                    }
                    // 1380: the (178) carries the list as it now stands, and
                    // the entry goes back into the cache beside it.
                    let rows = entry.picks_list.clone().unwrap_or_default();
                    cache.insert(agent, entry, now);
                    rows
                });
                Ok(SceneReply::Picks {
                    target: agent,
                    picks: rows,
                })
            }
            Err(_) => Ok(SceneReply::Alert {
                message: "Error picks delete".to_owned(),
                modal: false,
            }),
        }
    })
}

/// `UserProfileModule.UpdateUserPreferences` (1487-1507): the two preferences,
/// answered with nothing on success and one non-modal alert on the service's
/// `false` (1501-1505). 1503's "[PROFILES]: UserPreferences update error" is
/// logged here ahead of the alert, in the pin's order; the crate has had a
/// logging facade all along (`set_home_drive.rs` 176 and `owner_name_drive.rs`
/// 155 both use it) and what was missing was this call.
///
/// `visible` arrives already reduced: `HandleUpdateUserInfo`
/// (`LLClientView.cs` 9562-9565) compares the packet's `DirectoryVisibility`
/// with the literal `"hidden"` and passes a bool, so every other text — including
/// an empty one — is visible.
pub(super) fn update_user_info(
    services: Services,
    agent: Uuid,
    info: SceneUserInfo,
) -> SceneAnswer {
    if !services.profiles().registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        // 1496-1498: the endpoint, and the blank test that discards the `foreign`
        // half of 1918-1934's answer — 1496 assigns it to `_`, so a foreign sender
        // whose URI resolved is posted to at 1501 like any other.
        let target = match services.endpoint(agent).await {
            Endpoint::Local => None,
            Endpoint::Foreign(uri) => Some(uri),
            Endpoint::Blank => return Ok(SceneReply::Missing),
        };
        let preferences = UserPreferences {
            user_id: agent,
            im_via_email: info.im_via_email,
            visible: info.visible,
            // 1489-1494 builds the model with `Email` unset and the serializer
            // drops a member carrying its type's default, so the field goes out
            // *absent* and not empty: `fixtures/profiles/members.json`'s
            // "UserPreferences defaults" row serializes to `{}`, and the row
            // above it drops `Visible` for the same reason while `IMViaEmail`
            // stays. The `false` the viewer hears about is a different thing —
            // `UserProfilesHandlers.cs` 480-483's `-32604` on a failed update,
            // which turns the call at 1501 into the alert below.
            email: String::new(),
        };
        match services
            .profiles()
            .request_members_to(
                target.as_deref(),
                "user_preferences_update",
                &preferences,
                &random_json_id(),
            )
            .await
        {
            Ok(_) => Ok(SceneReply::Missing),
            Err(_) => {
                // 1503, ahead of the alert 1504 raises. The pin logs at
                // Information and names nobody; the field carries the agent because
                // a region serves many and the message is the pin's own.
                tracing::info!(agent = %agent, "[PROFILES]: UserPreferences update error");
                Ok(SceneReply::Alert {
                    message: "Error updating preferences".to_owned(),
                    modal: false,
                })
            }
        }
    })
}

/// 851-859's flush: the sender's cached classified list cleared so the next
/// request reads the service, and the entry's deadline left where the last
/// `AddOrUpdate` put it — see
/// [`ferroan_region::profiles::ProfileCache::clear_classifieds`]. A viewer with no
/// entry gets nothing, as `TryGetValue` that misses leaves `uce` null and the `if`
/// skips.
fn flush_classifieds(profiles: &ProfilesClient, agent: Uuid) {
    let cache = profiles.cache();
    let now = Instant::now();
    locked(&cache, |cache| {
        cache.clear_classifieds(agent, now);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // Q921's (399). The handler is `user_preferences.rs`'s and not this module's,
    // but the harness below is this module's — the same `Services`, the same stub
    // and the same `SUCCESS`/`REFUSED` envelopes Q861's four writes are driven
    // against — so the legs live here beside theirs and not in a third module of
    // the same shape.
    use crate::user_preferences::{no_subscriber, user_preferences_request};
    use ferroan_region::profiles::{PROFILE_CACHE_EXPIRE, ProfileCache, ProfileCacheEntry};
    use ferroan_services::profiles::UserProfilePick;
    use serde_json::{Value, json};
    use std::collections::HashMap;

    /// The capture's success envelope for a method whose connector answers
    /// `return true` with no result: `fixtures/profiles/service.json`'s
    /// "picks_delete" step replies `{"id":"1","jsonrpc":"2.0"}`, and
    /// `UserProfilesHandlers.cs` 316-340 and 457-484 answer `SerializeMembers` of
    /// the model for the two writes that carry one. An empty `result` map is a
    /// legal member set for both, and these four handlers read neither.
    const SUCCESS: &str = r#"{"id":"1","jsonrpc":"2.0","result":{}}"#;

    /// The capture's failure envelope, verbatim from the "classified_delete" step:
    /// `{"id":"1","jsonrpc":"2.0","error":{"code":-32604,"message":"data error
    /// removing record"}}`. `JsonRpcRequestManager.cs` 106-111 and 174-180 turn an
    /// `error` member into the `false` every one of the four alerts on.
    const REFUSED: &str = r#"{"id":"1","jsonrpc":"2.0","error":{"code":-32604,"message":"data error removing record"}}"#;

    /// A serving task that stops with the test that started it. Dropping a
    /// `JoinHandle` detaches its task rather than cancelling it, so the stub below
    /// holds this guard instead of the handle; `profile_bridge.rs` 811-822 states
    /// the rule and the two are not shared, because a private item of one
    /// module's `#[cfg(test)]` block is not in another's.
    struct Server(tokio::task::JoinHandle<()>);

    impl Drop for Server {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    /// The profiles service's one route: it answers `reply` to every request and
    /// records the request body it was sent, so a leg's witness is what went out
    /// and not only that something did.
    async fn stub(reply: &'static str) -> (std::net::SocketAddr, Arc<Mutex<Vec<String>>>, Server) {
        stub_text(reply.to_owned()).await
    }

    /// A connector with the section `Initialise` (275-315) needs, pointing at a
    /// stub: the registered half of what the probe below refuses.
    fn registered(addr: std::net::SocketAddr) -> ProfilesClient {
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{addr}/\n"
        ))
        .expect("the ini");
        ProfilesClient::from_config(&config).expect("the connector")
    }

    /// [`registered`] with a `[Modules]` section whose `UserManagementModule` key
    /// names neither user-management class, so `Initialise`'s two returns leave the
    /// module on and `RegionLoaded`'s third disable (370-376) is the one that
    /// binds. `UserManagementModule.cs` 97-98 compares the key against the class's
    /// own `Name` — `"BasicUserManagementModule"` (111-114) — with the `GetString`
    /// default set to that same `Name`, so an absent key enables it and a present
    /// one has to match; `HGUserManagementModule.cs` 46-48 reads the key with a
    /// `null` default and 57-59 names it `"HGUserManagementModule"`, so only that
    /// value seeds the second. A third name seeds neither, the loader's
    /// `Setup_<id>` skip (`RegionModulesControllerPlugin.cs` 154-158, the two ids
    /// `OpenSim.Region.CoreModules.addin.xml` 56-57) never coming into it.
    fn registered_without_user_management(addr: std::net::SocketAddr) -> ProfilesClient {
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{addr}/\n\
             [Modules]\nUserManagementModule=SomeOtherUserManagementModule\n"
        ))
        .expect("the ini");
        ProfilesClient::from_config(&config).expect("the connector")
    }

    /// [`registered`] with the loader's own disable: a valid `[UserProfiles]`
    /// section pointing at a stub, basic user management seeded, and
    /// `[Modules] Setup_UserProfilesModule=disabled`.
    ///
    /// `OpenSim.Region.CoreModules.addin.xml` 44 names `UserProfileModule` under
    /// the id `UserProfilesModule` with a `<RegionModule>` element, so
    /// `RegionModulesControllerPlugin.cs` 114-119 files it among the non-shared
    /// nodes and 348's loop constructs it — the loop that reads `Setup_<ID>` at
    /// 353 and `continue`s at 356-357 on the literal `disabled`. The class is
    /// never instantiated, so its `Initialise` (275-315) never runs, `Enabled`
    /// stays at its field default and `RegionLoaded`'s 378 never subscribes
    /// `OnNewClient`.
    fn module_disabled(addr: std::net::SocketAddr) -> ProfilesClient {
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{addr}/\n\
             [Modules]\nSetup_UserProfilesModule=disabled\n"
        ))
        .expect("the ini");
        ProfilesClient::from_config(&config).expect("the connector")
    }

    /// The account service's answer for an id no account holds. The live
    /// owner-lookups run records it (`fixtures/owner-lookups/README.md`: "An
    /// unknown id is `result` `null`"), and `grid.rs` 820-823 reads that as the
    /// miss 1327-1328's `IsLocalGridUser` answers false on: `u != null && …` with `u`
    /// null.
    const ACCOUNT_UNKNOWN: (u16, &str) = (
        200,
        "<ServerResponse><result>null</result></ServerResponse>",
    );

    /// The same read answered with a row: `result` as a map, the one shape
    /// `get_account` keeps, carrying the two names `account_name` reads. The
    /// committed witness for that shape is `set_home_drive.rs` 530-538, the
    /// sibling port of the same 1312-1335 question, and 1326's `GetUserAccount`
    /// answers a non-null account from it, which is what makes 1334 true.
    const ACCOUNT_ROW: (u16, &str) = (
        200,
        "<ServerResponse><result type=\"List\"><FirstName>Ann</FirstName>\
         <LastName>Smith</LastName></result></ServerResponse>",
    );

    /// A read that failed rather than missed: a non-2xx status.
    /// `UserAccountServicesConnector.cs` 383-386 catches the throw and
    /// `GetUserAccount` returns null, so 1327-1328 answers false and 1923-1924 blanks
    /// the URI exactly as a miss does. The sibling port's test for the same leg is
    /// `set_home_drive.rs` 920-944.
    const ACCOUNT_FAILED: (u16, &str) = (500, "<ServerResponse/>");

    /// The account service's one route, answering `(status, reply)` and recording
    /// every request body, so a locality test witnesses the read that was made and
    /// not only the write that was not. The status is a parameter and not always
    /// 200 because [`Services::endpoint`] has a third outcome: a failed call is
    /// `Err` where a miss is `Ok(None)`, and 1922 reads the sender's URI either way.
    /// Bind before serve, as `set_home_drive.rs` 560-563 states.
    async fn account_stub(
        answer: (u16, &'static str),
    ) -> (String, Arc<Mutex<Vec<String>>>, Server) {
        let (status, reply) = answer;
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&calls);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the bind");
        let addr = listener.local_addr().expect("the address");
        let handle = tokio::spawn(async move {
            let app = axum::Router::new().fallback(move |body: String| {
                let recorded = Arc::clone(&recorded);
                async move {
                    recorded.lock().expect("the calls").push(body);
                    (
                        axum::http::StatusCode::from_u16(status).expect("the status"),
                        [(axum::http::header::CONTENT_TYPE, "text/xml")],
                        reply.to_owned(),
                    )
                }
            });
            axum::serve(listener, app).await.expect("the serve");
        });
        (format!("http://{addr}"), calls, Server(handle))
    }

    /// A frame with nobody in it, as `attachment_walk.rs` 361-364 builds one: the
    /// scene 1445's `FindPresence` answers null from.
    fn empty_frame() -> Arc<TerrainFrame> {
        Arc::new(TerrainFrame::start_without_map().expect("a frame starts"))
    }

    /// A `Services` over a connector and that empty frame, with no account service
    /// configured: 1323-1324's "no account service at all" answers every sender
    /// local, so the write reaches the stub, and 1445's `FindPresence` answers null
    /// for every target, so no note is refused as an NPC's. The tests that need
    /// either half otherwise build their own pair.
    fn services(profiles: ProfilesClient) -> Services {
        Services::new(
            profiles,
            String::new(),
            Uuid::nil(),
            empty_frame(),
            no_arrivals(),
        )
    }

    /// `Arrivals` over nobody, which is 1922's foreign half with no retained
    /// identity behind it: the answer is `None`, 897's empty string follows, and
    /// every endpoint is the blank one all four test for. A sender the account
    /// service holds a row for never asks it — 1920 answers local before 1922 runs —
    /// so the empty book is the right stand-in for the tests above that configure no
    /// account service.
    fn no_arrivals() -> Arrivals {
        arrivals(Vec::new())
    }

    /// `Arrivals` over seated senders, standing in for the book
    /// [`ferroan_region::simulation::SimulationState::circuit_service_url`] reads.
    /// The list is keyed by agent because the lookup is by agent, and an agent it
    /// does not hold answers `None` the way a circuit that carried no such key does.
    /// What the book holds is measured where the book is filled — the arrival's
    /// `serviceurls` are parsed at accept and retained there — and not here, so a
    /// test of the endpoint's answer and a test of the lookup do not share a stub.
    fn arrivals(seated: Vec<(Uuid, String)>) -> Arrivals {
        Arc::new(move |agent: Uuid| {
            seated
                .iter()
                .find(|(id, _)| *id == agent)
                .map(|(_, url)| url.clone())
        })
    }

    /// Seat one NPC on a frame that is already running, as
    /// `Scene.AddNewAgent(npcAvatar, PresenceType.Npc)` (`NPCModule.cs` 228)
    /// does. A created NPC is made root by the arrival `CompleteMovement` runs
    /// (234), so its row is not a child agent and `FindPresence` (1957-1964)
    /// hands it back.
    async fn seat_npc(frame: &TerrainFrame, npc: Uuid) {
        frame
            .create_npc(ferroan_scene::npc::NpcCreate {
                agent_id: Some(npc),
                first_name: "Seam".to_owned(),
                last_name: "Npc".to_owned(),
                position: [128.0, 128.0, 25.0],
                owner: Uuid::from_u128(1),
                sense_as_agent: false,
                group_title: String::new(),
                group_id: Uuid::nil(),
                appearance: ferroan_scene::npc::NpcAppearance {
                    outfit: Default::default(),
                    visual_params: vec![7, 7],
                    texture: vec![8],
                    height: 1.9,
                    hover: 0.0,
                },
            })
            .expect("a running frame takes the create")
            .wait()
            .await
            .expect("the frame answered")
            .expect("the create landed");
    }

    /// A frame holding one **root** NPC, the only presence 1445-1450's guard
    /// refuses.
    async fn npc_frame(npc: Uuid) -> Arc<TerrainFrame> {
        let frame = empty_frame();
        seat_npc(&frame, npc).await;
        frame
    }

    /// One entry holding a classified list and two picks, as `picks_request` and
    /// `pick_info_request` would have left it.
    fn seeded(profiles: &ProfilesClient, agent: Uuid, keep: Uuid, drop: Uuid) {
        let cache = profiles.cache();
        let now = Instant::now();
        let entry = ProfileCacheEntry {
            picks_list: Some(vec![(drop, "Gone".to_owned()), (keep, "Stays".to_owned())]),
            picks: Some(HashMap::from([
                (
                    drop,
                    UserProfilePick {
                        pick_id: drop,
                        ..UserProfilePick::new()
                    },
                ),
                (
                    keep,
                    UserProfilePick {
                        pick_id: keep,
                        ..UserProfilePick::new()
                    },
                ),
            ])),
            classifieds_lists: Some(vec![(drop, "East Ad".to_owned())]),
            // Q921's six fields stay at their defaults, which is what the two
            // handlers named above leave them: neither reads `props`, and the
            // entry's waiting list is empty until a (169) finds it.
            ..ProfileCacheEntry::default()
        };
        locked(&cache, |cache| cache.insert(agent, entry, now));
    }

    /// 1442-1443: the library owner's notes are never written, and the return is
    /// before the service, so the stub sees no request at all.
    #[tokio::test]
    async fn the_library_owner_s_notes_are_never_written() {
        let (addr, calls, _server) = stub(SUCCESS).await;
        let services = services(registered(addr));
        let answer = avatar_notes_update(
            services.clone(),
            Uuid::from_u128(1),
            SceneAvatarNotes {
                target: MR_OPEN_SIM,
                notes: "a note".to_owned(),
            },
        );
        assert!(
            matches!(answer.reply().await, Ok(SceneReply::Missing)),
            "1443 returns the empty reply, as a successful write does"
        );
        assert!(
            calls.lock().expect("the calls").is_empty(),
            "1442-1443 returns before the service is reached"
        );
    }

    /// The three exits every one of the four shares: an unregistered connector has
    /// no endpoint, which is the empty string 830, 1355, 1461 and 1497 test with
    /// `IsNullOrWhiteSpace`, and all four answer nothing and send nothing.
    #[test]
    fn an_unregistered_region_writes_nothing_for_any_of_the_four() {
        let services = services(ProfilesClient::default());
        assert!(!services.profiles().registered());
        let agent = Uuid::from_u128(1);
        let target = Uuid::from_u128(2);
        let answers = [
            avatar_notes_update(
                services.clone(),
                agent,
                SceneAvatarNotes {
                    target,
                    notes: "a note".to_owned(),
                },
            ),
            classified_delete(services.clone(), agent, target),
            pick_delete(services.clone(), agent, target),
            update_user_info(
                services.clone(),
                agent,
                SceneUserInfo {
                    im_via_email: true,
                    visible: true,
                },
            ),
        ];
        for answer in answers {
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Missing))),
                "a write answered something other than nothing with no connector"
            );
        }
    }

    /// 1918-1934's foreign half with nothing seated behind it, and the silent return
    /// all four run on it. 1920's `IsLocalGridUser` asks the account service for the
    /// sender's row, the service holds no account for this id, and 1922 then reads
    /// the sender's `ProfileServerURI` out of the retained book: no arrival is
    /// seated here, so 897's empty string is the answer, 1923-1924 blanks it, and
    /// 1460-1461, 1355-1358, 1497-1498 and 831-832 return with no packet — which is
    /// also the review's other half: **no service call**, so the profiles stub
    /// records nothing while the account stub records one locality read per write.
    ///
    /// 834-838's modal is the one branch this test does not reach, and the reason is
    /// the empty book and not an unreachable branch: the modal needs a URI that is
    /// not blank, and what seats one is a foreign sender whose arriving circuit
    /// carried `ProfileServerURI`. The two tests below —
    /// `a_foreign_classified_delete_raises_the_modal_and_calls_no_service` and
    /// `a_visitor_s_three_writes_land_at_its_home_grid` — are those; this one is the
    /// blank-URI case the review asks to keep silent.
    #[tokio::test]
    async fn a_stranger_s_write_reaches_no_profile_service() {
        let (addr, calls, _profiles) = stub(SUCCESS).await;
        let (account, account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
        let scope = Uuid::from_u128(0x861a_0001);
        let services = Services::new(
            registered(addr),
            account,
            scope,
            empty_frame(),
            no_arrivals(),
        );
        let agent = Uuid::from_u128(0x861a_0002);
        let target = Uuid::from_u128(0x861a_0003);
        let answers = [
            avatar_notes_update(
                services.clone(),
                agent,
                SceneAvatarNotes {
                    target,
                    notes: "a note".to_owned(),
                },
            ),
            classified_delete(services.clone(), agent, target),
            pick_delete(services.clone(), agent, target),
            update_user_info(
                services.clone(),
                agent,
                SceneUserInfo {
                    im_via_email: true,
                    visible: true,
                },
            ),
        ];
        for answer in answers {
            assert!(
                matches!(answer.reply().await, Ok(SceneReply::Missing)),
                "a stranger's write answered something other than nothing"
            );
        }
        assert!(
            calls.lock().expect("the calls").is_empty(),
            "the endpoint 1922-1924 resolved for a stranger is blank, so all four \
             returned before the call"
        );
        let bodies = account_calls.lock().expect("the calls").clone();
        assert_eq!(
            bodies.len(),
            4,
            "1920 runs once per write, and the read is the pin's own post: {bodies:?}"
        );
        assert_eq!(
            bodies[0],
            format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getaccount&ScopeID={scope}&UserID={agent}"),
            "the locality read is `grid::account_name`'s post, as `set_home_drive.rs` \
             856-860 pins for the same call"
        );
    }

    /// 1326's `GetUserAccount` answering a row, which is the one outcome
    /// [`Services::endpoint`] reaches that no other test configures: [`services`]
    /// hands every account URI the empty string, so 1323-1324 answers local with no
    /// read at all and the stranger's test above answers a miss. A row makes 1334
    /// true, 1928-1932 resolves the region's own `ProfileServerUri` and the write
    /// goes to it carrying the members 1452-1457 builds — the locality read decides
    /// *whether* a write is made and never *what* it carries, which is the claim
    /// this leg exists to witness.
    #[tokio::test]
    async fn an_account_row_makes_the_sender_local_and_the_write_lands() {
        let (addr, calls, _profiles) = stub(SUCCESS).await;
        let (account, account_calls, _account) = account_stub(ACCOUNT_ROW).await;
        let scope = Uuid::from_u128(0x861a_0001);
        let services = Services::new(
            registered(addr),
            account,
            scope,
            empty_frame(),
            no_arrivals(),
        );
        let agent = Uuid::from_u128(0x861a_0002);
        let target = Uuid::from_u128(0x861a_0003);

        avatar_notes_update(
            services,
            agent,
            SceneAvatarNotes {
                target,
                notes: "a note".to_owned(),
            },
        )
        .reply()
        .await
        .expect("the call was made");

        let bodies: Vec<Value> = calls
            .lock()
            .expect("the calls")
            .iter()
            .map(|body| serde_json::from_str(body).expect("the envelope"))
            .collect();
        assert_eq!(
            bodies.len(),
            1,
            "1928-1932 resolved the region's own URI for a local sender, so the \
             write reached the connector"
        );
        assert_eq!(
            bodies[0]["method"],
            json!("avatar_notes_update"),
            "the connector's own method name, as 1464's registration reaches it"
        );
        assert_eq!(
            bodies[0]["params"],
            json!({"UserId": agent.to_string(), "TargetId": target.to_string(), "Notes": "a note"}),
            "1452-1457: the row decides nothing about the members"
        );
        assert_eq!(
            account_calls.lock().expect("the calls").len(),
            1,
            "1920's locality read ran once for the one write"
        );
    }

    /// 1326's failed read, which reaches [`Services::endpoint`]'s `Err` arm and from
    /// there the same resolution the stranger's `Ok(None)` arm reaches. The pin's
    /// connector catches the throw at 383-386 and hands `GetUserAccount` a null
    /// account, so 1327-1328 answers false and 1922 reads the sender's URI either way;
    /// with no arrival seated the book answers nothing, 1923-1924 blanks it, and all
    /// four return with no packet and no service call — the same silence a stranger
    /// gets, reached the other way. What the arm owes beyond that is the warning and
    /// the guarantee that a body the account service refused is refused here rather
    /// than unwrapped, which is the whole of the outside input this port reads. That
    /// the same failed read still sends the write to a home grid the arrival named is
    /// `a_visitor_s_three_writes_land_at_its_home_grid`, which runs both answers.
    #[tokio::test]
    async fn a_failed_account_read_writes_nothing_for_any_of_the_four() {
        let (addr, calls, _profiles) = stub(SUCCESS).await;
        let (account, account_calls, _account) = account_stub(ACCOUNT_FAILED).await;
        let scope = Uuid::from_u128(0x861a_0011);
        let services = Services::new(
            registered(addr),
            account,
            scope,
            empty_frame(),
            no_arrivals(),
        );
        let agent = Uuid::from_u128(0x861a_0012);
        let target = Uuid::from_u128(0x861a_0013);
        let answers = [
            avatar_notes_update(
                services.clone(),
                agent,
                SceneAvatarNotes {
                    target,
                    notes: "a note".to_owned(),
                },
            ),
            classified_delete(services.clone(), agent, target),
            pick_delete(services.clone(), agent, target),
            update_user_info(
                services,
                agent,
                SceneUserInfo {
                    im_via_email: true,
                    visible: true,
                },
            ),
        ];
        for answer in answers {
            assert!(
                matches!(answer.reply().await, Ok(SceneReply::Missing)),
                "a failed locality read answered something other than nothing"
            );
        }
        assert!(
            calls.lock().expect("the calls").is_empty(),
            "the endpoint a failed read left blank is the empty string all four \
             test with, so none reached the service"
        );
        assert_eq!(
            account_calls.lock().expect("the calls").len(),
            4,
            "1920 runs once per write and each of the four reads failed"
        );
    }

    /// 1922's foreign half with an arrival behind it: a visitor whose home grid
    /// handed this region a `ProfileServerURI` on the circuit it arrived on. 1459,
    /// 1354 and 1496 discard 1918-1934's `foreign` half and then post to it — 1464,
    /// 1362 and 1501 — so the destination is the home grid and not this region's own
    /// `[UserProfiles] ProfileServiceURL`. Both stubs are bound and both record, so
    /// the witness is the pair: one request per write at the home grid's stub, none
    /// at the region's.
    ///
    /// The two account answers run in one loop because 1922 reads the URI the same
    /// way for both — a miss and a caught failure are 1327-1328's false alike, and
    /// 1923-1926 then answers the home grid's URI. What each write *carries* is the
    /// local case's business, and the account-row test above asserts it; what this
    /// one owes is the destination and the reply.
    #[tokio::test]
    async fn a_visitor_s_three_writes_land_at_its_home_grid() {
        for answer in [ACCOUNT_UNKNOWN, ACCOUNT_FAILED] {
            let (home_addr, home_calls, _home) = stub(SUCCESS).await;
            let (local_addr, local_calls, _local) = stub(SUCCESS).await;
            let (account, _account_calls, _account) = account_stub(answer).await;
            let agent = Uuid::from_u128(0x861b_0002);
            let target = Uuid::from_u128(0x861b_0003);
            let services = Services::new(
                registered(local_addr),
                account,
                Uuid::from_u128(0x861b_0001),
                empty_frame(),
                // `LLLoginService.cs` 1109-1110 appends a `/` to every value, so
                // this is the shape the arriving circuit carries and the shape
                // `HostUri::parse` has to give the port back from.
                arrivals(vec![(agent, format!("http://{home_addr}/"))]),
            );

            let notes = avatar_notes_update(
                services.clone(),
                agent,
                SceneAvatarNotes {
                    target,
                    notes: "a note".to_owned(),
                },
            )
            .reply()
            .await;
            let picks = pick_delete(services.clone(), agent, target).reply().await;
            let preferences = update_user_info(
                services.clone(),
                agent,
                SceneUserInfo {
                    im_via_email: true,
                    visible: true,
                },
            )
            .reply()
            .await;

            assert!(
                matches!(notes, Ok(SceneReply::Missing)),
                "1470: a note that landed sends no packet, wherever it landed"
            );
            assert!(
                matches!(preferences, Ok(SceneReply::Missing)),
                "1507: a preference write that landed sends no packet"
            );
            assert!(
                matches!(&picks,
                    Ok(SceneReply::Picks { target: sender, picks })
                        if sender == &agent && picks.is_empty()),
                "1379-1382: the viewer held no cached list, so the (178) carries the \
                 empty dictionary 1382 builds"
            );

            let methods: Vec<Value> = home_calls
                .lock()
                .expect("the calls")
                .iter()
                .map(|body| serde_json::from_str::<Value>(body).expect("the envelope"))
                .map(|body| body["method"].clone())
                .collect();
            assert_eq!(
                methods,
                vec![
                    json!("avatar_notes_update"),
                    json!("picks_delete"),
                    json!("user_preferences_update"),
                ],
                "1464, 1362 and 1501 posted to the URI 1922 resolved, in the order \
                 the three writes were made"
            );
            assert!(
                local_calls.lock().expect("the calls").is_empty(),
                "1928-1932's `ProfileServerUri` is the local answer and a foreign \
                 sender never reaches it"
            );
        }
    }

    /// 834-838: the one of the four that is a modal, and the one that makes no
    /// service call at all. A foreign sender whose home grid the region *can* name
    /// is asked to change its classifieds there and the method returns — 840-843's
    /// parameters are never built, 844's call is never made and 851-859's flush
    /// never runs. This is the branch the module doc used to call unreachable, and
    /// what makes it reachable is the seated arrival and not anything else.
    ///
    /// The cache entry is seeded so the flush's absence is witnessed and not merely
    /// assumed: 851-859 would have cleared `classifieds_lists`, so the entry still
    /// holding its list afterwards is the evidence the modal came before it.
    #[tokio::test]
    async fn a_foreign_classified_delete_raises_the_modal_and_calls_no_service() {
        let (home_addr, home_calls, _home) = stub(SUCCESS).await;
        let (local_addr, local_calls, _local) = stub(SUCCESS).await;
        let (account, account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
        let profiles = registered(local_addr);
        let agent = Uuid::from_u128(0x861c_0001);
        let gone = Uuid::from_u128(0x861c_0002);
        let services = Services::new(
            profiles.clone(),
            account,
            Uuid::from_u128(0x861c_0003),
            empty_frame(),
            arrivals(vec![(agent, format!("http://{home_addr}/"))]),
        );
        let cache = profiles.cache();
        seeded(&profiles, agent, Uuid::from_u128(0x861c_0004), gone);

        assert!(
            matches!(
                classified_delete(services, agent, gone).reply().await,
                Ok(SceneReply::Alert { message, modal: true })
                    if message == "Please change classifieds on your home grid"
            ),
            "836 raises the module's own text, modal — the one modal of the four"
        );
        assert!(
            home_calls.lock().expect("the calls").is_empty()
                && local_calls.lock().expect("the calls").is_empty(),
            "834-838 returns before the parameters at 840-843 and the call at 844, \
             so neither the home grid's nor this region's service is asked"
        );
        assert_eq!(
            account_calls.lock().expect("the calls").len(),
            1,
            "1920 ran once: 836 is behind 831-832's endpoint read, so the locality \
             read is what told the region the sender was a stranger's"
        );
        assert_eq!(
            locked(&cache, |cache| cache
                .get(agent, Instant::now())
                .and_then(|entry| entry.classifieds_lists))
            .map(|list| list.len()),
            Some(1),
            "851-859 did not run, so the cached list is still there for the next \
             `avatarclassifiedsrequest` to serve"
        );
    }

    /// 836's modal behind the two home-grid hostnames the review's FIX admitted:
    /// an absolute DNS name's empty final label and a label outside ASCII, each
    /// recorded `Dns` in `fixtures/grid/host-names.txt` as `name-osgrid-dot` and
    /// `iri-e9-domain`, and each one `ferroan-config`'s default narrowing turned
    /// away — so 1922 answered 1924's blank and the viewer was told nothing, which
    /// is the silence this row removes.
    ///
    /// The modal makes no service call at all, 834-838 returning before 843's, so
    /// the host need not resolve and no stub stands in for the home grid. What is
    /// witnessed is the modal, this region's stub empty and one `getaccount` post:
    /// the last being 1920's locality read, which is what told the region the
    /// sender was a stranger's and therefore that 831-832's test passed.
    /// `the_arriving_uri_is_resolved_through_the_pin_s_grammar` witnesses the same
    /// two texts at the endpoint and
    /// `a_visitor_s_three_writes_land_at_its_home_grid` the three posts a resolved
    /// foreign URI draws, the two legs this test does not repeat.
    #[tokio::test]
    async fn a_home_grid_hostname_the_narrowing_refused_still_raises_the_modal() {
        for text in [
            "https://profiles.example.org.:8443/",
            "https://b\u{fc}cher.example:8443/",
        ] {
            let (local_addr, local_calls, _local) = stub(SUCCESS).await;
            let (account, account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
            let agent = Uuid::from_u128(0x861f_0001);
            let gone = Uuid::from_u128(0x861f_0002);
            let services = Services::new(
                registered(local_addr),
                account,
                Uuid::from_u128(0x861f_0003),
                empty_frame(),
                arrivals(vec![(agent, text.to_owned())]),
            );

            assert!(
                matches!(
                    classified_delete(services, agent, gone).reply().await,
                    Ok(SceneReply::Alert { message, modal: true })
                        if message == "Please change classifieds on your home grid"
                ),
                "836 raises the modal for {text}, which 1922 resolved instead of \
                 blanking"
            );
            assert!(
                local_calls.lock().expect("the calls").is_empty(),
                "834-838 returns before 844's call, so this region's service is \
                 asked nothing for {text}"
            );
            assert_eq!(
                account_calls.lock().expect("the calls").len(),
                1,
                "1920 ran once for {text}: 836 is behind 831-832's endpoint read, \
                 so the locality read is what told the region the sender was a \
                 stranger's"
            );
        }
    }

    /// 1923-1924's blanking reached from a seated arrival rather than from an empty
    /// book: the circuit carried text and `new OSHHTPHost(turl)` refused it, so
    /// 916-917's `IsValidHost` is clear, 919 answers the empty string, and all four
    /// return exactly as they do for a stranger. The five texts are five of the
    /// constructor's refusals — a host `Uri.CheckHostName` will not answer, a port
    /// outside [0, 65535], a path the port parse cannot read, an empty label that
    /// is not the last one, and the same out-of-range port behind a host the
    /// review's FIX admitted — each a leg of `GridInfo.cs` 187-279 that
    /// [`HostUri`] carries and that `fixtures/grid-port/measurements.txt` measures.
    /// The last two are here because admitting the two hostname forms must not
    /// admit anything else: the port is still tested before the host, and an empty
    /// label still refuses unless it is the absolute name's final one, which
    /// `label-a-dot2-b` in `fixtures/grid/host-names.txt` records as `Unknown`.
    #[tokio::test]
    async fn a_home_grid_uri_the_pin_s_grammar_refuses_is_still_silent() {
        for text in [
            "http://ho st:8001/",
            "http://home.invalid:99999/",
            "http://home.invalid:8001/grid/rpc",
            "http://a..b:8001/",
            "https://profiles.example.org.:99999/",
        ] {
            let (local_addr, local_calls, _local) = stub(SUCCESS).await;
            let (account, _account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
            let agent = Uuid::from_u128(0x861d_0001);
            let target = Uuid::from_u128(0x861d_0002);
            let services = Services::new(
                registered(local_addr),
                account,
                Uuid::from_u128(0x861d_0003),
                empty_frame(),
                arrivals(vec![(agent, text.to_owned())]),
            );
            let answers = [
                avatar_notes_update(
                    services.clone(),
                    agent,
                    SceneAvatarNotes {
                        target,
                        notes: "a note".to_owned(),
                    },
                ),
                classified_delete(services.clone(), agent, target),
                pick_delete(services.clone(), agent, target),
                update_user_info(
                    services,
                    agent,
                    SceneUserInfo {
                        im_via_email: true,
                        visible: true,
                    },
                ),
            ];
            for answer in answers {
                assert!(
                    matches!(answer.reply().await, Ok(SceneReply::Missing)),
                    "the refused URI {text} leaves 919's empty string and all four \
                     returned before any call"
                );
            }
            assert!(
                local_calls.lock().expect("the calls").is_empty(),
                "a URI the grammar refuses is 1924's blank, and a blank endpoint \
                 reaches no service"
            );
        }
    }

    /// [`Services::endpoint`]'s foreign half on its own, one seated sender per text,
    /// because the three tests above witness the outcome and not the grammar. What
    /// is witnessed is 1922-1926's answer: the text runs through `new OSHHTPHost`
    /// and `IsValidHost`, and what comes back is `.URI` — always with a port, always
    /// lower-case, never a path. The trailing `/` `LLLoginService.cs` 1109-1110
    /// appended is gone and the port is back, which is the round trip 915-917 and
    /// 952-954 make; the two scheme-less and out-of-range texts answer the empty
    /// string 919 and 958 return. The last two are the review's FIX: an absolute
    /// DNS name and an internationalised label, each a hostname the pin's
    /// `OSHHTPHost` keeps and `ferroan-config`'s default narrowing refused, so each
    /// used to answer 1924's blank and take the three writes and 836's modal with
    /// it.
    #[tokio::test]
    async fn the_arriving_uri_is_resolved_through_the_pin_s_grammar() {
        let (addr, _calls, _server) = stub(SUCCESS).await;
        let (account, _account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
        let id = |n: u128| Uuid::from_u128(0x861e_0010 + n);
        let seated = vec![
            (id(1), format!("http://{addr}/")),
            (id(2), format!("HTTP://{addr}/")),
            (id(3), "https://Home.Invalid:8081/".to_owned()),
            (id(4), "http://home.invalid/".to_owned()),
            (id(5), String::new()),
            (id(6), "http://ho st:8001/".to_owned()),
            (id(7), "http://home.invalid:99999/".to_owned()),
            (id(8), "http://home.invalid:8001/grid/rpc".to_owned()),
            (id(9), "http".to_owned()),
            // The two host forms the review's FIX named. Both answer `Dns` to
            // `Uri.CheckHostName` — `osgrid.org.` is recorded as
            // `name-osgrid-dot` and `é.example` as `iri-e9-domain` in
            // `fixtures/grid/host-names.txt` — and the narrowing
            // `ferroan-config` gates on by default turns each away, which is
            // what [`pin_host_gate`] replaces.
            (id(10), "https://profiles.example.org.:8443/".to_owned()),
            (id(11), "https://b\u{fc}cher.example:8443/".to_owned()),
            // The review's second FIX: an internationalised label that carries a
            // Greek capital sigma before the hyphen. `ToLowerInvariant` answers a
            // regular sigma there and Rust's `str::to_lowercase` answered the final
            // one, which is a different outbound name and not a different spelling
            // of the same one.
            (
                id(12),
                "https://\u{0392}\u{039F}\u{039B}\u{039F}\u{03A3}-grid.example:8443/".to_owned(),
            ),
        ];
        let services = Services::new(
            registered(addr),
            account,
            Uuid::from_u128(0x861e_0001),
            empty_frame(),
            arrivals(seated),
        );
        let expected = [
            // The arrival's trailing `/` dropped and the written port given back.
            (1, Endpoint::Foreign(format!("http://{addr}"))),
            // The whole string lower-cased before it is parsed, scheme included.
            (2, Endpoint::Foreign(format!("http://{addr}"))),
            // The scheme is kept and the host lower-cased.
            (3, Endpoint::Foreign("https://home.invalid:8081".to_owned())),
            // No port written, so the scheme's default and `URI` carries it anyway.
            (4, Endpoint::Foreign("http://home.invalid:80".to_owned())),
            // 897's empty string: nothing to parse.
            (5, Endpoint::Blank),
            // `CheckHostName` refuses the space.
            (6, Endpoint::Blank),
            // The port lies outside [0, 65535].
            (7, Endpoint::Blank),
            // The port parse cannot read a path.
            (8, Endpoint::Blank),
            // The four-letter "http" throws at `url[4]` and the constructor catches.
            (9, Endpoint::Blank),
            // An absolute DNS name's empty final label, kept as the cut left it.
            (
                10,
                Endpoint::Foreign("https://profiles.example.org.:8443".to_owned()),
            ),
            // A label outside ASCII, kept as written and lower-cased with the
            // rest of the string, which `ToLowerInvariant` leaves this alone.
            (
                11,
                Endpoint::Foreign("https://b\u{fc}cher.example:8443".to_owned()),
            ),
            // The pin's own answer, recorded as `reviewer-final-sigma` in
            // `fixtures/grid/host-uri.txt`: a regular sigma, U+03C3, where the
            // region's `str::to_lowercase` answered the final one, U+03C2.
            (
                12,
                Endpoint::Foreign(
                    "https://\u{03B2}\u{03BF}\u{03BB}\u{03BF}\u{03C3}-grid.example:8443".to_owned(),
                ),
            ),
        ];
        for (n, want) in expected {
            assert_eq!(
                services.endpoint(id(n)).await,
                want,
                "1922-1926's answer for the text seated at {n}"
            );
        }
    }

    /// The two host strings the review's FIX named, read straight off the gate
    /// rather than through a seated arrival. The wiring test above shows what the
    /// lookup answers for them; this shows the gate's own verdict on the exact
    /// text, and that the narrowing below `ferroan-config` is what refused it.
    ///
    /// The witness is `Uri.CheckHostName` at the pin, read through
    /// `ferroan-services`'s port of it. That port is not asserted here against a
    /// second implementation: `the_accept_set_is_the_pins` in
    /// `crates/ferroan-services/src/grid/host_name.rs` compares it against every
    /// row of `fixtures/grid/host-names.txt`, all 457 of them run through
    /// `Uri.CheckHostName` on .NET 10.0.15, and `cargo xtask grid host-names-verify`
    /// re-runs that recording against this machine's runtime. Two of those rows are
    /// the forms in question — `name-osgrid-dot` (`osgrid.org.`, the empty final
    /// label) and `iri-e9-domain` (`é.example`, the label outside ASCII) — so the
    /// verdict on these two strings rests on the same measured answer as the whole
    /// gate does, and not on a rule invented here.
    #[test]
    fn the_two_host_forms_the_review_named_are_dns_to_the_port() {
        for host in ["profiles.example.org.", "b\u{fc}cher.example"] {
            assert_eq!(
                ferroan_services::grid::check_host_name(&host.encode_utf16().collect::<Vec<u16>>()),
                Some(ferroan_services::grid::HostNameType::Dns),
                "the recording's {host} form is a DNS name, not an unknown or basic one"
            );
            assert!(
                pin_host_gate(host),
                "the gate the FIX asks for keeps {host}"
            );
            // The narrowing `HostUri::parse` gates on by default refuses both, which
            // is the divergence `pin_host_gate` exists to replace and the reason
            // this is not a test of the default parse.
            assert_eq!(
                ferroan_config::grid_info::HostUri::parse(&format!("https://{host}:8443/")),
                ferroan_config::grid_info::Parsed::Invalid,
                "the default narrowing still refuses {host}, so the seam is what fixes it"
            );
        }
    }

    /// One row of `fixtures/grid/host-uri.txt` this test reads: the case's label,
    /// the arriving text, whether `new OSHHTPHost` kept it and the `URI` it built.
    struct Recorded {
        label: String,
        input: String,
        valid: bool,
        uri: String,
    }

    /// One hex field of the recording, `-` for the empty text, decoded and then
    /// re-encoded to the same upper-case spelling so a row this side reads
    /// differently from the probe fails here rather than answering a name the
    /// recording never carried.
    fn hex_field(line: &str, label: &str, field: &str) -> String {
        if field == "-" {
            return String::new();
        }
        let bytes: Vec<u8> = field
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let text = std::str::from_utf8(pair)
                    .unwrap_or_else(|error| panic!("{line}: {label} field {field}: {error}"));
                u8::from_str_radix(text, 16)
                    .unwrap_or_else(|error| panic!("{line}: {label} field {field}: {error}"))
            })
            .collect();
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|error| panic!("{line}: {label} is not UTF-8: {error}"));
        let reencoded: String = text
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        assert_eq!(
            reencoded, field,
            "{line}: {label} re-encodes to another spelling"
        );
        text
    }

    /// Every `URI` row of the recording `new OSHHTPHost(url)` made at Pin10
    /// `7dbaf74dd6` on .NET 10.0.15, written by `cargo xtask grid
    /// host-uri-generate` and re-run against this machine's own runtime by
    /// `cargo xtask grid host-uri-verify`. Its `RUNTIME` and `PIN` lines and its
    /// casing column belong to
    /// `the_invariant_mapping_is_the_pins` in `crates/ferroan-config/src/grid_info.rs`,
    /// which reads the same file; this side reads the verdict and the `URI`.
    fn recorded_uris() -> Vec<Recorded> {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/grid/host-uri.txt");
        let text = std::fs::read_to_string(&path).expect("the host URI recording");
        let mut declared = None;
        let mut rows = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split(' ').filter(|field| !field.is_empty()).collect();
            let at = number + 1;
            match fields[0] {
                "URI" => {
                    assert_eq!(
                        fields.len(),
                        7,
                        "line {at}: a row is a label, the input, the lower-casing, \
                         a verdict, the URI and the IdnHost"
                    );
                    rows.push(Recorded {
                        label: fields[1].to_owned(),
                        input: hex_field(line, fields[1], fields[2]),
                        valid: match fields[4] {
                            "Valid" => true,
                            "Refused" => false,
                            other => panic!("line {at}: the verdict {other}"),
                        },
                        uri: hex_field(line, fields[1], fields[5]),
                    });
                }
                "ROWS" => declared = fields[1].parse::<usize>().ok(),
                "RUNTIME" | "PIN" => {}
                other => panic!("line {at}: the recording carries {other}"),
            }
        }
        let declared = declared.expect("the recording's ROWS line");
        assert_eq!(rows.len(), declared, "the recording's URI rows");
        rows
    }

    /// Every row of the recording driven through the two halves the endpoint is
    /// made of, which is the whole of [`Services::endpoint`]'s foreign path and
    /// therefore of `UserManagementModule.cs` 915-917 and 952-954:
    /// [`HostUri::parse_with_host_gate`] under [`pin_host_gate`], answering
    /// `new OSHHTPHost(turl)`'s `IsValidHost` and `.URI`.
    ///
    /// What this adds over the tests above is the two together on all forty-six
    /// arriving texts. It also records what the FIX does not move: the gate
    /// answers on the host text the casing left, so a casing that changes the
    /// text could change whether the endpoint is blank, and across the recording
    /// it does not. The two casings leave a different host on twenty-three of the
    /// forty-six rows — `reviewer-final-sigma`, `reviewer-final-sigma-no-port`
    /// and the twenty-one `gap-` rows — and `check_host_name` answers `Dns` on
    /// both spellings of every one of them, so the accept set stands and only the
    /// destination moves. The nine sigma rows the recording also carries are not
    /// in that set: `sigma-hyphen-alpha` is a capital sigma in front of the same
    /// hyphen and both mappings answer U+03C3 on it, because the final-sigma
    /// rule's reach is wider and narrower than one sentence carries.
    /// `the_two_casings_differ_on_these_rows` in
    /// `crates/ferroan-config/src/grid_info.rs` names the set and asserts those
    /// agreements, so the twenty-three is a measurement here and not a count
    /// carried between documents. The row the review named is
    /// `reviewer-final-sigma`, whose `URI` is where the three writes are posted at
    /// `crates/ferroan-region/src/profiles.rs` 1665.
    ///
    /// The gate itself is not asserted here against a second implementation: it is
    /// [`pin_host_gate`]'s port of `Uri.CheckHostName`, and
    /// `the_accept_set_is_the_pins` in `crates/ferroan-services/src/grid/host_name.rs`
    /// compares that port against all 457 rows of `fixtures/grid/host-names.txt`.
    #[test]
    fn the_recording_reaches_the_endpoint_unchanged() {
        for row in recorded_uris() {
            let answer = HostUri::parse_with_host_gate(&row.input, pin_host_gate);
            if row.input.is_empty() {
                assert!(
                    matches!(answer, Parsed::Empty),
                    "{}: 897's empty string leaves the constructor's own return",
                    row.label
                );
                continue;
            }
            match answer {
                Parsed::Valid(host) => {
                    assert!(
                        row.valid,
                        "{}: the pin refused {} and the endpoint would post to it",
                        row.label, row.input
                    );
                    assert_eq!(host.uri(), row.uri, "{}: .URI", row.label);
                }
                Parsed::Invalid => assert!(
                    !row.valid,
                    "{}: the pin kept {} and the endpoint is blank",
                    row.label, row.uri
                ),
                Parsed::Empty => unreachable!("a non-empty text is not empty"),
            }
        }
    }

    /// 1445-1450: a note whose target is a root NPC raises the module's own text,
    /// non-modal, and the method returns before the model at 1452 and the service
    /// at 1464, so the stub sees no request. The target's presence row is the
    /// frame's, and the sender is local, so what refuses the note is the guard and
    /// not the endpoint the test above exercises.
    #[tokio::test]
    async fn a_note_for_a_root_npc_is_refused_and_writes_nothing() {
        let (addr, calls, _server) = stub(SUCCESS).await;
        let npc = Uuid::from_u128(3);
        let services = Services::new(
            registered(addr),
            String::new(),
            Uuid::nil(),
            npc_frame(npc).await,
            no_arrivals(),
        );
        let answer = avatar_notes_update(
            services,
            Uuid::from_u128(1),
            SceneAvatarNotes {
                target: npc,
                notes: "a note".to_owned(),
            },
        );
        assert!(
            matches!(answer.reply().await,
                Ok(SceneReply::Alert { message, modal: false })
                    if message == "Notes for NPCs not available"),
            "1448 raises the module's own text, non-modal"
        );
        assert!(
            calls.lock().expect("the calls").is_empty(),
            "1449 returns before the model at 1452 and the service at 1464"
        );
    }

    /// 1445-1450's three filters read against the three rows each of them must
    /// **not** refuse, all of them seated in one frame. A root NPC is refused,
    /// which the sibling test above witnesses and this one re-asserts against the
    /// other rows; a **child** NPC is not, because `FindPresence` (1957-1964)
    /// answers null for a child agent and `!row.child` is that leg; a
    /// **non-NPC** presence is not, because the guard's third leg is `IsNPC`; and
    /// an id the frame holds no row for is not, because the first leg names the
    /// target.
    ///
    /// One frame is the point rather than three. The sibling test seats an NPC and
    /// then makes that same NPC its own target, so a guard that dropped
    /// `row.uuid == target`, or `!row.child`, or the `PresenceType::Npc` arm would
    /// refuse every note in the region for as long as any NPC was present and
    /// stay green on every test in the module. Here the root NPC sits in the frame
    /// while the other three notes go out, so each of the three landings reddens
    /// on the one filter it reads and the recorded bodies name the target each was
    /// asked for rather than only counting three calls.
    #[tokio::test]
    async fn the_npc_guard_refuses_the_root_npc_and_no_row_beside_it() {
        let (addr, calls, _server) = stub(SUCCESS).await;
        let root = Uuid::from_u128(4);
        let child = Uuid::from_u128(5);
        let viewer = Uuid::from_u128(6);
        let stranger = Uuid::from_u128(7);
        let agent = Uuid::from_u128(1);

        let frame = empty_frame();
        seat_npc(&frame, root).await;
        seat_npc(&frame, child).await;
        // `MakeChildAgent` (`ScenePresence.cs` 1789-1791), the door that turns the
        // second NPC's root row into the child `FindPresence` answers null from:
        // the same kind and the same owner, `child` true and the actor gone.
        frame
            .make_child(child)
            .expect("a running frame takes the make-child")
            .wait()
            .await
            .expect("the frame answered");
        // An arrival with no viewer circuit behind it, seated the way
        // `environment_caps.rs` 1553-1559 seats one: `Avatar::new` gives the row
        // `PresenceType::default()`, which is `User`, so `IsNPC` is false for it.
        frame
            .arrive(
                viewer,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0; 3],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                [1.0, 0.0, 0.0],
            )
            .expect("a running frame takes the arrival")
            .wait()
            .await
            .expect("the arrival seated");

        let services = Services::new(
            registered(addr),
            String::new(),
            Uuid::nil(),
            frame,
            no_arrivals(),
        );
        let note = |target: Uuid| SceneAvatarNotes {
            target,
            notes: "a note".to_owned(),
        };

        let refused = avatar_notes_update(services.clone(), agent, note(root));
        assert!(
            matches!(refused.reply().await,
                Ok(SceneReply::Alert { message, modal: false })
                    if message == "Notes for NPCs not available"),
            "1448 raises the module's own text for the root NPC while a child NPC \
             and a viewer sit in the same frame"
        );
        assert!(
            calls.lock().expect("the calls").is_empty(),
            "1449 returns before the model at 1452 and the service at 1464, so the \
             refusal is the only thing the frame has produced so far"
        );

        let asked = [child, viewer, stranger];
        for target in asked {
            let landed = avatar_notes_update(services.clone(), agent, note(target));
            assert!(
                matches!(landed.reply().await, Ok(SceneReply::Missing)),
                "1470: the note for {target} is not a root NPC's, so it lands and \
                 the pin sends nothing"
            );
        }

        let bodies: Vec<Value> = calls
            .lock()
            .expect("the calls")
            .iter()
            .map(|body| serde_json::from_str(body).expect("the envelope"))
            .collect();
        assert_eq!(
            bodies.len(),
            asked.len(),
            "the three rows the guard does not refuse each reached the service"
        );
        for (body, target) in bodies.iter().zip(asked) {
            assert_eq!(
                body["params"]["TargetId"],
                Value::String(target.to_string()),
                "1452-1457: the call carries the target that was asked for and not \
                 the NPC's"
            );
        }
    }

    /// What each of the four puts on the wire, member for member. This is the
    /// request side of the door: the method strings are the connector's own
    /// registrations (`UserProfilesConnector.cs` 91, 95, 97 and 101), the subject
    /// of every call is the circuit's agent and not the packet's
    /// `AgentData.AgentID`, and the two model writes go through
    /// `OSD.SerializeMembers` — at the module's 1464 and 1501 and inside the pin's
    /// model overload at `JsonRpcRequestManager.cs` 84 — with the members the pin
    /// drops absent rather than false.
    #[tokio::test]
    async fn each_write_reaches_the_service_with_the_members_the_module_builds() {
        let (addr, calls, _server) = stub(SUCCESS).await;
        let services = services(registered(addr));
        let agent = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let classified = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);
        let pick = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);

        // 1452-1457: the asker's own id beside the target the packet named.
        avatar_notes_update(
            services.clone(),
            agent,
            SceneAvatarNotes {
                target,
                notes: "a note".to_owned(),
            },
        )
        .reply()
        .await
        .expect("the call was made");
        // 843: the raw-OSD overload, one member.
        classified_delete(services.clone(), agent, classified)
            .reply()
            .await
            .expect("the call was made");
        // 1360-1362: the same shape with the pick.
        pick_delete(services.clone(), agent, pick)
            .reply()
            .await
            .expect("the call was made");
        // 1489-1494 with `Email` left unset, and 9564's `visible` false: both are
        // the members `SerializeMembers` drops, so neither is on the wire.
        update_user_info(
            services.clone(),
            agent,
            SceneUserInfo {
                im_via_email: true,
                visible: false,
            },
        )
        .reply()
        .await
        .expect("the call was made");
        // The same write the other way: `IMViaEmail` false drops and `Visible`
        // true stays, which is the pair of rows
        // `fixtures/profiles/service.json` captured for
        // `user_preferences_update` and `user_preferences_update email`.
        update_user_info(
            services.clone(),
            agent,
            SceneUserInfo {
                im_via_email: false,
                visible: true,
            },
        )
        .reply()
        .await
        .expect("the call was made");

        let bodies: Vec<Value> = calls
            .lock()
            .expect("the calls")
            .iter()
            .map(|body| serde_json::from_str(body).expect("the envelope"))
            .collect();
        let methods: Vec<&str> = bodies
            .iter()
            .map(|body| body["method"].as_str().expect("a method"))
            .collect();
        assert_eq!(
            methods,
            [
                "avatar_notes_update",
                "classified_delete",
                "picks_delete",
                "user_preferences_update",
                "user_preferences_update",
            ],
            "the five calls went out in the order the packets came, under the \
             connector's own method names"
        );
        assert_eq!(
            bodies[0]["params"],
            json!({"UserId": agent.to_string(), "TargetId": target.to_string(), "Notes": "a note"}),
            "1452-1457: the asker's id, the packet's target and the notes"
        );
        assert_eq!(
            bodies[1]["params"],
            json!({"classifiedId": classified.to_string()}),
            "843: one member, and the id the packet carried"
        );
        assert_eq!(
            bodies[2]["params"],
            json!({"pickId": pick.to_string()}),
            "1360-1362: one member, and the id the packet carried"
        );
        assert_eq!(
            bodies[3]["params"],
            json!({"UserId": agent.to_string(), "IMViaEmail": true}),
            "1489-1494 with the email unset and `visible` false: both members \
             the serializer drops are absent and not false"
        );
        assert_eq!(
            bodies[4]["params"],
            json!({"UserId": agent.to_string(), "Visible": true}),
            "the same write with the two preferences the other way"
        );
        // The three that name a subject name the sender's own id and not the
        // packet's `AgentData.AgentID`. The two raw-OSD deletes name no subject at
        // all: 843 and 1360-1362 build one member each, the id to delete.
        for index in [0, 3, 4] {
            assert_eq!(
                bodies[index]["params"]["UserId"],
                json!(agent.to_string()),
                "the subject of call {index} is the sender's own id"
            );
        }
        for index in [1, 2] {
            assert_eq!(
                bodies[index]["params"]
                    .as_object()
                    .map_or(0, |members| members.len()),
                1,
                "call {index} carries the id to delete and nothing else"
            );
        }
    }

    /// 851-859's flush: the classified list the (42) is built from is cleared, so
    /// the next `avatarclassifiedsrequest` reads the service again. The pin also
    /// nulls `uce.classifieds` at 857, which has no counterpart in
    /// [`ProfileCacheEntry`] — that field belongs to the classifieds management
    /// path, the rest of the row.
    #[tokio::test]
    async fn a_landed_classified_delete_flushes_the_cached_list() {
        let (addr, _calls, _server) = stub(SUCCESS).await;
        let profiles = registered(addr);
        let services = services(profiles.clone());
        let agent = Uuid::from_u128(7);
        let classified = Uuid::from_u128(8);
        seeded(&profiles, agent, Uuid::from_u128(9), classified);
        let cache = profiles.cache();
        assert!(
            locked(&cache, |cache| cache
                .get(agent, Instant::now())
                .and_then(|entry| entry.classifieds_lists))
            .is_some(),
            "the entry the flush needs was not seeded"
        );

        assert!(
            matches!(
                classified_delete(services.clone(), agent, classified)
                    .reply()
                    .await,
                Ok(SceneReply::Missing)
            ),
            "860: a delete that landed sends no packet"
        );
        assert_eq!(
            locked(&cache, |cache| cache
                .get(agent, Instant::now())
                .and_then(|entry| entry.classifieds_lists)),
            None,
            "851-859 cleared the list"
        );
    }

    /// 851-859's flush nulls two fields of the entry the cache holds and refreshes
    /// nothing, so the picks a `picks_request` cached four minutes ago still go at
    /// the deadline that insert gave them and not five minutes past the delete. The
    /// pin's `UserProfileCacheEntry` is a class and its two-argument `TryGetValue`
    /// (`ExpiringCacheOS.cs` 286-294) hands back a reference into the cache with no
    /// purge and no expiry test, which is why the mutation there cannot move the
    /// deadline; a re-insert of the whole entry does move it, and the picks the
    /// classified delete has nothing to do with then outlive their own expiry.
    #[tokio::test]
    async fn a_classified_delete_leaves_the_cached_picks_on_their_own_deadline() {
        let (addr, _calls, _server) = stub(SUCCESS).await;
        let profiles = registered(addr);
        let services = services(profiles.clone());
        let agent = Uuid::from_u128(7);
        let keep = Uuid::from_u128(8);
        let gone = Uuid::from_u128(9);
        let cache = profiles.cache();
        // Seeded four minutes before the delete, so the deadline under test is one
        // minute away and not the five a re-insert would give it. Subtracting more
        // than the monotonic clock has read panics rather than wrapping, which on a
        // host booted seconds ago would abort the test before it asserted anything,
        // so the seed is the oldest instant this host can name: on any host up four
        // minutes that is the instant the subtraction gives, and on a younger one it
        // is as far back as the clock reaches. Both probes are then taken from the
        // deadline the cache computes from it, so what the test tells apart is the
        // distance between the two deadlines and not the host's uptime.
        let now = Instant::now();
        let seeded_at = (0..=240u64)
            .rev()
            .find_map(|age| now.checked_sub(std::time::Duration::from_secs(age)))
            .unwrap_or(now);
        let deadline = seeded_at + PROFILE_CACHE_EXPIRE;
        let before = deadline - std::time::Duration::from_secs(30);
        let past = deadline + std::time::Duration::from_secs(1);
        // The second probe falls one second past the deadline the insert gave and
        // has to fall before the one a re-insert at the delete would give; that
        // difference is the whole test, and a clock too young to seed the entry far
        // enough back cannot make it.
        assert!(
            past < now + PROFILE_CACHE_EXPIRE,
            "this host's monotonic clock is too young to seed the entry far enough \
             back for the two deadlines to differ"
        );
        locked(&cache, |cache| {
            cache.insert(
                agent,
                ProfileCacheEntry {
                    picks_list: Some(vec![(gone, "Gone".to_owned()), (keep, "Stays".to_owned())]),
                    picks: None,
                    classifieds_lists: Some(vec![(gone, "East Ad".to_owned())]),
                    // Q921's six fields stay at their defaults: the classifieds
                    // delete reads no profile cell, and the expiry this test
                    // measures is the entry's own and not one a worker reset.
                    ..ProfileCacheEntry::default()
                },
                seeded_at,
            )
        });

        assert!(
            matches!(
                classified_delete(services.clone(), agent, gone)
                    .reply()
                    .await,
                Ok(SceneReply::Missing)
            ),
            "860: a delete that landed sends no packet"
        );

        // Thirty seconds before that deadline the list is clear and the picks are
        // untouched: the flush took the classifieds and left the rest.
        let held = locked(&cache, |cache| cache.get(agent, before));
        assert_eq!(
            held.as_ref()
                .and_then(|entry| entry.classifieds_lists.as_ref()),
            None,
            "851-859 cleared the list"
        );
        assert_eq!(
            held.as_ref()
                .and_then(|entry| entry.picks_list.as_ref())
                .map(Vec::len),
            Some(2),
            "the flush left the picks it has nothing to do with"
        );

        // One second past it the entry is expired and the lazy sweep drops it with
        // the picks in it.
        assert!(
            locked(&cache, |cache| cache.get(agent, past)).is_none(),
            "the deadline 851-859 left alone had passed"
        );
    }

    /// 1369-1382: the deleted id leaves both cached lists and the (178) carries
    /// the list as it now stands, with the sender's own id as its target.
    #[tokio::test]
    async fn a_landed_pick_delete_answers_the_list_less_the_deleted_pick() {
        let (addr, _calls, _server) = stub(SUCCESS).await;
        let profiles = registered(addr);
        let services = services(profiles.clone());
        let agent = Uuid::from_u128(7);
        let keep = Uuid::from_u128(8);
        let gone = Uuid::from_u128(9);
        seeded(&profiles, agent, keep, gone);

        let answer = pick_delete(services.clone(), agent, gone)
            .reply()
            .await
            .expect("the call was made");
        match answer {
            SceneReply::Picks { target, picks } => {
                assert_eq!(target, agent, "1382 sends the sender's own id");
                assert_eq!(
                    picks,
                    vec![(keep, "Stays".to_owned())],
                    "1373-1374 removed the one id from the list and 1380 answers it"
                );
            }
            other => panic!("a delete that landed answered {other:?}"),
        }

        // 1375: the entry went back into the cache with the record and the list
        // both less the deleted id, so the next read does not answer it again.
        let cache = profiles.cache();
        let cached = locked(&cache, |cache| cache.get(agent, Instant::now()));
        let entry = cached.expect("the entry is still cached");
        assert_eq!(entry.picks_list, Some(vec![(keep, "Stays".to_owned())]));
        let records = entry.picks.expect("the records are still cached");
        assert_eq!(records.len(), 1, "1372 removed the record beside the row");
        assert_eq!(records.get(&keep).map(|pick| pick.pick_id), Some(keep));
    }

    /// 1379's null `uce` and 1383's empty dictionary: a viewer with nothing cached
    /// still gets a (178), with no rows.
    #[tokio::test]
    async fn a_pick_delete_with_no_cached_entry_answers_an_empty_list() {
        let (addr, _calls, _server) = stub(SUCCESS).await;
        let services = services(registered(addr));
        let answer = pick_delete(services.clone(), Uuid::from_u128(7), Uuid::from_u128(8))
            .reply()
            .await
            .expect("the call was made");
        assert!(
            matches!(answer, SceneReply::Picks { target, ref picks }
                if target == Uuid::from_u128(7) && picks.is_empty()),
            "1383 answered {answer:?}"
        );
    }

    /// The four alerts, each with the module's own text and the `false` all four
    /// pass to `SendAgentAlertMessage` (1365, 846, 1466 and 1504). A service that
    /// answers `error` is the `false` out of `JsonRpcRequest`, and the text is
    /// quoted from the four call sites rather than written here.
    #[tokio::test]
    async fn the_four_alerts_on_a_service_that_answered_false() {
        let (addr, _calls, _server) = stub(REFUSED).await;
        let services = services(registered(addr));
        let agent = Uuid::from_u128(1);
        let target = Uuid::from_u128(2);
        let legs = [
            (
                "Error updating note",
                avatar_notes_update(
                    services.clone(),
                    agent,
                    SceneAvatarNotes {
                        target,
                        notes: "a note".to_owned(),
                    },
                ),
            ),
            (
                "Error deleting classified",
                classified_delete(services.clone(), agent, target),
            ),
            (
                "Error picks delete",
                pick_delete(services.clone(), agent, target),
            ),
            (
                "Error updating preferences",
                update_user_info(
                    services.clone(),
                    agent,
                    SceneUserInfo {
                        im_via_email: true,
                        visible: true,
                    },
                ),
            ),
        ];
        for (text, answer) in legs {
            match answer.reply().await.expect("the call was made") {
                SceneReply::Alert { message, modal } => {
                    assert_eq!(message, text, "1466, 846, 1365 and 1504");
                    assert!(!modal, "{text}'s leg passes false");
                }
                other => panic!("{text}'s leg answered {other:?}"),
            }
        }
    }

    /// The (399)'s three preferences out of an answer, and a panic naming what
    /// came instead. `SceneReply` carries no `PartialEq` and the crate's public
    /// enum does not grow one for a test, so every Q921 leg below reads the
    /// variant through this rather than comparing it whole.
    async fn preferences(answer: SceneAnswer) -> (bool, bool, String) {
        match answer.reply().await.expect("the answer") {
            SceneReply::UserInfo {
                im_via_email,
                visible,
                email,
            } => (im_via_email, visible, email),
            other => panic!("the (399) answered {other:?} and not the three preferences"),
        }
    }

    /// 9549-9553's `else`, and the one difference between this row and Q861's
    /// four: a region with no `[UserProfiles] ProfileServiceURL` answers the
    /// viewer's profile window with three empty preferences rather than with
    /// nothing. Every one of the four writes above answers `Missing` on the same
    /// connector, which is why the probe is here and not only in
    /// [`an_unregistered_region_writes_nothing_for_any_of_the_four`].
    ///
    /// The answer is `Ready` and not `wait`, which is the witness that 1516's
    /// `GetUserProfileServerURI` never ran. [`no_subscriber`] is the one place the
    /// pair is written and `scene_call.rs`'s exhaustive-match arm gives the same
    /// because the frame holds no connector to ask; both are read here so the two
    /// cannot drift apart.
    #[tokio::test]
    async fn a_region_with_no_subscriber_answers_the_three_preferences() {
        let services = services(ProfilesClient::default());
        assert!(
            !services.profiles().registered(),
            "the unregistered connector is what 9549-9553 answers"
        );
        let answer = user_preferences_request(services.clone(), Uuid::from_u128(1));
        assert!(
            matches!(answer, SceneAnswer::Ready(_)),
            "9549-9553 answers at once, with no future to await"
        );
        assert_eq!(
            preferences(answer).await,
            (false, true, String::new()),
            "9552's `SendUserInfoReply(false, true, \"\")`: `IMViaEMail` false, \
             `DirectoryVisibility` the literal 4461 derives from `visible` true, \
             and an `EMail` the one-argument `Utils.StringToBytes` turns into no \
             bytes at all"
        );
        let SceneReply::UserInfo {
            im_via_email,
            visible,
            email,
        } = no_subscriber()
        else {
            panic!("`no_subscriber` did not answer the (399)'s three preferences")
        };
        assert_eq!(
            (im_via_email, visible, email),
            (false, true, String::new()),
            "`scene_call.rs`'s exhaustive-match arm gives the pair this module \
             writes, because the frame holds no connector to ask"
        );
    }

    /// `RegionLoaded`'s third disable (370-376), and the one the (399)'s own
    /// comment used to predict away: a region with a valid `ProfileServiceURL` and
    /// **no** user-management module holds no `IUserManagement`, so 373 logs
    /// "UserManagementModule not loaded. Profiles Disabled", 374 sets `Enabled =
    /// false` and 375 returns before 378 subscribes `OnNewClient`. 449 therefore
    /// never runs, `OnUserInfoRequest` stays null, and `HandleUserInfoRequest`
    /// (9546-9553) takes its `else` and sends `SendUserInfoReply(false, true, "")`
    /// at 9552 — a packet, and **no service call**, 1516's
    /// `GetUserProfileServerURI` never having run.
    ///
    /// The reply the stub answers with carries an `EMail`, so the fixed triple and
    /// the account's own preferences cannot be mistaken for one another: an
    /// implementation that reaches 1524 answers `"Someone@Example.invalid"` and is
    /// caught here on the text, and one that reaches it and fails answers
    /// `Missing` and is caught on the shape.
    #[tokio::test]
    async fn a_configured_url_with_no_user_management_answers_the_fixed_preferences() {
        let (addr, calls, _server) = stub(
            r#"{"id":"1","jsonrpc":"2.0","result":{"UserId":"11111111-1111-4111-8111-111111111111","Visible":true,"EMail":"Someone@Example.invalid"}}"#,
        )
        .await;
        let services = services(registered_without_user_management(addr));
        assert!(
            services.profiles().registered(),
            "the connector is the registered half: 284 and 293 both passed, and \
             only 370-376's disable is left to test"
        );
        let answer = user_preferences_request(services, Uuid::from_u128(0x921a_0003));
        assert!(
            matches!(answer, SceneAnswer::Ready(_)),
            "9552 answers at once, so there is no future to await and 1516 never \
             ran; a `wait` here means the request went past 370-376"
        );
        assert_eq!(
            preferences(answer).await,
            (false, true, String::new()),
            "9552's fixed reply, and not the account's own `EMail` 1530 would have \
             carried back"
        );
        assert!(
            calls.lock().expect("the calls").is_empty(),
            "no subscriber means no call: 1524's post was never made, so the \
             profiles stub saw nothing at all"
        );
    }

    /// The loader's own disable, and the third way the module goes off: a valid
    /// `[UserProfiles]` section, basic user management seeded, and
    /// `Setup_UserProfilesModule=disabled`.
    ///
    /// `RegionModulesControllerPlugin.cs` 353-357 drops the node before it
    /// constructs it, so `UserProfileModule.Initialise` (275-315) never runs and
    /// neither does `RegionLoaded`'s 378 subscription. `Enabled` is still the
    /// field default `false`, the four registrations at 433-445 never happen, and
    /// `HandleUserInfoRequest` (`LLClientView.cs` 9546-9553) takes its `else` and
    /// sends `SendUserInfoReply(false, true, "")` at 9552 — the same fixed triple
    /// and the same silence as the test above, reached by a different route. The
    /// stub answers with an `EMail` for the same reason it does there: the two are
    /// told apart on the text.
    #[tokio::test]
    async fn a_disabled_profile_module_answers_the_fixed_preferences() {
        let (addr, calls, _server) = stub(
            r#"{"id":"1","jsonrpc":"2.0","result":{"UserId":"11111111-1111-4111-8111-111111111111","Visible":true,"EMail":"Someone@Example.invalid"}}"#,
        )
        .await;
        let services = services(module_disabled(addr));
        let registered = services.profiles().registered();
        // The reply first, because it is the one the viewer sees: on an
        // implementation that reads the section and not the loader's key, 1524's
        // post runs and 1530 carries this `EMail` back, and the assertion below
        // names it.
        let answer = user_preferences_request(services, Uuid::from_u128(0x921a_0005));
        assert_eq!(
            preferences(answer).await,
            (false, true, String::new()),
            "9552's fixed reply, and not the account's own `EMail` 1530 would have \
             carried back"
        );
        assert!(
            calls.lock().expect("the calls").is_empty(),
            "no subscriber means no call: 1516's `GetUserProfileServerURI` never \
             ran, so the profiles stub saw nothing at all"
        );
        assert!(
            !registered,
            "the loader skipped the node, so there is no connector to register: \
             284 and 293 never ran and neither did 314's `Enabled = true`"
        );
    }

    /// The same `[Modules]` section with the key **absent** and a *different*
    /// module disabled, which is the leg that keeps the test above from passing on
    /// an implementation that turns the whole profiles area off whenever any
    /// `Setup_*` key says `disabled`. `BasicProfileModule` is addin.xml 43's own
    /// node, one line above `UserProfilesModule`, and 353-357 reads the key per
    /// node id. The account service is not configured, so [`Services::endpoint`]
    /// answers [`Endpoint::Local`] for every sender and the call lands on the stub
    /// exactly as [`registered`] without the disable lands.
    #[tokio::test]
    async fn another_module_being_disabled_leaves_the_profile_module_on() {
        let (addr, calls, _server) = stub(SUCCESS).await;
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{addr}/\n\
             [Modules]\nSetup_BasicProfileModule=disabled\n"
        ))
        .expect("the ini");
        let profiles = ProfilesClient::from_config(&config).expect("the connector");
        let services = services(profiles);
        assert!(
            services.profiles().subscribed(),
            "a `[Modules]` section that disables a *different* node leaves this \
             one constructed: 353-357 reads `Setup_UserProfilesModule` and nothing \
             else"
        );
        let answer = user_preferences_request(services, Uuid::from_u128(0x921a_0006));
        assert!(
            matches!(answer, SceneAnswer::Waiting(_)),
            "the module is subscribed, so 1516 runs and the (399) waits on the \
             service rather than answering at 9552"
        );
        assert_eq!(
            preferences(answer).await,
            (false, false, String::new()),
            "the account's own three preferences, which 1530 carries back"
        );
        assert_eq!(
            calls.lock().expect("the calls").len(),
            1,
            "the stub was reached once, so the leg above is not passing on a \
             handler that never calls"
        );
    }

    /// The same two sections with the key **absent**, which is the shipped case and
    /// the one the test above must not be vacuous against: `GetString`'s default is
    /// the class's own `Name`, so 97-98 passes, `IUserManagement` is held, 378
    /// subscribes and the (399) reaches 1524 as before. Without this leg the test
    /// above would pass on an implementation that simply never calls the service.
    #[tokio::test]
    async fn an_absent_user_management_key_still_reaches_the_profile_service() {
        let (addr, calls, _server) = stub(SUCCESS).await;
        let services = services(registered(addr));
        assert_eq!(
            preferences(user_preferences_request(
                services,
                Uuid::from_u128(0x921a_0004)
            ))
            .await,
            (false, false, String::new()),
            "an empty `result` map leaves the three at the defaults 1522 built"
        );
        assert_eq!(
            calls.lock().expect("the calls").len(),
            1,
            "1524's call was made, so the gate above is the module's and not a \
             refusal to call the service at all"
        );
    }

    /// 1918-1934's foreign half with nothing seated behind it, and 1517-1519's
    /// silent return: the account service holds no row for this id, so 1922 reads
    /// the sender's `ProfileServerURI` out of the retained book, no arrival is
    /// seated here, and 897's empty string is the answer. 1519 returns before
    /// 1520's model is built, so the profiles stub records nothing while the
    /// account stub records the one locality read 1920 makes — the same pair of
    /// witnesses [`a_stranger_s_write_reaches_no_profile_service`] gives for the
    /// four writes, over one request instead of four.
    #[tokio::test]
    async fn a_stranger_s_preferences_request_reaches_no_profile_service() {
        let (addr, calls, _profiles) = stub(SUCCESS).await;
        let (account, account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
        let scope = Uuid::from_u128(0x921a_0001);
        let services = Services::new(
            registered(addr),
            account,
            scope,
            empty_frame(),
            no_arrivals(),
        );
        let agent = Uuid::from_u128(0x921a_0002);
        assert!(
            matches!(
                user_preferences_request(services, agent).reply().await,
                Ok(SceneReply::Missing)
            ),
            "1519 returns with no packet, as the four writes do on 1460-1461"
        );
        assert!(
            calls.lock().expect("the calls").is_empty(),
            "1517-1519 returns before 1524's call, so the profile service sees nothing"
        );
        let bodies = account_calls.lock().expect("the calls").clone();
        assert_eq!(
            bodies.len(),
            1,
            "1920 runs once for the one request: {bodies:?}"
        );
        assert_eq!(
            bodies[0],
            format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getaccount&ScopeID={scope}&UserID={agent}"),
            "the locality read is `grid::account_name`'s post, as \
             `a_stranger_s_write_reaches_no_profile_service` pins for the same call"
        );
    }

    /// 1523-1528: `JsonRpcRequest` answers `false` on an `error` member
    /// (`JsonRpcRequestManager.cs` 106-111 and 174-180) and the method returns
    /// with no packet. The log at 1526 and the alert at 1527 are both commented
    /// out at the pin, so this row sends nothing and says nothing — the same
    /// answer a blank endpoint gives, and a different one from the four writes
    /// above, whose `false` raises 1504's alert.
    #[tokio::test]
    async fn a_preferences_request_the_service_refused_answers_nothing() {
        let (addr, calls, _server) = stub(REFUSED).await;
        let services = services(registered(addr));
        assert!(
            matches!(
                user_preferences_request(services, Uuid::from_u128(1))
                    .reply()
                    .await,
                Ok(SceneReply::Missing)
            ),
            "1528 returns with no packet"
        );
        assert_eq!(
            calls.lock().expect("the calls").len(),
            1,
            "1524's call was made and refused, so the silence is 1523's and not \
             a return before the call"
        );
    }

    /// 1530's cast: the three fields are the ones the service answered and not the
    /// ones 1522 built. The request carried a `UserId` and three defaults, so a
    /// reply that answers two of them and not the third leaves the third at what
    /// the request put there — `JsonRpcRequestManager.cs` 120's
    /// `DeserializeMembers(ref parameters, resultmap)` runs over the same
    /// instance, which is what
    /// `profile_bridge.rs`'s `a_member_the_reply_does_not_answer_keeps_what_the_request_carried`
    /// probes for the (184).
    ///
    /// The first reply is the captured envelope step 50 of
    /// `fixtures/profiles/service.json` carries, decoded: the service's
    /// `response.Result = OSD.SerializeMembers(prefs)` (`UserProfilesHandlers.cs`
    /// 447) with `IMViaEmail` false and so dropped by the writer. Its `UserId` is
    /// **capital**, the wire key
    /// `crates/ferroan-services/src/profiles/wire/members.rs` 487-516's `to_osd`
    /// writes and `apply_osd` reads; the lowercase `{"userId": …}` bodies the
    /// oracle's own `user_preferences_request` steps carry
    /// (`tools/profiles-oracle/ServiceCases.cs` 179-182) are hand-written and are
    /// not what the module sends, so nothing here copies them.
    #[tokio::test]
    async fn a_preferences_request_answers_the_deserialized_model() {
        // Step 50's reply verbatim: `Visible` true and an `EMail`, `IMViaEmail`
        // dropped as a default.
        let (addr, _calls, _server) = stub(
            r#"{"id":"1","jsonrpc":"2.0","result":{"UserId":"11111111-1111-4111-8111-111111111111","Visible":true,"EMail":"Someone@Example.invalid"}}"#,
        )
        .await;
        let agent = Uuid::from_u128(0x921b_0001);
        assert_eq!(
            preferences(user_preferences_request(services(registered(addr)), agent)).await,
            (false, true, "Someone@Example.invalid".to_owned()),
            "1530-1532: the reply's two members reached the answer and the third \
             kept the default 1522 built, because a member the reply does not \
             carry is left where the request left it"
        );

        // The same shape with all three answered, `Visible` false this time — the
        // one the (400)'s 4461 turns into the literal `"hidden"`.
        let (addr, _calls, _server) = stub(
            r#"{"id":"1","jsonrpc":"2.0","result":{"UserId":"11111111-1111-4111-8111-111111111111","IMViaEmail":true,"Visible":false,"EMail":"a@b.invalid"}}"#,
        )
        .await;
        assert_eq!(
            preferences(user_preferences_request(services(registered(addr)), agent)).await,
            (true, false, "a@b.invalid".to_owned()),
            "all three are the service's, and `visible` false is not turned into \
             true anywhere on the way"
        );
    }

    /// What the (399) puts on the wire, member for member: the method string the
    /// module's call site names at 1524, the asker's own id 1520 and 1522 build
    /// the model with, and nothing else — `Visible` and `IMViaEmail` take their
    /// type's default and `EMail` the `string.Empty` of `UserProfiles.cs` 99, and
    /// `OSD.SerializeMembers` drops a member carrying its type's default, so the
    /// three go out **absent** and not false. The `id` is 1524's fourth argument,
    /// `UUID.Random().ToString()`.
    #[tokio::test]
    async fn the_preferences_request_carries_the_asker_s_own_id_alone() {
        let (addr, calls, _server) = stub(SUCCESS).await;
        let services = services(registered(addr));
        let agent = Uuid::from_u128(0x921c_0001);
        assert_eq!(
            preferences(user_preferences_request(services, agent)).await,
            (false, false, String::new()),
            "an empty `result` map leaves the three at the defaults 1522 built"
        );
        let bodies: Vec<Value> = calls
            .lock()
            .expect("the calls")
            .iter()
            .map(|body| serde_json::from_str(body).expect("the envelope"))
            .collect();
        assert_eq!(bodies.len(), 1, "one call, as 1524 makes");
        assert_eq!(bodies[0]["jsonrpc"], json!("2.0"));
        assert_eq!(
            bodies[0]["method"],
            json!("user_preferences_request"),
            "1524's method string"
        );
        assert_eq!(
            bodies[0]["params"],
            json!({"UserId": agent.to_string()}),
            "1520-1522: the asker's own id and nothing else, under the capital \
             `UserId` the wire writes"
        );
        assert_eq!(
            bodies[0]["params"]
                .as_object()
                .map_or(0, |members| members.len()),
            1,
            "the three members holding their type's default are absent and not \
             false, as `fixtures/profiles/members.json`'s \"UserPreferences \
             defaults\" row serializes to `{{}}`"
        );
        let id = bodies[0]["id"].as_str().expect("a json-rpc id");
        assert!(
            Uuid::parse_str(id).is_ok(),
            "1524's fourth argument is `UUID.Random().ToString()`, and this is {id}"
        );
    }

    /// 1918-1934's foreign half with a URI seated behind it: 1518 resolves the
    /// sender's home grid and 1524 posts **there**, and not to the region's own
    /// `[UserProfiles] ProfileServiceURL`, exactly as 1464, 1362 and 1501 do for
    /// the four writes. Without this leg a handler that dropped 1518's `target`
    /// and always posted to the configured endpoint would pass every test above.
    #[tokio::test]
    async fn a_visitor_s_preferences_request_lands_at_its_home_grid() {
        let (home_addr, home_calls, _home) = stub(SUCCESS).await;
        let (local_addr, local_calls, _local) = stub(SUCCESS).await;
        let (account, _account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
        let agent = Uuid::from_u128(0x921d_0002);
        let services = Services::new(
            registered(local_addr),
            account,
            Uuid::from_u128(0x921d_0001),
            empty_frame(),
            // `LLLoginService.cs` 1109-1110 appends a `/` to every value, so this
            // is the shape the arriving circuit carries.
            arrivals(vec![(agent, format!("http://{home_addr}/"))]),
        );
        assert_eq!(
            preferences(user_preferences_request(services, agent)).await,
            (false, false, String::new()),
            "the home grid answered an empty `result`, so the three are the \
             defaults 1522 built"
        );
        let methods: Vec<Value> = home_calls
            .lock()
            .expect("the calls")
            .iter()
            .map(|body| serde_json::from_str::<Value>(body).expect("the envelope"))
            .map(|body| body["method"].clone())
            .collect();
        assert_eq!(
            methods,
            vec![json!("user_preferences_request")],
            "1524 posted to the URI 1922 resolved for the visitor"
        );
        assert!(
            local_calls.lock().expect("the calls").is_empty(),
            "1928-1932's `ProfileServerUri` is the local answer and a foreign \
             sender never reaches it"
        );
    }

    /// A `classifieds_info_query` answer for the (43) legs below: a creator, so
    /// 665 does not return, and a position that parses, so 681 raises the (44).
    /// The `Name` is the witness — the two other grids answer [`SUCCESS`], whose
    /// empty `result` leaves 612's zero creator in place and returns `Missing` at
    /// 665, so a (44) carrying this text can only have come from this listener.
    const HOME_GRID_ANSWER: &str = concat!(
        r#"{"id":"1","jsonrpc":"2.0","result":{"ClassifiedId":"00000000-0000-0000-0000-0000000000a1","#,
        r#""CreatorId":"00000000-0000-0000-0000-0000000000b2","GlobalPos":"<1,2,3>","#,
        r#""Name":"East Ad","Description":"a classified"}}"#
    );

    /// Q921's (43) `ClassifiedInfoRequest`, and the one profile read whose
    /// locality the handler decides for itself: 650's `GetUserProfileServerURI(target,
    /// out serverURI)` takes the id the books named at 618, which is the asker only
    /// when nobody listed the classified, and 657 posts to what it answered. A
    /// handler that dropped 618's target and resolved `remoteClient.AgentId`
    /// instead would ask a stranger's classified of the wrong grid, and one that
    /// resolved nobody at all would ask this region's own service about an owner it
    /// has never heard of. Neither is a compile error and both are visible to a
    /// viewer.
    ///
    /// Three listeners and three ids, because the two wrong answers are two
    /// different failures and not one: resolving nobody posts to the region's own
    /// service, resolving the asker posts to the asker's home grid, and only 650's
    /// own `target` lands on the owner's. Each of the three is asserted.
    ///
    /// A `Services`-level probe and not a wire one, for the reason [`Server`]'s
    /// comment gives and the one at the top of this module's test block gives: the
    /// harness is this module's and these stubs are private to it. The wire door
    /// is `circuit_dispatch.rs`'s (43) arm, and `main.rs`'s
    /// `a_classified_info_request_over_a_real_circuit_is_answered_by_the_profile_service`
    /// drives a local owner through it.
    #[tokio::test]
    async fn a_foreign_owner_s_classified_is_asked_at_the_owner_s_home_grid() {
        use super::profile_bridge::locked_books;

        use crate::classified_info::classified_info_request;

        let (owner_addr, owner_calls, _owner_grid) = stub(HOME_GRID_ANSWER).await;
        let (asker_addr, asker_calls, _asker_grid) = stub(SUCCESS).await;
        let (local_addr, local_calls, _local) = stub(SUCCESS).await;
        let (account, _account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
        let asker = Uuid::from_u128(0xc3);
        let owner = Uuid::from_u128(0xb2);
        let classified = Uuid::from_u128(0xa1);
        let services = Services::new(
            registered(local_addr),
            account,
            Uuid::from_u128(0x921d_0001),
            empty_frame(),
            // `LLLoginService.cs` 1109-1110 appends a `/` to every value, so this
            // is the shape the arriving circuit carries. Both are visitors: the
            // account service holds a row for neither, so 1920's
            // `IsLocalGridUser` answers false for both and 1922 runs for both.
            arrivals(vec![
                (asker, format!("http://{asker_addr}/")),
                (owner, format!("http://{owner_addr}/")),
            ]),
        );
        let profiles = services.profiles().clone();

        // 533-542's note, which is what moves 618's target off the asker.
        assert!(
            locked_books(&profiles.books(), |books| books
                .note_listed(classified, owner)),
            "the id enters the books"
        );

        let reply = classified_info_request(services, asker, classified)
            .reply()
            .await
            .expect("the handler answered");

        let methods = |calls: &Arc<Mutex<Vec<String>>>| -> Vec<Value> {
            calls
                .lock()
                .expect("the calls")
                .iter()
                .map(|body| serde_json::from_str::<Value>(body).expect("the envelope"))
                .map(|body| body["method"].clone())
                .collect()
        };
        assert_eq!(
            methods(&owner_calls),
            vec![json!("classifieds_info_query")],
            "657 posted to the URI 1922 resolved for 618's target, the owner"
        );
        assert!(
            asker_calls.lock().expect("the calls").is_empty(),
            "650 resolves the owner and not `remoteClient.AgentId`, so the asker's \
             own home grid is not asked"
        );
        assert!(
            local_calls.lock().expect("the calls").is_empty(),
            "1928-1932's `ProfileServerUri` is the local answer, and a foreign \
             owner's classified never reaches this region's service"
        );

        let SceneReply::ClassifiedInfo(info) = reply else {
            panic!("681's parse holds on `<1,2,3>`, so the (44) went out: {reply:?}");
        };
        assert_eq!(
            info.name, "East Ad",
            "the (44) carries the answer 657's grid returned and not one of the \
             other two's"
        );
        assert_eq!(
            info.classified_id, classified,
            "663 merged the answer over 612's instance, which carried this id"
        );
    }

    /// 651-652: an owner whose home grid the region cannot name — a circuit that
    /// carried no `ProfileServerURI`, which `UserManagementModule.cs` 897 answers
    /// the empty string for — returns with no packet and no call, the same blank
    /// test the four writes run at 831-832, 1355-1358 and 1460-1461. The asker is
    /// seated and foreign, so what this witnesses is 650 reading the **owner** and
    /// finding nothing: a handler that resolved the asker instead would post to
    /// the asker's own grid, and [`SUCCESS`]'s empty `result` would answer `Missing`
    /// there too, leaving the recorded call as the only thing that tells the two
    /// apart.
    #[tokio::test]
    async fn an_owner_with_no_resolved_home_grid_answers_nothing_and_calls_no_service() {
        use super::profile_bridge::locked_books;

        use crate::classified_info::classified_info_request;

        let (asker_addr, asker_calls, _asker_grid) = stub(SUCCESS).await;
        let (local_addr, local_calls, _local) = stub(SUCCESS).await;
        let (account, _account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
        let asker = Uuid::from_u128(0xc3);
        let owner = Uuid::from_u128(0xb2);
        let classified = Uuid::from_u128(0xa1);
        let services = Services::new(
            registered(local_addr),
            account,
            Uuid::from_u128(0x921d_0001),
            empty_frame(),
            // The asker arrived on a circuit that carried one; the owner's did not.
            arrivals(vec![(asker, format!("http://{asker_addr}/"))]),
        );
        let profiles = services.profiles().clone();
        assert!(
            locked_books(&profiles.books(), |books| books
                .note_listed(classified, owner)),
            "the id enters the books, so 618's target is the owner"
        );

        let reply = classified_info_request(services, asker, classified)
            .reply()
            .await
            .expect("the handler answered");

        assert!(
            matches!(reply, SceneReply::Missing),
            "652 returns with nothing: {reply:?}"
        );
        assert!(
            asker_calls.lock().expect("the calls").is_empty(),
            "the asker's grid is not the owner's, and 650 asked only for the owner's"
        );
        assert!(
            local_calls.lock().expect("the calls").is_empty(),
            "651's blank test sits ahead of 657, so no call was made anywhere"
        );
    }

    /// Q921's (174) `AvatarPropertiesUpdate` — `UserProfileModule.AvatarPropertiesUpdate`
    /// (1759-1786), which [`crate::avatar_properties::avatar_properties_update`]
    /// carries. Nothing in the region crate called it before these four, and the
    /// client's tests stand in `SceneReply::Missing` for it, so the gate, the blank
    /// test, the write's alert, the web-URL cut and the flush-and-refresh had no
    /// witness of their own. Each exit below is witnessed by what the stub recorded
    /// and not only by the answer, which is the rule the four above follow.
    ///
    /// A `Services`-level probe and not a wire one, for the reason [`Server`]'s
    /// comment gives: these stubs are private to this module's `#[cfg(test)]`
    /// block. The wire door is `circuit_dispatch.rs` 533-542, and what 1785
    /// re-enters is the (169), which `main.rs`'s
    /// `a_169_for_a_resident_answers_the_page_the_service_answered` drives from a
    /// real packet over a real circuit.
    mod a174 {
        use super::*;

        use crate::avatar_properties::Services as PageServices;
        use crate::avatar_properties::avatar_properties_update;
        use ferroan_client::CapsRegistry;
        use ferroan_client::SceneAvatarPropertiesUpdate;
        use ferroan_region::grid::PresenceClient;
        use ferroan_region::groups::GroupsClient;
        use ferroan_services::profiles::UserProfileProperties;

        /// The web URL 1765-1766's cut blanks. No character of it is one JSON
        /// escapes, so a recorded body holds it verbatim and the cut is witnessed by
        /// its absence and not by a key name the model's serde attributes choose.
        pub(super) const WEB_URL: &str = "https://example.invalid/profile";

        /// Port 9 on the loopback, where nothing listens. The three handles below
        /// are the ones the (173) and the presence leg reach and the (174)'s five
        /// exits do not, so a URI nothing answers is the honest stand-in and a
        /// second stub per test would witness the wrong leg.
        pub(super) const IDLE: &str = "http://127.0.0.1:9/";

        /// The page a seeded entry holds, which a (174) must take out of it.
        pub(super) const SEEDED: &str = "the page before the write";

        pub(super) fn agent() -> Uuid {
            Uuid::from_u128(0x861a_0002)
        }

        /// Q921's five handles over one of this module's [`Services`], as
        /// `circuit_dispatch.rs` 291-297 builds them: the writes' four plus the
        /// frame, the groups connector 156-157 reads, the caps registry 201-212's
        /// loop raises the (173) on, the presence connector 1979 asks, and the fetch
        /// counter the (169)'s own bound keeps.
        /// [`page`] over a connector and an account service, which the two tests
        /// whose refresh must reach the profile service need. [`services`]'s empty
        /// account URI is the pin's null `Scene.UserAccountService` at 1866: 122's
        /// `ok` holds, the read at 128 throws, 114's `try` and 216's `catch` answer
        /// `None`, and `fetch` returns before 149's post — so a refresh over it
        /// posts nothing and witnesses nothing.
        pub(super) fn page_with_account(profiles: ProfilesClient, account: String) -> PageServices {
            page(Services::new(
                profiles,
                account,
                Uuid::from_u128(0x861a_0001),
                empty_frame(),
                no_arrivals(),
            ))
        }

        pub(super) fn page(writes: Services) -> PageServices {
            PageServices::new(
                writes,
                empty_frame(),
                GroupsClient::from_config(&Config::parse("").expect("an empty ini"))
                    .expect("a config with no [Groups] section answers the default client"),
                CapsRegistry::new(IDLE).expect("the registry takes a URI and reads no seed"),
                PresenceClient::new(IDLE),
            )
        }

        fn update() -> SceneAvatarPropertiesUpdate {
            SceneAvatarPropertiesUpdate {
                image_id: Uuid::from_u128(0x861a_0011),
                first_life_image_id: Uuid::from_u128(0x861a_0012),
                about_text: "the page a viewer just wrote".to_owned(),
                first_life_text: String::new(),
                publish_profile: true,
                publish_mature: false,
                web_url: WEB_URL.to_owned(),
            }
        }

        /// A cache entry holding a settled page: what 1775-1783's flush takes, and
        /// what a write the service refused must leave where it lies.
        pub(super) fn seed_props(services: &PageServices, who: Uuid) {
            let cache = services.profiles().cache();
            let mut props = UserProfileProperties::new();
            props.user_id = who;
            props.about_text = SEEDED.to_owned();
            locked(&cache, |cache| {
                cache.insert(
                    who,
                    ProfileCacheEntry {
                        props: Some(props),
                        ..ProfileCacheEntry::default()
                    },
                    std::time::Instant::now(),
                )
            });
        }

        /// The entry's settled page, `None` when the entry is gone or holds none.
        pub(super) fn settled_props(
            services: &PageServices,
            who: Uuid,
        ) -> Option<UserProfileProperties> {
            locked(&services.profiles().cache(), |cache| {
                cache
                    .get(who, std::time::Instant::now())
                    .and_then(|entry| entry.props)
            })
        }

        /// The gate ahead of 1761. `OnNewClient` subscribes
        /// `OnUpdateAvatarProperties` at 429 beside `RequestAvatarProperties` at
        /// 428, and `RegionLoaded` (363-380) reaches both only past `Enabled`'s two
        /// tests, so a region that configured a URI and names no user-management
        /// module has no handler at all: `HandlerAvatarPropertiesUpdate`'s
        /// 9088-9089 null test returns before the packet is read. `Missing` and no
        /// call, which is the state `registered()` alone would have answered the
        /// (399) differently for and that FIX 2's gate now shares.
        #[tokio::test]
        async fn a_region_with_no_subscriber_answers_nothing_for_a_174() {
            let (addr, calls, _server) = stub(SUCCESS).await;
            let services = page(services(registered_without_user_management(addr)));
            let answer = avatar_properties_update(services, agent(), update());
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Missing))),
                "the gate answers before 1761 and not from the frame: {answer:?}"
            );
            assert!(
                calls.lock().expect("the calls").is_empty(),
                "no subscriber means no call: 1768 was never reached"
            );
        }

        /// 1761-1763's blank test, ahead of the web-URL cut and of the write. A
        /// stranger's `ProfileServerURI` is 1922-1924's empty string, so the method
        /// returns with no alert and no call — the same silence the four writes above
        /// answer, and reached here through the account read rather than through an
        /// unregistered connector.
        #[tokio::test]
        async fn a_stranger_s_174_reaches_no_profile_service() {
            let (addr, calls, _profiles) = stub(SUCCESS).await;
            let (account, account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
            let services = page(Services::new(
                registered(addr),
                account,
                Uuid::from_u128(0x861a_0001),
                empty_frame(),
                no_arrivals(),
            ));
            let answer = avatar_properties_update(services, agent(), update());
            assert!(
                matches!(answer.reply().await, Ok(SceneReply::Missing)),
                "1763 returns before the cut and before the write"
            );
            assert!(
                calls.lock().expect("the calls").is_empty(),
                "a blank endpoint posts nowhere: 1768 was never reached"
            );
            assert_eq!(
                account_calls.lock().expect("the calls").len(),
                1,
                "1920's locality read ran once, as it does for the four above"
            );
        }

        /// 1768-1773's refused write: the transport failing is `false` at 1768, which
        /// raises the one non-modal alert on this route and reaches no flush, so a
        /// viewer whose write failed keeps the page it already had for the rest of
        /// 171's 300 seconds. The entry seeded here is the witness that the flush at
        /// 1775-1783 did not run.
        #[tokio::test]
        async fn a_refused_174_raises_the_alert_and_flushes_nothing() {
            let (addr, calls, _server) = stub(REFUSED).await;
            let services = page(services(registered(addr)));
            let who = agent();
            seed_props(&services, who);
            let answer = avatar_properties_update(services.clone(), who, update())
                .reply()
                .await;
            assert!(
                matches!(
                    &answer,
                    Ok(SceneReply::Alert { message, modal: false })
                        if message == "Error updating properties"
                ),
                "1770-1772 raises the alert and 838's modal is 1924's blank, not a \
                 refused write: {answer:?}"
            );
            assert_eq!(
                calls.lock().expect("the calls").len(),
                1,
                "1768 posted once and 1785's refresh never ran"
            );
            assert!(
                settled_props(&services, who).is_some(),
                "the refused write left the flush at 1775-1783 unreached, so the \
                 entry still holds its page"
            );
        }

        /// The two exits a successful write runs: 1765-1766's cut, which leaves a
        /// local sender's URL alone, then 1775-1783's flush and 1785's refresh. The
        /// refresh is why this returns the (169)'s own answer and not `Missing` —
        /// 1785 is `RequestAvatarProperties(remoteClient, remoteClient.AgentId)`, so
        /// the page comes back to the viewer through the three packets the (169)
        /// raises — and the second recorded call is the witness that it ran.
        #[tokio::test]
        async fn a_successful_174_flushes_the_props_and_re_enters_the_page() {
            let (addr, calls, _server) = stub(SUCCESS).await;
            let (account, _account_calls, _account_server) = account_stub(ACCOUNT_ROW).await;
            let services = page_with_account(registered(addr), account);
            let who = agent();
            seed_props(&services, who);
            let answer = avatar_properties_update(services.clone(), who, update())
                .reply()
                .await;
            assert!(
                answer.is_ok(),
                "1785's refresh answers the (169) and not an error: {answer:?}"
            );
            let bodies = calls.lock().expect("the calls").clone();
            assert_eq!(
                bodies.len(),
                2,
                "1785 re-entered the (169) on the asker's own id, so the stub saw \
                 1768's write and then 149's fetch: {bodies:?}"
            );
            let first: Value = serde_json::from_str(&bodies[0]).expect("the envelope");
            assert_eq!(
                first["method"],
                json!("avatar_properties_update"),
                "the write is 1768's own method name and ran first"
            );
            assert!(
                bodies[0].contains(WEB_URL),
                "1765-1766 cuts nothing for a region that carries web URLs, so the \
                 write went out with the URL the viewer sent: {}",
                bodies[0]
            );
            // The flush is witnessed by the second call and not by an empty entry:
            // 1775-1783's `props = null` is what makes 1662's `uce.props is not
            // null` false and 1683's `else` the next ask's path, and 1785 then
            // settles a fresh page over the same entry, so what the entry holds at
            // the end is the service's and not the page the viewer wrote. The
            // assertion is that the page it held before is gone either way.
            let after = settled_props(&services, who);
            assert!(
                !after
                    .as_ref()
                    .is_some_and(|props| props.about_text == SEEDED),
                "1775-1783's flush took the page the cache held and 1785's fetch \
                 re-entered, so the entry no longer carries it: {after:?}"
            );
        }

        /// 1765-1766's cut, the same one 152-153 runs on the fetch path: a region
        /// that will not carry profile web URLs does not send one. `Initialise`
        /// reads `AllowUserProfileWebURLs` at 306 after the URI is settled and
        /// before `Enabled = true`, and a module that is off keeps its field
        /// initializer, so this connector is configured and the key is what turns
        /// the cut on.
        #[tokio::test]
        async fn a_region_that_will_not_carry_web_urls_blanks_the_174_s_url() {
            let (addr, calls, _server) = stub(SUCCESS).await;
            let config = Config::parse(&format!(
                "[UserProfiles]\nProfileServiceURL=http://{addr}/\n\
                 AllowUserProfileWebURLs=false\n"
            ))
            .expect("the ini");
            let services = page(services(
                ProfilesClient::from_config(&config).expect("the connector"),
            ));
            assert!(
                !services.profiles().allow_web_urls(),
                "the key is what the cut tests, and a subscribed region reads it"
            );
            let who = agent();
            seed_props(&services, who);
            let answer = avatar_properties_update(services.clone(), who, update())
                .reply()
                .await;
            assert!(answer.is_ok(), "the cut runs inside the write: {answer:?}");
            let bodies = calls.lock().expect("the calls").clone();
            assert!(!bodies.is_empty(), "1768 still posted");
            assert!(
                !bodies[0].contains(WEB_URL),
                "1766 blanked the URL 1765 refused, so the write went out without \
                 it: {}",
                bodies[0]
            );
            assert!(
                settled_props(&services, who).is_none(),
                "the cut is above the write and not instead of it: 1775's flush ran"
            );
        }
    }

    /// `fixtures/profiles/writes.json`, Q905's recording: what the pinned
    /// `UserProfileModule`'s four handlers post for the four writes a viewer's
    /// packet asks for, and what the viewer is told, over twenty-seven scenarios.
    /// Read through `include_str!` rather than restated, so the comparison below is
    /// against the pin's own recorded behaviour and not against a reading of it.
    fn writes_recording() -> Value {
        serde_json::from_str(include_str!("../../../fixtures/profiles/writes.json"))
            .expect("fixtures/profiles/writes.json parses")
    }

    /// [`stub`] over a reply the caller built instead of naming a constant. The
    /// recording's rows each answer with the reply text their own row recorded, which
    /// is a string the fixture holds and not a `&'static str` this file has.
    async fn stub_text(reply: String) -> (std::net::SocketAddr, Arc<Mutex<Vec<String>>>, Server) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&calls);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the bind");
        let addr = listener.local_addr().expect("the address");
        let handle = tokio::spawn(async move {
            let app = axum::Router::new().fallback(move |body: String| {
                let recorded = Arc::clone(&recorded);
                let reply = reply.clone();
                async move {
                    recorded.lock().expect("the calls").push(body);
                    (
                        axum::http::StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        reply,
                    )
                }
            });
            axum::serve(listener, app).await.expect("the serve");
        });
        (addr, calls, Server(handle))
    }

    /// The argument the rows that post nothing were made with, for the six that have
    /// one. A row with no post cannot carry its own argument in the fixture, so each
    /// of the six is named here; the twenty that post carry theirs in their own
    /// recorded body, which is read below and is what checks the rule this table
    /// follows — the scenario name's prefix is the method. The seventh silent row,
    /// `preferences-nohome-silent`, is not in the table because 1487's method takes
    /// no argument at all: `update_user_info` is handed the viewer and the two
    /// preferences and nothing else, and a row that is not named resolves to no
    /// argument rather than to a wrong one.
    const SILENT_ROW_IDS: [(&str, &str); 6] = [
        // 1442-1443 returns before the model and before 1445's presence question, so
        // the target is the library owner's — `Constants.cs` 84's string, whose bytes
        // [`MR_OPEN_SIM`] binds — and no body carries it.
        (
            "notes-mrosim-silent",
            "11111111-1111-0000-0000-000100bba000",
        ),
        // 1445-1450's root NPC, `WritesCases.cs` 162's `Npc`. The child row's body
        // carries the same id, which is what ties the two rows to one presence.
        (
            "notes-npc-root-refused",
            "00000000-0000-0000-0000-0000000000cc",
        ),
        // The three the endpoint resolved to nothing for, each with the argument the
        // posting rows of the same handler carry: `notes-home-success` posts
        // `Subject`, and both classified rows post `ClassB`.
        (
            "notes-nohome-silent",
            "00000000-0000-0000-0000-0000000000bb",
        ),
        (
            "classified-home-modal-refusal",
            "00000000-0000-0000-0000-0000000000e2",
        ),
        (
            "classified-nohome-silent",
            "00000000-0000-0000-0000-0000000000e2",
        ),
        (
            "picks-nohome-silent",
            "00000000-0000-0000-0000-0000000000d2",
        ),
    ];

    /// The one `params` member each method carries its argument in: 1456's
    /// `TargetId`, 843's `classifiedId`, 1361's `pickId`. The two model writes carry
    /// three members and one of them is the sender, so reading the first member of
    /// the map would read the wrong one.
    fn argument_member(method: &str) -> Option<&'static str> {
        match method {
            "avatar_notes_update" => Some("TargetId"),
            "classified_delete" => Some("classifiedId"),
            "picks_delete" => Some("pickId"),
            _ => None,
        }
    }

    /// The bytes a recording's `*_hex` field stands for. The fixture writes them with
    /// `Hex`, so an odd width or a non-digit pair is a broken recording and not a
    /// Ferroan answer; the panic names the field rather than the index.
    fn hex_bytes(text: &str) -> Vec<u8> {
        assert!(
            text.len().is_multiple_of(2),
            "a recorded field of odd hex width: {text}"
        );
        (0..text.len() / 2)
            .map(|index| {
                u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                    .unwrap_or_else(|error| panic!("recorded hex {text}: {error}"))
            })
            .collect()
    }

    /// Q905's comparison: every one of the recording's twenty-seven rows, driven
    /// through the handler it names and compared on all three of what the fixture
    /// holds — the post, what the viewer was told, and what the cache was left
    /// holding.
    ///
    /// The rig is the one the module's own tests build and the ids are the
    /// recording's, so the posted body is compared **exactly** and not member by
    /// member against a substitution: a handler that posted another id, another
    /// member set, the members in another order or another text reddens on the
    /// equality itself. Each stub answers with the reply text its own row recorded,
    /// so the effect below is produced by the pin's answer and not by a canned one,
    /// and the two `JsonRpcRequest` overloads are told apart by the fixture rather
    /// than by this file: `no-result` is accepted on the two raw-OSD methods and
    /// refused on the two model ones, which is `rpc_overloads`' own claim.
    ///
    /// The alert is compared as the (171) the pin's viewer wrote and not as the bare
    /// text the handler answers. `SendAgentAlertMessage` (`LLClientView.cs`
    /// 3237-3238) prepends a slash to a non-modal message that is none of the four it
    /// exempts, and Ferroan's builder for that call is `entity_feed::agent_alert`
    /// (`entity_feed.rs` 648-671), downstream of the handler. So the row's text goes
    /// through that builder and the field's bytes are compared against the recording's
    /// `message_hex`, which carries the slash, the terminator and the 254-byte cut: a
    /// handler answering another text, and a builder dropping the slash, both redden
    /// here, and neither rule is written out a second time in this file.
    ///
    /// The two `classifieds` keys are compared as the record of a gap and not as an
    /// effect: [`ProfileCacheEntry`] holds the list the (42) is built from and the
    /// pick records behind the (178), and no classified records — `profiles.rs`
    /// 312-319 says so and names the fields, so 856's `uce.classifieds = null` has
    /// nothing here to null.
    #[tokio::test]
    async fn the_recording_s_rows_are_what_the_module_posts_and_leaves() {
        let recording = writes_recording();
        assert_eq!(
            recording["pin"].as_str().expect("the pin"),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording is of the revision REFERENCES.md pins"
        );
        let handlers: Vec<&str> = recording["handlers"]
            .as_array()
            .expect("the handler list")
            .iter()
            .map(|handler| handler.as_str().expect("a handler name"))
            .collect();
        assert_eq!(
            handlers,
            [
                "UserProfileModule.NotesUpdate (UserProfileModule.cs 1438-1470)",
                "UserProfileModule.ClassifiedDelete (UserProfileModule.cs 828-860)",
                "UserProfileModule.PickDelete (UserProfileModule.cs 1352-1383)",
                "UserProfileModule.UpdateUserPreferences (UserProfileModule.cs 1487-1507)",
            ],
            "the four handlers the row records, in the order the fixture lists them"
        );

        let scenarios = recording["scenarios"].as_array().expect("the scenarios");
        assert_eq!(
            scenarios.len(),
            27,
            "twenty-seven scenarios: the four handlers over the two endpoints a visitor \
             resolves to, the three presences 1445's question answers, and the cache the \
             two deletes read"
        );

        // `WritesCases.cs` 158's viewer, so the subject every posting row carries is
        // the recording's own and the bodies compare exactly.
        let viewer =
            Uuid::parse_str("00000000-0000-0000-0000-0000000000aa").expect("the rig's viewer");
        // `WritesCases.cs` 176's note, which every posting notes row carries. The
        // comparison below reads the fixture's own value back out of the posted body,
        // so this is the argument and not the expectation.
        let note = "a note about a resident";

        for scenario in scenarios {
            let name = scenario["name"].as_str().expect("a scenario name");
            // `threw` is the one field the pin's answer can fill without moving a
            // posted byte. A handler that threw on a scenario that posts nothing leaves
            // `posts`, `sent` and `packets` empty exactly as the refusal it would have
            // answered with does, so every comparison below would read the throw as
            // that silence and pass. The probe refuses to emit such a row
            // (`WritesCases.Observe`'s own guard); the field is asserted null anyway,
            // because the file is the record and not the run that made it.
            let threw = scenario.get("threw").expect("every row carries `threw`");
            assert!(
                threw.is_null(),
                "{name}: the pinned handler threw {threw}, which this test would read as \
                 the silence the row's empty `posts`, `sent` and `packets` carry"
            );
            let prefix = name.split('-').next().expect("a name with a prefix");
            let method = match prefix {
                "notes" => "avatar_notes_update",
                "classified" => "classified_delete",
                "picks" => "picks_delete",
                "preferences" => "user_preferences_update",
                other => panic!("{name} names no handler: {other}"),
            };

            let posts = scenario["posts"].as_array().expect("the posts");
            assert!(
                posts.len() <= 1,
                "{name}: one write is one post, and the fixture records {} of them",
                posts.len()
            );
            let recorded_post = posts.first();
            let recorded_body: Option<Value> = recorded_post.map(|post| {
                serde_json::from_str(post["body"].as_str().expect("a recorded body"))
                    .expect("the recorded body parses")
            });
            if let Some(body) = &recorded_body {
                assert_eq!(
                    body["method"].as_str().expect("the recorded method"),
                    method,
                    "{name}: the rule the seven silent rows are driven by"
                );
            }

            // The argument: the id the row's own body carries, or the one
            // `SILENT_ROW_IDS` names for a row that posted nothing.
            let argument = match argument_member(method).zip(recorded_body.as_ref()) {
                Some((member, body)) => Some(
                    Uuid::parse_str(
                        body["params"][member]
                            .as_str()
                            .expect("the recorded argument"),
                    )
                    .unwrap_or_else(|error| panic!("{name}: {error}")),
                ),
                None => SILENT_ROW_IDS
                    .iter()
                    .find(|(row, _)| *row == name)
                    .map(|(_, id)| Uuid::parse_str(id).expect("a named id")),
            };

            let presence = scenario["presence"].as_str().expect("a presence");
            let frame = match presence {
                // 1445's null: the graph holds no row for the target.
                "absent" => empty_frame(),
                "npc-root" | "npc-child" => {
                    let npc = argument.expect("an NPC row names a target");
                    let frame = npc_frame(npc).await;
                    if presence == "npc-child" {
                        // `MakeChildAgent` (`ScenePresence.cs` 1789-1791), the door
                        // that turns the NPC's root row into the child
                        // `FindPresence` (1957-1964) answers null from.
                        frame
                            .make_child(npc)
                            .expect("a running frame takes the make-child")
                            .wait()
                            .await
                            .expect("the frame answered");
                    }
                    frame
                }
                "resident" => {
                    // An arrival with no viewer circuit behind it, seated the way
                    // `the_npc_guard_refuses_the_root_npc_and_no_row_beside_it` seats
                    // one: `PresenceType::default()` is `User`, so `IsNPC` is false.
                    let seated = argument.expect("a resident row names its target");
                    let frame = empty_frame();
                    frame
                        .arrive(
                            seated,
                            ferroan_scene::Presence {
                                position: [128.0, 128.0, 25.0],
                                rotation: [0.0, 0.0, 0.0, 1.0],
                                velocity: [0.0; 3],
                                control_flags: 0,
                                draw_distance: 255.0,
                            },
                            [1.0, 0.0, 0.0],
                        )
                        .expect("a running frame takes the arrival")
                        .wait()
                        .await
                        .expect("the arrival seated");
                    frame
                }
                other => panic!("{name} names no presence: {other}"),
            };

            // The reply the row's own service answered with, and the two endpoints:
            // the region's and the visitor's home grid.
            let reply = recorded_post
                .and_then(|post| post["reply"].as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| SUCCESS.to_owned());
            let (home_addr, home_calls, _home) = stub_text(reply.clone()).await;
            let (local_addr, local_calls, _local) = stub_text(reply).await;

            let actor = scenario["actor"].as_str().expect("an actor");
            // 1323-1324: an empty `UserAccountServerURI` is no account service at all
            // and every sender is local. The two visitor rows are strangers, so both
            // read the account and get the miss 1327-1328 answers false on.
            // `Server`'s `Drop` aborts the listener, so the binding has to outlive
            // the call that reads it and not the block that started it.
            let mut account_server: Option<Server> = None;
            let account_url = if actor == "local-resident" {
                String::new()
            } else {
                let (url, _calls, server) = account_stub(ACCOUNT_UNKNOWN).await;
                account_server = Some(server);
                url
            };
            let seated = if actor == "visitor-with-home-profile-address" {
                // `LLLoginService.cs` 1109-1110 appends a `/` to every value it
                // copies onto the circuit, so this is the shape the arrival book
                // holds and the shape `HostUri::parse` gives the port back from.
                arrivals(vec![(viewer, format!("http://{home_addr}/"))])
            } else {
                no_arrivals()
            };
            let services =
                Services::new(registered(local_addr), account_url, viewer, frame, seated);

            let cache = services.profiles().cache();
            seed_from_recording(&cache, viewer, &scenario["cache_before"], name);

            let answer = match method {
                "avatar_notes_update" => avatar_notes_update(
                    services.clone(),
                    viewer,
                    SceneAvatarNotes {
                        target: argument.expect("a notes row names a target"),
                        notes: note.to_owned(),
                    },
                ),
                "classified_delete" => {
                    classified_delete(services.clone(), viewer, argument.expect("an id"))
                }
                "picks_delete" => pick_delete(services.clone(), viewer, argument.expect("an id")),
                "user_preferences_update" => update_user_info(
                    services.clone(),
                    viewer,
                    SceneUserInfo {
                        im_via_email: true,
                        visible: true,
                    },
                ),
                _ => unreachable!("the prefix above named one of the four"),
            };
            let posted = answer.reply().await.expect("the call was made");
            // The account read happens inside the call above and nowhere after it,
            // so its listener goes down here. The two profiles stubs live to the end
            // of the row because `local_calls` and `home_calls` are read below.
            drop(account_server);

            // What the viewer was told: `sent` is the fixture's own kind list and
            // `packets` the datagrams behind it.
            let sent: Vec<&str> = scenario["sent"]
                .as_array()
                .expect("the sent list")
                .iter()
                .map(|kind| kind.as_str().expect("a kind"))
                .collect();
            let packets = scenario["packets"].as_array().expect("the packets");
            assert_eq!(
                sent.len(),
                packets.len(),
                "{name}: the kind list and the datagrams are the same count"
            );
            match (sent.as_slice(), &posted) {
                ([], SceneReply::Missing) => {}
                (["alert"], SceneReply::Alert { message, modal }) => {
                    let packet = &packets[0];
                    assert_eq!(
                        packet["type"].as_str().expect("a type"),
                        "AgentAlertMessage"
                    );
                    // The test's own doc: the handler's bare text through the pin's
                    // own builder, and the field's bytes against the recording's.
                    let alert = ferroan_client::agent_alert(viewer, message, *modal);
                    assert_eq!(
                        alert.alert_data.message,
                        hex_bytes(packet["message_hex"].as_str().expect("the recorded field")),
                        "{name}: the (171) field `StringToBytes256` made of 3241's text"
                    );
                    assert_eq!(
                        packet["modal"].as_bool().expect("the recorded flag"),
                        *modal,
                        "{name}: 836's true is the one modal of the four"
                    );
                    assert_eq!(
                        packet["agent_id"].as_str().expect("the recorded sender"),
                        viewer.to_string(),
                        "{name}: 3233-3243 sends to the circuit's agent"
                    );
                }
                (["picks_reply"], SceneReply::Picks { target, picks }) => {
                    let packet = &packets[0];
                    assert_eq!(packet["type"].as_str().expect("a type"), "AvatarPicksReply");
                    assert_eq!(
                        packet["agent_id"].as_str().expect("the recorded sender"),
                        target.to_string(),
                        "{name}: 1382's sender is the circuit's agent"
                    );
                    assert_eq!(
                        packet["target_id"].as_str().expect("the recorded target"),
                        target.to_string(),
                        "{name}: 1382's target"
                    );
                    let recorded_rows: Vec<(String, String)> = packet["data"]
                        .as_array()
                        .expect("the recorded rows")
                        .iter()
                        .map(|row| {
                            (
                                row["pick_id"].as_str().expect("a pick id").to_owned(),
                                row["pick_name_text"]
                                    .as_str()
                                    .expect("a pick name")
                                    .to_owned(),
                            )
                        })
                        .collect();
                    assert_eq!(
                        recorded_rows,
                        picks
                            .iter()
                            .map(|(id, text)| (id.to_string(), text.clone()))
                            .collect::<Vec<(String, String)>>(),
                        "{name}: 1380's list as 1374-1375 left it, in the order the reply \
                         carries it"
                    );
                }
                (kinds, other) => panic!(
                    "{name}: the recording says the viewer was told {kinds:?} and the handler \
                     answered {other:?}"
                ),
            }

            // What went out, and to which of the two endpoints.
            let local_bodies = recorded_calls(&local_calls);
            let home_bodies = recorded_calls(&home_calls);
            match recorded_post.and_then(|post| post["endpoint"].as_str()) {
                None => assert!(
                    local_bodies.is_empty() && home_bodies.is_empty(),
                    "{name}: 1461, 831-832, 1355-1358 and 1497 each return before the post, \
                     so neither endpoint was reached"
                ),
                Some("local") => {
                    assert!(
                        home_bodies.is_empty(),
                        "{name}: 1928-1932's `ProfileServerUri` is the local answer"
                    );
                    assert_eq!(local_bodies.len(), 1, "{name}: one write, one post");
                    assert_body(
                        &local_bodies[0],
                        recorded_post.expect("a local row recorded a post"),
                        name,
                    );
                }
                Some("home") => {
                    assert!(
                        local_bodies.is_empty(),
                        "{name}: 1464, 1362 and 1501 post to what 1922 resolved"
                    );
                    assert_eq!(home_bodies.len(), 1, "{name}: one write, one post");
                    assert_body(
                        &home_bodies[0],
                        recorded_post.expect("a home row recorded a post"),
                        name,
                    );
                }
                Some(other) => panic!("{name} posts to no endpoint named {other}"),
            }

            // What the cache was left holding.
            compare_cache(&cache, viewer, &scenario["cache_after"], name);
        }
    }

    /// One posted body against the row that recorded it: the same version, the same
    /// method and **the same `params`**, compared whole. The recorded `id` is the one
    /// member that cannot match — 844, 1362, 1464 and 1501 each pass
    /// `UUID.Random().ToString()` and the fixture replaces it with its
    /// `id_placeholder` — so it is checked to be a UUID and nothing more.
    fn assert_body(posted: &Value, recorded_post: &Value, name: &str) {
        let recorded_body: Value =
            serde_json::from_str(recorded_post["body"].as_str().expect("a recorded body"))
                .expect("the recorded body parses");
        assert_eq!(
            posted["jsonrpc"].as_str().expect("the version"),
            "2.0",
            "{name}: the envelope `JsonRPCMethod.cs` 32's handlers answer into"
        );
        assert_eq!(
            posted["method"], recorded_body["method"],
            "{name}: the connector's own registration"
        );
        assert_eq!(
            posted["params"], recorded_body["params"],
            "{name}: the members, their order and their values, as the module built them"
        );
        let id = posted["id"].as_str().expect("the posted id");
        assert_eq!(
            id.len(),
            36,
            "{name}: `UUID.Random().ToString()`'s text is the width the fixture's own \
             mask is the width of"
        );
        Uuid::parse_str(id)
            .unwrap_or_else(|error| panic!("{name}: the posted id {id} is not a UUID: {error}"));
    }

    /// The bodies a stub recorded, parsed.
    fn recorded_calls(calls: &Arc<Mutex<Vec<String>>>) -> Vec<Value> {
        calls
            .lock()
            .expect("the calls")
            .iter()
            .map(|body| serde_json::from_str(body).expect("the envelope"))
            .collect()
    }

    /// [`ProfileCacheEntry`] over what the recording's `cache_before` holds, or no
    /// entry at all for a row whose viewer held none. The two classified record maps
    /// the fixture also names have no field here, as the test's own doc says.
    fn seed_from_recording(
        cache: &Arc<Mutex<ProfileCache>>,
        agent: Uuid,
        before: &Value,
        name: &str,
    ) {
        if !before["present"].as_bool().expect("a present flag") {
            return;
        }
        let pairs = |rows: &Value| -> Vec<(Uuid, String)> {
            rows.as_array()
                .unwrap_or_else(|| panic!("{name}: the recording holds no rows here"))
                .iter()
                .map(|row| {
                    (
                        Uuid::parse_str(row[0].as_str().expect("an id"))
                            .unwrap_or_else(|error| panic!("{name}: {error}")),
                        row[1].as_str().expect("a name").to_owned(),
                    )
                })
                .collect()
        };
        let entry = ProfileCacheEntry {
            picks_list: Some(pairs(&before["picks_list"])),
            picks: Some(
                before["picks"]
                    .as_array()
                    .unwrap_or_else(|| panic!("{name}: the recording holds no pick records"))
                    .iter()
                    .map(|row| {
                        let pick = UserProfilePick {
                            pick_id: Uuid::parse_str(row["id"].as_str().expect("an id"))
                                .expect("a recorded pick id"),
                            creator_id: Uuid::parse_str(
                                row["creator"].as_str().expect("a creator"),
                            )
                            .expect("a recorded creator"),
                            name: row["name"].as_str().expect("a name").to_owned(),
                            top_pick: row["top"].as_bool().expect("a top flag"),
                            ..UserProfilePick::new()
                        };
                        (pick.pick_id, pick)
                    })
                    .collect(),
            ),
            classifieds_lists: Some(pairs(&before["classifieds_list"])),
            ..ProfileCacheEntry::default()
        };
        let now = Instant::now();
        locked(cache, |cache| cache.insert(agent, entry, now));
    }

    /// What the cache holds after the row ran, against the recording's own
    /// `cache_after`. The three keys [`ProfileCacheEntry`] has are compared whole and
    /// in order, because the (42) and the (178) are built in the order the entry
    /// holds them; the two classified record keys are compared as the gap they are.
    fn compare_cache(cache: &Arc<Mutex<ProfileCache>>, agent: Uuid, after: &Value, name: &str) {
        let held = locked(cache, |cache| {
            cache.get(agent, Instant::now()).map(|entry| {
                (
                    entry.picks_list.clone(),
                    entry
                        .picks
                        .as_ref()
                        .map(|picks| {
                            picks
                                .iter()
                                .map(|(id, pick)| (*id, pick.name.clone()))
                                .collect::<Vec<(Uuid, String)>>()
                        })
                        .map(|mut rows| {
                            // A `HashMap`'s order is not the entry's, and the fixture
                            // sorts its rows by id, so both sides are sorted here and
                            // the order claim is made on the two lists above.
                            rows.sort_by_key(|(id, _)| *id);
                            rows
                        }),
                    entry.classifieds_lists.clone(),
                )
            })
        });
        if !after["present"].as_bool().expect("a present flag") {
            assert!(
                held.is_none(),
                "{name}: 851-859 and 1374-1375 are the only two places the four writes \
                 touch the entry, and this row leaves the viewer holding one"
            );
            return;
        }
        let Some((picks_list, picks, classifieds_list)) = held else {
            panic!("{name}: the recording reads the entry back and the cache does not hold it");
        };
        let rows = |value: &Value, key: &str| -> Vec<(String, String)> {
            value[key]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: the recording holds no {key}"))
                .iter()
                .map(|row| {
                    (
                        row[0].as_str().expect("an id").to_owned(),
                        row[1].as_str().expect("a name").to_owned(),
                    )
                })
                .collect()
        };
        // The pick **records** are rows of four members and not the pairs the two
        // lists are, so they need their own reader; what is compared is the id and
        // the name, which is all 1374-1375's removal can move.
        let records = |value: &Value| -> Vec<(String, String)> {
            value["picks"]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: the recording holds no pick records"))
                .iter()
                .map(|row| {
                    (
                        row["id"].as_str().expect("an id").to_owned(),
                        row["name"].as_str().expect("a name").to_owned(),
                    )
                })
                .collect()
        };
        let held_rows = |list: &Option<Vec<(Uuid, String)>>| -> Vec<(String, String)> {
            list.as_ref()
                .map(|rows| {
                    rows.iter()
                        .map(|(id, text)| (id.to_string(), text.clone()))
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(
            rows(after, "picks_list"),
            held_rows(&picks_list),
            "{name}: 1374-1375's removal, read back in the order the entry holds it"
        );
        assert_eq!(
            after["picks_list_nulled"].as_bool().expect("a flag"),
            picks_list.is_none(),
            "{name}: the list nulled and not merely emptied"
        );
        assert_eq!(
            records(after),
            picks
                .as_ref()
                .map(|records| {
                    records
                        .iter()
                        .map(|(id, text)| (id.to_string(), text.clone()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
            "{name}: the pick records 1374 removed the deleted id from"
        );
        assert_eq!(
            after["picks_nulled"].as_bool().expect("a flag"),
            picks.is_none(),
            "{name}: the records nulled and not merely emptied"
        );
        assert_eq!(
            rows(after, "classifieds_list"),
            held_rows(&classifieds_list),
            "{name}: 851-859's flush, read back"
        );
        assert_eq!(
            after["classifieds_list_nulled"].as_bool().expect("a flag"),
            classifieds_list.is_none(),
            "{name}: 855's null, which leaves the entry standing with no list"
        );
        // The gap, recorded rather than compared: the pin's `uce.classifieds` is a
        // `Dictionary<UUID, UserClassifiedAdd>` and [`ProfileCacheEntry`] holds no such
        // field, so there is nothing here for 856's null to reach. The fixture says
        // what the pin left; `profiles.rs` 312-319 says why this file cannot.
        assert!(
            after["classifieds"].is_array() && after["classifieds_nulled"].is_boolean(),
            "{name}: the recording names both classified record keys"
        );
    }

    /// Q927's (175) `AvatarInterestsUpdate`, beside Q921's (174) above for the same
    /// reason that module's own header gives: the handler is
    /// [`crate::avatar_properties::avatar_interests_update`]'s and not this
    /// module's — both writes end in 1629's reader with its `ClientsWaitingProps`
    /// fan-out — but the harness is this module's, so the legs live here beside
    /// theirs and not in a third module of the same shape.
    ///
    /// The fixtures are `a174`'s too, promoted to `pub(super)` rather than copied:
    /// the seated agent, the seeded page, the idle URI and the two `PageServices`
    /// builders are the same witnesses for both writes, and one copy would let the
    /// two drift. `a174`'s `update()` stays private to it — a (174) carries eight
    /// cells and a (175) six, and the two builders are the point of the pair.
    ///
    /// What these five legs add over `a174`'s is the one difference between the two
    /// handlers that is easy to miss and hard to see from the pin alone: 1601-1609
    /// has **no web-URL cut**, so `AllowUserProfileWebURLs` changes nothing on this
    /// route. Two legs say so on purpose — one asserts the posted member set whole
    /// against the capture, and one turns the key off and requires the same six.
    mod a175 {
        use super::a174::{SEEDED, agent, page, page_with_account, seed_props, settled_props};
        use super::*;

        use crate::avatar_properties::avatar_interests_update;
        use ferroan_client::SceneAvatarInterestsUpdate;

        /// The five cells `fixtures/profiles/service.json`'s
        /// "avatar_interests_update" step posts, and the six its reply echoes back.
        /// They are the capture's and not invented: the step's request is
        /// `{"UserId":"11111111-1111-4111-8111-111111111111","WantToMask":7,
        /// "WantToText":"new want","SkillsMask":11,"SkillsText":"new skills",
        /// "Language":"fr"}` and its `result` carries the same five members back,
        /// which is the shape 1611's `JsonRpcRequest` round-trips through
        /// `request_members_to`. A body built for a packet carrying these values is
        /// the body the pin's own service received, member for member.
        const WANT_TO_MASK: u32 = 7;
        const WANT_TO_TEXT: &str = "new want";
        const SKILLS_MASK: u32 = 11;
        const SKILLS_TEXT: &str = "new skills";
        const LANGUAGE: &str = "fr";

        /// The six of 1595's five arguments and the circuit's own agent. `Language`
        /// takes `languages`, which `HandleAvatarInterestsUpdate` (12424) filled
        /// from the packet's `LanguagesText` — the one field whose name and whose
        /// member differ, and the reason the struct field is `language` and not
        /// `languages_text`.
        fn interests() -> SceneAvatarInterestsUpdate {
            SceneAvatarInterestsUpdate {
                want_to_mask: WANT_TO_MASK,
                want_to_text: WANT_TO_TEXT.to_owned(),
                skills_mask: SKILLS_MASK,
                skills_text: SKILLS_TEXT.to_owned(),
                language: LANGUAGE.to_owned(),
            }
        }

        /// The gate ahead of 1597, and the reason it is `subscribed()` and not
        /// `registered()`: 428, 429 and 430 are three subscriptions `OnNewClient`
        /// makes in one method, so a region that configured a URI and names no
        /// user-management module has no `OnAvatarInterestUpdate` handler either —
        /// 12419's `?.Invoke` finds an empty delegate and the viewer hears nothing.
        /// `Missing` and no call, and the gate this leg drives is the handler's
        /// own: `avatar_properties.rs` tests `subscribed()` itself ahead of 1597.
        /// The refusal stands at the two doors as well — `circuit_dispatch.rs`'s
        /// arm answers it before the frame is reached and `scene_call.rs`'s arm
        /// answers the same silence — and this leg reaches neither.
        #[tokio::test]
        async fn a_region_with_no_subscriber_answers_nothing_for_a_175() {
            let (addr, calls, _server) = stub(SUCCESS).await;
            let services = page(services(registered_without_user_management(addr)));
            let answer = avatar_interests_update(services, agent(), interests());
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Missing))),
                "the gate answers before 1597 and not from the frame: {answer:?}"
            );
            assert!(
                calls.lock().expect("the calls").is_empty(),
                "no subscriber means no call: 1611 was never reached"
            );
        }

        /// 1597-1599's blank test, ahead of the model at 1601 and of the write. A
        /// stranger's `ProfileServerURI` is 1922-1924's empty string, so the method
        /// returns with no alert and no call — the same silence the (174) above
        /// answers, reached here through the account read rather than through an
        /// unregistered connector. The account read running once is the witness that
        /// 1597 really called `GetUserProfileServerURI` and not that the endpoint was
        /// short-circuited somewhere upstream.
        #[tokio::test]
        async fn a_stranger_s_175_reaches_no_profile_service() {
            let (addr, calls, _profiles) = stub(SUCCESS).await;
            let (account, account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
            let services = page(Services::new(
                registered(addr),
                account,
                Uuid::from_u128(0x861a_0001),
                empty_frame(),
                no_arrivals(),
            ));
            let answer = avatar_interests_update(services, agent(), interests());
            assert!(
                matches!(answer.reply().await, Ok(SceneReply::Missing)),
                "1599 returns before the model and before the write"
            );
            assert!(
                calls.lock().expect("the calls").is_empty(),
                "a blank endpoint posts nowhere: 1611 was never reached"
            );
            assert_eq!(
                account_calls.lock().expect("the calls").len(),
                1,
                "1920's locality read ran once, as it does for the four writes and \
                 the (174)"
            );
        }

        /// 1611-1615's refused write: the transport failing is `false` at 1611,
        /// which raises 1613's non-modal alert and reaches no flush, so a viewer
        /// whose write failed keeps the page it already had for the rest of 171's
        /// 300 seconds. The entry seeded here is the witness that 1618-1625 did not
        /// run, and the single recorded call is the witness that 1626's refresh did
        /// not either. The text is this row's own and not 1771's: the two handlers
        /// alert different strings and a copy of one over the other leaves every
        /// other leg green.
        #[tokio::test]
        async fn a_refused_175_raises_the_alert_and_flushes_nothing() {
            let (addr, calls, _server) = stub(REFUSED).await;
            let services = page(services(registered(addr)));
            let who = agent();
            seed_props(&services, who);
            let answer = avatar_interests_update(services.clone(), who, interests())
                .reply()
                .await;
            assert!(
                matches!(
                    &answer,
                    Ok(SceneReply::Alert { message, modal: false })
                        if message == "Error updating interests"
                ),
                "1613 raises this row's own text with the `false` that makes the box \
                 non-modal, where 836's classifieds alert is modal and 834's foreign \
                 test is what raises it: {answer:?}"
            );
            assert_eq!(
                calls.lock().expect("the calls").len(),
                1,
                "1611 posted once and 1626's refresh never ran"
            );
            assert!(
                settled_props(&services, who).is_some(),
                "the refused write left the flush at 1618-1625 unreached, so the \
                 entry still holds its page"
            );
        }

        /// The three exits a successful write runs, and the one difference between
        /// the two handlers: the posted member set. 1601-1609's initializer carries
        /// six of `UserProfileProperties`' fourteen cells and the (174) carries a
        /// different eight, so the whole `params` map is asserted here and not
        /// member by member — the eight the handler does not copy are **absent** and
        /// not defaulted, which is the rule
        /// [`fixtures/profiles/members.json`](../../../fixtures/profiles/members.json)'s
        /// "UserProfileProperties defaults" row records as `{}`. A `WebUrl` in this
        /// map would be the (174)'s cell leaking across, and the capture's own step
        /// is the authority that none belongs.
        ///
        /// The refresh is why this returns the (169)'s own answer and not `Missing`:
        /// 1626 is `RequestAvatarProperties(remoteClient, remoteClient.AgentId)`, so
        /// the page comes back through the three packets the (169) raises, and the
        /// second recorded call is the witness that it ran. As in `a174`, the flush
        /// is witnessed by that second call and not by an empty entry — 1626 settles
        /// a fresh page over the same one, so what the entry holds at the end is the
        /// service's and the assertion is that the page it held before is gone.
        #[tokio::test]
        async fn a_successful_175_posts_the_capture_s_six_members_and_re_enters_the_page() {
            let (addr, calls, _server) = stub(SUCCESS).await;
            let (account, _account_calls, _account_server) = account_stub(ACCOUNT_ROW).await;
            let services = page_with_account(registered(addr), account);
            let who = agent();
            seed_props(&services, who);
            let answer = avatar_interests_update(services.clone(), who, interests())
                .reply()
                .await;
            assert!(
                answer.is_ok(),
                "1626's refresh answers the (169): {answer:?}"
            );
            let bodies = calls.lock().expect("the calls").clone();
            assert_eq!(
                bodies.len(),
                2,
                "1626 re-entered the (169) on the asker's own id, so the stub saw \
                 1611's write and then 149's fetch: {bodies:?}"
            );
            let first: Value = serde_json::from_str(&bodies[0]).expect("the envelope");
            assert_eq!(
                first["method"],
                json!("avatar_interests_update"),
                "1611's own method name, which is not 1768's, and it ran first"
            );
            assert_eq!(
                first["params"],
                json!({
                    "UserId": who.to_string(),
                    "WantToMask": WANT_TO_MASK,
                    "WantToText": WANT_TO_TEXT,
                    "SkillsMask": SKILLS_MASK,
                    "SkillsText": SKILLS_TEXT,
                    "Language": LANGUAGE,
                }),
                "1601-1609's six cells and none of the (174)'s eight: the capture's \
                 \"avatar_interests_update\" step posts exactly these members, so a \
                 seventh is a divergence and a missing one is a dropped cell"
            );
            let after = settled_props(&services, who);
            assert!(
                !after
                    .as_ref()
                    .is_some_and(|props| props.about_text == SEEDED),
                "1618-1625's flush took the page the cache held and 1626's fetch \
                 re-entered, so the entry no longer carries it: {after:?}"
            );
        }

        /// 1765-1766's cut has **no counterpart** on this route, and this leg says so
        /// on purpose rather than leaving it to omission. `AllowUserProfileWebURLs`
        /// turns 1765-1766 on for the (174) and 152-153 on the fetch path, and
        /// nothing turns it on for the (175): 1601-1609's initializer sets no
        /// `WebUrl`, so the member is already at the default the serializer drops
        /// and 1766's equivalent would have nothing to blank. A cut added here would
        /// be a divergence from the pin rather than a fix of one, and the leg is the
        /// mutation's witness: turn the key off and require the same six members.
        ///
        /// The refresh over [`services`]'s empty account URI posts nothing, as
        /// [`page_with_account`]'s own doc records — 1866's null
        /// `Scene.UserAccountService` throws at 128, 216's `catch` answers `None` and
        /// `fetch` returns before 149's post — so the one recorded call is the write
        /// and the count is a witness that no second leg slipped in beside it.
        #[tokio::test]
        async fn a_region_that_will_not_carry_web_urls_changes_nothing_for_a_175() {
            let (addr, calls, _server) = stub(SUCCESS).await;
            let config = Config::parse(&format!(
                "[UserProfiles]\nProfileServiceURL=http://{addr}/\n\
                 AllowUserProfileWebURLs=false\n"
            ))
            .expect("the ini");
            let services = page(services(
                ProfilesClient::from_config(&config).expect("the connector"),
            ));
            assert!(
                !services.profiles().allow_web_urls(),
                "the key is what the (174)'s cut tests, and a subscribed region reads it"
            );
            let who = agent();
            seed_props(&services, who);
            let answer = avatar_interests_update(services.clone(), who, interests())
                .reply()
                .await;
            assert!(answer.is_ok(), "the write still runs: {answer:?}");
            let bodies = calls.lock().expect("the calls").clone();
            assert_eq!(
                bodies.len(),
                1,
                "1611 posted and 1626's refresh reached no service, as the empty \
                 account URI above records: {bodies:?}"
            );
            let first: Value = serde_json::from_str(&bodies[0]).expect("the envelope");
            assert_eq!(
                first["params"],
                json!({
                    "UserId": who.to_string(),
                    "WantToMask": WANT_TO_MASK,
                    "WantToText": WANT_TO_TEXT,
                    "SkillsMask": SKILLS_MASK,
                    "SkillsText": SKILLS_TEXT,
                    "Language": LANGUAGE,
                }),
                "the same six the key-off region above carries: there is no cut here"
            );
            assert!(
                settled_props(&services, who).is_none(),
                "the write ran to 1626, so 1618's flush took the entry and nothing \
                 settled over it: a (175) that left the cache alone reddens here"
            );
        }
    }
}
