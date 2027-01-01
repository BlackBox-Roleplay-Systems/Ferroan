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
//     (425-451 with the four registrations at 433, 439, 440 and 445; 500-607;
//     876-956; 1021-1125; 1399-1426; 1918-1934)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (4374-4409,
//     4520-4544 and 8983-9014 with the lookup at 8992 and the `catch` at
//     9008-9012)
//   Source/OpenSim.Framework.Servers.HttpServer/JsonRpcRequestManager.cs
//     (106-111, 174-180)
//   Source/OpenSim.Framework/WebUtil.cs (652, 717-725)
//   Source/OpenSim.Framework/Constants.cs (84-85)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The four handlers keep the module's branches, their order and their replies,
// every exit past the argument gate included. The rows they forward are bounded
// by the reply bound `crates/ferroan-region/src/profiles.rs` records under
// `region.profile-reply-bytes`, so this file adds no bound of its own; what it
// adds that the pin has not is the table held in name order, and what it cannot
// do is the `FindPresence` NPC test. Both, and the divergences
// `notice/q860-region-profile-rpc-client.md` names, are recorded there and in
// `notice/q860-profile-bridges.md`.
// Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The profiles bridge: the four generic-message methods `UserProfileModule`
//! registers in `OnNewClient` — `avatarclassifiedsrequest` (`UserProfileModule.cs`
//! 433), `avatarpicksrequest` (439), `pickinforequest` (440) and
//! `avatarnotesrequest` (445) at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — and the four reply packets their
//! answers become: the (42), the (176), the (178) and the (184).
//!
//! A (261) `GenericMessage` reaches here through
//! [`super::circuit_dispatch`]'s login-scene closure and no other way.
//! `LLClientView.HandleGenericMessage` (8983-9014) lower-cases and trims the
//! packet's method name, looks it up in the dictionary `AddGenericPacketHandler`
//! filled and invokes what it finds inside a `try`; a method the module never
//! registered is dropped there with no packet and no log, and neither is an
//! exception a handler raises. The four registrations happen in `OnNewClient`
//! (425-451), which the module loader reaches only while `Initialise` set
//! `Enabled` — and `Enabled` is `[UserProfiles] ProfileServiceURL` being present
//! and non-empty ([`ProfilesClient::registered`], whose `from_config` answers an
//! unregistered connector for both). So an unregistered region answers
//! [`SceneReply::Missing`] for every method, which is the pin's
//! `m_genericPacketHandlers.Count == 0` return (8985-8986), and the
//! `IsNullOrWhiteSpace(serverURI)` exit each handler has (551, 913, 1050 and
//! 1412) is the same condition one step later.
//!
//! [`HANDLERS`] holds one entry per method **in name order**, as the brief for
//! row P5.107 requires. A fifth method of this row lands there and nowhere else:
//! the one-area-per-file rule [`super::group_bridge`] states for Q758's four and
//! [docs/found/Q795.md](../../../docs/found/Q795.md) gives for splitting the
//! region binary's hot files.
//!
//! What is *not* here is the rest of Q860's row, four items of which Q921 has
//! now carried elsewhere: the (169) `AvatarPropertiesRequest` and the (171),
//! (172) and (173) it raises (`avatar_properties.rs`); the (43)
//! `ClassifiedInfoRequest` and the (44) it raises (`classified_info.rs`); the
//! (399) `UserInfoRequest` (`user_preferences.rs`); the `ClientsWaitingProps`
//! fan-out (`ProfileCache::add_waiting` and `take_waiting`); and the
//! `m_classifiedCache` and `m_classifiedInterest` counters the two classifieds
//! loops bump (533-542 and 585-594), which [`ClassifiedBooks`] holds, these two
//! loops write and `classified_info.rs` drains at 614-628.
//!
//! What remains, and [docs/found/Q860.md](../../../docs/found/Q860.md) proposes
//! rather than claims: `PickInfoRequest`'s hypergrid illusion branch
//! (1071-1107) with `cacheForeignImage` (1065-1066); the foreign half of
//! `GetUserProfileServerURI` (1918-1934) for the **reads** — Q861 ports it for the
//! four writes and reads the URI off the arriving circuit rather than fetching,
//! and Q921's (43) is the one read that now takes it, resolving its **owner** at
//! 650 and posting 657 to whatever grid answered, so the four handlers below are
//! what is left posting to the connector; `GetPick` (1127) and the
//! write at 1334; and the one alert this row owes the viewer on a failed pick call
//! (1061).
//!
//! Every item is `pub(super)`, which is the visibility a private item of the
//! crate root had before the split: the whole binary, and no one outside it. The
//! call sites are the `if let` arm in `dispatch_circuits`'s login-scene closure
//! and the fallback arm in `scene_call_with_address`.

use super::*;
use ferroan_client::ScenePickInfo;
use ferroan_region::global_pos::parse_global_pos;
use ferroan_region::profiles::{ClassifiedBooks, ProfileCache, ProfilesClient, random_json_id};
// Only the test below reads it: it binds `MR_OPEN_SIM`'s bytes to the constant
// the login response already carries, so a change to either without the other
// fails here and not in a viewer's classifieds list.
#[cfg(test)]
use ferroan_services::login::response::LIBRARY_OWNER_ID;
use ferroan_services::parse_uuid;
use ferroan_services::profiles::wire::Osd;
use ferroan_services::profiles::{UserProfileNotes, UserProfilePick};
use std::collections::HashMap;
use std::time::Instant;

/// `Constants.m_MrOpenSimID` (`Constants.cs` 84-85), the id the classifieds and
/// the picks handlers answer an empty list for (510-514 and 886-890). The bytes
/// are written out because a `const` cannot call `parse_str` and `unwrap` is
/// denied workspace-wide. `ferroan_services::login::response::LIBRARY_OWNER_ID`
/// is the same constant under the name the login response gives it, and the test
/// `mr_open_sim_is_the_login_response_s_library_owner` below binds the two, so
/// neither can change without the other failing the build.
pub(super) const MR_OPEN_SIM: Uuid = Uuid::from_bytes([
    0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0xbb, 0xa0, 0x00,
]);

/// One method's handler. The pin's `GenericMessage` delegate passes the client,
/// the method name and the parameter list (433); this keeps the connector, the
/// asking agent and the parameters, because the name is what selected the
/// handler and the client is the `sender is not IClientAPI` guard at 502-503,
/// 878-879, 1023-1024 and 1401-1402 — a guard the circuit's packet-id check and
/// its login-scene seat have already made before this is reached.
type Handler = fn(ProfilesClient, Uuid, &[String]) -> SceneAnswer;

/// The four methods `UserProfileModule.OnNewClient` registers, **in name order**,
/// and the handler each one reaches. A method not held here answers nothing, as
/// `HandleGenericMessage`'s dictionary lookup that misses does (8992).
const HANDLERS: [(&str, Handler); 4] = [
    ("avatarclassifiedsrequest", classifieds_request),
    ("avatarnotesrequest", notes_request),
    ("avatarpicksrequest", picks_request),
    ("pickinforequest", pick_info_request),
];

/// One (261), dispatched on the name the circuit already lower-cased and
/// trimmed (`LLClientView.cs` 8990).
pub(super) fn generic_message(
    profiles: ProfilesClient,
    agent: Uuid,
    method: &str,
    args: &[String],
) -> SceneAnswer {
    if !profiles.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    let Some((_, handler)) = HANDLERS.iter().find(|(name, _)| *name == method) else {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    };
    handler(profiles, agent, args)
}

