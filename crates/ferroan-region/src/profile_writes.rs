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
//     (893-950 and 1312-1335, the two calls 1920 and 1922 make for the sender's
//     locality and endpoint)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (3232-3244,
//     9556-9568, 12323-12329, 12371-12375, 12408-12414)
//   Source/OpenSim.Framework/Constants.cs (84-85)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The four handlers keep the module's branches, their order and their answers,
// every exit included, and every alert they raise is the module's own text: the
// four a `false` return raises (1466-1467, 846-847, 1364-1365 and 1504), and in
// the notes handler alone the root-NPC guard's at 1448, which no `false` return
// raises. What is Ferroan's own — the connector's shape, the cache's bound and
// the fact that three of the four answer no packet at all — is recorded in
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
//! beyond that (178), and it has two sources rather than one: the service's
//! `false` return at 1466-1467, 846-847, 1364-1365 and 1504, and the root-NPC
//! guard at 1445-1450, whose alert at 1448 is not on a `false` return.
//!
//! Two guards the pin runs reach the four writes through [`Services`], and one of
//! their outcomes does not. 1445-1450's `FindPresence(targetID)?.IsNPC` raises
//! "Notes for NPCs not available" and the write is not made, from
//! [`Services::note_target_is_npc`]; the target's presence rows are the only
//! per-agent presence fact the frame answers, so the note write asks for the list
//! and filters it. The foreign half of `GetUserProfileServerURI` (1918-1934)
//! reaches them as [`Services::endpoint`]: a sender whose account row the account
//! service does not answer is foreign, and 1460-1461, 1355-1358, 1497-1498 and
//! 831-832 return silently on the blank URI that leaves them with, so a foreign
//! sender's write reaches no service at all.
//!
//! 834-838's modal "Please change classifieds on your home grid" is **not**
//! reproduced, because Ferroan cannot reach it. 1922 asks
//! `GetUserServerURL(agent, "ProfileServerURI", out failed)`
//! (`UserManagementModule.cs` 893-950), which answers the empty string unless the
//! cached `UserData` holds a `ServerURLs` dictionary or a `HomeURL` to ask the home
//! grid's user-agent service with; Ferroan keeps no `m_userCacheByID` and no
//! `UserAgentServiceConnector`, so neither is ever there, `failed` is always set
//! and 1923-1924 blanks the URI. 831-832's blank test runs before 834 in any case.
//!
//! Every item is `pub(super)`, the visibility a private item of the crate root
//! had before the split: the whole binary, and no one outside it.

use super::profile_bridge::{MR_OPEN_SIM, locked};
use super::*;
use ferroan_client::{SceneAvatarNotes, SceneUserInfo};
use ferroan_region::profiles::ProfilesClient;
use ferroan_region::profiles::random_json_id;
use ferroan_services::profiles::wire::Osd;
use ferroan_services::profiles::{UserPreferences, UserProfileNotes};
use std::time::Instant;

/// 1918-1934's answer for one sender, and the blank test all four run on it
/// (831-832, 1355-1358, 1460-1461 and 1497-1498).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Endpoint {
    /// 1928-1932: the sender is local and 1930's `ProfileServerUri` is the
    /// region's own `[UserProfiles] ProfileServiceURL`, which
    /// [`ProfilesClient`] already holds and writes through.
    Local,
    /// The empty URI. Either the connector is unregistered — the section absent or
    /// its URI empty, which [`ProfilesClient::registered`] says — or the sender is
    /// foreign and 1922-1924 resolved no endpoint for them. All four return.
    Blank,
}

/// What the four handlers read before the service call, built once per region in
/// `dispatch_circuits` the way [`GodMarkServices`] is and cloned into each write:
/// `profiles` is the connector `profile_bridge` shares, the pin's one `rpc`
/// handle; `account_uri` and `scope` are `[UserAccountService]
/// UserAccountServerURI` and `RegionInfo.ScopeID`, the pair 1920's
/// `IsLocalGridUser` reads the sender's row with; and `terrain` is the frame 1445's
/// `FindPresence` asks.
#[derive(Clone)]
pub(super) struct Services {
    profiles: ProfilesClient,
    account_uri: String,
    scope: Uuid,
    terrain: Arc<TerrainFrame>,
}

impl Services {
    pub(super) fn new(
        profiles: ProfilesClient,
        account_uri: String,
        scope: Uuid,
        terrain: Arc<TerrainFrame>,
    ) -> Self {
        Self {
            profiles,
            account_uri,
            scope,
            terrain,
        }
    }

    /// The connector the four writes share.
    pub(super) fn profiles(&self) -> &ProfilesClient {
        &self.profiles
    }

