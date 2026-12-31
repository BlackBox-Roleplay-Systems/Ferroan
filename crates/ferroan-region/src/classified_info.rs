// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `UserProfileModule.ClassifiedInfoRequest` (609-686): the (43)
//! `ClassifiedInfoRequest` for one classified id, answered with the (44)
//! `ClassifiedInfoReply` or with nothing at all.
//!
//! Q921 (row P5.120) is the row that owes it. Until it the packet fell through
//! the circuit (`crates/ferroan-client/src/circuit.rs`, the (43)'s decode arm)
//! and the region answered nothing, so opening a classified in a viewer's
//! profile page gave no details; [docs/found/Q921.md](../../../docs/found/Q921.md)
//! lists the omission. This file is the handler, and the three places beside it
//! are the two book writers in `profile_bridge.rs` (533-542 and 585-594, which
//! are what put an id in the books for this handler to drain) and the
//! `subscribed()` gate in `circuit_dispatch.rs`.
//!
//! # Two routes to one packet
//!
//! The pin answers from a cached record when the books named an owner and that
//! owner's cache entry holds the id (631-648), and from the profile service
//! otherwise (650-684). Both raise the same fourteen-argument
//! `SendClassifiedInfoReply` (640-643 and 682-684), and both gate it on the same
//! `Vector3.TryParse(ad.GlobalPos, …)`, so a record whose position will not
//! parse sends nothing on either route — 645's `return` sits inside the cache
//! hit's `if` and *outside* 638's, which is the one asymmetry in the shape: a
//! cache hit returns whether or not the packet went, and a service answer sends
//! only when it parses.
//!
//! The parse is [`parse_global_pos_single`] and not [`parse_global_pos`],
//! because 638 and 681 call the `Single` overload and a classified's `GlobalPos`
//! column is written by `Vector3.ToString()` in the store. The two differ in nine
//! of sixty-one measured inputs and agree on every refusal; the measurement is
//! recorded on [`parse_global_pos_single`] itself.
//!
//! # Whose grid the service route asks
//!
//! 650's `GetUserProfileServerURI(target, out serverURI)` takes `target`, and 657
//! posts to what that answered. `target` is the asker only when nobody listed the
//! classified: 611 starts it at `remoteClient.AgentId` and 618 replaces it with
//! `m_classifiedCache[queryClassifiedID]`, so a classified a visitor listed is
//! asked of **that visitor's** home grid and not this region's, and a region that
//! cannot name it answers nothing at all (651-652).
//!
//! It is the only resolution in the module whose subject the handler decides for
//! itself, and that is what makes the argument easy to reach for the wrong one.
//! The other six take theirs from outside: 738 (`ClassifiedInfoUpdate`) and 830
//! (`ClassifiedDelete`) pass `remoteClient.AgentId`; the three
//! `Object sender, string method, List<String> args` handlers at 550
//! (`ClassifiedsRequest`), 912 (`PicksRequest`) and 1049 (`PickInfoRequest`) pass
//! the id `args[0]` named; and `GetPicks` (972) passes what its caller gave it.
//! None of the six is a cache lookup the handler itself ran.
//!
//! [`profile_writes::Services::endpoint`] is the resolver, and the two probes in
//! `profile_writes.rs`'s test block drive it over three listeners — this region's
//! own service, the asker's home grid and the owner's — because those are the
//! three destinations a wrong answer can land on, and a handler that resolved
//! nobody, or resolved the asker, fails on a different one of the three.
//!
//! # What is not carried
//!
//! Two things, both recorded in [docs/found/Q921.md](../../../docs/found/Q921.md):
//!
//! * 668-669's `cacheForeignImage(target, ad.SnapshotId)`, which runs on the
//!   foreign arm. That arm is reachable here — 650 resolves the owner, and a
//!   visitor's classified is asked of their own home grid — so the call is not
//!   dead code on this route and is still not carried: Ferroan holds no
//!   `OpenProfileClient` and no `Scene.AssetService` on a profile path, which is
//!   the reason `avatar_properties.rs`'s header gives for its own pair at
//!   1835-1839. The (44) goes out carrying the snapshot id 663 merged, and nothing
//!   is fetched or warmed behind it.
//! * The `FindPresence` / `IsNPC` test the classifieds and picks handlers have
//!   (516-521 and 892-897). This handler has none of its own — 609-686 asks the
//!   books and the cache and the service, and never the scene — so there is
//!   nothing to skip.
//!
//! The bound this file's books carry is
//! [region.classified-interest](../../../docs/limits/region.classified-interest.md).

