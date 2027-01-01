// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/SlConst.cs,
//   Source/OpenSim.Data.Model/Core/UserAccount.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   Source/OpenSim.Data.Model/Core/UserAccount.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q485's two requests (P4.G9.11, "Agent data and user key"): `llRequestAgentData`
//! and `llRequestUserKey`, with the prim-wide `dataserver` delivery the pin runs
//! beside them. Every body here is `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
//! at Pin10 `7dbaf74dd6` — `llRequestAgentData` 16763-16833 and
//! `llRequestUserKey` 21008-21055 — and the signatures are the pinned engine's
//! own `builtins.txt` at secondlife/slua `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1`
//! (362 and 370): `key llRequestAgentData( key id, integer data )` and
//! `key llRequestUserKey( string username )`.
//!
//! The frame thread answers both (D39), as it answers Q484b's three, and
//! `frame.rs` holds the one dispatch arm that reaches this module, the one
//! `mod` line that declares it, the fan-out's `skip` parameter and the
//! registry's drop in [`Scene::scene_listen_release`](super::scene_listen::Scene::scene_listen_release).
//! The account leg is Q484b's: this module's lookups leave the frame as
//! [`crate::name_requests::AccountJob`] on the same bounded queue, share the
//! same two bounds, and the worker's answer comes back through
//! [`Scene::account_resolved`](super::scene_name_requests::Scene::account_resolved).
//! The differences from the pin — its unbounded pools, its scan's
//! `OrdinalIgnoreCase`, the pending set it clears on a stop and a crossing
//! hold — are recorded in `docs/found/Q485.md` rather than left to find.
//!
//! # The pending set, and who is owed the answer
//!
//! The pin records every query id it draws in `m_PendingDataserver`
//! (`LSLSystemAPI.cs` 843; `NewDataserverQuery` 846-851 writes the id on the
//! script thread, before either request's pool hop at 16780 and 21022) and
//! `PostDataserverEvent` (19538-19546) removes the id to learn whether the
//! asker is **still owed** the reply: an owed answer posts to the asker's own
//! copy unmarked, and one asked for before a reset, a state change or an
//! unload posts to the asker **skipped** (`PostDataserverToPrim`'s `skip`,
//! `PhloxEngine.cs` 2137-2163) while every other script of the prim still
//! hears it marked. Ferroan's half of that set is `Scene::open_agent_requests`,
//! one entry per asking script, and it covers these two requests' queries only:
//! a query joins the set where the account queue takes its job, leaves where
//! the answer takes it, and the whole entry drops on the reset and the state
//! change (`scene_listen_release`). A query the set no longer holds is not
//! owed, and the answer's fan-out skips its asker — the pin's own `TryRemove`
//! reading, witnessed by the pin's `DataserverToPrimTests`. Q484b's two
//! requests keep their recorded divergence (no pending set at all, `frame.rs`
//! 25381-25384) and neither joins nor leaves this set.
//!
//! # The per-script bound
//!
//! The pin bounds neither request's lookup: `llRequestAgentData` queues its
//! body on `ThreadPool.QueueUserWorkItem` (16780) and `llRequestUserKey` runs
//! its on `Task.Run` (21022), both unbounded, and Ferroan's frame thread does
//! no I/O (D39). So both share Q484b's queue bounds — [`NAME_REQUEST_PLACES`]
//! and [`NAME_REQUEST_WAITING`] — and add one bound of their own,
//! [`OPEN_AGENT_REQUESTS_PER_SCRIPT`]: the queries one script holds open with
//! no answer landed. Past it the call keeps the key its sleep owes and raises
//! no event, reporting on `script.open-agent-requests`. The pin's own count of
//! owed queries (`PendingDataserverCount`, 853) is what a replay reads the
//! drop-on-reset behaviour against.
//!
//! # The privacy stance
//!
//! `DATA_ONLINE` answers through the pin's `IsOnlineToThisScript` (5002-5029,
//! whose own comment at 4996-5001 gives the stance): an avatar in this region
//! is online; one elsewhere is online to its owner's scripts, to its friends'
//! scripts, and to everyone's unless it has ticked "Only friends and groups
//! know I'm online". Ferroan tells the first branch only — a local non-child
//! presence is "1" and every other key is "0" — because the branches past it
//! read the presence service, the friends module and the profile preferences,
//! and Ferroan registers none of the three. The stance is a strict subset of
//! the pin's true set, so Ferroan never tells more than the pin does; the cases
//! where it tells less — a remote owner, a remote friend, a remote avatar with
//! the setting ticked off — are recorded in `docs/found/Q485.md`, and the pin's
//! `DataOnlinePrivacyTests` is the reference the stance is written against.