/// What a call's `result` array read row by row gave.
enum Rows {
    /// The rows, in the array's order, a repeated id collapsed into the place
    /// the first one took ([`push_row`]).
    Read(Vec<(Uuid, String)>),
    /// Every exit past the argument gate that answers the pin's empty list: a
    /// blank endpoint (551-555 and 913-917), a call that answered `false`
    /// (564-567 and 925-928) and a `result` that is not an array (570-574 and
    /// 931-935).
    Empty,
    /// A row that is not a map, which is `(OSDMap)map` (578 and 939) throwing
    /// inside the `foreach`. `HandleGenericMessage`'s `catch` (9008-9012) logs it
    /// and the request sends **nothing** — not even the rows read before the bad
    /// one, because `SendAvatarClassifiedReply` and `SendAvatarPicksReply` are
    /// after the loop. This is the only exit inside the loop: `AsUUID` answers the
    /// zero UUID for a member it cannot read ([`row_uuid`]) and `AsString` the
    /// empty text, so neither throws and a row is never dropped for its contents.
    Abort,
}

/// `UserProfileModule.ClassifiedsRequest` (500-607): one (42) carrying the
/// asked-about avatar's classifieds, or no packet at all on an argument the
/// module will not read.
///
/// The `FindPresence(targetID)` / `p.IsNPC` test (516-521) is **not**
/// reproduced: the bridge holds no presence handle, so an NPC target is answered
/// from the service like any other avatar.
///
/// The two loops do note every classified they answer in the pin's
/// `m_classifiedCache` and `m_classifiedInterest` (533-542 out of a cached list,
/// 585-594 out of a service answer), and Q921 is what makes that worth doing:
/// `ClassifiedInfoRequest` (609-686) drains the pair at 614-628 to find whose
/// classified a (43) is about, so an id the books never saw is answered about the
/// asker. See [`locked_books`] for the lock order and
/// [region.classified-interest](../../../docs/limits/region.classified-interest.md)
/// for the bound the pin's dictionaries do not have.
pub(super) fn classifieds_request(
    profiles: ProfilesClient,
    _agent: Uuid,
    args: &[String],
) -> SceneAnswer {
    // 507-508: an argument that is not a UUID, or is the zero UUID, returns
    // before any packet exists.
    let Some(target) = uuid_arg(args, 0).filter(|id| !id.is_nil()) else {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    };
    if target == MR_OPEN_SIM {
        return SceneAnswer::Ready(Ok(SceneReply::Classifieds {
            target,
            classifieds: Vec::new(),
        }));
    }
    let cache = profiles.cache();
    let books = profiles.books();
    // 527-545: a cached list answers as it stands and no call is made. The pin
    // sends `uce.classifiedsLists` here and the copy it just built into
    // `classifieds` is the same object, so the two are one list.
    if let Some(rows) = locked(&cache, |cache| {
        let list = cache
            .get(target, Instant::now())
            .and_then(|entry| entry.classifieds_lists)?;
        // 533-542, inside the cache's own lock section and in a second one of its
        // own, per row: every classified the reply is about is noted against the
        // avatar it was listed for, so a (43) that follows finds its owner.
        for (classified, _) in &list {
            locked_books(&books, |books| books.note_listed(*classified, target));
        }
        Some(list)
    }) {
        return SceneAnswer::Ready(Ok(SceneReply::Classifieds {
            target,
            classifieds: rows,
        }));
    }
    SceneAnswer::wait(async move {
        let rows = match list_rows(
            &profiles,
            "avatarclassifiedsrequest",
            target,
            "classifieduuid",
            Some((&books, target)),
        )
        .await
        {
            Rows::Read(rows) => {
                // 597-603: the entry an earlier request cached beside this one is
                // kept and `classifiedsLists` set on it, not replaced. The pin's
                // write sits past all three empty exits — a blank endpoint (551-555),
                // a call that answered `false` (563-567) and a `result` that is not
                // an array (570-574) each send and return above it — so an empty list
                // from a failed call caches nothing and the next ask calls again.
                let now = Instant::now();
                locked(&cache, |cache| {
                    let mut entry = cache.get(target, now).unwrap_or_default();
                    entry.classifieds_lists = Some(rows.clone());
                    cache.insert(target, entry, now);
                });
                rows
            }
            Rows::Empty => Vec::new(),
            Rows::Abort => return Ok(SceneReply::Missing),
        };
        Ok(SceneReply::Classifieds {
            target,
            classifieds: rows,
        })
    })
}

/// `UserProfileModule.PicksRequest` (876-956): one (178) carrying the
/// asked-about avatar's picks, unsorted — the sort, the twenty-pick cut and the
/// per-pick name width are `LLClientView.SendAvatarPicksReply`'s own (4374-4409),
/// which is the client stack's and not the module's.
///
/// Two differences from the classifieds handler above, both the pin's: 881 has
/// no `targetID.IsZero()` test, so the zero UUID is a real target here and goes
/// to the service; and nothing bumps a counter, because the picks have no
/// management path. The `FindPresence` / `IsNPC` test (892-897) is not
/// reproduced either, for the reason the classifieds handler gives.
pub(super) fn picks_request(
    profiles: ProfilesClient,
    _agent: Uuid,
    args: &[String],
) -> SceneAnswer {
    let Some(target) = uuid_arg(args, 0) else {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    };
    if target == MR_OPEN_SIM {
        return SceneAnswer::Ready(Ok(SceneReply::Picks {
            target,
            picks: Vec::new(),
        }));
    }
    let cache = profiles.cache();
    if let Some(rows) = locked(&cache, |cache| {
        cache
            .get(target, Instant::now())
            .and_then(|entry| entry.picks_list)
    }) {
        return SceneAnswer::Ready(Ok(SceneReply::Picks {
            target,
            picks: rows,
        }));
    }
    SceneAnswer::wait(async move {
        let rows = match list_rows(&profiles, "avatarpicksrequest", target, "pickuuid", None).await
        {
            Rows::Read(rows) => {
                // 946-952, past the same three exits (913-916, 924-928, 931-935):
                // a failed call caches nothing, as the classifieds handler above
                // records for its own.
                let now = Instant::now();
                locked(&cache, |cache| {
                    let mut entry = cache.get(target, now).unwrap_or_default();
                    entry.picks_list = Some(rows.clone());
                    cache.insert(target, entry, now);
                });
                rows
            }
            Rows::Empty => Vec::new(),
            Rows::Abort => return Ok(SceneReply::Missing),
        };
        Ok(SceneReply::Picks {
            target,
            picks: rows,
        })
    })
}

/// `UserProfileModule.NotesRequest` (1399-1426): one (176) carrying the notes
/// the service answers for the target the request named.
///
/// The only one of the four with no cache, no MrOpenSim test and no NPC test.
/// The request carries the asker's own id (1409) beside the target it names
/// (1406) and the handler compares neither, so which notes come back is the
/// service's answer and not a decision this bridge makes; the bridge holds no
/// presence handle either, so the NPC case is out of reach as well. It is also
/// the only one whose reply always goes out past an unparseable argument gate —
/// a blank endpoint (1412-1416) and a call that answered `false` (1419-1423)
/// both send the (176) with the notes the fresh model was built with, which is
/// C#'s null and an empty field on the wire.
pub(super) fn notes_request(profiles: ProfilesClient, agent: Uuid, args: &[String]) -> SceneAnswer {
    // 1406: an argument that is not a UUID returns before any packet.
    let Some(target) = uuid_arg(args, 0) else {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    };
    SceneAnswer::wait(async move {
        let asked = UserProfileNotes {
            user_id: agent,
            target_id: target,
            notes: None,
        };
        match profiles
            .request_members("avatarnotesrequest", &asked, &random_json_id())
            .await
        {
            // 1424-1425: the model is the deserialized one, so the target in the
            // reply is the service's and not the argument's. The service echoes
            // it (`handlers.rs` 442-447 answers `note.to_osd()`), which is why
            // the two agree in practice; reading the reply is what the pin does.
            Ok(answered) => Ok(SceneReply::Notes {
                target: answered.target_id,
                notes: answered.notes,
            }),
            Err(_) => Ok(SceneReply::Notes {
                target,
                notes: None,
            }),
        }
    })
}