use super::profile_bridge::{locked, locked_books};
use super::profile_writes::{Endpoint, Services};
use super::*;
use ferroan_client::{SceneClassifiedInfo, SceneResult};
use ferroan_region::global_pos::parse_global_pos_single;
use ferroan_region::profiles::random_json_id;
use ferroan_services::profiles::UserClassifiedAdd;
use std::time::Instant;

/// 659-660's text, written through `SendAgentAlertMessage(…, false)`: the one
/// alert this handler owes and the only thing the viewer hears when the service
/// takes the call badly. Not modal, unlike 834-838's classified-deletion modal.
const CLASSIFIED_INFO_ERROR: &str = "Error getting classified info";

/// `UserProfileModule.ClassifiedInfoRequest` (609-686).
///
/// `classified` is the packet's one field, `request.data.classified_id`, read at
/// `LLClientView.cs` 12289-12295, and `agent` is the asker — 611's
/// `remoteClient.AgentId`, which is the target until the books name another.
///
/// `services` is the copied-out pair the four writes and the (399) take, and the
/// reason this handler takes it and not the connector alone is 650: the service
/// route resolves the **owner's** grid, which needs `[UserAccountService]
/// UserAccountServerURI`, `RegionInfo.ScopeID` and the owner's arriving
/// `ProfileServerURI`, and a `ProfilesClient` holds none of the three.
///
/// The gate is `ProfilesClient::subscribed()` and it is applied by the caller,
/// `circuit_dispatch.rs`, for the reason the (169) arm gives: 435 subscribes
/// `OnClassifiedInfoRequest` inside the same `OnNewClient` as 428 and 429, so a
/// region that configures a service and names no user-management module has no
/// subscriber and `HandleClassifiedInfoRequest` invokes an empty delegate.
pub(super) fn classified_info_request(
    services: Services,
    agent: Uuid,
    classified: Uuid,
) -> SceneAnswer {
    // 611-612: the asker is the target, and the record the service will be asked
    // about starts as the pin's `new() { ClassifiedId = queryClassifiedID }` —
    // every field at its C# initializer, `GlobalPos` at `"<0,0,0>"`
    // (`UserProfiles.cs` 46), which parses and so would send a (44) at the origin
    // were it not replaced by the answer at 663.
    let mut target = agent;
    let record = UserClassifiedAdd {
        classified_id: classified,
        ..UserClassifiedAdd::new()
    };

    // 614-628: the drain, and the only reader of both dictionaries. An id the
    // books hold names its owner and comes down one; at zero it leaves them, so
    // a second (43) for the same classified asks about the asker instead and the
    // pin's own answer for an id it never saw.
    let books = services.profiles().books();
    if let Some(owner) = locked_books(&books, |books| books.take_owner(classified)) {
        target = owner;
    }

    // 631-648: a cached record answers, and 645's `return` is outside 638's `if`
    // so a hit whose position will not parse answers with nothing rather than
    // falling through to the service.
    let cache = services.profiles().cache();
    if let Some(cached) = locked(&cache, |cache| {
        cache
            .get(target, Instant::now())
            .and_then(|entry| entry.classifieds)
            .and_then(|rows| rows.get(&classified).cloned())
    }) {
        return SceneAnswer::Ready(Ok(info_reply(&cached).unwrap_or(SceneReply::Missing)));
    }

    SceneAnswer::wait(service(services, target, record))
}