use super::scene_name_requests::name_request_key;
use super::*;
use crate::name_requests::{
    AccountFacts, AccountJob, AccountQuery, OPEN_AGENT_REQUESTS_PER_SCRIPT,
};

/// `DATA_ONLINE` (`SlConst.cs` 69 at Pin10): the presence leg's code, and the
/// one code the privacy rule above gates.
const DATA_ONLINE: i32 = 1;
/// `DATA_NAME` (`SlConst.cs` 68): the presence leg's name when the region
/// holds the avatar, the account leg's `"first last"` otherwise (16790-16803).
const DATA_NAME: i32 = 2;
/// `DATA_BORN` (`SlConst.cs` 67): the account's creation date as `"yyyy-MM-dd"`
/// (`BornOf`, 4937-4942).
const DATA_BORN: i32 = 3;
/// `DATA_RATING` (`SlConst.cs` 71): removed from SL, always the six zeroes
/// (16813-16815).
const DATA_RATING: i32 = 4;
/// `DATA_PAYINFO` (`SlConst.cs` 70): the two payment bits of the account's
/// flags (`PayInfo`, 5031-5035).
const DATA_PAYINFO: i32 = 8;
/// InWorldz's `DATA_ACCOUNT_TYPE` (`LSLSystemAPI.cs` 4934): the account's
/// `UserTitle`, the label the viewer's profile shows (16810-16812).
const DATA_ACCOUNT_TYPE: i32 = 11001;
/// `PAYMENT_INFO_ON_FILE` (`SlConst.cs` 200): the first of the two payment
/// bits `PayInfo` masks.
const PAYMENT_INFO_ON_FILE: i32 = 1;
/// `PAYMENT_INFO_USED` (`SlConst.cs` 201): the second.
const PAYMENT_INFO_USED: i32 = 2;
/// `DATA_RATING`'s answer, removed from SL and always the six zeroes (16814).
const RATING_ZEROES: &str = "0,0,0,0,0,0";
/// The hundred milliseconds both requests carry: `llRequestAgentData`'s
/// `ScriptSleep(100)` (16832, the pin's own literal) and `llRequestUserKey`'s
/// `USER_KEY_REQUEST_DELAY` (21006, "YEngine's m_sleepMsOnRequestAgentData"),
/// the latter run only when the region does not hold the name (21052).
const AGENT_REQUEST_SLEEP_MS: u32 = 100;
/// The last name a name with no second word answers (21019), the same
/// `"Resident"` `llName2Key`'s split gives at 5175.
const USER_KEY_DEFAULT_LAST: &str = "Resident";

impl Scene {
    /// The Q485 dispatch: the row's two scene bindings, ids 48500-48501.
    ///
    /// `frame.rs` reaches this through one arm naming the two constants, as
    /// the busy-file rule asks; every body is here.
    pub(super) fn scene_agent_data(&mut self, call: &SceneCall) -> SceneAnswer {
        match call.func {
            SCENE_REQUEST_AGENT_DATA => self.agent_data(call),
            SCENE_REQUEST_USER_KEY => self.user_key(call),
            other => {
                SceneAnswer::Failed(format!("scene call {other} has no agent-data handler").into())
            }
        }
    }

