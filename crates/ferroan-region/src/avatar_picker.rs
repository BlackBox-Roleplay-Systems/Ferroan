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
// Ported to Rust for Ferroan from:
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs (HandleAvatarPickerRequest, 240-247; AddAdditionalUsers, 262-264; GetUserData, 276-323; the cache field, 65; the subscription, 133, and its handler, 190-195)
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/HGUserManagementModule.cs (AddAdditionalUsers override, 64-156)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The people-search bridge: the one door Q920's row P6.46 opens, the (26)
//! `AvatarPickerRequest` a viewer's people search posts, answered from the
//! account service and the region's own name cache and not from the frame.
//!
//! [`UserManagementModule.HandleAvatarPickerRequest`] (`UserManagementModule.cs`
//! 240-247 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) is three lines:
//! log the query, `GetUserData(query, 500, 1)`, `client.SendAvatarPickerReply`.
//! The whole of the region's work is the second, and this file is that one
//! method — the module subscribed at `OnNewClient` (190-195, the `+=` at 194) and
//! holds no other part of the door. The circuit decodes the packet, reads
//! `AgentData.AgentID`, `AgentData.QueryID` and the `Data.Name` field and nothing
//! else (`LLClientView.cs` 9527-9537), carries the query over as
//! [`ferroan_client::SceneCall::AvatarPicker`] and turns the answer into the (28)
//! in [`ferroan_client::SceneReply::AvatarPicker`]; the name cache it scans is
//! the one the circuit's `UUIDNameRequest` already fills
//! ([`ferroan_client::RegionNames::cached_users`]).
//!
//! Q920 follows the rule Q758 set for the groups bridge, Q860 for the profiles
//! bridge and Q862 for the presence bridge: one area per file, so a feature that
//! adds one of these lands here and not in the region binary's `main.rs`, and a
//! merge that changes one of them lands here too — the same reason
//! [docs/found/Q795.md](../../../docs/found/Q795.md) gives for splitting the
//! region's hot files. [`super::presence_bridge`] is the shape this copies, and
//! the call sites are the `if let` arm in `dispatch_circuits`'s login-scene
//! closure and the match arm in `scene_call_with_address`.
//!
//! Every item is `pub(super)`, which is the visibility a private item of the
//! crate root had before the move: the whole binary, and no one outside it.
//!
//! Two of the pin's behaviours are **not** reproduced and both are recorded rather
//! than carried, as
//! [docs/found/Q920.md](../../../docs/found/Q920.md) says. The first is the
//! cache's expiry: the pin's `ExpiringCacheOS.Values` answers every entry it
//! holds and lets a timer remove the stale ones on a cycle of up to 120 seconds
//! (`UserManagementModule.cs` 65), while this scan skips an expired entry, so a
//! resident whose name entry lapsed a moment ago is shown by a C# region and is
//! not by this one. The second is the row bound below, which the pin has no
//! equivalent of: `GetUserData`'s two page arguments are never read by its own
//! body, so the pin answers every match it found and this one answers at most
//! [`MAX_PICKER_ROWS`].

use super::*;
use ferroan_client::ScenePickerUser;
use ferroan_diag::{Action, Hit, Kind, REGION_AVATAR_PICKER_ROWS, hit};
use ferroan_region::grid::account_search;
use std::collections::HashSet;