/// `UserProfileModule.PickInfoRequest` (1021-1125): one (184) carrying a single
/// pick record.
///
/// Of the four this is the one that can answer nothing past its argument gate: a
/// blank endpoint (1050-1051), a call that answered `false` (1060-1063) and a
/// stored position that does not parse (1068-1069) all return with no packet.
/// Two more of its branches are the rest of the row and are not here — the
/// `SendAgentAlertMessage("Error selecting pick", false)` at 1061 and the
/// hypergrid illusion at 1071-1107, whose guard `IsLocalGrid(pick.Gatekeeper,
/// true) == 0` is never true while the connector is local
/// ([`ProfilesClient::is_local`]).
pub(super) fn pick_info_request(
    profiles: ProfilesClient,
    _agent: Uuid,
    args: &[String],
) -> SceneAnswer {
    // 1026-1030: two arguments, and either one unreadable returns.
    let Some(target) = uuid_arg(args, 0) else {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    };
    let Some(wanted) = uuid_arg(args, 1) else {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    };
    let cache = profiles.cache();
    if let Some(record) = locked(&cache, |cache| {
        cache
            .get(target, Instant::now())
            .and_then(|entry| entry.picks)
            .and_then(|picks| picks.get(&wanted).cloned())
    }) {
        // 1034-1047: the parse decides whether a packet goes out and the branch
        // returns either way, so a cached record whose position will not parse
        // answers nothing and no call is made.
        return SceneAnswer::Ready(match parse_global_pos(&record.global_pos) {
            Some(position) => Ok(SceneReply::PickInfo(pick_info(&record, position))),
            None => Ok(SceneReply::Missing),
        });
    }
    SceneAnswer::wait(async move {
        // 1053-1057: the request carries the two ids and nothing else, so the
        // model serialises to `PickId`, `CreatorId` and the `"<0,0,0>"` default
        // `GlobalPos` and every member the writer drops is left out.
        let asked = UserProfilePick {
            pick_id: wanted,
            creator_id: target,
            ..UserProfilePick::new()
        };
        let record = match profiles
            .request_members("pickinforequest", &asked, &random_json_id())
            .await
        {
            Ok(record) => record,
            Err(_) => return Ok(SceneReply::Missing),
        };
        // 1065-1066 `cacheForeignImage` and 1071-1107 the illusion branch are
        // the rest of the row; a local connector reaches neither.
        let Some(position) = parse_global_pos(&record.global_pos) else {
            return Ok(SceneReply::Missing);
        };
        // 1111-1119: `uce.picks ??= new Dictionary<…>(); uce.picks[PickId] =
        // pick;` keeps the two lists an earlier request cached beside the record.
        locked(&cache, |cache| {
            cache.merge_pick(target, record.clone(), Instant::now())
        });
        Ok(SceneReply::PickInfo(pick_info(&record, position)))
    })
}

/// The (184)'s thirteen arguments, in the order `SendPickInfoReply`
/// (`LLClientView.cs` 4520-4544) takes them and both call sites pass them
/// (`UserProfileModule.cs` 1041-1043 and 1122-1124).
///
/// The eighth argument is named `user` and both call sites pass `ParcelName`, so
/// the (184)'s `User` field carries the **parcel's name** and not anyone's. That
/// is reproduced as the pin has it;
/// [docs/found/Q860.md](../../../docs/found/Q860.md) records the observation for
/// the manager to triage rather than a fix, because it may be the protocol's
/// intent and not a defect.
fn pick_info(record: &UserProfilePick, position: [f64; 3]) -> ScenePickInfo {
    ScenePickInfo {
        pick_id: record.pick_id,
        creator_id: record.creator_id,
        top_pick: record.top_pick,
        parcel_id: record.parcel_id,
        name: record.name.clone(),
        description: record.desc.clone(),
        snapshot_id: record.snapshot_id,
        user: record.parcel_name.clone(),
        original_name: record.original_name.clone(),
        sim_name: record.sim_name.clone(),
        global_pos: position,
        sort_order: record.sort_order,
        enabled: record.enabled,
    }
}

/// One call's `params` and `result`, and the rows read out of it. `method` and
/// `key` are the pin's own strings at 563 and 580 for the classifieds and
/// 924 and 941 for the picks; `creatorId` is `OSD.FromUUID(targetID)` (559
/// and 921).
///
/// `books` is `Some((books, owner))` for the classifieds and `None` for the
/// picks, because 585-594 notes every row in the two books and the picks loop at
/// 940-950 notes nothing — the picks have no management path, which is what
/// `picks_request`'s own doc says at 955. The note is taken **per row read**
/// and not per row kept, so a service that answers the same classified id twice
/// leaves it in the books twice, as the pin's does, even though [`push_row`]
/// collapses it to one row; that is the one place the two disagree, and the
/// disagreement is the pin's.
async fn list_rows(
    profiles: &ProfilesClient,
    method: &str,
    target: Uuid,
    key: &str,
    books: Option<(&Mutex<ClassifiedBooks>, Uuid)>,
) -> Rows {
    let mut params = Osd::map();
    params.insert("creatorId", Osd::Uuid(target));
    let Ok(envelope) = profiles
        .request_osd(method, &params, &random_json_id())
        .await
    else {
        return Rows::Empty;
    };
    let Osd::Array(items) = envelope.get("result") else {
        return Rows::Empty;
    };
    let mut rows: Vec<(Uuid, String)> = Vec::new();
    let mut places: HashMap<Uuid, usize> = HashMap::new();
    for item in items {
        // 579-580 and 940-941: `(OSDMap)map` throws on anything that is not a
        // map, and the throw lands in `HandleGenericMessage`'s catch
        // (`LLClientView.cs` 9008-9012), past both senders, so the whole reply is
        // lost and not the row. The two reads inside the loop do not throw:
        // `AsUUID` answers the zero UUID for a member it cannot read and `AsString`
        // the empty text, so a row whose id will not parse keeps its place.
        if !matches!(item, Osd::Map(_)) {
            return Rows::Abort;
        }
        let id = row_uuid(item, key);
        push_row(&mut rows, &mut places, id, row_name(item, "name"));
        // 585-594, inside the loop and inside the row's own `lock (m_classifiedCache)`:
        // a new id enters with the avatar it was listed for and a count of zero,
        // and the count is then incremented whatever happened before.
        if let Some((books, owner)) = books {
            locked_books(books, |books| books.note_listed(id, owner));
        }
    }
    Rows::Read(rows)
}