    /// `llRequestAgentData` (`LSLSystemAPI.cs` 16763-16833 at Pin10), in the
    /// pin's order.
    ///
    /// A null host is the pin's 16765 and Ferroan's missing item — every script
    /// the pin runs has an item id (Q443), so this is the internal mismatch the
    /// row's handlers refuse, and the query is drawn only once the item and the
    /// code are in hand (16767-16768). The key goes back with the pin's
    /// hundred milliseconds whatever the leg answers, and every leg raises its
    /// event around that: the immediate legs post inside the call — the pin's
    /// pool posts them within its first milliseconds and the body then sleeps
    /// (16832), so the script hears the event after the pause either way — and
    /// the account leg leaves the frame as a [`AccountQuery::Facts`] job whose
    /// answer runs the same fan-out through `account_resolved`. An id that does
    /// not parse posts the empty answer during the call and keeps the key and
    /// the sleep (16770-16774), the query already owed so the fan-out skips
    /// nobody. The pin's `catch` (16825-16829) posts the empty answer for a
    /// lookup that throws; Ferroan's worker answers `None` for a failed
    /// lookup, and [`agent_data_answer`] renders the null account's answers —
    /// the two differ only for a grid that returns a malformed cell, which
    /// `docs/found/Q485.md` records.
    fn agent_data(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(asker) = call.item else {
            return SceneAnswer::Failed(
                "llRequestAgentData arrived without the script's item".into(),
            );
        };
        let Some(code) = call.args.ints.first() else {
            return SceneAnswer::Failed("llRequestAgentData arrived without the data code".into());
        };
        // 16767-16768: the query is drawn and owed before the lookup runs.
        let query = Uuid::new_v4();
        let owed = || SceneAnswer::ValueDelayed {
            value: SceneValue::Key(query.to_string().into_bytes()),
            sleep_ms: AGENT_REQUEST_SLEEP_MS,
            shout: None,
        };
        // The prim every leg posts on, read once; a gone part posts nothing the
        // way the pin's `PostDataserverToPrim` returns 0 at 2139.
        let owner_part = self.scene_owner_local(&call.owner);
        // 16770-16774: the parse refusal, the event posted during the call the
        // way the pin posts it before it sleeps.
        let Some(agent) = name_request_key(call) else {
            self.agent_data_fanout(owner_part, asker, &query, "");
            return owed();
        };
        // The legs the pin's pool runs without a lookup.
        if *code == DATA_ONLINE {
            // 16787-16789, through the reach the privacy rule above shapes: a
            // local non-child presence answers "1" and every other key —
            // absent, a child, a stranger's — "0".
            let online = self
                .name_presence_of(agent)
                .is_some_and(|presence| !presence.child);
            self.agent_data_fanout(owner_part, asker, &query, if online { "1" } else { "0" });
            return owed();
        }
        if *code == DATA_RATING {
            // 16813-16815: removed from SL, always the six zeroes.
            self.agent_data_fanout(owner_part, asker, &query, RATING_ZEROES);
            return owed();
        }
        if *code == DATA_NAME
            && let Some(presence) = self.name_presence_of(agent)
        {
            // 16790-16796: the presence leg, which has no child test — any
            // local presence answers `sp.Name`, a child agent's name included.
            let name = presence.name();
            self.agent_data_fanout(owner_part, asker, &query, &name);
            return owed();
        }
        if !matches!(
            *code,
            DATA_NAME | DATA_BORN | DATA_ACCOUNT_TYPE | DATA_PAYINFO
        ) {
            // 16819-16821: every other code — the pin's default, which the
            // three `DATA_SIM_*` codes (5, 6, 7) fall through to like any
            // unknown one — answers the empty string inside the call.
            self.agent_data_fanout(owner_part, asker, &query, "");
            return owed();
        }
        // The account-backed codes: `DATA_NAME`'s second leg (16797-16803),
        // `DATA_BORN` (16807-16809), `DATA_ACCOUNT_TYPE` (16810-16812) and
        // `DATA_PAYINFO` (16816-16818).
        if self.account_names.is_none() {
            // The pin's null service: `BornOf` answers the epoch (4940-4942),
            // `AccountTypeOf` and the name leg the empty string (4946,
            // 16803), `PayInfo` the zero (5033), and the worker's absence
            // answers the same, posted now.
            let answer = agent_data_answer(*code, None);
            self.agent_data_fanout(owner_part, asker, &query, &answer);
            return owed();
        }
        let Some(part) = owner_part else {
            // The pin still runs the lookup and then posts to nothing (2139).
            // Skipping the job answers the same and spends no request on it,
            // as Q484b's leg does.
            return owed();
        };
        if self.open_agent_cap_reached(asker, "agent-data") {
            return owed();
        }
        let job = AccountJob {
            query: AccountQuery::Facts(agent, *code),
            scope: self.sim_geo.scope_id,
            query_id: *query.as_bytes(),
            part,
            asker,
        };
        self.name_request_enqueue(job);
        owed()
    }