/// The rows one (26) answer may carry (Q920): the page size the pin's own
/// handler asks for, `GetUserData(query, 500, 1)`
/// (`UserManagementModule.cs` 245 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`).
///
/// **500 is intent and not a limit the pin enforces**, and the difference is
/// worth stating because it is the one place this bridge is stricter than the
/// reference by choice. `GetUserData`'s body (276-323) takes `page_size` and
/// `page_number` in its parameter list and refers to neither of them in any of
/// its 48 lines, so there is no paging in this door and a C# region answers every
/// match it found however long the list. The unbounded pass is the cache one, and
/// it is the one a viewer trips: with an empty query — what a user gets after
/// clearing the picker's search box — the account leg searches nothing at all
/// (`UserAccountServerPostHandler.cs` 164-198 trims at 174 and skips the store
/// call at 175-176, answering `result = "null"` at 181, which
/// [`ferroan_region::grid::account_search`] reads as an empty list), the
/// lower-cased query at 310 is empty, and the prefix test at 317 is then true for
/// every name, so the scan over `m_userCacheByID.Values` (311) answers every
/// entry the region's name cache holds — up to `region.name-cache`'s 8,192.
/// Nothing in the handler, the module or `SendAvatarPickerReply`
/// (`LLClientView.cs` 3096-3160) bounds that list before it is split into
/// datagrams, so a viewer who clears the search box on a busy region is sent a
/// reply whose length depends on how many residents have logged in.
///
/// Ferroan cuts at the pin's own stated number and reports the cut, so the same
/// viewer is sent 500 rows and a readout that says the list was longer. The two
/// other bounds that could apply are looser and stay as backstops: the account
/// service's reply is read under `MAX_SERVICE_REPLY`, one MiB
/// (`crates/ferroan-region/src/grid.rs` 114), and a 1 MiB reply of minimal
/// account fields holds far more than 500 rows, so **this bound fires first**;
/// the reply side's own bounds are `client.avatar-picker-datagrams` (256) and
/// `udp.task-outbox` (1024), neither of which a legal 500-row reply reaches.
/// See [docs/limits/region.avatar-picker-rows.md](../../../docs/limits/region.avatar-picker-rows.md).
pub(super) const MAX_PICKER_ROWS: usize = 500;