/// 650 onward: the route that reaches the profile service.
async fn service(services: Services, target: Uuid, record: UserClassifiedAdd) -> SceneResult {
    // 650-654: `GetUserProfileServerURI(target, out serverURI)` and 651's
    // `IsNullOrWhiteSpace`. The argument is 618's `target`, which is the asker
    // only while no book entry has named an owner, and the module header's
    // "Whose grid the service route asks" section is the record of why that
    // distinction is the whole of this fix.
    //
    // [`Endpoint::Blank`] is the whole of 651's test here: the caller's
    // `subscribed()` gate has already proved the connector registered, so the
    // resolver's own unregistered branch cannot fire and `Blank` can only be
    // 1922's empty answer for an owner whose circuit carried no usable
    // `ProfileServerURI`. The empty-endpoint guard this replaced was unreachable
    // behind that gate for the same reason, and `Endpoint::Blank` subsumes it —
    // `server_uri()` is empty exactly when the connector is unregistered
    // (`ProfilesClient::build` refuses an empty one at 1067-1073), which is the
    // resolver's first branch.
    let endpoint = match services.endpoint(target).await {
        // 1928-1932: the owner is local, so the URI is this region's own
        // `[UserProfiles] ProfileServiceURL` and the connector already holds it.
        Endpoint::Local => None,
        // 1922-1926: the owner is a visitor and 657 posts to their home grid.
        Endpoint::Foreign(uri) => Some(uri),
        // 651-652: return, with no packet and no call.
        Endpoint::Blank => return Ok(SceneReply::Missing),
    };

    // 656-662: `rpc.JsonRpcRequest(ref Adobject, "classifieds_info_query", …)`,
    // the `ref object` overload (`JsonRpcRequestManager.cs` 65-122), which sends
    // `OSD.SerializeMembers(ad)` as the `params` and merges the `result` map back
    // over the same instance at 120. [`ProfilesClient::request_members_to`] is
    // that shape: a clone of the parameters with the answer's members applied, so
    // a `result` that omits `CreatorId` leaves 612's zero there and 665 answers.
    let asked = match services
        .profiles()
        .request_members_to(
            endpoint.as_deref(),
            "classifieds_info_query",
            &record,
            &random_json_id(),
        )
        .await
    {
        Ok(asked) => asked,
        // 658-661: a call the transport refused, an `error` member, a `_Result`
        // that is not a map or a `result` that is not one all answer `false`
        // (95-118) and all raise the same alert. A foreign owner's home grid that
        // refuses the call raises it here exactly as this region's service does:
        // 657's `false` is the transport's answer and not the endpoint's.
        Err(_) => {
            return Ok(SceneReply::Alert {
                message: CLASSIFIED_INFO_ERROR.to_owned(),
                modal: false,
            });
        }
    };

    // 665-666: an answer that names no creator is not a classified, and the pin
    // returns without sending and without caching.
    if asked.creator_id.is_nil() {
        return Ok(SceneReply::Missing);
    }

    // 668-669 would run `cacheForeignImage(target, ad.SnapshotId)` here, and the
    // arm is reachable now that 650 resolves the owner; nothing is carried, for
    // the reason the module header's "What is not carried" gives.

    // 671-679: the answer is cached under **its own** id, which is not necessarily
    // the id the (43) asked about — 663 replaced the instance and 676 keys on
    // `ad.ClassifiedId`. An entry an earlier request cached beside this one is
    // kept, as 673-674's `TryGetValue` and 675's `??=` both do. The key is the
    // owner either way, so a foreign owner's answer warms **their** entry here and
    // not the asker's, which is 678's `AddOrUpdate(target, …)` and not anything
    // about the grid the call went to.
    let now = Instant::now();
    locked(&services.profiles().cache(), |cache| {
        cache.merge_classified(target, asked.clone(), now)
    });

    // 681-684: the same parse and the same packet the cache route raises.
    match info_reply(&asked) {
        Some(reply) => Ok(reply),
        None => Ok(SceneReply::Missing),
    }
}