    /// One immediate leg's event: the pin posts it through `PostDataserverEvent`
    /// (16823) on the asker's prim, and a part that is gone posts to nothing
    /// (2139). The query was drawn this call and no answer is outstanding for
    /// it, so the asker is owed it and the fan-out skips nobody.
    fn agent_data_fanout(&self, owner_part: Option<u32>, asker: Uuid, query: &Uuid, text: &str) {
        if let Some(part) = owner_part {
            self.notecard_fanout(part, None, asker, query.as_bytes(), text);
        }
    }

    /// `llRequestUserKey` (`LSLSystemAPI.cs` 21008-21055 at Pin10), in the
    /// pin's order.
    ///
    /// An empty username is the whole answer (21011): no query is drawn, so
    /// nothing is owed, no event is raised and no sleep runs, and Ferroan's
    /// empty key crosses as the engine's LSL-mode raw-text key whose bytes are
    /// the pin's empty string's. Every other name draws a query (21013) and
    /// splits into at most two words (21016-21019, [`user_key_split`]), and the
    /// lookup leaves the frame unconditionally — even for an avatar the region
    /// holds (21022) — because the pin's `Task.Run` runs it so. The in-region
    /// scan (21045-21051) moves the sleep only: the key comes back with the
    /// hundred milliseconds when the region does not hold the name and without
    /// them when it does (21052), and the event arrives whichever, carrying the
    /// principal id or the zero key (21032-21034, 21026-21030).
    fn user_key(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(asker) = call.item else {
            return SceneAnswer::Failed(
                "llRequestUserKey arrived without the script's item".into(),
            );
        };
        let username = call.args.texts.first().map_or_else(String::new, |text| {
            String::from_utf8_lossy(text).into_owned()
        });
        // 21011: `string.IsNullOrEmpty(username)` — the empty name answers the
        // empty string, before any query is drawn.
        if username.is_empty() {
            return SceneAnswer::Value(SceneValue::Key(Vec::new()));
        }
        let query = Uuid::new_v4();
        let (first, last) = user_key_split(&username);
        // 21045-21051: the in-region scan, which moves the sleep only — the
        // event's data is the account leg's answer and both engines ask the
        // service the same split words (21032), so which comparison the scan
        // runs cannot change what the event tells. The pin compares under
        // `StringComparison.OrdinalIgnoreCase` here where `llName2Key` reads
        // `InvariantCultureIgnoreCase` (5182-5183); Ferroan runs the tree's
        // one fold on both sides. The two readings agree on ASCII and on every
        // ordinary letter and part company only on a character whose case
        // mapping they do not share — `docs/found/Q485.md` records it.
        let here = self.name_find_presence(&first, &last).is_some();
        let sleep_ms = if here { 0 } else { AGENT_REQUEST_SLEEP_MS };
        let owed = || SceneAnswer::ValueDelayed {
            value: SceneValue::Key(query.to_string().into_bytes()),
            sleep_ms,
            shout: None,
        };
        let owner_part = self.scene_owner_local(&call.owner);
        if self.account_names.is_none() {
            // 21026-21030: the pin's null service posts the zero key.
            let zero = Uuid::nil().to_string();
            if let Some(part) = owner_part {
                self.notecard_fanout(part, None, asker, query.as_bytes(), &zero);
            }
            return owed();
        }
        let Some(part) = owner_part else {
            // The pin still runs the lookup and then posts to nothing (2139).
            return owed();
        };
        if self.open_agent_cap_reached(asker, "user-key") {
            return owed();
        }
        let job = AccountJob {
            query: AccountQuery::UserKey(first, last),
            scope: self.sim_geo.scope_id,
            query_id: *query.as_bytes(),
            part,
            asker,
        };
        self.name_request_enqueue(job);
        owed()
    }