/// `UUID.TryParse(args[index], …)` (507, 881, 1026, 1029 and 1406), through the
/// reading `fixtures/profiles/scalars.json` measured on .NET 10 rather than
/// `uuid`'s own parser, which takes the braced and `urn:uuid:` spellings the pin
/// refuses. A parameter list that holds nothing at all is the same answer:
/// C#'s `List<String>` indexer throws `ArgumentOutOfRangeException`, which the
/// `catch` at 9008-9012 logs and the viewer is given nothing for.
fn uuid_arg(args: &[String], index: usize) -> Option<Uuid> {
    parse_uuid(args.get(index)?)
}

/// `m[key].AsUUID()` (580 and 941). The reader accepts the two forms the service
/// writes — an `Osd::Uuid` for a classified (`service.rs` 113) and an
/// `Osd::String` for a pick (`service.rs` 140, whose text a PostgreSQL row drops
/// at the zero UUID and a SQLite or MySQL row keeps) — and answers the zero UUID
/// for every other form. That is `AsUUID`'s own rule and not a throw, measured
/// twice at this pin: over 39 inputs in the `coercions` array of
/// [fixtures/experience/write.json](../../../fixtures/experience/write.json),
/// where an integer, an unparseable text, a real, a boolean, a date, a binary, a
/// uri, an undef, an empty map and an empty array all answer the nil UUID and not
/// one of the 39 rows is an `EX:`; and over the nine rows the `ids` array of
/// [fixtures/profiles/reads.json](../../../fixtures/profiles/reads.json) parses
/// off a JSON body, which adds the three the store actually writes — invalid
/// text, integer 7 and a member the row does not hold — and the pin's own
/// unguarded indexer beside them, answering `null` for an absent member rather
/// than throwing.
///
/// So a bad stored id costs that row its identity and keeps the row, and every
/// row that fails the same way collapses onto the one zero key [`push_row`]
/// describes — which is why the (178) a SQLite store answers can carry a
/// `00000000-…` pick the viewer cannot open.
fn row_uuid(row: &Osd, key: &str) -> Uuid {
    match row.get(key) {
        Osd::Uuid(value) => *value,
        Osd::String(text) => parse_uuid(text).unwrap_or(Uuid::nil()),
        _ => Uuid::nil(),
    }
}

/// `m["name"].AsString()` (581 and 942). A member the row does not carry reads
/// as `OSD.Undef`, and `AsString` on that is the empty string rather than a
/// throw, so a row missing its name keeps its place beside a row missing its id
/// — both are rows the pin answers and neither loses the request.
fn row_name(row: &Osd, key: &str) -> String {
    row.get(key).as_string()
}

/// C#'s `Dictionary<UUID, string>` indexer, `classifieds[cid] = name` (583) and
/// `picks[cid] = name` (943): a repeated id keeps the place the first one took
/// and the later name, and the reply enumerates in that order. Pushing both rows
/// would send a (42) or a (178) with a duplicate the viewer cannot read back.
///
/// `places` is the dictionary's own half, the id's place in `rows`, and the pin
/// has it because .NET's dictionary is a hash table: the lookup costs one probe
/// and not a walk of everything read before it. That matters because of what
/// bounds the array. `list_rows` reads a `result` whose length nothing bounds
/// but the reply body's bytes — 1 MiB, `MAX_PROFILE_REPLY`, reported under
/// `region.profile-reply-bytes` — and a 1 MiB body holds about twenty thousand
/// rows at the shortest text a *distinct* id can be written in,
/// `{"pickuuid":"…"}` and no name. A scan per row over that many is quadratic in
/// a count the service chose: measured over twenty thousand distinct-id rows the
/// scan took 0.236 s against 0.004 s for this one, answering the same rows in
/// the same order.
///
/// Neither buffer is sized from `items.len()`, because that count is the one
/// number in a reply no bound limits, and the one shape that spends all of it on
/// nothing is an array of empty maps: every one collapses onto the zero key, so
/// 349,525 of them answer a single row and the old reservation asked for
/// 13,981,000 bytes to hold it. Both now grow with what the reply answers, which
/// is what the pin's dictionary does.
fn push_row(
    rows: &mut Vec<(Uuid, String)>,
    places: &mut HashMap<Uuid, usize>,
    id: Uuid,
    name: String,
) {
    match places.get(&id) {
        Some(at) => rows[*at].1 = name,
        None => {
            places.insert(id, rows.len());
            rows.push((id, name));
        }
    }
}

/// The pin's `lock(m_profilesCache)` (523, 597, 900, 946, 1034 and 1111): one
/// critical section per read and per write, with no `await` inside either, so
/// the lock is taken, the value cloned out or committed in, and dropped before
/// the next statement can suspend.
///
/// A poisoned lock is the previous holder having panicked, and what it holds is
/// still a coherent [`ProfileCache`] — no invariant of one is half-applied by a
/// panic between two of its methods. Reading through the poison serves the
/// region; the pin never has to consider it because a .NET `Monitor` is not
/// poisoned.
pub(super) fn locked<T>(
    cache: &Mutex<ProfileCache>,
    body: impl FnOnce(&mut ProfileCache) -> T,
) -> T {
    let mut guard = cache.lock().unwrap_or_else(|poison| poison.into_inner());
    body(&mut guard)
}