/// `UserManagementModule.GetUserData` (276-323) for one (26): the account
/// service's rows, then the name cache's, then the hook the hypergrid module
/// overrides, in that order and with the pin's own two skip rules.
///
/// The guard at 278-279 comes first and is the whole of
/// [`ferroan_region::grid::account_search`]'s emptiness test being skipped too:
/// `m_userAccountService == null` is a region whose
/// `[UserAccountService] UserAccountServerURI` is absent or empty, which
/// `RegionConfig` reads as an empty string ("Empty skips the level lookup",
/// `crates/ferroan-region/src/config.rs` 361-362), and the pin returns
/// `new List<UserData>()` there — an empty list, not a refusal, and **before
/// either pass**, so the cache scan never runs either. The circuit turns that
/// into a (28) whose count byte is zero (`LLClientView.cs` 3106-3112), which is
/// the shape a region with no account service answers and the reason the empty
/// list has two tests and not one. The other half of the guard,
/// `m_Scenes.Count <= 0`, has no counterpart here: a region serves circuits only
/// once its scene is up, so the count is never zero on this route.
///
/// The first pass (285-307) is the account service. A transport failure is the
/// connector's own catch (`UserAccountServicesConnector.cs` 160-163), which
/// logs and falls through with no reply, so `GetUserData` parses nothing and
/// still runs its second pass — which is why an `Err` here warns and continues
/// and is not a [`SceneRefused`]. Every row the service answers is added to
/// `users` **and** to `found` (303-304), unfiltered: the service has already
/// done the matching, and a row it answers is a row the viewer asked for.
///
/// The second pass (309-319) is the name cache. The query is lower-cased once
/// (310) and each name is lower-cased inside its own prefix test (317), which
/// this keeps as two `starts_with` calls over lower-cased text rather than one
/// over the pair, because the pin's order of operations decides what an empty
/// query matches. An id already in `found` is skipped (313-314), and so are the
/// zero id and an unknown user (315-316) — the latter is not in the pin's cache
/// walk as a separate rule but as `data.IsUnknownUser`, and
/// [`ferroan_client::RegionNames::cached_users`] applies both filters for this
/// one because no other reader of that scan wants them. The cache pass does
/// **not** add to `found` (318 adds to `users` and nothing else), which is a
/// divergence this keeps: the pin's cache is keyed by id and holds each id once,
/// so the set only matters for the account pass's duplicate check, and an id the
/// cache answers twice would answer twice there too.
///
/// The third pass (321) is `AddAdditionalUsers`, whose base is an empty method
/// (262-264). The one override in the tree is
/// `HGUserManagementModule.AddAdditionalUsers` (`HGUserManagementModule.cs`
/// 64-156), which reads an `@` in the query as `first.last@foo.com`, scans the
/// cache a third time for it — once on the domain alone (80-86) and once on both
/// halves (95-105) — and, when neither matches and the first half holds a `.`,
/// asks the other world through a `UserAgentServiceConnector` (108-154); Ferroan
/// has no port of that module, no hypergrid picker and no such connector, so this
/// is the empty base and the divergence is recorded here rather than carried.
///
/// The bound is applied once, over the assembled list and not inside either
/// pass, so the readout's observed value is the rows the two passes wanted
/// before the cut and not the bound plus one — the shape
/// [`ferroan_region::region_info_write::cut_terrain_writes`] sets. `agent_id`
/// stays `None` for the same reason `regions_by_name`'s does
/// (`crates/ferroan-region/src/grid.rs` 1494-1503): the readout's route names the
/// door, and a people search is one query answered for one circuit rather than an
/// action against one agent, which the circuit's own `agent_id` field on its
/// other bounds carries.
pub(super) fn avatar_picker(
    account_uri: String,
    scope: Uuid,
    names: ferroan_client::RegionNames,
    query: String,
) -> SceneAnswer {
    SceneAnswer::wait(async move {
        let mut users: Vec<ScenePickerUser> = Vec::new();
        let mut found: HashSet<Uuid> = HashSet::new();
        // 278-279: no account service, no scenes. An empty list and not a
        // refusal, and before either pass, so the cache is not scanned either.
        if account_uri.is_empty() {
            return Ok(SceneReply::AvatarPicker(users));
        }

        // 285-307: the account service. `GetUserData` skips the whole pass on a
        // null answer (288), which `account_search` reads as an empty list; a
        // transport failure is the connector's own catch (160-163) and leaves the
        // second pass to run, so this warns and continues.
        match account_search(&account_uri, scope, &query).await {
            Ok(rows) => {
                for (id, first, last) in rows {
                    users.push(ScenePickerUser { id, first, last });
                    found.insert(id);
                }
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the account service did not answer a picker search, so \
                     only the name cache is scanned: {error}"
                );
            }
        }

        // 309-319: the name cache. The query is lower-cased once (310) and each
        // name inside its own prefix test (317), so an empty query matches every
        // entry and is the case the row bound exists for.
        let q = query.to_lowercase();
        for (id, first, last) in names.cached_users() {
            if found.contains(&id) {
                continue;
            }
            if !first.to_lowercase().starts_with(&q) && !last.to_lowercase().starts_with(&q) {
                continue;
            }
            users.push(ScenePickerUser { id, first, last });
        }

        // 321: `AddAdditionalUsers`, whose base (262-264) is empty and whose one
        // override is the hypergrid module Ferroan has no port of.

        if users.len() > MAX_PICKER_ROWS {
            hit(&Hit {
                id: REGION_AVATAR_PICKER_ROWS,
                kind: Kind::Hard,
                configured: MAX_PICKER_ROWS as u64,
                observed: u64::try_from(users.len()).unwrap_or(u64::MAX),
                action: Action::Truncate,
                route: "AvatarPickerRequest",
                agent_id: None,
            });
            users.truncate(MAX_PICKER_ROWS);
        }
        Ok(SceneReply::AvatarPicker(users))
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    use axum::Router;
    use ferroan_client::{NameFuture, NameSource, RegionNames, UserName};
    use ferroan_http::{Field, FieldMap, build_xml_response};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A name source that answers nothing. Every entry these tests' caches hold
    /// was put there directly by [`RegionNames::add_arrival`] or
    /// [`RegionNames::add_creator`], so no lookup is queued and neither future is
    /// ever asked for.
    struct NoSource;

    impl NameSource for NoSource {
        fn account(&self, _id: Uuid) -> NameFuture {
            Box::pin(std::future::ready(None))
        }
        fn grid_user(&self, _id: Uuid) -> NameFuture {
            Box::pin(std::future::ready(None))
        }
    }

    /// The region's name cache, with its lookup queue started on this test's
    /// runtime as [`RegionNames::start`] requires.
    fn names() -> RegionNames {
        RegionNames::start(std::sync::Arc::new(NoSource))
    }

    fn id(tail: u128) -> Uuid {
        Uuid::parse_str(&format!("11111111-1111-4111-8111-{tail:012}")).expect("a test id")
    }

    /// A stub account service, and the record of what was posted to it.
    ///
    /// The reply is built the way the pinned server builds it: `account0`,
    /// `account1`, … each holding the account's `ToKeyValuePairs()`
    /// (`UserAccountServerPostHandler.cs` 187-193), and `result = "null"` when
    /// there are no rows (181), which [`account_search`] reads as an empty list
    /// and which is the shape `GetUserData`'s null check at 288 skips.
    struct Service {
        base: String,
        calls: std::sync::Arc<AtomicUsize>,
        bodies: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        serving: tokio::task::JoinHandle<()>,
    }

    async fn service(rows: &[(Uuid, &str, &str)]) -> Service {
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let bodies = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut reply = FieldMap::new();
        if rows.is_empty() {
            reply.insert("result".into(), Field::Str("null".into()));
        } else {
            for (index, (principal, first, last)) in rows.iter().enumerate() {
                let mut account = FieldMap::new();
                account.insert("PrincipalID".into(), Field::Str(principal.to_string()));
                account.insert("FirstName".into(), Field::Str((*first).to_owned()));
                account.insert("LastName".into(), Field::Str((*last).to_owned()));
                reply.insert(format!("account{index}"), Field::Map(account));
            }
        }
        let answer = build_xml_response(&reply).expect("the stub answers LLSD the region reads");
        let app = {
            let (calls, bodies) = (
                std::sync::Arc::clone(&calls),
                std::sync::Arc::clone(&bodies),
            );
            Router::new().fallback(move |body: String| {
                let (calls, bodies, answer) = (
                    std::sync::Arc::clone(&calls),
                    std::sync::Arc::clone(&bodies),
                    answer.clone(),
                );
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    bodies.lock().expect("the stub's log").push(body);
                    answer
                }
            })
        };
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port to serve on");
        let base = format!("http://{}", socket.local_addr().expect("the address"));
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.expect("served") });
        Service {
            base,
            calls,
            bodies,
            serving,
        }
    }

    impl Service {
        fn call_count(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }

        fn last_body(&self) -> String {
            self.bodies
                .lock()
                .expect("the stub's log")
                .last()
                .cloned()
                .expect("the stub was posted to")
        }
    }

    /// One (26) driven to its answer, which is the region's list and not the
    /// circuit's datagrams: the (28) is `send_avatar_picker_reply`'s and the
    /// client's own tests carry it against the recording.
    async fn search(
        uri: &str,
        scope: Uuid,
        names: RegionNames,
        query: &str,
    ) -> Vec<ScenePickerUser> {
        let Ok(SceneReply::AvatarPicker(users)) =
            avatar_picker(uri.to_owned(), scope, names, query.to_owned())
                .reply()
                .await
        else {
            panic!("a people search is answered with a list and is never refused");
        };
        users
    }

    /// The `query` term of a posted form body, in either of its two spellings.
    ///
    /// The connector writes [`ferroan_region::grid`]`::service_fields`'s three
    /// protocol fields, then `ScopeID` and then the lowercase `query` the pin's
    /// connector spells it with, so no other term can carry the prefix. An empty
    /// query posts the key **bare**, with no `=` and no value at all:
    /// `ServerUtils.BuildQueryString` (`ServerUtils.cs` 398-411 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) appends both only when the
    /// value is neither null nor empty, and `ferroan_http`'s encoder does the same
    /// ("an empty value takes no `=` and no encoded value",
    /// `crates/ferroan-http/src/query.rs` 375-392). A cleared search box is that
    /// case, so a helper that accepted only `query=` would report the post the
    /// common one as a post with no query field.
    fn query_term(body: &str) -> String {
        body.split('&')
            .find(|term| *term == "query" || (*term).starts_with("query="))
            .map(|term| term.strip_prefix("query=").unwrap_or_default().to_owned())
            .unwrap_or_else(|| panic!("the post carried no query field: {body}"))
    }

    /// How many times one limit has been reported. `ferroan-diag` logs one ring
    /// line per id per minute and counts the rest, and the ring is what carries
    /// the `configured=` and `observed=` figures, so a test that runs alongside
    /// another cannot rely on its own line being the one still there; the counter
    /// behind `# limits` is not rate-limited and is what these assert.
    fn hits(limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"truncate\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|count| count.parse().ok())
            .unwrap_or(0)
    }

    /// Requirement A's guard, and the first of the two tests the empty list needs.
    ///
    /// A region whose `[UserAccountService] UserAccountServerURI` is absent or
    /// empty — `RegionConfig` reads both as an empty string, "Empty skips the
    /// level lookup" — is `m_userAccountService == null` at
    /// `UserManagementModule.cs` 278-279, and the pin returns
    /// `new List<UserData>()` there: **before either pass**, so the name cache is
    /// not scanned either and no HTTP call is made. The answer is the empty list
    /// and not a refusal, which the circuit turns into one 43-byte (28) whose
    /// count byte is zero (`LLClientView.cs` 3106-3112).
    ///
    /// The same cache searched with a service configured answers the same entry,
    /// so what makes the empty answer is the guard and not an empty cache.
    #[tokio::test]
    async fn a_region_with_no_account_service_answers_the_empty_list_before_either_pass() {
        let scope = id(9);
        let cache = names();
        cache.add_arrival(id(1), "Resident", "Example");
        // 278-279: the guard, and the cache's matching entry is not reached.
        let without = search("", scope, cache.clone(), "Res").await;
        assert!(
            without.is_empty(),
            "the guard at 278-279 returns before the cache pass at 309-319, and the \
             cache holds an entry that matches: {without:?}"
        );
        // The same cache, the same query, a service configured: this stub answers
        // `result = "null"`, which 288 skips, so the cache pass is the only thing
        // that could answer — and it does, which is what makes the empty answer
        // above the guard and not an empty cache.
        let service = service(&[]).await;
        let with = search(&service.base, scope, cache, "Res").await;
        assert_eq!(
            with,
            vec![ScenePickerUser {
                id: id(1),
                first: "Resident".to_owned(),
                last: "Example".to_owned(),
            }],
            "309-319 ran and matched the entry the guard had skipped: {with:?}"
        );
        assert_eq!(service.call_count(), 1, "a configured URI is posted to");
        service.serving.abort();
    }

    /// The second of the two empty-list tests: a search that ran both legs and
    /// found nobody. The account service answered no row and the cache holds
    /// entries that do not match, so the list is empty for the reason a viewer's
    /// own search is usually empty — and the post was still made, because the
    /// trim that would have skipped it is the *server's* and not the connector's
    /// (`UserAccountServerPostHandler.cs` 174-176 against
    /// `UserAccountServicesConnector.cs` 133-193).
    #[tokio::test]
    async fn a_query_matching_nothing_answers_the_empty_list_after_both_legs_ran() {
        let service = service(&[]).await;
        let cache = names();
        cache.add_arrival(id(1), "Resident", "Example");
        cache.add_arrival(id(2), "Another", "Resident");
        let users = search(&service.base, id(9), cache, "Zzz").await;
        assert!(users.is_empty(), "neither leg matched: {users:?}");
        assert_eq!(
            service.call_count(),
            1,
            "the connector posts whatever the query is; the trim is the server's"
        );
        service.serving.abort();
    }

    /// The empty query with **both** legs asserted, which is the case the row
    /// bound exists for.
    ///
    /// Leg one is the post: `METHOD=getaccounts`, this region's `ScopeID` and an
    /// empty `query` term, spelled lowercase as the pin's connector spells it.
    /// Leg two is the cache: 310 lower-cases the query to `""`, 317's
    /// `StartsWith("")` is true for every name, and so the scan over
    /// `m_userCacheByID.Values` (311) answers every entry the cache holds — up to
    /// `region.name-cache`'s 8,192, which is why [`MAX_PICKER_ROWS`] cuts and
    /// reports.
    #[tokio::test]
    async fn an_empty_query_reaches_both_legs_and_the_cache_leg_matches_every_entry() {
        let service = service(&[]).await;
        let scope = id(9);
        let cache = names();
        cache.add_arrival(id(1), "Resident", "Example");
        cache.add_arrival(id(2), "Another", "Resident");
        cache.add_creator(id(3), UserName::new("Creator", "This"), false, false, true);
        let users = search(&service.base, scope, cache, "").await;
        let body = service.last_body();
        assert!(
            body.contains("METHOD=getaccounts"),
            "the post was not a search: {body}"
        );
        assert!(
            body.contains(&format!("ScopeID={scope}")),
            "the post did not carry this region's scope (287): {body}"
        );
        assert!(
            query_term(&body).is_empty(),
            "the query term was not empty: {:?}",
            query_term(&body)
        );
        let mut ids: Vec<Uuid> = users.iter().map(|user| user.id).collect();
        ids.sort();
        assert_eq!(
            ids,
            vec![id(1), id(2), id(3)],
            "every cached entry matched an empty query, in the cache's own order \
             which a HashMap does not fix: {users:?}"
        );
        service.serving.abort();
    }

    /// The cache pass's two skip rules, `data.Id.IsZero() || data.IsUnknownUser`
    /// (315-316). Both entries match the query, so a scan that did not skip them
    /// would answer three rows and not one.
    #[tokio::test]
    async fn a_zero_id_and_an_unknown_user_cache_entry_are_skipped() {
        let service = service(&[]).await;
        let cache = names();
        // `add_arrival` and `add_creator` take whatever id the caller hands them,
        // which is how the zero id becomes reachable in the cache at all.
        cache.add_arrival(Uuid::nil(), "Zero", "Id");
        cache.add_creator(id(2), UserName::new("Unknown", "User"), true, true, false);
        cache.add_arrival(id(3), "Resident", "Example");
        let users = search(&service.base, id(9), cache, "").await;
        assert_eq!(
            users.len(),
            1,
            "315-316 skip the zero id and an unknown user, and the empty query \
             would otherwise match all three: {users:?}"
        );
        assert_eq!(users[0].id, id(3));
        service.serving.abort();
    }

    /// The deduplication at 313-314, and the order the two passes answer in.
    ///
    /// The account service answers `principal` and the cache holds the same id
    /// under a different name, so without the `found` test the id would answer
    /// twice. A second cache entry that matches and is *not* in `found` is what
    /// proves the cache pass ran at all: three rows were wanted and two came
    /// back, and the account service's is first because 285-307 runs before
    /// 309-319.
    #[tokio::test]
    async fn an_entry_the_account_search_already_returned_is_not_duplicated() {
        let principal = id(7);
        let service = service(&[(principal, "Resident", "Example")]).await;
        let cache = names();
        cache.add_arrival(principal, "Cache", "Name");
        cache.add_arrival(id(8), "Resident", "Other");
        let users = search(&service.base, id(9), cache, "Res").await;
        assert_eq!(
            users.len(),
            2,
            "313-314 skipped the id the account pass had already found and 318 added \
             nothing to `found`, so the second cache row is still answered: {users:?}"
        );
        assert_eq!(users[0].id, principal, "285-307 answers first");
        assert_eq!(
            users[0].first, "Resident",
            "the service's row and not the cache's"
        );
        assert_eq!(users[0].last, "Example");
        assert_eq!(users[1].id, id(8), "317 matched it and 318 added it");
        service.serving.abort();
    }

    /// [`MAX_PICKER_ROWS`]: the cut, the report and the number it cuts to.
    ///
    /// The pin has no equivalent — `GetUserData`'s `page_size` and `page_number`
    /// are never read by its own body (276-323) — so a C# region answers all 502
    /// rows this cache holds and splits them across seventeen datagrams, the
    /// 1080 flush firing after every thirtieth 35-byte record (43 + 35 × 29 is
    /// 1058 and 43 + 35 × 30 is 1093), the last carrying the remaining 22.
    /// Ferroan answers the pin's own stated page size and reports the cut, with
    /// the rows the two passes **wanted** as the readout's observed value and not
    /// the bound plus one, because the bound is applied once over the assembled
    /// list (`region_info_write::cut_terrain_writes`'s shape).
    ///
    /// The readout's `configured=500 observed=502` figures live in the ring line,
    /// which `ferroan-diag` rate-limits to one per id per minute, so what is
    /// asserted here is the counter and the action behind `# limits` and not the
    /// figures themselves.
    ///
    /// Both figures are written out and neither is read from the constant under
    /// test: a test that took its input count and its expected result from
    /// `MAX_PICKER_ROWS` would stay green at any bound, and
    /// `docs/limits/region.avatar-picker-rows.md` records 500 as the pin's own
    /// stated page size (`GetUserData(query, 500, 1)`, 245). The assertion on the
    /// constant is the same shape the two cap tests beside it use, and the one on
    /// `cached_users` is what makes 502 a witnessed figure rather than an intent:
    /// the cache holds every row it was handed, so the cut takes two off and the
    /// observed value is 502 and not 501.
    #[tokio::test]
    async fn the_row_bound_fires_reports_and_cuts_to_the_pin_s_own_page_size() {
        assert_eq!(MAX_PICKER_ROWS, 500, "the limits row's bound");

        let service = service(&[]).await;
        let cache = names();
        // 502 rows, two over the bound, from a written-out figure.
        for index in 0..502u128 {
            cache.add_arrival(id(index), "Resident", "Example");
        }
        assert_eq!(
            cache.cached_users().len(),
            502,
            "the cache leg answers every row the empty query matches"
        );
        let before = hits(ferroan_diag::REGION_AVATAR_PICKER_ROWS);
        let users = search(&service.base, id(9), cache, "").await;
        assert_eq!(
            users.len(),
            500,
            "the list is cut to the pin's own stated page size"
        );
        assert!(
            hits(ferroan_diag::REGION_AVATAR_PICKER_ROWS) > before,
            "the cut reported nothing under {}",
            ferroan_diag::REGION_AVATAR_PICKER_ROWS
        );
        let report = ferroan_diag::render();
        assert!(
            report.contains(&format!(
                "{REGION_AVATAR_PICKER_ROWS} action=truncate hits="
            )),
            "the report did not carry the truncate counter: {report}"
        );
        service.serving.abort();
    }

    /// A transport failure is the connector's own catch
    /// (`UserAccountServicesConnector.cs` 160-163), which logs and falls through
    /// with no reply, so `GetUserData` parses nothing and still runs its second
    /// pass: the answer is the cache's rows and not a refusal, and a region whose
    /// account service is down still answers a people search from the residents it
    /// has seen.
    #[tokio::test]
    async fn an_account_service_that_cannot_be_reached_leaves_the_cache_pass_to_answer() {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port to bind and not serve");
        let dead = format!("http://{}", socket.local_addr().expect("the address"));
        drop(socket);
        let cache = names();
        cache.add_arrival(id(1), "Resident", "Example");
        let users = search(&dead, id(9), cache, "Res").await;
        assert_eq!(
            users.len(),
            1,
            "the Err warns and continues, as the connector's catch does: {users:?}"
        );
        assert_eq!(users[0].id, id(1));
    }
}