    /// Q485's per-script bound's one check, shared by the two bodies: whether
    /// the asking script already holds as many open requests as
    /// [`OPEN_AGENT_REQUESTS_PER_SCRIPT`] allows, and the refusal readout when
    /// it does. The pin bounds neither pool (16780, 21022), so the readout
    /// names Ferroan's own bound and the call keeps the key its sleep owes
    /// while raising no event — the answer the missing service gets, minus its
    /// post, because no job is in flight for one to come back to.
    fn open_agent_cap_reached(&self, asker: Uuid, request: &str) -> bool {
        if self.open_agent_count(asker) < OPEN_AGENT_REQUESTS_PER_SCRIPT {
            return false;
        }
        let limit = OPEN_AGENT_REQUESTS_PER_SCRIPT as u64;
        refuse(
            SCRIPT_OPEN_AGENT_REQUESTS,
            Kind::Hard,
            limit,
            limit.saturating_add(1),
            "agent-request",
        );
        log::warn!(
            "ferroan-scene: a script holds {OPEN_AGENT_REQUESTS_PER_SCRIPT} open {request} \
             requests; the call keeps its query key and raises no event"
        );
        true
    }

    /// The queries one script holds open with no answer landed (Q485's bound's
    /// read): the frame's half of the pin's `m_PendingDataserver` count (853),
    /// scoped to these two requests' job-backed queries.
    fn open_agent_count(&self, asker: Uuid) -> usize {
        self.open_agent_requests.get(&asker).map_or(0, Vec::len)
    }

    /// One query into the asking script's open set, when the job is one of
    /// Q485's two: the queue takes the job here, so the request is open from
    /// this point until its answer lands or the script is released. A job the
    /// queue refuses is not open and never joins, and a job the worker could
    /// not take is forgotten by [`Self::name_fill`]'s send-failure branch.
    /// `llName2Key` draws no query and Q484b's two keep their recorded
    /// divergence, so neither joins the set.
    pub(super) fn open_agent_track(&mut self, job: &AccountJob) {
        let query_id = match job.query {
            AccountQuery::Facts(..) | AccountQuery::UserKey(..) => job.query_id,
            AccountQuery::ByKey(..) | AccountQuery::ByName(..) => return,
        };
        self.open_agent_requests
            .entry(job.asker)
            .or_default()
            .push(query_id);
    }

    /// One query out of the asking script's open set, and whether it was in
    /// it: the pin's `TryRemove` at 19544, and the answer's owed-ness the
    /// fan-out reads from it. An asker the set no longer holds — reset, state
    /// change — is the pin's not-owed asker: skipped by the fan-out while the
    /// prim's other scripts still hear the answer marked (19542-19546).
    pub(super) fn open_agent_take(&mut self, asker: Uuid, query_id: &[u8; 16]) -> bool {
        let Some(open) = self.open_agent_requests.get_mut(&asker) else {
            return false;
        };
        let Some(at) = open.iter().position(|id| id == query_id) else {
            return false;
        };
        open.remove(at);
        if open.is_empty() {
            self.open_agent_requests.remove(&asker);
        }
        true
    }

    /// The whole open set a release drops: the reset and the state change, the
    /// pin's `ReleaseScriptResources` clearing `m_PendingDataserver` at 813.
    /// The pin also clears on a stop (723) and a crossing hold (739); Ferroan's
    /// drive runs the release on the reset and the state change only —
    /// "Ferroan holds no path that unloads a held session" — and
    /// `docs/found/Q485.md` records the two ends the pin clears that this hook
    /// does not reach.
    pub(super) fn open_agent_drop_item(&mut self, item: Uuid) {
        self.open_agent_requests.remove(&item);
    }
}

