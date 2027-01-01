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
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs (HandleAvatarPickerRequest, 240-247; AddAdditionalUsers, 262-264; GetUserData, 276-323; the cache field, 65; the module's selection, Initialise 95-104 against Name 111-114; the subscription, AddRegion 121-136 and its handler, 190-195)
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/HGUserManagementModule.cs (the module's selection, Initialise 46-55 against Name 57-60; AddAdditionalUsers override, 64-156)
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
//! Two of the pin's behaviours were **not** reproduced when this bridge landed
//! and one is now. The cache's expiry was the first: the pin's
//! `ExpiringCacheOS.Values` answers every entry it holds and lets a timer remove
//! the stale ones on a cycle of up to 120 seconds (`UserManagementModule.cs` 65),
//! while the first pass of this item skipped an expired entry, so a resident
//! whose name entry lapsed a moment ago was shown by a C# region and was not by
//! this one. The review of 30 December asked for that interval back and it is
//! kept — [`ferroan_client::RegionNames::cached_users`] tests no expiry, and
//! the purge that removes the stale entries runs on a watcher task on the
//! pin's 120-second schedule under `region.name-cache-purge`, which no picker
//! request sweeps or moves — as [docs/found/Q920.md](../../../docs/found/Q920.md)
//! records under "The expiry test, repaired" and §9. What is still not reproduced is the row bound below, which the
//! pin has no equivalent of: `GetUserData`'s two page arguments are never read by
//! its own body, so the pin answers every match it found and this one answers at
//! most [`MAX_PICKER_ROWS`].

use super::*;
use ferroan_client::{QueryKey, ScenePickerUser, culture_lower};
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
/// (262-264) and whose one override in the tree is
/// `HGUserManagementModule.AddAdditionalUsers` (`HGUserManagementModule.cs`
/// 64-156). Which of the two runs is a configuration question and not a code one:
/// `[Modules] UserManagementModule` selects the module, and the hypergrid one is
/// enabled only when the value names it (`HGUserManagementModule.cs` 46-60), so
/// [`UserManagementModule::hypergrid`] decides and [`additional_users`] is the
/// override's cache half. Its remote leg (108-154), which asks the other world
/// through a `UserAgentServiceConnector` over `WebUtil.GlobalExpiringBadURLs`, is
/// not here: this region has neither, and it is Q953's.
///
/// The bound fires at **two** places and the two readouts are told apart by
/// their action and not by their route, which is `"AvatarPickerRequest"` at both.
/// The account leg stops collecting at [`MAX_PICKER_ROWS`] inside
/// [`ferroan_region::grid::account_search`] and reports `Action::Drop` with the
/// rows the reply held: `MAX_SERVICE_REPLY` bounds the reply's bytes and a
/// mebibyte of minimal account fields holds far more rows than this door answers
/// with, so without that cut the triples and the id set are built in full before
/// any cut reaches them, four searches at a time per circuit under
/// [`ferroan_diag::CLIENT_AVATAR_PICKERS`]. The list assembled from the passes is cut here and
/// reports `Action::Truncate`, its observed value the rows the passes collected —
/// now capped above by the account leg's bound plus whatever the name cache
/// answers. Neither figure is the bound plus one, the shape
/// [`ferroan_region::region_info_write::cut_terrain_writes`] sets. Bounding at
/// intake moves no row the (26) answers with, because the account pass runs
/// first and the cut takes from the front; `the_account_leg_bounds_at_intake_without_moving_a_row`
/// holds that against a reply of more rows than the bound. `agent_id`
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
    module: ferroan_region::config::UserManagementModule,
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
        match account_search(&account_uri, scope, &query, MAX_PICKER_ROWS).await {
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

        // 309-319: the name cache. The query is keyed once (310) and each name
        // inside its own prefix test (317-318), so an empty query matches every
        // entry and is the case the row bound exists for. `QueryKey` is those two
        // expressions and not a lower-casing: the one-argument `StartsWith` at
        // 317-318 reads the current culture and treats the two Unicode spellings
        // of one accented letter as equal, while folding nothing and expanding
        // neither ß nor Æ. The rule is measured over the twenty-five pairs and the 956 rows
        // the recording holds under `search.culture.pairs` and `search.culture.boundary`, and
        // lives in `crates/ferroan-client/src/name_prefix.rs`, which answers all of them as
        // the pin answers them and records the three tables behind that.
        let q = QueryKey::new(&query);
        for (id, first, last) in names.cached_users() {
            if found.contains(&id) {
                continue;
            }
            if !q.matches(&first) && !q.matches(&last) {
                continue;
            }
            users.push(ScenePickerUser { id, first, last });
        }

        // 321: `AddAdditionalUsers`, the virtual call. Which override runs is the
        // module's name and not this function's business: the base (262-264) is
        // empty, so the call adds nobody under the base module, and the one
        // override in the tree is the hypergrid module's (HGUserManagementModule.cs
        // 64-156), whose cache half is `additional_users` below. The region reaches
        // here at all only when a module is enabled and has subscribed
        // (`UserManagementModule.cs` 121-136, 190-195), which the dispatch decides.
        if module.hypergrid() {
            additional_users(&query, &mut users, &found, &names);
        }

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

/// `HGUserManagementModule.AddAdditionalUsers` (64-156 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), the cache half of the pin's third
/// pass, and the whole of it that needs no network (Q920's finding 4).
///
/// The override does nothing at all unless the query holds an `@` (66), tested on
/// the **raw** query and not on the lower-cased one 310 built. What it does then
/// depends on the half before the `@`:
///
/// * `query.Split('@')` must give exactly two parts, and anything else — `a@b@c`,
///   or a query ending in `@` with a third empty part — is logged at Debug and
///   returns having added nobody (68-73);
/// * a blank first half, which is the query `@foo.com`, scans the cache for every
///   entry whose **last** name the culture-sensitive prefix test at 84 matches
///   against `"@" + the trimmed second half` (75-77, 80-86), adds every match, and
///   returns (88-89). No early exit: every resident of that grid answers. The test
///   is 317's and is keyed with [`QueryKey`], because the one-argument
///   `StartsWith` is the culture-sensitive comparison and not an ordinal one;
/// * a first half that is not blank is `first.last@foo.com`, and the scan (95-105)
///   adds the **first** entry whose last name equals the domain and whose first
///   name equals the lower-cased first half, then returns from inside the loop
///   (104, "It's cached. We're done."). Only one row can answer this way, however
///   many entries match. The equality at 99-100 is `Equals`, which on .NET is
///   ordinal over the two en-US-lower-cased strings, so this branch is
///   [`culture_lower`] on both sides and an ordinal `==` and not [`QueryKey`]:
///   folding an element stream in here — dropping the ignorable code points out of either
///   side, or decomposing it — would make two domains equal that 99 holds unequal.
///
/// Both scans skip an id the account pass already put in `found` (82-83, 97-98)
/// and neither adds to it, as the second pass does not (318).
///
/// **Two differences, recorded rather than carried.** The two scans have no
/// `data.Id.IsZero() || data.IsUnknownUser` test of their own, which the second
/// pass has at 315-316, and [`ferroan_client::RegionNames::cached_users`] applies
/// that filter for every reader of it — so an unknown creator cached under a
/// qualified name is answered by a C# region's `@foo.com` search and is not by
/// this one. And the pin's `m_userCacheByID.Values` is a dictionary's value order
/// while this is a `HashMap`'s, so with two entries matching the exact form the
/// pin answers the first it holds and this answers one of them; the row is the
/// same shape either way and only which of two matches reaches the wire can
/// differ.
///
/// A third was recorded here and is closed. The pin's `ToLower()` at 76, 92, 99
/// and 100 and its one-argument `StartsWith` at 84 all read the culture a region
/// installs, and this file read Rust's mapping and an ordinal comparison; that
/// was Q953's finding 5 and it is fixed by the same three tables 317 is fixed by,
/// [`QueryKey`] for the prefix at 84 and [`culture_lower`] for the equality at
/// 99-100.
///
/// The remote leg (108-154) is not here. It needs a `UserAgentServiceConnector`
/// built from `"http://" + words[1]` and a `WebUtil.GlobalExpiringBadURLs` cache
/// neither of which this region has, and the review split it to Q953. A search
/// this function does not match therefore adds nobody and leaves the list as the
/// first two passes left it.
///
/// No bound of its own: the scan is over a cache [`MAX_PICKER_ROWS`]'s doc
/// already bounds at `region.name-cache`'s 8,192 entries, and every row it adds
/// goes through the same cut at the end of [`avatar_picker`].
fn additional_users(
    query: &str,
    users: &mut Vec<ScenePickerUser>,
    found: &HashSet<Uuid>,
    names: &ferroan_client::RegionNames,
) {
    // 66: the raw query, and no `@` means the override adds nobody.
    if !query.contains('@') {
        return;
    }
    // 68-73: two parts or nothing.
    let words: Vec<&str> = query.split('@').collect();
    let Ok([head, tail]) = <[&str; 2]>::try_from(words.as_slice()) else {
        tracing::debug!(
            "ferroan-region: the people search carried a malformed address, and the \
             hypergrid pass added nobody"
        );
        return;
    };
    // 75-77: the first half is trimmed as it is, the second trimmed, and the `@`
    // the split removed is put back on the domain. Neither half is lower-cased
    // here. 76 and 92 lower-case them, and each comparison they feed lower-cases
    // the other side too, so the lower-casing belongs to the two rules below and
    // not to this line: lower-casing the tail with Rust's own mapping would put a
    // dotted capital I back as `i` U+0307 where en-US gives a single `i`, which is
    // the divergence [`CASE_DELTA`] in `crates/ferroan-client/src/name_prefix.rs`
    // closes for 317 and would reopen here.
    let head = head.trim();
    let match1 = format!("@{}", tail.trim());
    let cached = names.cached_users();
    // 78-90: `@foo.com`, every resident of that grid, and then done.
    // `IsNullOrWhiteSpace` is `Char.IsWhiteSpace` over the whole string, which
    // `str::trim` agrees with.
    //
    // 84's `d.LastName.ToLower().StartsWith(match1)` is the one-argument
    // `StartsWith`, and on .NET 10.0.15 under en-US that is the culture-sensitive
    // comparison 317 uses and not an ordinal one: measured over the recording's
    // own twenty-five pairs, a `match1` built from `e` plus U+0301 finds a cached
    // U+00E9 here, a join control one side carries and the other does not makes no
    // difference, and the same two strings compare unequal ordinally. So this
    // branch is keyed the way 317's is, and the query carries the `@` 77 puts back
    // rather than the lower-cased tail 76 built. That is what makes the pin answer
    // a resident twice for one bare-domain query whose accent is spelled the other
    // way: 317 adds them and 84 adds them again, and an ordinal second pass would
    // leave the viewer one row.
    if head.is_empty() {
        let q = QueryKey::new(&match1);
        for (id, first, last) in cached {
            if found.contains(&id) {
                continue;
            }
            if q.matches(&last) {
                users.push(ScenePickerUser { id, first, last });
            }
        }
        return;
    }
    // 92-106: `first.last@foo.com`, the first exact match and then done. 99-100 is
    // a different comparison from 84's and not the same one: `Equals` on .NET is an
    // ordinal equality over the two en-US-lower-cased strings 76 and 92 built, and
    // `String.Compare` — the culture-aware one — answers true on a pair `Equals`
    // answers false, which is what tells the two apart on this runtime. So this
    // branch lower-cases both sides and compares ordinally, and it lower-cases with
    // en-US's mapping and not Rust's: [`culture_lower`] is 310's `ToLower` and
    // nothing else, with no element stream built from it, because 99-100 is an ordinal
    // equality and folding the walk in would make two domains equal that 99 holds.
    let match0 = culture_lower(head);
    let match1 = culture_lower(&match1);
    for (id, first_name, last) in cached {
        if found.contains(&id) {
            continue;
        }
        if culture_lower(&last) == match1 && culture_lower(&first_name) == match0 {
            users.push(ScenePickerUser {
                id,
                first: first_name,
                last,
            });
            return;
        }
    }
    // 108-154: the remote leg, which is Q953's.
}
#[cfg(test)]
mod tests {
    use super::*;

    use axum::Router;
    use ferroan_client::{NameFuture, NameSource, RegionNames, UserName};
    use ferroan_http::{Field, FieldMap, build_xml_response};
    use ferroan_region::config::UserManagementModule;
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
    ///
    /// The module is [`UserManagementModule::Basic`], which is what a standalone
    /// grid runs: `Standalone.ini`'s `[Modules]` section (7-33 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) carries no
    /// `UserManagementModule` key, so `GetString("UserManagementModule", Name)`
    /// at `UserManagementModule.cs` 97 answers the module's own `Name` (111-114),
    /// the test at 98 passes and `m_Enabled` is true at 100. The tests below are
    /// about the two passes that module has; the ones about the third pass carry
    /// their own through [`search_module`].
    async fn search(
        uri: &str,
        scope: Uuid,
        names: RegionNames,
        query: &str,
    ) -> Vec<ScenePickerUser> {
        search_module(uri, scope, names, query, UserManagementModule::Basic).await
    }

    /// [`search`] with the module named, for the third pass and for the
    /// configuration in which nothing is subscribed at all.
    async fn search_module(
        uri: &str,
        scope: Uuid,
        names: RegionNames,
        query: &str,
        module: UserManagementModule,
    ) -> Vec<ScenePickerUser> {
        let Ok(SceneReply::AvatarPicker(users)) = answer(uri, scope, names, query, module).await
        else {
            panic!("a people search is answered with a list and is never refused");
        };
        users
    }

    /// The [`SceneAnswer`] itself, for the two tests that assert what the module
    /// gate answers instead of a list.
    async fn answer(
        uri: &str,
        scope: Uuid,
        names: RegionNames,
        query: &str,
        module: UserManagementModule,
    ) -> ferroan_client::SceneResult {
        avatar_picker(uri.to_owned(), scope, names, query.to_owned(), module)
            .reply()
            .await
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
        action_hits(limit, "truncate")
    }

    /// The same counter under `Action::Drop`, which is what the account leg's
    /// intake cut reports and what the assembled list's never does. The two are
    /// one id, so the action is the only thing that tells the two readouts apart
    /// and a test that has to witness the intake cut has to read this one.
    fn drops(limit: &str) -> u64 {
        action_hits(limit, "drop")
    }

    fn action_hits(limit: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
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
    // The hold below spans the awaits in this body, and clippy's default-set
    // `await_holding_lock` denies that under this workspace's `-D warnings`. The
    // span is the point and not a way around the gate: the call being measured is
    // async. `crate::diag_serial` says why holding through an await is safe here.
    #[allow(clippy::await_holding_lock)]
    async fn the_row_bound_fires_reports_and_cuts_to_the_pin_s_own_page_size() {
        // The count below is a delta over a store this binary's other tests
        // *clear*, so the binary's one gate is held for the whole body and not
        // only across the two reads: a clear landing between them answers zero
        // for the entry and the `>` fails on a cut that fired. That is Q958.
        // `crate::diag_serial` says why one gate and not a copy per module.
        let _diag = crate::diag_serial::hold();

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

    /// [`MAX_PICKER_ROWS`] at **intake**: the account leg stops collecting where
    /// the reply's byte bound cannot stop it, says so under the door's own id, and
    /// moves no row the (26) answers with.
    ///
    /// `MAX_SERVICE_REPLY` bounds the reply's bytes and nothing else. A mebibyte
    /// of minimal account fields holds far more rows than this door answers with —
    /// `docs/limits/region.avatar-picker-rows.md` says so of this very reply, and
    /// the measurement taken for the profile service's reply under the same bound
    /// is about twenty thousand rows
    /// (`docs/limits/region.profile-reply-bytes.md`) — so with no cut at intake one
    /// search builds every row the reply holds as a `(Uuid, String, String)` triple
    /// and puts its id in a set, four searches at a time per circuit under
    /// [`ferroan_diag::CLIENT_AVATAR_PICKERS`], to answer with five hundred.
    ///
    /// **The answer is the same with and without the cut, and that is the point and
    /// not a weakness of the test.** The account pass runs first and the assembled
    /// list is cut from its front, so a reply of more rows than the bound already
    /// answers its first five hundred and the cut takes away only what no viewer
    /// would have seen. What the cut takes away is the allocation, and no assertion
    /// on `users` can see it: delete the bound in `account_search` and every row
    /// assertion below stays green, because the list is cut to the same 500 either
    /// way. What this test therefore witnesses is the **door** — that a reply past
    /// the bound still answers the page in the reply's own order and still reports
    /// under the door's id — and the bound itself is witnessed by
    /// `grid.rs`'s `account_search_answers_at_most_the_callers_bound_and_reports_it`,
    /// which reads the length `account_search` answers with and reddens when the
    /// bound goes. Neither test alone says both things.
    ///
    /// The 600 rows are legal under the byte bound. Each is an `accountN` map of a
    /// 36-character id and two short names, so the reply is near a hundred
    /// kilobytes and `MAX_SERVICE_REPLY` never fires; a test answered by a refusal
    /// would witness the byte bound and not this one.
    ///
    /// The search runs twice, past the bound and exactly at it. The second half is
    /// the other side of `>`: a reply of exactly [`MAX_PICKER_ROWS`] rows **is** the
    /// page, so it is collected whole and reported nowhere, and a report written
    /// `>=` fires a saturation that never happened. It is the same test and not a
    /// second one because the counter is process-wide — see the comment at the
    /// second snapshot.
    #[tokio::test]
    // As the test above: the hold spans this body's four awaits and the lint
    // denies the span.
    #[allow(clippy::await_holding_lock)]
    async fn the_account_leg_bounds_at_intake_without_moving_a_row() {
        // Both deltas below are over a store this binary's other tests *clear*
        // with `ferroan_diag::reset_run`, so the binary's one gate is held for
        // the whole body: a clear landing between a snapshot and its re-read
        // answers zero for the entry, and `after - before` then subtracts with
        // overflow. That is Q958, and it arrived here from a change that does
        // not touch this file. `crate::diag_serial` says why one gate and not a
        // copy per module.
        let _diag = crate::diag_serial::hold();

        let rows: Vec<(Uuid, &str, &str)> = (0..600u128)
            .map(|index| (id(index), "Resident", "Example"))
            .collect();
        let many = service(&rows).await;
        let drop_before = drops(ferroan_diag::REGION_AVATAR_PICKER_ROWS);
        let cache = names();

        let users = search(&many.base, id(9), cache, "").await;

        assert_eq!(
            users.len(),
            MAX_PICKER_ROWS,
            "a reply of 600 rows answers the pin's own stated page size, and the answer is \
             the bound's and not the reply's: {} rows",
            users.len()
        );
        for (slot, user) in users.iter().enumerate() {
            let slot = u128::try_from(slot).expect("an index inside five hundred");
            assert_eq!(
                user.id,
                id(slot),
                "the cut takes from the front, so slot {slot} is the reply's own row {slot} \
                 and not one the intake bound reordered"
            );
        }
        assert_eq!(
            drops(ferroan_diag::REGION_AVATAR_PICKER_ROWS) - drop_before,
            1,
            "the intake cut reported nothing under {} action=drop, so the bound either did \
             not fire or fired without reporting",
            ferroan_diag::REGION_AVATAR_PICKER_ROWS
        );
        many.serving.abort();

        // The other side of the bound, in the same test and not a second one. The
        // counter behind `# limits` is process-wide and keyed by id and action, so
        // a second test reading this id would take the first test's hit for its
        // own: split in two, the "reports nothing" case failed about one run in
        // four on the 600-row test's cut landing between its snapshot and its
        // read. One test owns the id for the whole of its two searches.
        let exact: Vec<(Uuid, &str, &str)> = (0..500u128)
            .map(|index| (id(index), "Resident", "Example"))
            .collect();
        let exact_service = service(&exact).await;
        let drop_before = drops(ferroan_diag::REGION_AVATAR_PICKER_ROWS);
        let cache = names();

        let users = search(&exact_service.base, id(9), cache, "").await;

        assert_eq!(
            users.len(),
            exact.len(),
            "a reply of exactly the bound is the page and not one row over it, so a bound \
             one row short is caught here"
        );
        assert_eq!(
            drops(ferroan_diag::REGION_AVATAR_PICKER_ROWS) - drop_before,
            0,
            "a reply of exactly the bound reported an intake cut under {}, which is a \
             saturation that never happened",
            ferroan_diag::REGION_AVATAR_PICKER_ROWS
        );
        exact_service.serving.abort();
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

    /// The cache the four hypergrid tests below share, rebuilt per test because
    /// [`RegionNames`] is not `Clone`.
    ///
    /// Every shape in it is read off the pin. `Ada.Resident` of `grid.example` is
    /// what a hypergrid arrival leaves behind: `Scene.cs` 3526 calls
    /// `UserManagementModule.AddUser(agentID, first, last, homeURL)`, whose
    /// non-local branch (`UserManagementModule.cs` 1204-1209) stores
    /// `FirstName = first + "." + last` and `LastName = "@" + host.HostAndPort`, so
    /// the resident of `grid.example` named Ada Resident sits in the cache as
    /// `Ada.Resident` / `@grid.example`. (`Scene.cs` 3515-3523 splits the arrival's
    /// own `firstname` on `.` when its `lastname` starts with `@`, and `AddUser`
    /// joins the two halves back with a `.`, so the qualified form survives that
    /// round trip.)
    ///
    /// [`RegionNames::add_arrival`] is the arrival path and stamps the entry
    /// `ARRIVAL_FOR`, the pin's `HGEXPIRE` of 3,600,000 at :49; the pin marks such
    /// an entry `IsLocal = false` and this does not, and nothing reads the flag:
    /// neither the cache pass's skip rules (315-316) nor either of the override's
    /// two scans (:82-83, :97-98) tests `IsLocal`.
    fn foreign_grid_cache() -> RegionNames {
        let cache = names();
        cache.add_arrival(id(1), "Ada.Resident", "@grid.example");
        cache.add_arrival(id(2), "Resident", "Example");
        cache
    }

    /// The two entries [`the_exact_form_does_not_fold_what_the_prefix_form_folds`]
    /// needs, built twice over: one is what the test answers and the other is what
    /// the same test answers next, and [`RegionNames`] is moved by every search.
    fn folded_cache() -> RegionNames {
        let cache = names();
        cache.add_arrival(id(6), "ipek", "@grid.example");
        cache.add_arrival(id(7), "Ada", "@caf\u{00E9}.example");
        cache
    }

    /// Q920 finding 4, row P6.46, in the shape the review gave: a cached person of
    /// another grid, found by the qualified form.
    ///
    /// The base module's own scan cannot find her, which is the whole reason the
    /// override exists. 310 lower-cases the query to `ada.resident@grid.example` and
    /// 317 asks whether either name *starts with* that: `"ada.resident"` is shorter
    /// than the query and so is `"@grid.example"`, neither disjunct matches her, and
    /// the local `Resident Example` matches neither either. Both passes together
    /// would answer an empty list, against the one row the review's Pin10 probe saw.
    /// The row can only come from `AddAdditionalUsers`'s exact scan,
    /// `HGUserManagementModule.cs` 95-105, whose test at 99-100 is
    /// `LastName.ToLower() == match1 && FirstName.ToLower() == match0` — equalities
    /// and not prefixes, which is why a query longer than a name can still find her
    /// there and nowhere else.
    ///
    /// The second half is the other half of finding 1: the same cache and the same
    /// query under [`UserManagementModule::Basic`], which is what a standalone
    /// grid runs, answer nothing, because the base module's `AddAdditionalUsers` is
    /// the empty override at 262-264. The third pass is the hypergrid module's and
    /// not the region's.
    #[tokio::test]
    async fn a_cached_person_of_another_grid_is_found_by_the_qualified_form() {
        let service = service(&[]).await;
        let query = "Ada.Resident@grid.example";
        let users = search_module(
            &service.base,
            id(9),
            foreign_grid_cache(),
            query,
            UserManagementModule::Hypergrid,
        )
        .await;
        assert_eq!(
            users.len(),
            1,
            ":95-105 matched the cached resident of the other grid and stopped: {users:?}"
        );
        assert_eq!(users[0].id, id(1));
        assert_eq!(users[0].first, "Ada.Resident", "the cache's own spelling");
        assert_eq!(users[0].last, "@grid.example");
        assert_eq!(
            service.call_count(),
            1,
            "the account pass ran first (285-307)"
        );

        let basic = search(&service.base, id(9), foreign_grid_cache(), query).await;
        assert!(
            basic.is_empty(),
            "the base module's AddAdditionalUsers is empty (262-264), so a \
             standalone grid does not answer her: {basic:?}"
        );
        service.serving.abort();
    }

    /// The override's first form, `@foo.com` (78-90): every cached resident of that
    /// grid, and each of them **twice**.
    ///
    /// The duplicate is the pin's and not a slip in the port. For a bare domain the
    /// two scans ask the same question with the same string: 310 lower-cases the
    /// whole query to `@grid.example` and 317's second disjunct compares that
    /// against `LastName.ToLower()`, while 76-77 build `match1` as `"@" + words[1]`
    /// — the same `@grid.example` — and :84 compares it against
    /// `LastName.ToLower()` too. Neither pass adds to `found` (318 adds to `users`
    /// and nothing else, and :80-86 does the same), so the skip at 313-314 and the
    /// one at :82-83 both miss and the same `UserData` is appended twice. The
    /// domain-form leg is therefore redundant with the base scan as well as
    /// duplicating it, which
    /// [TB473](../../../docs/tranquillity-bugs/tb473-the-domain-form-of-the-people-search-lists-each-resident-twice.md)
    /// records.
    ///
    /// 76 lower-cases the domain and 84 compares it against a lower-cased
    /// `LastName`, so an entry whose host was cached in mixed case still matches —
    /// `host.HostAndPort` at 1207 keeps the case the `HomeURI` carried. The local
    /// entry is excluded by that comparison and not by a filter: all three entries
    /// are in the cache and only two carry the domain.
    #[tokio::test]
    async fn the_domain_form_lists_each_resident_of_the_grid_twice() {
        let service = service(&[]).await;
        let cache = names();
        cache.add_arrival(id(1), "Ada.Resident", "@grid.example");
        cache.add_arrival(id(3), "Bea.Holiday", "@GRID.example");
        cache.add_arrival(id(2), "Resident", "Example");
        let users = search_module(
            &service.base,
            id(9),
            cache,
            "@grid.example",
            UserManagementModule::Hypergrid,
        )
        .await;
        let mut ids: Vec<Uuid> = users.iter().map(|user| user.id).collect();
        ids.sort();
        assert_eq!(
            ids,
            vec![id(1), id(1), id(3), id(3)],
            "317's LastName disjunct and :84 both matched the two residents of the \
             domain, the mixed-case one included, and neither recorded them in \
             `found`: {users:?}"
        );
        service.serving.abort();
    }

    /// The same duplicate over a domain whose only non-ASCII character is spelled
    /// two ways: `search.cases` index 29 of `fixtures/avatar-picker/picker.json`,
    /// `the-domain-form-finds-a-resident-whose-domain-spells-the-accent-the-other-way`.
    ///
    /// The cached last name carries the precomposed U+00E9 and the query carries
    /// `e` plus U+0301. Both passes read the culture the region installed, so both
    /// match her and neither records her in `found`: 317 adds one row and :84 adds
    /// the same one again, and the recording's `answer_count` is **2** with both rows
    /// carrying the cache's own NFC spelling (`40636166c3a92e6578616d706c65` in the
    /// case's `datagrams[0].hex`). The count is the witness and not the shape. :84
    /// read Rust's `to_lowercase` and an ordinal `starts_with` before Q953's finding
    /// 5, and that answers the second pass false — `"@cafe\u{0301}.example"` is not a
    /// prefix of `"@café.example"` by code point — so the viewer was given one row
    /// where the pin gives two.
    ///
    /// The local entry is here so the count is not a formality: `Resident Example`
    /// matches neither pass, and an implementation that answered every entry would
    /// report six rows and not two.
    #[tokio::test]
    async fn the_domain_form_finds_a_resident_whose_domain_spells_the_accent_the_other_way() {
        let service = service(&[]).await;
        // The query as the recording spells it: `e` U+0301, and not U+00E9.
        let query = "@cafe\u{0301}.example";
        let cache = names();
        cache.add_arrival(id(1), "Ada", "@caf\u{00E9}.example");
        cache.add_arrival(id(2), "Resident", "Example");
        let users = search_module(
            &service.base,
            id(9),
            cache,
            query,
            UserManagementModule::Hypergrid,
        )
        .await;
        assert_eq!(
            users.len(),
            2,
            "317's LastName disjunct and HGUserManagementModule.cs:84 both matched the \
             one resident of the domain, each with a different Unicode spelling of the \
             accent, and neither recorded her in `found`: {users:?}"
        );
        assert!(
            users
                .iter()
                .all(|user| user.id == id(1) && user.last == "@caf\u{00E9}.example"),
            "both rows are the cache's own NFC spelling and not the query's NFD one: \
             {users:?}"
        );
        assert_eq!(
            service.call_count(),
            1,
            "the account pass ran first (285-307) and answered nothing, so `found` was \
             empty and neither skip at 313-314 or :82-83 had anything to skip"
        );
        service.serving.abort();
    }

    /// The exact scan's `return` at :104, which is the difference between its
    /// domain-form sibling at :80-86 and itself: two entries match `first.last` and
    /// the pin answers one.
    ///
    /// Two ids holding the same names is not a contrivance — the cache is keyed by
    /// `UUID` and the pin's own `AddUser` at 1185-1189 returns early on a known
    /// entry, so two grids can leave one person under two ids with one spelling.
    /// Which of the two reaches the wire is not fixed: the pin walks a
    /// `Dictionary`'s value order and this walks a `HashMap`'s, which is the
    /// difference [`additional_users`]'s doc records and not something the row's
    /// shape can hide.
    #[tokio::test]
    async fn the_qualified_form_answers_one_match_and_returns() {
        let service = service(&[]).await;
        let cache = names();
        cache.add_arrival(id(1), "Ada.Resident", "@grid.example");
        cache.add_arrival(id(2), "Ada.Resident", "@grid.example");
        let users = search_module(
            &service.base,
            id(9),
            cache,
            "ada.resident@GRID.example",
            UserManagementModule::Hypergrid,
        )
        .await;
        assert_eq!(
            users.len(),
            1,
            ":104 returned after the first exact match, though two entries matched: \
             {users:?}"
        );
        assert!(
            users[0].id == id(1) || users[0].id == id(2),
            "the one row is one of the two matches: {:?}",
            users[0]
        );
        service.serving.abort();
    }

    /// 99-100's `Equals` over two en-US-lower-cased strings, with the dotted capital
    /// I: `search.culture.pairs` index 11 holds the bare measurement of
    /// `İpek`.ToLower() and this is the region's answer to it through the third pass.
    ///
    /// en-US gives U+0130 a single U+0069 and nothing behind it, so 92's lower-cased
    /// head is `ipek` and 100's `FirstName.ToLower()` is `ipek` too and the two are
    /// equal. Unicode's full mapping — which is Rust's `to_lowercase` — gives
    /// U+0069 U+0307, and that is not `ipek`, so the qualified form answered nothing
    /// for a name the pin finds. The row can only come from here: 317's two disjuncts
    /// both fail, `"İpek"` does not start with `"ipek@grid.example"` and neither does
    /// `"@grid.example"`, so a count of 1 is the third pass and a count of 0 is Rust's
    /// case map.
    ///
    /// This is the half of the equality that [`culture_lower`] and
    /// [`ferroan_client::QueryKey`] share. The half they differ on is the test below.
    #[tokio::test]
    async fn the_exact_form_lower_cases_with_the_culture_the_region_installed() {
        let service = service(&[]).await;
        let cache = names();
        cache.add_arrival(id(5), "\u{0130}pek", "@grid.example");
        let users = search_module(
            &service.base,
            id(9),
            cache,
            "ipek@grid.example",
            UserManagementModule::Hypergrid,
        )
        .await;
        assert_eq!(
            users.len(),
            1,
            ":99-100 compared the two lower-cased names and found them equal, under \
             en-US's mapping of U+0130 and not Unicode's: {users:?}"
        );
        assert_eq!(
            users[0].first, "\u{0130}pek",
            "the cache's own spelling reaches the wire; the lower-casing at 92 and 100 \
             is a comparison and not a copy"
        );
        assert_eq!(users[0].last, "@grid.example");
        service.serving.abort();
    }

    /// What the exact form must **not** do: drop the ignorable code points out of the two
    /// sides or take them as element streams. Both belong to 317's prefix test and :84's,
    /// and neither reaches 99-100, whose `Equals` is an ordinal equality over the two
    /// strings 76 and 92 lower-cased.
    ///
    /// Two pairs, one per step. The first half carries a U+200C join control the
    /// cached first name does not: `ToLower` leaves U+200C alone and `Equals` is
    /// ordinal, so the pin answers false and adds nobody, where a keyed comparison
    /// would strip the control and answer id(6). The second half spells the domain
    /// the other way round — the very pair the test above answers **two rows** for the
    /// bare-domain form — and here the answer is **no rows**, because 99 holds two
    /// lower-cased strings apart that `String.Compare` would join. Probe 8 measured
    /// both: `Equals` false and `Compare == 0` true on that pair, on .NET 10.0.15
    /// under en-US.
    ///
    /// Neither row witnesses the fix. Rust's `to_lowercase` and an ordinal `==` answer
    /// both of them the same way, no rows; what they witness is the other direction,
    /// that folding the walk into 99-100 — which is the obvious thing to do once
    /// [`QueryKey`] is in the file for 84 — would answer two rows the pin does not. So
    /// one implementation of the third pass cannot serve both branches: the prefix at
    /// 84 is [`QueryKey`] and the equality at 99-100 is [`culture_lower`] with an
    /// ordinal `==`, and these two rows are what tells them apart on the wire.
    ///
    /// The two entries cannot cross-contaminate the other's query, which is why the
    /// same two serve both: 317's two disjuncts are tested against the **whole** query,
    /// head included, so `"@grid.example"` is no prefix of `"i\u{200C}pek@grid.example"`
    /// keyed and `"@café.example"` is no prefix of `"ada@café.example"` keyed. Each
    /// query can only be answered by the exact scan, and the exact scan answers neither.
    #[tokio::test]
    async fn the_exact_form_does_not_fold_what_the_prefix_form_folds() {
        let service = service(&[]).await;

        let control = search_module(
            &service.base,
            id(9),
            // The join control in the query's first half, and not in the cache's.
            // `RegionNames` is moved by the call, so the second search below gets its
            // own copy of the same two entries.
            folded_cache(),
            "i\u{200C}pek@grid.example",
            UserManagementModule::Hypergrid,
        )
        .await;
        assert!(
            control.is_empty(),
            "99-100 is an ordinal equality over two lower-cased strings and U+200C is \
             one 92's `ToLower` keeps, so the pin adds nobody where a keyed comparison \
             would strip it and answer id(6): {control:?}"
        );

        let spelling = search_module(
            &service.base,
            id(9),
            folded_cache(),
            "Ada@cafe\u{0301}.example",
            UserManagementModule::Hypergrid,
        )
        .await;
        assert!(
            spelling.is_empty(),
            "the same two spellings of one accent that answer two rows for the \
             bare-domain form answer none here: 99 compares `@caf\u{00E9}.example` with \
             `@cafe\u{0301}.example` ordinally and holds them apart: {spelling:?}"
        );
        assert_eq!(
            service.call_count(),
            2,
            "both queries reached the account pass and it answered nothing, so `found` \
             was empty throughout and neither search was cut short by a skip"
        );
        service.serving.abort();
    }

    /// 69-73: an address that does not split into exactly two parts is logged and
    /// adds nobody, and the query still goes to the base module's scan.
    ///
    /// `"@y@z"` splits into three, so the pin refuses it and the one row below is
    /// the base scan's: 317's second disjunct matches id(7)'s `LastName`, whose
    /// cached host begins with the whole lower-cased query. That is what makes the
    /// count a witness and not a formality — an implementation written as
    /// `split_once('@')` instead of a length test would read the empty head as the
    /// domain form, build `match1` as `@y@z`, hand :80-86 the same entry and answer
    /// it a second time. The row's content is the same either way; two rows instead
    /// of one is the difference.
    #[tokio::test]
    async fn an_address_that_is_not_two_parts_adds_nobody() {
        let service = service(&[]).await;
        let cache = names();
        cache.add_arrival(id(7), "Whoever", "@y@z Nowhere");
        let users = search_module(
            &service.base,
            id(9),
            cache,
            "@y@z",
            UserManagementModule::Hypergrid,
        )
        .await;
        assert_eq!(
            users.len(),
            1,
            "69-73 refused the malformed address and 317's LastName disjunct still \
             matched the one entry in the cache: {users:?}"
        );
        assert_eq!(users[0].id, id(7));
        service.serving.abort();
    }

    /// 66-67: no `@` in the query and the override adds nobody, so a plain name
    /// search is answered by the account pass and the base scan alone.
    ///
    /// The foreign resident is in the cache and is the entry a search for `Resident`
    /// must *not* reach: neither disjunct of 317 matches her — `"ada.resident"` does
    /// not start with `"resident"`, and neither does `"@grid.example"` — and with no
    /// `@` there is no third pass to reach her either.
    #[tokio::test]
    async fn a_query_with_no_at_sign_is_answered_by_the_cache_pass_alone() {
        let service = service(&[]).await;
        let users = search_module(
            &service.base,
            id(9),
            foreign_grid_cache(),
            "Resident",
            UserManagementModule::Hypergrid,
        )
        .await;
        assert_eq!(
            users.len(),
            1,
            "66 returned before the scan, and 317 matched only the local entry: {users:?}"
        );
        assert_eq!(users[0].id, id(2));
        service.serving.abort();
    }

    /// The `found` skip at :97-98, over the same `HashSet<UUID>` the account pass
    /// fills at 304 and the base scan reads at 313-314.
    ///
    /// The exact form is the one that can witness it. For a bare domain the two
    /// scans ask the same question with the same string, so an id the base scan
    /// answered is one the override answers again whatever this skip does and the
    /// count cannot see it (the test above is that case); for `first.last@domain`
    /// the base scan's prefix test at 317 cannot match at all, because no
    /// `FirstName` starts with a string longer than itself and then `@domain`, so
    /// every row here is the override's or there are none.
    ///
    /// The service answers id(3), which the cache holds under the qualified name,
    /// and id(4) is a second resident of the same grid whose first name does not
    /// match. With the skip the answer is the service's one row; without it :99-100
    /// would match id(3) — its `LastName` is `match1` and its `FirstName` is
    /// `match0` — and `return` at :104 would end the scan there, putting the same id
    /// on the wire a second time under the cache's spelling. The loop's early return
    /// is what makes the count independent of the order the `HashMap` answers in:
    /// id(3) is the only entry that matches, so whichever way the walk runs it is
    /// the one a missing skip would add.
    #[tokio::test]
    async fn the_hypergrid_pass_skips_an_id_the_account_pass_already_found() {
        let service = service(&[(id(3), "Ada", "Resident")]).await;
        let cache = names();
        cache.add_arrival(id(3), "Ada.Resident", "@grid.example");
        cache.add_arrival(id(4), "Bea.Holiday", "@grid.example");
        let users = search_module(
            &service.base,
            id(9),
            cache,
            "ada.resident@grid.example",
            UserManagementModule::Hypergrid,
        )
        .await;
        assert_eq!(
            users.len(),
            1,
            ":97-98 skipped the id the account pass had found, and :104's return was \
             never reached because id(4) does not match: {users:?}"
        );
        assert_eq!(users[0].id, id(3), "285-307 answered it");
        assert_eq!(
            users[0].first, "Ada",
            "the service's row and not the cache's qualified name"
        );
        assert_eq!(users[0].last, "Resident");
        service.serving.abort();
    }
}
