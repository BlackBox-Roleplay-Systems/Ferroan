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
//     828-860; 1352-1383; 1440-1470; 1487-1507)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (3232-3244,
//     9556-9568, 12323-12329, 12371-12375, 12408-12414)
//   Source/OpenSim.Framework/Constants.cs (84-85)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The four handlers keep the module's branches, their order and their answers,
// every exit included, and the one alert each raises on a `false` return is the
// module's own text. What is Ferroan's own — the connector's shape, the cache's
// bound and the fact that three of the four answer no packet at all — is
// recorded in `crates/ferroan-region/entries/profile-writes-q861.md`.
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
//! on the way out, and only on the `false` return.
//!
//! Two guards the pin runs are **not** reproduced, for the reason Q860 records
//! for the same two: `FindPresence(targetID)?.IsNPC` at 1445-1450, which raises
//! "Notes for NPCs not available", and the foreign half of
//! `GetUserProfileServerURI` (1918-1934) that 834-838 turns into a modal
//! "Please change classifieds on your home grid". The bridge holds no presence
//! handle and [`ProfilesClient::is_local`] is always true, so neither guard can
//! fire here and an NPC target is written like any other avatar.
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

/// `UserProfileModule.NotesUpdate` (1440-1470): one note write, answered with
/// nothing on success and one non-modal alert on the service's `false` (1464-1468).
///
/// The subject is the circuit's agent and not the packet's: 1454 writes
/// `UserId = remoteClient.AgentId`, and the packet's `AgentData.AgentID` never
/// reaches the module. `target` is the packet's `Data.TargetID`, and the note is
/// stored under the sender's own id either way (1454).
pub(super) fn avatar_notes_update(
    profiles: ProfilesClient,
    agent: Uuid,
    notes: SceneAvatarNotes,
) -> SceneAnswer {
    // 1442-1443: the library owner's notes are never written, and silently —
    // the one return in this method that raises nothing.
    if notes.target == MR_OPEN_SIM {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    if !profiles.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let note = UserProfileNotes {
            user_id: agent,
            target_id: notes.target,
            notes: Some(notes.notes),
        };
        match profiles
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
pub(super) fn classified_delete(
    profiles: ProfilesClient,
    agent: Uuid,
    classified: Uuid,
) -> SceneAnswer {
    if !profiles.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        // 843: `new OSDMap() { { "classifiedId", OSD.FromUUID(classifiedId) } }`,
        // the raw-OSD overload (2030-2033) and not a model, so the key is the
        // pin's own and the value goes as a UUID the service reads with
        // `AsUUID`.
        let mut params = Osd::map();
        params.insert("classifiedId", Osd::Uuid(classified));
        match profiles
            .request_osd("classified_delete", &params, &random_json_id())
            .await
        {
            Ok(_) => {
                flush_classifieds(&profiles, agent);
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
pub(super) fn pick_delete(profiles: ProfilesClient, agent: Uuid, pick: Uuid) -> SceneAnswer {
    if !profiles.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    let cache = profiles.cache();
    SceneAnswer::wait(async move {
        // 1360-1362: the raw-OSD overload, `"pickId"` and nothing else. The
        // method's one guard is the blank-endpoint return at 1354-1358, which
        // the `registered()` test above has already answered for.
        let mut params = Osd::map();
        params.insert("pickId", Osd::Uuid(pick));
        match profiles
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
/// `false` (1501-1505). The pin also logs "[PROFILES]: UserPreferences update
/// error" (1503); the crate carries no logging facade, as
/// `profile_bridge`'s estate-arm comment records, so the log is not here and the
/// alert is.
///
/// `visible` arrives already reduced: `HandleUpdateUserInfo`
/// (`LLClientView.cs` 9562-9565) compares the packet's `DirectoryVisibility`
/// with the literal `"hidden"` and passes a bool, so every other text — including
/// an empty one — is visible.
pub(super) fn update_user_info(
    profiles: ProfilesClient,
    agent: Uuid,
    info: SceneUserInfo,
) -> SceneAnswer {
    if !profiles.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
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
        match profiles
            .request_members("user_preferences_update", &preferences, &random_json_id())
            .await
        {
            Ok(_) => Ok(SceneReply::Missing),
            Err(_) => Ok(SceneReply::Alert {
                message: "Error updating preferences".to_owned(),
                modal: false,
            }),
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

    use ferroan_region::profiles::ProfileCacheEntry;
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
        let profiles = registered(addr);
        let answer = avatar_notes_update(
            profiles,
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
        let profiles = ProfilesClient::default();
        assert!(!profiles.registered());
        let agent = Uuid::from_u128(1);
        let target = Uuid::from_u128(2);
        let answers = [
            avatar_notes_update(
                profiles.clone(),
                agent,
                SceneAvatarNotes {
                    target,
                    notes: "a note".to_owned(),
                },
            ),
            classified_delete(profiles.clone(), agent, target),
            pick_delete(profiles.clone(), agent, target),
            update_user_info(
                profiles.clone(),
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
        let profiles = registered(addr);
        let agent = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let classified = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);
        let pick = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);

        // 1452-1457: the asker's own id beside the target the packet named.
        avatar_notes_update(
            profiles.clone(),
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
        classified_delete(profiles.clone(), agent, classified)
            .reply()
            .await
            .expect("the call was made");
        // 1360-1362: the same shape with the pick.
        pick_delete(profiles.clone(), agent, pick)
            .reply()
            .await
            .expect("the call was made");
        // 1489-1494 with `Email` left unset, and 9564's `visible` false: both are
        // the members `SerializeMembers` drops, so neither is on the wire.
        update_user_info(
            profiles.clone(),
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
            profiles,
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
                classified_delete(profiles, agent, classified).reply().await,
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
        let agent = Uuid::from_u128(7);
        let keep = Uuid::from_u128(8);
        let gone = Uuid::from_u128(9);
        let cache = profiles.cache();
        // Seeded four minutes before the delete, so the deadline under test is one
        // minute away and not the five a re-insert would give it.
        let seeded_at = Instant::now() - std::time::Duration::from_secs(240);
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
                classified_delete(profiles, agent, gone).reply().await,
                Ok(SceneReply::Missing)
            ),
            "860: a delete that landed sends no packet"
        );

        // Thirty seconds before the deadline the list is clear and the picks are
        // untouched: the flush took the classifieds and left the rest.
        let before = Instant::now() + std::time::Duration::from_secs(30);
        let held = locked(&cache, |cache| cache.get(agent, before));
        assert_eq!(
            held.as_ref().and_then(|entry| entry.classifieds_lists.as_ref()),
            None,
            "851-859 cleared the list"
        );
        assert_eq!(
            held.as_ref().and_then(|entry| entry.picks_list.as_ref()).map(Vec::len),
            Some(2),
            "the flush left the picks it has nothing to do with"
        );

        // Two minutes past the delete the entry is past the deadline the insert
        // gave it, and the lazy sweep drops it with the picks in it.
        let past = Instant::now() + std::time::Duration::from_secs(120);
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
        let agent = Uuid::from_u128(7);
        let keep = Uuid::from_u128(8);
        let gone = Uuid::from_u128(9);
        seeded(&profiles, agent, keep, gone);

        let answer = pick_delete(profiles.clone(), agent, gone)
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
        let profiles = registered(addr);
        let answer = pick_delete(profiles, Uuid::from_u128(7), Uuid::from_u128(8))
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
        let profiles = registered(addr);
        let agent = Uuid::from_u128(1);
        let target = Uuid::from_u128(2);
        let legs = [
            (
                "Error updating note",
                avatar_notes_update(
                    profiles.clone(),
                    agent,
                    SceneAvatarNotes {
                        target,
                        notes: "a note".to_owned(),
                    },
                ),
            ),
            (
                "Error deleting classified",
                classified_delete(profiles.clone(), agent, target),
            ),
            (
                "Error picks delete",
                pick_delete(profiles.clone(), agent, target),
            ),
            (
                "Error updating preferences",
                update_user_info(
                    profiles,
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