/// `username.Replace('.', ' ').Trim().Split(' ', StringSplitOptions.RemoveEmptyEntries)`
/// at 21016-21017, and the two-word reading at 21018-21019: the first word is
/// the first name, the second is the last, a name with no second word answers
/// `"Resident"`, and the third and later words fall away — the pin reads
/// `parts[1]` and not the remainder, which is where this split parts company
/// with [`name_split`]'s, whose `count: 2` keeps the remainder verbatim (5173).
/// A name of only separators answers `("", "Resident")` here without raising:
/// the pin's `parts.Length > 0` guard at 21018 takes the empty array, and the
/// `Replace` has already turned every dot into the space the split drops. The
/// `Trim` is not work the split does twice: the split breaks only on the space
/// and `RemoveEmptyEntries` drops only empty words, so a name padded with any
/// other whitespace — a tab, a newline — carries the padding into the word
/// this reads where the pin trims it away at 21016. The port trims after the
/// replace, in the pin's order, so the two read the same.
fn user_key_split(username: &str) -> (String, String) {
    let replaced = username.replace('.', " ");
    let mut words = replaced.trim().split(' ').filter(|word| !word.is_empty());
    let first = words.next().unwrap_or_default();
    let last = words.next().unwrap_or(USER_KEY_DEFAULT_LAST);
    (first.to_owned(), last.to_owned())
}

/// The answer the account leg posts for one data code, the pin's switch's
/// account arms: `DATA_NAME` joins the two words with one space (16801-16802),
/// `DATA_BORN` renders `Created` as `"yyyy-MM-dd"` (`BornOf`, 4937-4942),
/// `DATA_ACCOUNT_TYPE` answers the `UserTitle` (`AccountTypeOf`, 4945-4946),
/// `DATA_PAYINFO` shifts the flags and masks the two payment bits (5031-5035),
/// and a null account answers `""`, `"1970-01-01"`, `""` and `"0"`. The codes
/// that never leave the frame — `DATA_ONLINE`, `DATA_RATING` and every unknown
/// code, 16787-16789, 16813-16821 — are not here, and the fallback answers
/// them the empty string the pin's default does.
pub(super) fn agent_data_answer(code: i32, account: Option<&AccountFacts>) -> String {
    match code {
        DATA_NAME => account.map_or_else(String::new, |facts| {
            format!("{} {}", facts.first, facts.last)
        }),
        DATA_BORN => born_text(account.map_or(0, |facts| facts.created)),
        DATA_ACCOUNT_TYPE => account
            .and_then(|facts| facts.title.clone())
            .unwrap_or_default(),
        DATA_PAYINFO => payinfo_text(account.map_or(0, |facts| facts.flags)),
        _ => String::new(),
    }
}

/// `BornOf` (4937-4942): `DateTimeOffset.FromUnixTimeSeconds(created).UtcDateTime.ToString("yyyy-MM-dd")`,
/// and the epoch for a null account's zero — `Created` is the pin's `int?`
/// (`UserAccount.cs` 18), so an `i32`'s seconds cannot leave the `i64`
/// nanoseconds' range [`WallNow::from_unix_nanos`] takes, and [`date_text`]
/// answers the epoch for any date chrono will not render.
fn born_text(created: i32) -> String {
    date_text(WallNow::from_unix_nanos(i64::from(created) * 1_000_000_000))
}