/// [`locked`]'s companion over the two classifieds books, for the pin's second
/// `lock` — `lock (m_classifiedCache)` at 534, 586 and 615 — and on the same
/// reading: a poisoned lock is the previous holder having panicked, and what it
/// holds is still a coherent [`ClassifiedBooks`], no invariant of one being
/// half-applied by a panic between two of its methods.
///
/// The two locks are taken in one order only. `ClassifiedsRequest` nests the
/// books inside the cache exactly as the pin does (523 into 533, and 597's
/// section holds neither), and the (43) takes the books, **releases** them at
/// 628 and only then takes the cache at 631, so no thread ever holds the books
/// and waits for the cache and there is no cycle to deadlock on.
pub(super) fn locked_books<T>(
    books: &Mutex<ClassifiedBooks>,
    body: impl FnOnce(&mut ClassifiedBooks) -> T,
) -> T {
    let mut guard = books.lock().unwrap_or_else(|poison| poison.into_inner());
    body(&mut guard)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes above are `Constants.m_MrOpenSimID` and the login response's
    /// library owner is the same constant under another name
    /// (`login/response.rs` 103-106), so a change to either without the other
    /// fails here rather than in a viewer's classifieds list.
    #[test]
    fn mr_open_sim_is_the_login_response_s_library_owner() {
        assert_eq!(
            MR_OPEN_SIM.to_string(),
            LIBRARY_OWNER_ID,
            "the two spellings of Constants.m_MrOpenSimID have drifted apart"
        );
    }

    /// The brief for this row asks for one entry per method in name order, and
    /// the order is what a reader checks the file against.
    #[test]
    fn the_four_methods_are_held_in_name_order() {
        let names: Vec<&str> = HANDLERS.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                "avatarclassifiedsrequest",
                "avatarnotesrequest",
                "avatarpicksrequest",
                "pickinforequest",
            ],
            "HANDLERS is not in name order"
        );
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
    }

    /// A method the module never registered answers nothing, as
    /// `HandleGenericMessage`'s dictionary lookup that misses does (8992) — and
    /// the (261)'s own fifth method, `autopilot`, which the pin registers at
    /// `LLClientView.cs` 8759 and Ferroan does not handle at all, is one of them.
    #[test]
    fn an_unregistered_method_reaches_no_handler() {
        assert!(HANDLERS.iter().all(|(name, _)| *name != "autopilot"));
        assert!(
            HANDLERS
                .iter()
                .all(|(name, _)| *name != "AvatarPicksRequest")
        );
    }

    #[test]
    fn an_argument_the_module_will_not_read_answers_nothing() {
        assert!(uuid_arg(&[], 0).is_none(), "an empty list throws in C#");
        assert!(uuid_arg(&["".to_owned()], 0).is_none());
        assert!(uuid_arg(&["not a uuid".to_owned()], 0).is_none());
        // The two spellings `uuid`'s own parser takes and `UUID.TryParse`
        // refuses, which is why this is not `Uuid::parse_str`.
        assert!(uuid_arg(&["{11111111-1111-0000-0000-000100bba000}".to_owned()], 0).is_none());
        assert!(
            uuid_arg(
                &["urn:uuid:11111111-1111-0000-0000-000100bba000".to_owned()],
                0
            )
            .is_none()
        );
        let plain = "11111111-1111-0000-0000-000100bba000".to_owned();
        assert_eq!(uuid_arg(std::slice::from_ref(&plain), 0), Some(MR_OPEN_SIM));
        assert_eq!(uuid_arg(&[plain], 1), None, "the index is the caller's");
    }

    /// `m[key].AsUUID()` on the two forms the service writes, and on the three
    /// that answer the zero UUID: an integer, an unparseable text and a key the
    /// row does not hold. Nothing here throws, which is the pin's rule and not
    /// this port's reading of it — the 39 `AsUUID` rows in
    /// `fixtures/experience/write.json`'s `coercions` array at the same pin carry
    /// no `EX:`, and `a_row_whose_id_will_not_parse_keeps_its_place_at_the_zero_key`
    /// below reads the same three forms back out of a packet.
    #[test]
    fn a_row_uuid_is_read_in_the_form_the_service_wrote_it() {
        let mut row = Osd::map();
        row.insert("classifieduuid", Osd::Uuid(MR_OPEN_SIM));
        assert_eq!(row_uuid(&row, "classifieduuid"), MR_OPEN_SIM);
        row.insert("pickuuid", Osd::String(MR_OPEN_SIM.to_string()));
        assert_eq!(row_uuid(&row, "pickuuid"), MR_OPEN_SIM);
        row.insert("name", Osd::String("a classified".to_owned()));
        assert_eq!(row_uuid(&row, "pickuuid"), MR_OPEN_SIM);
        row.insert("other", Osd::Integer(7));
        assert_eq!(
            row_uuid(&row, "other"),
            Uuid::nil(),
            "an integer reads as the zero UUID"
        );
        assert_eq!(
            row_uuid(&row, "missing"),
            Uuid::nil(),
            "a member the row does not hold reads as the zero UUID"
        );
        row.insert("text", Osd::String("not a uuid".to_owned()));
        assert_eq!(row_uuid(&row, "text"), Uuid::nil());
    }

    /// `m["name"].AsString()` on a member the row does not carry: the empty
    /// string, not a throw, so the row survives and the request goes on.
    #[test]
    fn a_row_without_a_name_keeps_the_row() {
        let row = Osd::map();
        assert_eq!(row_name(&row, "name"), "");
        let mut typed = Osd::map();
        typed.insert("name", Osd::Integer(7));
        assert_eq!(row_name(&typed, "name"), "7", "AsString coerces");
    }

    /// A repeated id keeps its first place and takes the later name, which is
    /// what .NET's dictionary indexer does and what a (42) or a (178) enumerating
    /// in insertion order then shows the viewer.
    #[test]
    fn a_repeated_id_keeps_its_place_and_takes_the_later_name() {
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        let mut rows = Vec::new();
        let mut places = HashMap::new();
        push_row(&mut rows, &mut places, first, "one".to_owned());
        push_row(&mut rows, &mut places, second, "two".to_owned());
        push_row(&mut rows, &mut places, first, "three".to_owned());
        assert_eq!(
            rows,
            [(first, "three".to_owned()), (second, "two".to_owned()),]
        );
    }

    /// An array of empty maps, read through [`list_rows`] and not through a stub's
    /// reply packet, so what is measured is the row list itself. Every empty map
    /// collapses onto the zero key — the pin's `AsUUID` over a member the row does
    /// not hold, which the `ids` array of
    /// [fixtures/profiles/reads.json](../../../fixtures/profiles/reads.json)
    /// measured — so five hundred of them and four thousand answer the same one row.
    ///
    /// The two lengths must reserve the same room for it. That is the whole of the
    /// assertion and it is not decoration: the rule this replaces took the
    /// reservation from `items.len()`, the one number in a reply that is not
    /// bounded, so 500 empty maps reserved room for 500 rows and 4000 for 4000 and
    /// a body of a third of a million items would have reserved 13,981,000 bytes
    /// for a list holding one. Under that rule the two capacities differ and this
    /// test is red; under this one both are the single row the reply answered.
    #[tokio::test]
    async fn the_row_list_is_sized_by_what_a_reply_answers_and_not_by_what_it_offers() {
        let small = rows_of_empty_maps(500).await;
        let large = rows_of_empty_maps(4000).await;
        assert_eq!(
            small.len(),
            1,
            "every empty map collapses onto the zero key"
        );
        assert_eq!(
            large.len(),
            small.len(),
            "and so does four thousand times that"
        );
        assert_eq!(small[0].0, Uuid::nil());
        assert_eq!(small[0].1, "", "a row with no name keeps its place");
        assert_eq!(
            small.capacity(),
            large.capacity(),
            "the reservation follows what the reply answers and not what it offers: \
             4000 empty maps reserved room for 4000 rows of a list holding one, and \
             500 reserved room for 500"
        );
    }

    /// The rows one array of `offered` empty maps reads as, over a stub that
    /// answers it and a connector registered against it.
    async fn rows_of_empty_maps(offered: usize) -> Vec<(Uuid, String)> {
        let body = format!(r#"{{"result":[{}]}}"#, vec!["{}"; offered].join(","));
        let (addr, _server) = stub(axum::http::StatusCode::OK, body).await;
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        match list_rows(
            &registered(addr),
            "avatarpicksrequest",
            target,
            "pickuuid",
            None,
        )
        .await
        {
            Rows::Read(rows) => rows,
            _ => panic!(
                "an array of {offered} empty maps answered the empty list or an \
                 abort, but every one of them is a map and the rows are read"
            ),
        }
    }

    /// The connector an unregistered region holds: `Initialise` (275-315) leaves the
    /// module off with no `[UserProfiles]` section, and so does a section whose
    /// `ProfileServiceURL` is empty or absent (284 and 293). `generic_message`
    /// refuses on it before any handler runs, which is the pin's
    /// `m_genericPacketHandlers.Count == 0` return (`LLClientView.cs` 8985-8986) and
    /// the same condition as each handler's own blank-endpoint exit (551, 913, 1050
    /// and 1412) one step later.
    ///
    /// This is **not** the empty-list path, and the two probes below are what cover
    /// it: they hold a connector that *is* registered.
    #[test]
    fn an_unregistered_region_answers_nothing_for_every_method() {
        let profiles = ProfilesClient::default();
        assert!(!profiles.registered());
        assert!(profiles.is_local());
        assert_eq!(profiles.server_uri(), "");
        let agent = Uuid::from_u128(9);
        // Not `MR_OPEN_SIM`, so nothing here can be mistaken for the library-owner
        // branch either list handler has (510-514 and 886-890).
        let target = Uuid::from_u128(0x22).to_string();
        for method in [
            "avatarclassifiedsrequest",
            "avatarnotesrequest",
            "avatarpicksrequest",
            "pickinforequest",
        ] {
            let answer = generic_message(
                profiles.clone(),
                agent,
                method,
                &[target.clone(), target.clone()],
            );
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Missing))),
                "{method} answered something other than nothing with no connector"
            );
        }
    }

    /// A serving task that stops with the test that started it.
    ///
    /// Dropping a `JoinHandle` detaches its task rather than cancelling it, so a
    /// stub below that spawns a listener and throws the handle away leaves it
    /// serving until its runtime ends. Holding the handle in a guard whose `Drop`
    /// aborts the task makes the test's own scope the bound on the work it
    /// started. `currency.rs` 618-635 states the rule at length and `estate.rs`
    /// 1555-1563 carries the guard under the same name; the three are not
    /// shared, because a private item of one module's `#[cfg(test)]` block is
    /// not in another's.
    struct Server(tokio::task::JoinHandle<()>);

    impl Drop for Server {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    /// The profiles service's one route, answering the status and body a test names.
    /// `crates/ferroan-region/src/profiles.rs` has the same shape for its
    /// request-envelope probes and the two share nothing but the route. The handler
    /// clones the body into the future rather than moving it out of the closure, so
    /// the closure stays `Fn` and axum's `Handler` bound holds.
    async fn stub(status: axum::http::StatusCode, body: String) -> (std::net::SocketAddr, Server) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the bind");
        let addr = listener.local_addr().expect("the address");
        let handle = tokio::spawn(async move {
            let app = axum::Router::new().route(
                "/",
                axum::routing::post(move || {
                    let body = body.clone();
                    async move {
                        (
                            status,
                            [(axum::http::header::CONTENT_TYPE, "application/json")],
                            body,
                        )
                    }
                }),
            );
            axum::serve(listener, app).await.expect("the serve");
        });
        (addr, Server(handle))
    }

    /// A connector with the section `Initialise` (275-315) needs, pointing at a stub:
    /// the registered half of what the probe above refuses.
    fn registered(addr: std::net::SocketAddr) -> ProfilesClient {
        let config = Config::parse(&format!(
            "[UserProfiles]\nProfileServiceURL=http://{addr}/\n"
        ))
        .expect("the ini");
        ProfilesClient::from_config(&config).expect("the connector")
    }

    /// Every exit past the argument gate that answers the pin's empty list, for both
    /// list methods and against a connector that **is** registered: a `result` that
    /// is not an array (570-574 and 931-935), an `error` member
    /// (`JsonRpcRequestManager.cs` 106-111 and 174-180), the service's bare `false`
    /// (`WebUtil.cs` 717-725, which leaves `_Result` the empty map), and a call the
    /// service refused (`EnsureSuccessStatusCode`, `WebUtil.cs` 652). All four reach
    /// `Rows::Empty` and all four still send the reply: the (42) and the (178) carry
    /// the empty list the module built and never filled, which is the difference
    /// between them and `pickinforequest`, whose failed call answers nothing
    /// (1060-1063).
    ///
    /// The blank endpoint (551 and 913) is not here and cannot be: it is the
    /// unregistered connector `an_unregistered_region_answers_nothing_for_every_method`
    /// refuses one step earlier.
    #[tokio::test]
    async fn every_exit_past_the_argument_gate_still_sends_the_list_reply() {
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let args = [target.to_string(), target.to_string()];
        let cases: [(axum::http::StatusCode, String); 4] = [
            (
                axum::http::StatusCode::OK,
                r#"{"result":"not an array"}"#.to_owned(),
            ),
            (
                axum::http::StatusCode::OK,
                r#"{"error":{"code":-32601,"message":"no such method"}}"#.to_owned(),
            ),
            (axum::http::StatusCode::OK, "false".to_owned()),
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, String::new()),
        ];
        for (status, body) in cases {
            let (addr, _server) = stub(status, body.clone()).await;
            let profiles = registered(addr);
            let answer = generic_message(
                profiles.clone(),
                Uuid::from_u128(9),
                "avatarclassifiedsrequest",
                &args,
            )
            .reply()
            .await
            .expect("the answer");
            assert!(
                matches!(
                    answer,
                    SceneReply::Classifieds {
                        target: asked,
                        classifieds
                    } if asked == target && classifieds.is_empty()
                ),
                "{body} did not answer the (42) with the empty list"
            );
            let answer = generic_message(profiles, Uuid::from_u128(9), "avatarpicksrequest", &args)
                .reply()
                .await
                .expect("the answer");
            assert!(
                matches!(
                    answer,
                    SceneReply::Picks {
                        target: asked,
                        picks
                    } if asked == target && picks.is_empty()
                ),
                "{body} did not answer the (178) with the empty list"
            );
        }
    }

    /// The control for the four cases above: the same route answering rows, so that
    /// `Rows::Empty` is a reading of *this* stub and not of a stub nothing answers.
    /// The row's id arrives as text and not as an `Osd::Uuid`, which is the form the
    /// service's own writer does not use and `row_uuid` accepts either way.
    #[tokio::test]
    async fn the_same_route_answering_rows_fills_the_reply() {
        let (addr, _server) = stub(
            axum::http::StatusCode::OK,
            r#"{"result":[{"classifieduuid":"00000000-0000-0000-0000-00000000000a","name":"East Ad"}]}"#
                .to_owned(),
        )
        .await;
        let profiles = registered(addr);
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let answer = generic_message(
            profiles,
            Uuid::from_u128(9),
            "avatarclassifiedsrequest",
            &[target.to_string(), target.to_string()],
        )
        .reply()
        .await
        .expect("the answer");
        assert!(
            matches!(
                answer,
                SceneReply::Classifieds {
                    target: asked,
                    classifieds
                } if asked == target
                    && classifieds == [(Uuid::from_u128(0x0a), "East Ad".to_owned())]
            ),
            "the rows the service answered did not reach the (42)"
        );
    }

    /// The pin's cache write sits past all three empty exits — 597-603 reached from
    /// 551-555, 563-567 and 570-574, and 946-952 from 913-916, 924-928 and
    /// 931-935 — so a failed call caches nothing and the next ask calls again
    /// instead of being answered from a negative for the three hundred seconds
    /// `PROFILE_CACHE_EXPIRE` holds. Both halves are probed, because a bridge that
    /// never writes the cache at all would pass the first alone: the exit leaves
    /// the entry holding no list, and the read that follows the same route fills
    /// it. Each case's third element says which of the entry's two lists to read.
    #[tokio::test]
    async fn a_failed_call_leaves_the_cache_unwritten_and_a_read_fills_it() {
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let args = [target.to_string(), target.to_string()];
        let cases = [
            ("avatarclassifiedsrequest", "classifieduuid", true),
            ("avatarpicksrequest", "pickuuid", false),
        ];
        for (method, key, classifieds) in cases {
            let (addr, _server) = stub(axum::http::StatusCode::OK, "false".to_owned()).await;
            let profiles = registered(addr);
            generic_message(profiles.clone(), Uuid::from_u128(9), method, &args)
                .reply()
                .await
                .expect("the answer");
            let cached = locked(&profiles.cache(), |cache| cache.get(target, Instant::now()));
            assert!(
                cached
                    .as_ref()
                    .and_then(|entry| if classifieds {
                        entry.classifieds_lists.as_ref()
                    } else {
                        entry.picks_list.as_ref()
                    })
                    .is_none(),
                "{method}'s failed call cached {cached:?}, but the pin sends and returns \
                 above its cache write, so the next ask must call again"
            );
            let body = format!(
                r#"{{"result":[{{"{key}":"00000000-0000-0000-0000-00000000000a","name":"East Ad"}}]}}"#
            );
            let (addr, _server) = stub(axum::http::StatusCode::OK, body).await;
            let profiles = registered(addr);
            generic_message(profiles.clone(), Uuid::from_u128(9), method, &args)
                .reply()
                .await
                .expect("the answer");
            let cached = locked(&profiles.cache(), |cache| cache.get(target, Instant::now()));
            assert!(
                cached
                    .as_ref()
                    .and_then(|entry| if classifieds {
                        entry.classifieds_lists.as_ref()
                    } else {
                        entry.picks_list.as_ref()
                    })
                    .is_some_and(|rows| rows.len() == 1),
                "{method}'s read did not cache the rows it answered"
            );
        }
    }

    /// The one exit past the argument gate that answers **nothing**, for both list
    /// methods and through the real route: a row that is not a map loses the whole
    /// request and not the rows read before it, because the pin's `(OSDMap)map`
    /// throws inside the `foreach` (578 and 939), `HandleGenericMessage`'s `catch`
    /// (9008-9012) logs it, and both senders are after the loop. The array is
    /// seeded with a readable row first, so an implementation that answers the
    /// empty list or the rows before the bad one is red rather than merely
    /// different. The control is `the_same_route_answering_rows_fills_the_reply`
    /// above; `a_row_uuid_is_read_in_the_form_the_service_wrote_it` is the unit
    /// half of the same cast and does not reach a packet.
    #[tokio::test]
    async fn a_row_that_is_not_a_map_loses_every_row_before_it() {
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let args = [target.to_string(), target.to_string()];
        let methods: [(&str, &str); 2] = [
            ("avatarclassifiedsrequest", "classifieduuid"),
            ("avatarpicksrequest", "pickuuid"),
        ];
        for (method, key) in methods {
            let readable =
                format!(r#"{{"{key}":"00000000-0000-0000-0000-00000000000a","name":"a row"}}"#);
            let body = format!(r#"{{"result":[{readable},"not a map"]}}"#);
            let (addr, _server) = stub(axum::http::StatusCode::OK, body.clone()).await;
            let answer = generic_message(registered(addr), Uuid::from_u128(9), method, &args)
                .reply()
                .await
                .expect("the answer");
            assert!(
                matches!(answer, SceneReply::Missing),
                "{method} answered {answer:?} for {body}, but a row that is not a map \
                 must lose the whole request and send no packet"
            );
        }
    }

    /// A row whose id will not parse keeps its place instead of losing the request:
    /// `AsUUID` answers the zero UUID for an integer, for a text that is not one
    /// and for a member the row does not hold, so all three survive into the reply
    /// and collapse onto the one zero key at the place the first of them took,
    /// carrying the last of their names — the dictionary indexer's rule at 583 and
    /// 943. The `ids` array of
    /// [fixtures/profiles/reads.json](../../../fixtures/profiles/reads.json) is the
    /// measurement these rows are written out from: its nine are the two that read
    /// — a UUID, and a UUID the row holds with no name — and the seven a member
    /// will not read as one, of which a store can write three, bad text, an integer
    /// and a member the row does not hold at all, the last of which the pin's own
    /// unguarded indexer answers `null` rather than throwing. The rows are read off
    /// the answer and not off the cache alone, so a bridge that dropped them, or
    /// that kept them under their own keys, or that let a later bad row take a
    /// later place, is red. Both methods are probed, because only a pick's id is
    /// text a store can hold and only a classified's is a UUID the service's own
    /// writer emits.
    #[tokio::test]
    async fn a_row_whose_id_will_not_parse_keeps_its_place_at_the_zero_key() {
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let args = [target.to_string(), target.to_string()];
        let methods: [(&str, &str); 2] = [
            ("avatarclassifiedsrequest", "classifieduuid"),
            ("avatarpicksrequest", "pickuuid"),
        ];
        for (method, key) in methods {
            let body = format!(
                r#"{{"result":[
                     {{"{key}":"00000000-0000-0000-0000-00000000000a","name":"a row"}},
                     {{"{key}":7,"name":"an integer"}},
                     {{"name":"no id at all"}},
                     {{"{key}":"not a uuid","name":"bad text"}}
                   ]}}"#
            );
            let (addr, _server) = stub(axum::http::StatusCode::OK, body.clone()).await;
            let answer = generic_message(registered(addr), Uuid::from_u128(9), method, &args)
                .reply()
                .await
                .expect("the answer");
            let rows = match answer {
                SceneReply::Picks { picks, .. } => picks,
                SceneReply::Classifieds { classifieds, .. } => classifieds,
                other => panic!(
                    "{method} answered {other:?} for {body}, but a row whose id will not \
                     parse keeps its place and sends the packet"
                ),
            };
            assert_eq!(
                rows,
                vec![
                    (
                        Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_000a),
                        "a row".to_owned()
                    ),
                    (Uuid::nil(), "bad text".to_owned()),
                ],
                "{method} read {body} into {rows:?}"
            );
        }
    }

    /// The (176)'s two branches past its argument gate, which are the only two.
    /// The pin sends `note.TargetId` and `note.Notes` off the model the call
    /// *filled* (1424-1425), so the target in the reply is the service's and not
    /// the argument's; both empty exits — a blank endpoint (1412-1416) and a call
    /// that answered `false` (1419-1423) — send the fresh model's instead, a
    /// target the argument named and notes that are C#'s null. The stub answers a
    /// target the argument did not name, so a bridge that read the argument rather
    /// than the reply is red here and not merely different.
    #[tokio::test]
    async fn the_notes_reply_carries_the_target_the_service_answered() {
        let asked = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let answered = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);
        let args = [asked.to_string(), asked.to_string()];
        let body = format!(
            r#"{{"result":{{"UserId":"00000000-0000-0000-0000-000000000009","TargetId":"{answered}","Notes":"a note"}}}}"#
        );
        let (addr, _server) = stub(axum::http::StatusCode::OK, body).await;
        let answer = generic_message(
            registered(addr),
            Uuid::from_u128(9),
            "avatarnotesrequest",
            &args,
        )
        .reply()
        .await
        .expect("the answer");
        let (target, notes) = match answer {
            SceneReply::Notes { target, notes } => (target, notes),
            other => panic!(
                "the (176) answered {other:?}, but the pin reads the \
                            deserialized model's own target and notes (1424-1425)"
            ),
        };
        assert_eq!(target, answered);
        assert_eq!(notes.as_deref(), Some("a note"));
        let (addr, _server) = stub(axum::http::StatusCode::OK, "false".to_owned()).await;
        let answer = generic_message(
            registered(addr),
            Uuid::from_u128(9),
            "avatarnotesrequest",
            &args,
        )
        .reply()
        .await
        .expect("the answer");
        let (target, notes) = match answer {
            SceneReply::Notes { target, notes } => (target, notes),
            other => panic!(
                "the (176) answered {other:?}, but a call that answered false sends \
                 the fresh model (1419-1423)"
            ),
        };
        assert_eq!(target, asked);
        assert_eq!(notes, None);
    }

    /// A member the reply does not answer keeps what the request carried, because
    /// [`ProfilesClient::request_members`] applies the reply over a clone of the
    /// request (`crates/ferroan-region/src/profiles.rs` 1631-1632) and not over a
    /// fresh model. The `applied` array of
    /// [fixtures/profiles/reads.json](../../../fixtures/profiles/reads.json)
    /// measured this over five shapes; its first is the pick half below, a
    /// `GlobalPos` answered alone over the request 1052 builds, and its fifth is
    /// the notes half, `{"Notes":"a note"}` over a request carrying the two ids.
    /// Both halves are here and not in one, because the two `request_members`
    /// callers answer two different packets and a fresh read is wrong in two
    /// different places: the (184) would put a zero pick id and a zero creator id
    /// on the wire for a pick the service did name, and the (176) would send the
    /// zero target instead of the one the argument named. Every other stub reply
    /// in this file carries the members its own assertions read, so neither half
    /// is witnessed by them.
    #[tokio::test]
    async fn a_member_the_reply_does_not_answer_keeps_what_the_request_carried() {
        // The pick half, in the recording's first row's shape and with a position
        // the `<0,0,0>` default is not, so the one member the reply answered is
        // visible beside the two the request carried.
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let pick = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);
        let args = [target.to_string(), pick.to_string()];
        let (addr, _server) = stub(
            axum::http::StatusCode::OK,
            r#"{"result":{"GlobalPos":"<4,5,6>"}}"#.to_owned(),
        )
        .await;
        let answer = generic_message(
            registered(addr),
            Uuid::from_u128(9),
            "pickinforequest",
            &args,
        )
        .reply()
        .await
        .expect("the answer");
        let SceneReply::PickInfo(info) = answer else {
            panic!(
                "the (184) answered {answer:?}, but a record whose position parses \
                 answers the packet"
            );
        };
        assert_eq!(info.global_pos, [4.0, 5.0, 6.0]);
        assert_eq!(
            info.pick_id, pick,
            "the reply answered `GlobalPos` alone, so the (184)'s pick id is the one \
             the request carried and not a fresh model's zero"
        );
        assert_eq!(
            info.creator_id, target,
            "the reply answered `GlobalPos` alone, so the (184)'s creator id is the \
             one the request carried"
        );

        // The notes half, the recording's fifth row: `Notes` alone over a request
        // carrying the asker's id and the target the argument named.
        let (addr, _server) = stub(
            axum::http::StatusCode::OK,
            r#"{"result":{"Notes":"a note"}}"#.to_owned(),
        )
        .await;
        let answer = generic_message(
            registered(addr),
            Uuid::from_u128(9),
            "avatarnotesrequest",
            &args,
        )
        .reply()
        .await
        .expect("the answer");
        let (answered_target, notes) = match answer {
            SceneReply::Notes { target, notes } => (target, notes),
            other => panic!("the (176) answered {other:?}"),
        };
        assert_eq!(notes.as_deref(), Some("a note"));
        assert_eq!(
            answered_target, target,
            "the reply answered `Notes` alone, so the (176)'s target is the one the \
             request carried and not a fresh model's zero"
        );
    }

    /// The (184) on a miss. The record the service answered is merged under the
    /// **target** and not under the pick (1111-1119), and the reply's eighth
    /// argument carries `ParcelName` and not anyone's name, because both of the
    /// pin's call sites pass `pick.ParcelName` there (`LLClientView.cs`
    /// 4520-4544). A record whose own name and whose parcel's name are different
    /// strings is what tells those two apart.
    #[tokio::test]
    async fn a_pick_miss_answers_the_record_and_caches_it_under_the_target() {
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let pick = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);
        let args = [target.to_string(), pick.to_string()];
        let (addr, _server) = stub(
            axum::http::StatusCode::OK,
            format!(
                r#"{{"result":{{"PickId":"{pick}","CreatorId":"{target}","Name":"A pick","ParcelName":"The parcel","GlobalPos":"<4,5,6>"}}}}"#
            ),
        )
        .await;
        let profiles = registered(addr);
        let answer = generic_message(
            profiles.clone(),
            Uuid::from_u128(9),
            "pickinforequest",
            &args,
        )
        .reply()
        .await
        .expect("the answer");
        let SceneReply::PickInfo(info) = answer else {
            panic!("the (184) answered {answer:?}");
        };
        assert_eq!(
            info.user, "The parcel",
            "the (184)'s eighth argument must carry ParcelName, as both of the \
             pin's call sites pass it"
        );
        assert_eq!(info.name, "A pick");
        assert_eq!(info.global_pos, [4.0, 5.0, 6.0]);
        let cached = locked(&profiles.cache(), |cache| cache.get(target, Instant::now()));
        assert!(
            cached
                .as_ref()
                .and_then(|entry| entry.picks.as_ref())
                .is_some_and(|picks| picks.contains_key(&pick)),
            "the record was not cached under the target {target}: {cached:?}"
        );
    }

    /// The (184) on a miss whose stored position will not parse. The pin returns at
    /// 1068-1069, above its cache write at 1111-1119, so nothing goes out and
    /// nothing is remembered: a record that cannot be answered must not be cached
    /// as though the next ask could answer it.
    #[tokio::test]
    async fn a_pick_position_that_will_not_parse_answers_nothing_and_caches_nothing() {
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let pick = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);
        let args = [target.to_string(), pick.to_string()];
        let body = format!(
            r#"{{"result":{{"PickId":"{pick}","CreatorId":"{target}","Name":"A pick","GlobalPos":"not a position"}}}}"#
        );
        let (addr, _server) = stub(axum::http::StatusCode::OK, body).await;
        let profiles = registered(addr);
        let answer = generic_message(
            profiles.clone(),
            Uuid::from_u128(9),
            "pickinforequest",
            &args,
        )
        .reply()
        .await
        .expect("the answer");
        assert!(
            matches!(answer, SceneReply::Missing),
            "the (184) answered {answer:?}, but 1068-1069 returns with no packet"
        );
        let cached = locked(&profiles.cache(), |cache| cache.get(target, Instant::now()));
        assert!(
            cached
                .as_ref()
                .and_then(|entry| entry.picks.as_ref())
                .is_none_or(|picks| !picks.contains_key(&pick)),
            "a record whose position will not parse was cached: {cached:?}"
        );
    }

    /// The (184) on a hit whose stored position will not parse. 1034-1047 reads the
    /// cached record and the branch returns whether its position parses or not, so
    /// no call is made. The stub answers a record that **would** parse, so a bridge
    /// that called the service instead of reading the cache answers the (184) and
    /// is red here.
    #[tokio::test]
    async fn a_cached_pick_whose_position_will_not_parse_answers_nothing_without_calling() {
        let target = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
        let pick = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);
        let args = [target.to_string(), pick.to_string()];
        let (addr, _server) = stub(
            axum::http::StatusCode::OK,
            format!(
                r#"{{"result":{{"PickId":"{pick}","CreatorId":"{target}","Name":"A pick","ParcelName":"The parcel","GlobalPos":"<4,5,6>"}}}}"#
            ),
        )
        .await;
        let profiles = registered(addr);
        locked(&profiles.cache(), |cache| {
            cache.merge_pick(
                target,
                UserProfilePick {
                    pick_id: pick,
                    creator_id: target,
                    name: "A pick".to_owned(),
                    parcel_name: "The parcel".to_owned(),
                    global_pos: "not a position".to_owned(),
                    ..UserProfilePick::new()
                },
                Instant::now(),
            )
        });
        let answer = generic_message(profiles, Uuid::from_u128(9), "pickinforequest", &args)
            .reply()
            .await
            .expect("the answer");
        assert!(
            matches!(answer, SceneReply::Missing),
            "the (184) answered {answer:?}, but a cached record whose position \
             will not parse answers nothing and makes no call (1034-1047)"
        );
    }
}