    /// `GetUserProfileServerURI` (1918-1934) for one sender.
    ///
    /// The locality is 1920's `IsLocalGridUser` (`UserManagementModule.cs`
    /// 1312-1335) read the way `set_home_drive.rs` 183-188 reads it: an empty
    /// `[UserAccountService] UserAccountServerURI` is no account service at all and
    /// 1323-1324 answers every agent local, and otherwise 1329's `GetUserAccount`
    /// decides. A row makes the sender local, because Ferroan keeps no
    /// `m_userCacheByID` and so every write is the pin's first call for that agent,
    /// where 1331-1332 caches the row and returns true whatever `LocalToGrid` says;
    /// the pin's later calls read the cached `IsLocal` (1318-1319) and are the
    /// divergence [docs/found/Q861.md](../../../docs/found/Q861.md) records. A call
    /// the connector caught is no row too: `UserAccountServicesConnector.cs`
    /// 364-398 catches at 383-386 and falls through to a null account, and 1333
    /// then answers `u != null && IsResidentAwaitingAccount(u)` with `u` null.
    ///
    /// The read is skipped while the connector is unregistered, which the pin would
    /// have made — 1920 runs before the caller's blank test — and no packet, no
    /// alert and no profile-service call differs, while a region with no
    /// `[UserProfiles]` section stops paying for an account row on every write.
    ///
    /// A foreign sender's endpoint is **always** blank here, for the reason the
    /// module doc gives: 1922's `GetUserServerURL` has neither a `ServerURLs`
    /// dictionary nor a `HomeURL` to read, so it answers the empty string and
    /// 1923-1924 blanks it. 834-838's modal alert is therefore unreachable.
    pub(super) async fn endpoint(&self, agent: Uuid) -> Endpoint {
        if !self.profiles.registered() {
            return Endpoint::Blank;
        }
        if self.account_uri.is_empty() {
            return Endpoint::Local;
        }
        match ferroan_region::grid::account_name(&self.account_uri, self.scope, agent).await {
            Ok(Some((_first, _last))) => Endpoint::Local,
            Ok(None) => Endpoint::Blank,
            Err(error) => {
                // The names are dropped: 1329 tests the account, not its contents.
                tracing::warn!(
                    "ferroan-region: the account read for {} failed; the write is \
                     answered as a stranger's: {error}",
                    agent
                );
                Endpoint::Blank
            }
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
        let Ok(pending) = self.terrain.presence_rows() else {
            return false;
        };
        matches!(
            pending.wait().await,
            Ok(rows)
                if rows.iter().any(|row| {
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
        // 1459-1461: a blank endpoint — an unregistered connector, or a foreign
        // sender 1922-1924 resolved nothing for — returns with no packet and no
        // call, so the note is not written and the viewer is told nothing.
        if !matches!(services.endpoint(agent).await, Endpoint::Local) {
            return Ok(SceneReply::Missing);
        }
        let note = UserProfileNotes {
            user_id: agent,
            target_id: notes.target,
            notes: Some(notes.notes),
        };
        match services
            .profiles()
            .request_members("avatar_notes_update", &note, &random_json_id())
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
/// blank-endpoint return is [`ProfilesClient::registered`] and 834-838's foreign
/// branch is unreachable, as the module doc records.
///
/// 851-859 flushes the sender's cached classifieds so the next
/// `avatarclassifiedsrequest` reads the service again; the pin's `uce.classifieds`
/// field has no counterpart in [`ProfileCache`], which holds the list the (42)
/// is built from and not the records behind it, so only `classifieds_lists` is
/// cleared here.
pub(super) fn classified_delete(services: Services, agent: Uuid, classified: Uuid) -> SceneAnswer {
    if !services.profiles().registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        // 830-838: the endpoint is this method's first read and the blank test at
        // 831-832 runs before the foreign branch, so a foreign sender whose URI
        // 1922-1924 could not resolve returns here with no packet and no call. 834-838's
        // modal "Please change classifieds on your home grid" needs a URI that is
        // not blank, and Ferroan never has one: the module doc records why.
        if !matches!(services.endpoint(agent).await, Endpoint::Local) {
            return Ok(SceneReply::Missing);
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
        // 1354-1358: the endpoint is this method's first read and the blank
        // returns here. The `registered()` test above answers it for a region with
        // no profile service; what is left is the foreign sender, whose URI
        // 1922-1924 could not resolve, and 1354 discards the `foreign` half — the
        // modal at 834-838 belongs to classified deletion alone.
        if !matches!(services.endpoint(agent).await, Endpoint::Local) {
            return Ok(SceneReply::Missing);
        }
        // 1360-1362: the raw-OSD overload, `"pickId"` and nothing else.
        let mut params = Osd::map();
        params.insert("pickId", Osd::Uuid(pick));
        match services
            .profiles()
            .request_osd("picks_delete", &params, &random_json_id())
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
        // half of 1918-1934's answer — 1496 assigns it to `_`.
        if !matches!(services.endpoint(agent).await, Endpoint::Local) {
            return Ok(SceneReply::Missing);
        }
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
            .request_members("user_preferences_update", &preferences, &random_json_id())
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

    use ferroan_region::profiles::{PROFILE_CACHE_EXPIRE, ProfileCacheEntry};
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
                        axum::http::StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        reply.to_owned(),
                    )
                }
            });
            axum::serve(listener, app).await.expect("the serve");
        });
        (addr, calls, Server(handle))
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

    /// The account service's answer for an id no account holds. The live
    /// owner-lookups run records it (`fixtures/owner-lookups/README.md`: "An
    /// unknown id is `result` `null`"), and `grid.rs` 820-823 reads that as the
    /// miss 1333's `IsLocalGridUser` answers false on: `u != null && …` with `u`
    /// null.
    const ACCOUNT_UNKNOWN: (u16, &str) = (
        200,
        "<ServerResponse><result>null</result></ServerResponse>",
    );

    /// The same read answered with a row: `result` as a map, the one shape
    /// `get_account` keeps, carrying the two names `account_name` reads. The
    /// committed witness for that shape is `set_home_drive.rs` 530-538, the
    /// sibling port of the same 1312-1335 question, and 1329's `GetUserAccount`
    /// answers a non-null account from it, which is what makes 1333 true.
    const ACCOUNT_ROW: (u16, &str) = (
        200,
        "<ServerResponse><result type=\"List\"><FirstName>Ann</FirstName>\
         <LastName>Smith</LastName></result></ServerResponse>",
    );

    /// A read that failed rather than missed: a non-2xx status.
    /// `UserAccountServicesConnector.cs` 383-386 catches the throw and
    /// `GetUserAccount` returns null, so 1333 answers false and 1923-1924 blanks
    /// the URI exactly as a miss does. The sibling port's test for the same leg is
    /// `set_home_drive.rs` 920-944.
    const ACCOUNT_FAILED: (u16, &str) = (500, "<ServerResponse/>");

    /// The account service's one route, answering `(status, reply)` and recording
    /// every request body, so a locality test witnesses the read that was made and
    /// not only the write that was not. The status is a parameter and not always
    /// 200 because [`Services::endpoint`] has a third outcome: a failed call is
    /// `Err` where a miss is `Ok(None)`, and both answer the blank URI. Bind
    /// before serve, as `set_home_drive.rs` 560-563 states.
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
        Services::new(profiles, String::new(), Uuid::nil(), empty_frame())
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

    /// 1918-1934's foreign half and the silent return all four run on it. 1920's
    /// `IsLocalGridUser` asks the account service for the sender's row, the
    /// service holds no account for this id, 1922-1924 resolves no endpoint, and
    /// 1460-1461, 1355-1358, 1497-1498 and 831-832 return with no packet — which
    /// is also the review's other half: **no service call**, so the profiles stub
    /// records nothing while the account stub records one locality read per write.
    /// 834-838's modal is not here because it cannot be reached, as the module doc
    /// records; what a stranger does get is silence, from all four.
    #[tokio::test]
    async fn a_stranger_s_write_reaches_no_profile_service() {
        let (addr, calls, _profiles) = stub(SUCCESS).await;
        let (account, account_calls, _account) = account_stub(ACCOUNT_UNKNOWN).await;
        let scope = Uuid::from_u128(0x861a_0001);
        let services = Services::new(registered(addr), account, scope, empty_frame());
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

    /// 1329's `GetUserAccount` answering a row, which is the one outcome
    /// [`Services::endpoint`] reaches that no other test configures: [`services`]
    /// hands every account URI the empty string, so 1323-1324 answers local with no
    /// read at all and the stranger's test above answers a miss. A row makes 1333
    /// true, 1928-1932 resolves the region's own `ProfileServerUri` and the write
    /// goes to it carrying the members 1452-1457 builds — the locality read decides
    /// *whether* a write is made and never *what* it carries, which is the claim
    /// this leg exists to witness.
    #[tokio::test]
    async fn an_account_row_makes_the_sender_local_and_the_write_lands() {
        let (addr, calls, _profiles) = stub(SUCCESS).await;
        let (account, account_calls, _account) = account_stub(ACCOUNT_ROW).await;
        let scope = Uuid::from_u128(0x861a_0001);
        let services = Services::new(registered(addr), account, scope, empty_frame());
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

    /// 1326's failed read, which leaves [`Services::endpoint`] `Blank` through its
    /// `Err` arm and not through the `Ok(None)` one the stranger's test takes. The
    /// pin's connector catches the throw at 383-386 and hands `GetUserAccount` a
    /// null account, so 1333 answers false, 1923-1924 blanks the URI and all four
    /// return with no packet and no service call: the same silence a stranger gets,
    /// reached the other way. What the arm owes beyond that is the warning and the
    /// guarantee that a body the account service refused is refused here rather
    /// than unwrapped, which is the whole of the outside input this port reads.
    #[tokio::test]
    async fn a_failed_account_read_writes_nothing_for_any_of_the_four() {
        let (addr, calls, _profiles) = stub(SUCCESS).await;
        let (account, account_calls, _account) = account_stub(ACCOUNT_FAILED).await;
        let scope = Uuid::from_u128(0x861a_0011);
        let services = Services::new(registered(addr), account, scope, empty_frame());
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
        // `MakeChildAgent` (`ScenePresence.cs` 1787-1790), the door that turns the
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

        let services = Services::new(registered(addr), String::new(), Uuid::nil(), frame);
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
}