/// `PayInfo` (5031-5035): `((acct.UserFlags >> 2) & (PAYMENT_INFO_ON_FILE |
/// PAYMENT_INFO_USED)).ToString()`, the shift arithmetic as C#'s `int` runs it
/// — `UserFlags` is the pin's signed `int` (`UserAccount.cs` 20), so the shift
/// is arithmetic on both sides — and the mask the two bits at `SlConst.cs`
/// 200-201 carry, and `"0"` for a null account.
fn payinfo_text(flags: i32) -> String {
    ((flags >> 2) & (PAYMENT_INFO_ON_FILE | PAYMENT_INFO_USED)).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_key_split_takes_at_most_two_words_and_drops_the_rest() {
        // 21016-21019: dots normalize, empty words drop, the third and later
        // tokens fall away, and a name with no second word answers "Resident".
        assert_eq!(
            user_key_split("Nora Present"),
            ("Nora".to_owned(), "Present".to_owned())
        );
        assert_eq!(
            user_key_split("Nora.Present"),
            user_key_split("Nora Present")
        );
        assert_eq!(
            user_key_split("Nora A Present"),
            ("Nora".to_owned(), "A".to_owned())
        );
        assert_eq!(
            user_key_split("Nora"),
            ("Nora".to_owned(), "Resident".to_owned())
        );
        assert_eq!(user_key_split("."), (String::new(), "Resident".to_owned()));
        assert_eq!(
            user_key_split(" . . "),
            (String::new(), "Resident".to_owned())
        );
        assert_eq!(
            user_key_split("  Nora   Present  "),
            ("Nora".to_owned(), "Present".to_owned())
        );
        assert_eq!(
            user_key_split("Nora."),
            ("Nora".to_owned(), "Resident".to_owned())
        );
    }

    #[test]
    fn user_key_split_trims_the_whitespace_the_space_split_keeps() {
        // 21016: the pin trims every whitespace before it splits on the space,
        // so a tab- or newline-padded name reads the words the pin reads, and a
        // name of only whitespace reads as the pin's empty array does.
        assert_eq!(
            user_key_split("\tNora\t"),
            ("Nora".to_owned(), "Resident".to_owned())
        );
        assert_eq!(
            user_key_split(" \tNora\t "),
            ("Nora".to_owned(), "Resident".to_owned())
        );
        assert_eq!(
            user_key_split("\nNora.Present\r\n"),
            ("Nora".to_owned(), "Present".to_owned())
        );
        assert_eq!(user_key_split("\t"), (String::new(), "Resident".to_owned()));
    }

    #[test]
    fn born_text_renders_the_epoch_and_a_known_date() {
        // 4937-4942: the null account's zero is the epoch, and a real
        // `Created` renders `yyyy-MM-dd` in UTC.
        assert_eq!(born_text(0), "1970-01-01");
        assert_eq!(born_text(1_000_000_000), "2001-09-09");
        assert_eq!(born_text(i32::MAX), "2038-01-19");
        assert_eq!(born_text(i32::MIN), "1901-12-13");
    }

    #[test]
    fn payinfo_text_shifts_and_masks_as_c_ints_do() {
        // 5031-5035: `(flags >> 2) & 3`, the shift arithmetic on signed ints.
        assert_eq!(payinfo_text(0), "0");
        assert_eq!(payinfo_text(0b1100), "3");
        assert_eq!(payinfo_text(0b0100), "1");
        assert_eq!(payinfo_text(0b1000), "2");
        assert_eq!(payinfo_text(0b11), "0");
        // A negative flag: C#'s `>>` on `int` is arithmetic, as Rust's is.
        assert_eq!(payinfo_text(-8), "2");
        assert_eq!(payinfo_text(i32::MIN), "0");
    }

    #[test]
    fn agent_data_answer_renders_every_account_arm_and_the_null_account() {
        // 16797-16821, 4937-4946, 5031-5035: each code's account answer, and
        // the null account's `""`, `"1970-01-01"`, `""` and `"0"`.
        let facts = AccountFacts {
            first: "Nora".to_owned(),
            last: "Present".to_owned(),
            created: 1_000_000_000,
            title: Some("Resident".to_owned()),
            flags: 0b1100,
        };
        assert_eq!(agent_data_answer(DATA_NAME, Some(&facts)), "Nora Present");
        assert_eq!(agent_data_answer(DATA_BORN, Some(&facts)), "2001-09-09");
        assert_eq!(
            agent_data_answer(DATA_ACCOUNT_TYPE, Some(&facts)),
            "Resident"
        );
        assert_eq!(agent_data_answer(DATA_PAYINFO, Some(&facts)), "3");
        assert_eq!(agent_data_answer(DATA_NAME, None), "");
        assert_eq!(agent_data_answer(DATA_BORN, None), "1970-01-01");
        assert_eq!(agent_data_answer(DATA_ACCOUNT_TYPE, None), "");
        assert_eq!(agent_data_answer(DATA_PAYINFO, None), "0");
        // A null title answers the empty string the pin's `??` does (4946).
        let untitled = AccountFacts {
            title: None,
            ..facts.clone()
        };
        assert_eq!(agent_data_answer(DATA_ACCOUNT_TYPE, Some(&untitled)), "");
        // The codes that never leave the frame, and any unknown one, answer the
        // empty string the pin's default does (16819-16821).
        assert_eq!(agent_data_answer(DATA_ONLINE, Some(&facts)), "");
        assert_eq!(agent_data_answer(DATA_RATING, Some(&facts)), "");
        assert_eq!(agent_data_answer(5, Some(&facts)), "");
        assert_eq!(agent_data_answer(11001, Some(&facts)), "Resident");
    }
}