/// 638-644 and 681-684: the one packet both routes raise, and the parse that
/// gates it. `None` is the `Vector3.TryParse` failing, which on both routes sends
/// nothing — 638's `if` has no `else` and 681's is an `if` with no statement
/// after it.
///
/// The four `(uint)` casts at 640-643 and 682-684 are the **client's** and not
/// this file's: [`SceneClassifiedInfo`] carries the model's own `i32` and
/// `crates/ferroan-client/src/circuit_profiles.rs` casts at the wire's width, so
/// a negative `Price` or `CreationDate` reaches the packet as the pin's `(uint)`
/// leaves it rather than being narrowed twice.
fn info_reply(record: &UserClassifiedAdd) -> Option<SceneReply> {
    let global_pos = parse_global_pos_single(&record.global_pos)?;
    Some(SceneReply::ClassifiedInfo(Box::new(SceneClassifiedInfo {
        classified_id: record.classified_id,
        creator_id: record.creator_id,
        creation_date: record.creation_date,
        expiration_date: record.expiration_date,
        category: record.category,
        name: record.name.clone(),
        description: record.description.clone(),
        parcel_id: record.parcel_id,
        parent_estate: record.parent_estate,
        snapshot_id: record.snapshot_id,
        sim_name: record.sim_name.clone(),
        global_pos,
        parcel_name: record.parcel_name.clone(),
        classified_flags: record.flags,
        price: record.price,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    use ferroan_region::profiles::{ClassifiedBooks, ProfilesClient};
    use tokio::sync::mpsc::UnboundedReceiver;

    /// A serving task that stops with the test that started it, under the name
    /// `profiles.rs` 1667 gives: dropping a `JoinHandle` detaches its task rather
    /// than cancelling it, so a stub whose handle is thrown away keeps serving
    /// until the runtime ends.
    struct Server(tokio::task::JoinHandle<()>);

    impl Drop for Server {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    /// A stub of the profile service's one route. It hands back the body it was
    /// sent — the request 657's `JsonRpcRequest` puts on the wire — and answers
    /// the fixed envelope with the fixed status, so a test can stand up a service
    /// that refuses the call (658-661) or one that answers it (663) with no
    /// database behind either.
    async fn stub(
        status: axum::http::StatusCode,
        answer: String,
    ) -> (std::net::SocketAddr, UnboundedReceiver<String>, Server) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let app = axum::Router::new().route(
                "/",
                axum::routing::post(move |sent: String| {
                    let tx = tx.clone();
                    let answer = answer.clone();
                    async move {
                        let _ = tx.send(sent);
                        (
                            status,
                            [(axum::http::header::CONTENT_TYPE, "application/json")],
                            answer,
                        )
                    }
                }),
            );
            axum::serve(listener, app).await.unwrap()
        });
        (addr, rx, Server(handle))
    }

    /// A connector pointed at the stub, with no `[Modules]` section and so the
    /// absent-key default for user management: `registered()` and `subscribed()`
    /// are both true and `server_uri()` is the stub's, which is what the
    /// caller's gate needs in order to let the call through.
    async fn connector(addr: std::net::SocketAddr) -> ProfilesClient {
        ProfilesClient::from_config(
            &Config::parse(&format!(
                "[UserProfiles]\nProfileServiceURL=http://{addr}/\n"
            ))
            .expect("the ini"),
        )
        .expect("the connector")
    }

    /// A `Services` over a connector and an empty frame, with no account service
    /// configured: 1323-1324's "no account service at all" makes
    /// [`Services::endpoint`] answer [`Endpoint::Local`] for every id, so 650
    /// resolves every owner to 1930's configured URI and the call reaches the
    /// stub above exactly as it did before the resolution existed. The seven
    /// probes below are about the books, the cache, the parameters and the three
    /// returns; the two that are about the **destination** need an account service
    /// and seated arrivals, and those live in `profile_writes.rs`'s test block,
    /// whose harness already builds both and which states the rule for keeping a
    /// `Services` probe beside its own stubs.
    fn services(profiles: ProfilesClient) -> Services {
        Services::new(
            profiles,
            String::new(),
            Uuid::nil(),
            Arc::new(TerrainFrame::start_without_map().expect("a frame starts")),
            Arc::new(|_agent: Uuid| -> Option<String> { None }),
        )
    }

    /// A classified with every field set to something its zero value is not, so a
    /// (44) that carries a zero back has dropped a member. `price` is negative on
    /// purpose: 640-643 and 682-684 both cast it to `uint`, and it is the one
    /// field whose sign could be narrowed twice.
    fn record(classified: Uuid, creator: Uuid, position: &str) -> UserClassifiedAdd {
        UserClassifiedAdd {
            classified_id: classified,
            creator_id: creator,
            creation_date: 1_700_000_000,
            expiration_date: 1_800_000_000,
            category: 7,
            name: "East Ad".to_owned(),
            description: "a classified".to_owned(),
            parcel_id: Uuid::from_u128(0xb1),
            parent_estate: 9,
            snapshot_id: Uuid::from_u128(0xc1),
            sim_name: "Ferroan".to_owned(),
            global_pos: position.to_owned(),
            parcel_name: "Home".to_owned(),
            flags: 0x04,
            price: -5,
        }
    }

    /// The `result` map 663 merges back over the instance, in
    /// `UserClassifiedAdd`'s member order (`wire/members.rs` 238-258). `creator`
    /// is `None` for the 665-666 probe: an answer that omits `CreatorId` leaves
    /// 612's zero in place, and an answer that sends the zero UUID parses to the
    /// same zero, so both take the return at 666. The omission is the stronger
    /// witness, because it also witnesses that `request_members` merges onto a
    /// clone of the parameters and not over a fresh instance.
    fn info_answer(ad: &UserClassifiedAdd, creator: Option<Uuid>) -> String {
        let mut result = serde_json::json!({
            "ClassifiedId": ad.classified_id.to_string(),
            "CreatorId": ad.creator_id.to_string(),
            "CreationDate": ad.creation_date,
            "ExpirationDate": ad.expiration_date,
            "Category": ad.category,
            "Name": ad.name,
            "Description": ad.description,
            "ParcelId": ad.parcel_id.to_string(),
            "ParentEstate": ad.parent_estate,
            "SnapshotId": ad.snapshot_id.to_string(),
            "SimName": ad.sim_name,
            "GlobalPos": ad.global_pos,
            "ParcelName": ad.parcel_name,
            "Flags": ad.flags,
            "Price": ad.price,
        });
        if creator.is_none() {
            result.as_object_mut().expect("a map").remove("CreatorId");
        }
        serde_json::json!({ "id": "1", "jsonrpc": "2.0", "result": result }).to_string()
    }

    /// The (44) out of a reply, or a panic naming what came instead. Every probe
    /// below reads its reply through this, so a route that answers `Missing` or
    /// an alert fails with the reply's own text and not with a pattern mismatch.
    fn info(reply: SceneReply) -> SceneClassifiedInfo {
        match reply {
            SceneReply::ClassifiedInfo(info) => *info,
            other => panic!("the handler answered something else: {other:?}"),
        }
    }

    /// 614-648 with a book entry: `ClassifiedsRequest` noted the classified
    /// against the avatar that listed it and that avatar's cache holds the
    /// record, so a (43) from anyone reaches 635's
    /// `uce.classifieds[queryClassifiedID]`. No call reaches the service, which
    /// is the whole point of the books — the (43) is answered from what that
    /// handler already fetched.
    #[tokio::test]
    async fn a_cached_record_answers_the_forty_four_without_asking_the_service() {
        let asker = Uuid::from_u128(1);
        let owner = Uuid::from_u128(2);
        let classified = Uuid::from_u128(3);
        let held = record(classified, owner, "<1,2,3>");
        let (addr, mut rx, _server) =
            stub(axum::http::StatusCode::OK, info_answer(&held, Some(owner))).await;
        let profiles = connector(addr).await;

        // 533-542's note and 676's write: the record is cached under the owner.
        let noted = locked_books(&profiles.books(), |books| {
            books.note_listed(classified, owner)
        });
        assert!(noted, "the id enters the books");
        locked(&profiles.cache(), |cache| {
            cache.merge_classified(owner, held.clone(), Instant::now())
        });

        let reply = info(
            classified_info_request(services(profiles), asker, classified)
                .reply()
                .await
                .expect("the handler answered"),
        );
        assert_eq!(reply.classified_id, classified, "the record's own id");
        assert_eq!(reply.creator_id, owner, "the creator, and not the asker");
        assert_eq!(reply.name, held.name);
        assert_eq!(reply.description, held.description);
        assert_eq!(reply.sim_name, held.sim_name);
        assert_eq!(reply.parcel_name, held.parcel_name);
        assert_eq!(reply.parcel_id, held.parcel_id);
        assert_eq!(reply.snapshot_id, held.snapshot_id);
        assert_eq!(reply.classified_flags, held.flags);
        assert_eq!(reply.creation_date, held.creation_date);
        assert_eq!(reply.expiration_date, held.expiration_date);
        assert_eq!(reply.category, held.category);
        assert_eq!(reply.parent_estate, held.parent_estate);
        assert_eq!(reply.price, held.price, "a negative price survives");
        assert_eq!(reply.global_pos, [1.0, 2.0, 3.0], "638's parse");
        assert!(
            rx.try_recv().is_err(),
            "631-648 answered from the cache, so 650 onward never ran"
        );
    }

    /// 638's `if` has no `else` and 645's `return` sits outside it: a cached
    /// record whose `GlobalPos` will not parse answers with nothing and does
    /// **not** fall through to the service. The service route sends only when its
    /// parse holds (681), so the two routes agree on the packet and disagree on
    /// what happens next, and this is the disagreement.
    #[tokio::test]
    async fn a_cached_record_whose_position_will_not_parse_answers_nothing() {
        let asker = Uuid::from_u128(1);
        let owner = Uuid::from_u128(2);
        let classified = Uuid::from_u128(3);
        let held = record(classified, owner, "not a vector");
        let (addr, mut rx, _server) =
            stub(axum::http::StatusCode::OK, info_answer(&held, Some(owner))).await;
        let profiles = connector(addr).await;
        locked_books(&profiles.books(), |books| {
            books.note_listed(classified, owner)
        });
        locked(&profiles.cache(), |cache| {
            cache.merge_classified(owner, held.clone(), Instant::now())
        });

        let reply = classified_info_request(services(profiles), asker, classified)
            .reply()
            .await
            .expect("the handler answered");
        assert!(
            matches!(reply, SceneReply::Missing),
            "638's failed parse sends nothing: {reply:?}"
        );
        assert!(
            rx.try_recv().is_err(),
            "645 returns inside the cache hit's `if`, so the service was never asked"
        );
    }

    /// 650-684 with nothing in the books: the asker is the target (611), 612's
    /// instance is what goes out, and 676 keys the answer on the id the *answer*
    /// carries — which is not necessarily the id the (43) asked about.
    #[tokio::test]
    async fn the_service_route_sends_the_asked_id_and_caches_under_the_answers_own() {
        let asker = Uuid::from_u128(1);
        let asked = Uuid::from_u128(3);
        let answered = Uuid::from_u128(4);
        let creator = Uuid::from_u128(2);
        let answer_record = record(answered, creator, "<4,5,6>");
        let (addr, mut rx, _server) = stub(
            axum::http::StatusCode::OK,
            info_answer(&answer_record, Some(creator)),
        )
        .await;
        let profiles = connector(addr).await;

        let reply = classified_info_request(services(profiles.clone()), asker, asked)
            .reply()
            .await
            .expect("the handler answered");
        let reply = info(reply);
        assert_eq!(reply.classified_id, answered, "663 replaced 612's instance");
        assert_eq!(reply.creator_id, creator);
        assert_eq!(reply.global_pos, [4.0, 5.0, 6.0]);

        // The request on the wire, read as the JSON 657's `JsonRpcRequest` wrote.
        let sent = rx.recv().await.expect("the request");
        let body: serde_json::Value = serde_json::from_str(&sent).expect("the body");
        let asked_text = asked.to_string();
        assert_eq!(
            body["method"].as_str(),
            Some("classifieds_info_query"),
            "657's method name"
        );
        assert_eq!(
            body["params"]["ClassifiedId"].as_str(),
            Some(asked_text.as_str()),
            "612's instance carries the id the packet asked about"
        );
        assert_eq!(
            body["params"]["GlobalPos"].as_str(),
            Some("<0,0,0>"),
            "`UserProfiles.cs` 46's initializer is what 612's instance carries out"
        );
        // The other thirteen are not sent. `wire/value.rs` 132-143's `is_dropped`
        // leaves out the zero UUID, the integer zero, the empty string and
        // `false`, and 612's object initializer set nothing but `ClassifiedId` —
        // which `fixtures/profiles/members.json`'s "UserClassifiedAdd defaults"
        // row records as `GlobalPos` alone, and which the writer's own test at
        // `wire/value.rs` 315-326 asserts. The (43) therefore asks about one id
        // and says nothing else about it, and 663's merge is what fills the rest.
        assert_eq!(
            body["params"]
                .as_object()
                .map(|members| members.keys().map(String::as_str).collect::<Vec<&str>>()),
            Some(vec!["ClassifiedId", "GlobalPos"]),
            "and no member 612 left at its initializer"
        );

        let cache = profiles.cache();
        let entry = locked(&cache, |cache| cache.get(asker, Instant::now()))
            .expect("671-679 cached under 611's target, which no book entry moved");
        let rows = entry.classifieds.expect("the records");
        assert_eq!(
            rows.keys().copied().collect::<Vec<_>>(),
            vec![answered],
            "676 keys on `ad.ClassifiedId`, the answer's own id, and not on the asked one"
        );
        assert_eq!(
            rows.get(&answered).expect("the record").global_pos,
            "<4,5,6>",
            "and it is the answer that was cached, not the instance that went out"
        );
    }

    /// 618's assignment, observed where it is visible: a book entry moves the
    /// target off the asker, and 678's `AddOrUpdate(target, …)` keys the answer
    /// under the owner, so the asker's own cache entry is left alone.
    #[tokio::test]
    async fn a_book_entry_moves_the_target_and_the_answer_is_cached_under_the_owner() {
        let asker = Uuid::from_u128(1);
        let owner = Uuid::from_u128(2);
        let classified = Uuid::from_u128(3);
        let creator = Uuid::from_u128(4);
        let answer_record = record(classified, creator, "<1,2,3>");
        let (addr, _rx, _server) = stub(
            axum::http::StatusCode::OK,
            info_answer(&answer_record, Some(creator)),
        )
        .await;
        let profiles = connector(addr).await;
        let noted = locked_books(&profiles.books(), |books| {
            books.note_listed(classified, owner)
        });
        assert!(
            noted,
            "the id enters the books, and the (43) below drains it"
        );

        let reply = classified_info_request(services(profiles.clone()), asker, classified)
            .reply()
            .await
            .expect("the handler answered");
        assert_eq!(info(reply).classified_id, classified);

        let cache = profiles.cache();
        assert!(
            locked(&cache, |cache| cache.get(owner, Instant::now())).is_some(),
            "678 keyed on 618's target, not on 611's asker"
        );
        assert!(
            locked(&cache, |cache| cache.get(asker, Instant::now())).is_none(),
            "and the asker's own entry was not written"
        );
    }

    /// 658-661: a call the transport refused raises the module's own text through
    /// `SendAgentAlertMessage(…, false)` and nothing else. It is the one alert the
    /// (43) owes, and the one place its failure is audible — `ClassifiedsRequest`
    /// answers a failed call with an empty list (563-567) and says nothing.
    #[tokio::test]
    async fn a_failed_call_raises_the_alert_and_nothing_else() {
        let classified = Uuid::from_u128(3);
        let (addr, mut rx, _server) = stub(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            r#"{"error":"no"}"#.to_owned(),
        )
        .await;
        let profiles = connector(addr).await;
        let reply = classified_info_request(services(profiles), Uuid::from_u128(1), classified)
            .reply()
            .await
            .expect("the handler answered");
        match reply {
            SceneReply::Alert { message, modal } => {
                assert_eq!(message, CLASSIFIED_INFO_ERROR, "659-660's text");
                assert!(!modal, "660's `false`: not modal, unlike 834-838's");
            }
            other => panic!("the handler raised something else: {other:?}"),
        }
        assert!(rx.recv().await.is_some(), "and the call was made");
    }

    /// 665-666: an answer that names no creator is not a classified. The pin
    /// returns without sending **and without caching**, so the next (43) for the
    /// same classified asks again.
    #[tokio::test]
    async fn an_answer_that_names_no_creator_is_nothing_and_is_not_cached() {
        let asker = Uuid::from_u128(1);
        let classified = Uuid::from_u128(3);
        let answer_record = record(classified, Uuid::nil(), "<1,2,3>");
        let (addr, _rx, _server) = stub(
            axum::http::StatusCode::OK,
            info_answer(&answer_record, None),
        )
        .await;
        let profiles = connector(addr).await;
        let reply = classified_info_request(services(profiles.clone()), asker, classified)
            .reply()
            .await
            .expect("the handler answered");
        assert!(
            matches!(reply, SceneReply::Missing),
            "666 returns, and 681 is never reached: {reply:?}"
        );
        let cache = profiles.cache();
        assert!(
            locked(&cache, |cache| cache.get(asker, Instant::now())).is_none(),
            "671-679 sits past the zero-creator return, so nothing was cached"
        );
    }

    /// 681's `if` with no statement after it, on the route that reaches the
    /// service: an answer whose `GlobalPos` will not parse is **cached** —
    /// 671-679 is above it — and sent as nothing. The mirror of the cache route's
    /// asymmetry above, and the reason a bad `GlobalPos` column costs one call
    /// and not one call per (43).
    #[tokio::test]
    async fn a_service_answer_whose_position_will_not_parse_is_cached_and_not_sent() {
        let asker = Uuid::from_u128(1);
        let classified = Uuid::from_u128(3);
        let creator = Uuid::from_u128(2);
        let answer_record = record(classified, creator, "nonsense");
        let (addr, _rx, _server) = stub(
            axum::http::StatusCode::OK,
            info_answer(&answer_record, Some(creator)),
        )
        .await;
        let profiles = connector(addr).await;
        let reply = classified_info_request(services(profiles.clone()), asker, classified)
            .reply()
            .await
            .expect("the handler answered");
        assert!(
            matches!(reply, SceneReply::Missing),
            "681's failed parse sends nothing: {reply:?}"
        );
        let cache = profiles.cache();
        let entry = locked(&cache, |cache| cache.get(asker, Instant::now()))
            .expect("671-679 ran, and it is above 681");
        assert_eq!(
            entry
                .classifieds
                .expect("the records")
                .keys()
                .copied()
                .collect::<Vec<_>>(),
            vec![classified],
            "the answer's id is this one, because 663 kept 612's"
        );
    }

    /// The two halves of the pair the handler reads, over a real connector rather
    /// than a hand-built map: `note_listed` is what `ClassifiedsRequest`'s two
    /// loops call (533-542 and 585-594) and `take_owner` is what 614-628 calls,
    /// and the count between them is what decides when an id leaves the books.
    /// `profiles.rs` carries the same pair under probes of its own; this one is
    /// here because the (43) is the only reader and the only place the drain's
    /// off-by-one would be visible.
    #[test]
    fn the_drain_answers_the_last_of_three_readers_and_then_forgets() {
        let classified = Uuid::from_u128(3);
        let owner = Uuid::from_u128(2);
        let mut books = ClassifiedBooks::default();
        assert!(books.note_listed(classified, owner), "535-539's first note");
        assert!(books.note_listed(classified, owner), "541's second");
        assert!(books.note_listed(classified, owner), "593's third");
        assert_eq!(books.len(), 1, "one id, three counts");

        // 620 decrements and 622 tests for zero, so the first two drains answer
        // the owner and leave the id in, and the third removes it — and still
        // answers, because 618's assignment happens before the removal at 624.
        assert_eq!(books.take_owner(classified), Some(owner));
        assert_eq!(books.take_owner(classified), Some(owner));
        assert_eq!(books.take_owner(classified), Some(owner));
        assert_eq!(books.len(), 0, "624-625 removed both dictionaries' entry");
        assert_eq!(
            books.take_owner(classified),
            None,
            "and a fourth (43) falls to 611's asker"
        );
    }
}
