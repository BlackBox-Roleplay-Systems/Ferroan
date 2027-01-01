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
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs.
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q484b's two requests and the name→key lookup (P4.G9.10b): the three names
//! that reach the user-account service, with the prim-wide `dataserver`
//! delivery the pin runs beside them. Every body here is
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10 `7dbaf74dd6` —
//! `llRequestUsername` 4900-4931, `llRequestDisplayName` 4889-4892 and
//! `llName2Key` 5169-5192 — and the signatures are the pinned engine's own
//! `builtins.txt` at secondlife/slua `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1`
//! (371, 363 and 321): two `key … ( key id )` and one `key llName2Key( string name )`.
//!
//! The frame thread answers all three (D39), as it answers Q484a's three, and
//! `frame.rs` holds the one dispatch arm that reaches this module, the one
//! `mod` line that declares it, the three account requests and their arms.
//!
//! # The delivery the pin runs beside them
//!
//! `PostDataserverEvent` (19538-19546) does not post to the asker alone: it
//! removes the query from the pending set to learn whether the asker is still
//! owed it and hands the answer to `PostDataserverToPrim`
//! (`PhloxEngine.cs` 2137-2163), which posts it to **every script item of the
//! asker's prim**, the asker's own copy unmarked and the others' marked
//! `answersOtherScript`. That fan-out is Q375's `notecard_fanout`, and this row
//! shares it rather than writing a second one: the two requests' event is
//! exactly what it posts, and the shape the pin's own comment at 19542-19543
//! gives for it — "the reply goes to every script in the prim that made the
//! request" — is the shape of a name answer no less than of a notecard line.
//!
//! # The account leg, and what it costs
//!
//! The presence leg is the frame's own state and answers inside the call. The
//! account leg is not: `World.UserAccountService.GetUserAccount` blocks at the
//! pin because the connector behind it does (`SynchronousRestFormsRequester`),
//! and Ferroan's frame thread does no I/O (D39). So the lookup leaves the frame
//! as a [`crate::name_requests::AccountJob`] on a bounded queue, the call
//! answers what it already owes — the two requests answer the query key with
//! the pin's 100 ms and `llName2Key` parks its reply — and the region's account
//! worker's answer comes back through `Request::AccountFetched`, which runs the
//! fan-out or answers the parked call. A job the queue refuses is answered the
//! way a missing account is answered and reports on
//! `region.account-lookup-jobs`; an answer that lands after the part is gone or
//! the script is gone finds nothing to post to and goes nowhere.
//!
//! # The cap on concurrent async calls
//!
//! The pin counts every `RunAsync` body against `MAX_ASYNC_WORKERS = 6`
//! (`PhloxExecutionScheduler.cs` 209 at Pin10) and the two requests are among
//! those bodies (`SyscallShim.cs` 4570-4580 and 4590-4600), so the scene route
//! is counted against the same cap: [`NAME_REQUEST_PLACES`] places, taken when
//! the frame accepts a lookup and given back when its answer lands, and
//! [`NAME_REQUEST_WAITING`] requests waiting for one in FIFO order past them.
//! The recording's `async-cap` section is that cap's measurement and
//! `TerrainFrame::name_request_stats` is what a replay reads it against. What
//! the cap does not do is bound concurrency the way the pin's does — the pin's
//! six workers each run a body that blocks on the connector, and this row's
//! region has one account task that runs its lookups one at a time — and the
//! difference is recorded in
//! [`NAME_REQUEST_PLACES`](crate::name_requests::NAME_REQUEST_PLACES) and in
//! `docs/found/Q484b.md` rather than left for a reader to find.
//!
//! # The two divergences this module carries
//!
//! The pin has a pending-query set (`m_PendingDataserver`, 843-851) and drops a
//! reply whose query is not in it, which is how a reset or a state change stops
//! an old answer reaching a new one. Ferroan has no such set — Q375 recorded
//! the same gap at `frame.rs` 25381-25384 — so a late account answer posts to
//! whatever scripts the prim holds when it lands. `docs/found/Q484b.md`
//! records it.
//!
//! And `llName2Key`'s split throws at the pin, for a name that is not whitespace:
//! 5172's `IsNullOrWhiteSpace` answers the zero key first, and this module's
//! handler carries the same guard. For `" . "`, `"."`, `".."` — a name whose
//! characters are all separators — `name.Trim().Split(new[] { ' ', '.' }, 2,
//! StringSplitOptions.RemoveEmptyEntries)` answers an **empty array** and 5174's
//! `parts[0]` raises `IndexOutOfRangeException`, before the body's scan and
//! before `NeedsService`'s copy at 125-126 can answer anything. This module
//! refuses the call instead, stopping the script as the pin's exception stops it;
//! the bug is recorded in `docs/tranquillity-bugs/tb408-llname2key-separator-only-name.md`.
//! The recording cannot carry it: the harness's run helper requires every script
//! to reach `Waiting` and to say every case, and one the pin faults does neither.

use super::scene_agent_data::agent_data_answer;
use super::*;

use std::sync::atomic::Ordering;

use crate::name_requests::{
    ACCOUNT_JOBS, AccountAnswer, AccountJob, AccountQuery, NAME_REQUEST_PLACES,
    NAME_REQUEST_WAITING, NamePresence,
};

/// The pause the pin's `SysReturn` leaves on the call at 4905: the query key
/// comes back a tenth of a second after the call was made, whatever the lookup
/// behind it answers. Halcyon's own hundred milliseconds, which the pin's
/// comment at 4904 names.
const NAME_REQUEST_SLEEP_MS: u32 = 100;

/// The last name `llName2Key` answers for a name with no second part (5175).
const NAME2KEY_DEFAULT_LAST: &str = "Resident";

/// `UUID.Zero.ToString()`, the answer the pin gives for a name it finds
/// neither in the region nor in the account service (5172, 5191) and the key
/// `ReturnQueryKey` hands back for an id that does not parse (4902, 19536).
const NAME_ZERO_KEY: &[u8] = b"00000000-0000-0000-0000-000000000000";

impl Scene {
    /// The Q484b dispatch: the three scene bindings of the names row that
    /// reach the account service.
    ///
    /// `frame.rs` reaches this through one arm naming the three constants, as
    /// the busy-file rule asks; every body is here. `llRequestDisplayName` is
    /// the pin's one-line delegation at 4889-4892 and shares this module's
    /// request body whole, so the two ids name one arm each and one body.
    pub(super) fn scene_name_requests(&mut self, call: &SceneCall) -> SceneAnswer {
        match call.func {
            SCENE_REQUEST_USERNAME | SCENE_REQUEST_DISPLAY_NAME => self.name_request_username(call),
            SCENE_NAME2KEY => self.name_name2key(call),
            other => SceneAnswer::Failed(
                format!("scene call {other} has no name-requests handler").into(),
            ),
        }
    }

    /// `llRequestUsername` (`LSLSystemAPI.cs` 4900-4931), and
    /// `llRequestDisplayName` (4889-4892), which is that body and nothing else.
    ///
    /// The order is the pin's, and it is the order the recording reads: the id
    /// is parsed first and an id that does not parse answers the zero key with
    /// no query and no event (4902 through `ReturnQueryKey` 19536); every other
    /// id draws a query and hands it back with the 100 ms at 4905 **before**
    /// anything is looked up, so the key is owed whatever the lookup answers;
    /// then the presence leg (4909-4913), an avatar the region holds and that
    /// is not a child agent answering its own name; then the account leg
    /// (4916-4928), whose null answer removes the query and returns into the
    /// silence at 4924-4925 — the key still owed, the event never raised.
    ///
    /// Note what the body does not test. Unlike `llGetUsername` (4896) and
    /// `llKey2Name` (4307) it never compares the parsed key with `UUID.Zero`,
    /// so the zero key draws a query, finds neither a presence nor an account
    /// and answers the key with silence.
    fn name_request_username(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(asker) = call.item else {
            return SceneAnswer::Failed(
                "llRequestUsername arrived without the script's item".into(),
            );
        };
        let owner_part = self.scene_owner_local(&call.owner);
        let Some(key) = name_request_key(call) else {
            // 4902: the parse refusal. No query is drawn, so there is nothing
            // to owe and nothing to raise.
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Key(NAME_ZERO_KEY.to_vec()),
                sleep_ms: 0,
                shout: None,
            };
        };
        let query = Uuid::new_v4();
        // 4905, and every answer below carries it: the key is owed before the
        // lookup runs, so no leg of the lookup can withhold it.
        let owed = || SceneAnswer::ValueDelayed {
            value: SceneValue::Key(query.to_string().into_bytes()),
            sleep_ms: NAME_REQUEST_SLEEP_MS,
            shout: None,
        };
        // 4909-4913: the presence leg. `SceneGraph.GetScenePresence` reads the
        // region-wide presence map (`SceneGraph.cs` 995-1013), so a child is
        // found here and then refused by the `!sp.IsChildAgent` test at 4910 —
        // the one body in Q484's six that reads the flag, and Q484a's record
        // names this row as its next consumer.
        if let Some(presence) = self.name_presence_of(key)
            && !presence.child
        {
            let name = presence.name();
            if let Some(part) = owner_part {
                self.name_fanout(part, asker, &query, &name);
            }
            return owed();
        }
        // 4916-4928: the account leg. A region with no account service answers
        // the pin's null service here — the query is removed and the body
        // returns into the silence — and so does one whose lookup the queue
        // refuses, which reports instead of being silent.
        if self.account_names.is_none() {
            return owed();
        }
        let Some(part) = owner_part else {
            // The pin still runs the lookup and then posts to nothing:
            // `PostDataserverToPrim` returns 0 at 2139 for a group that is null
            // or deleted. Skipping the job answers the same and spends no
            // request on it.
            return owed();
        };
        let job = AccountJob {
            query: AccountQuery::ByKey(key),
            scope: self.sim_geo.scope_id,
            query_id: *query.as_bytes(),
            part,
            asker,
        };
        // The cap, and the only part of the leg that is not the pin's: the
        // request takes a place under the pin's `MAX_ASYNC_WORKERS` or waits for
        // one, and the place is given back when the answer lands
        // ([`Self::account_resolved`]). Whichever it did, the call owes the key
        // now and raises no event until the answer comes.
        self.name_request_enqueue(job);
        owed()
    }

    /// The account leg's entry into the cap (Q484b, shared by Q485's two): the
    /// request takes a place or waits for one, and the waiting requests drain
    /// in FIFO order as places come back.
    ///
    /// The pin's body runs on the async lane's worker, so its cap is the worker
    /// count and the queue behind it is unbounded
    /// (`PerformAsyncCall`/`EnsureAsyncWorker` 3480-3500, `DrainAsyncQueue`
    /// 3503-3523 at Pin10). Ferroan's frame thread does no I/O (D39), so the
    /// place is what the frame holds for an outstanding lookup and the queue is
    /// [`NAME_REQUEST_WAITING`] deep, past which a request is refused on
    /// `region.name-request-places` and answered the way a missing account is:
    /// the key its 100 ms already owes and no event. The refusal is reachable
    /// and not a formality — 64 held sessions each ask once — while the pin
    /// would queue all 64.
    ///
    /// Q485's two requests' jobs enter here too, and where the queue takes one
    /// its query joins the open set (`Scene::open_agent_track`,
    /// `frame/scene_agent_data.rs`) — a job the queue refuses is not open, and
    /// [`Self::name_fill`] forgets one the worker could not take.
    pub(super) fn name_request_enqueue(&mut self, job: AccountJob) {
        if self.name_waiters.load(Ordering::Acquire) >= NAME_REQUEST_WAITING {
            let cap = (NAME_REQUEST_PLACES + NAME_REQUEST_WAITING) as u64;
            refuse(
                REGION_NAME_REQUEST_PLACES,
                Kind::Hard,
                cap,
                cap.saturating_add(1),
                "name-request",
            );
            log::warn!(
                "ferroan-scene: a name request arrived with every place held and the waiting \
                 queue full; the request keeps its key and raises no event"
            );
            return;
        }
        // The open set joins the query the queue takes, not the one the frame
        // drew: a refused job raises no event and no answer will land for it,
        // so its query is not open. Only Q485's two variants join; the other
        // two keep their recorded divergence and `open_agent_track` skips them.
        self.open_agent_track(&job);
        self.name_queue.push_back(job);
        self.name_waiters.fetch_add(1, Ordering::AcqRel);
        self.name_fill();
    }

    /// Hands as many waiting requests to the region's account worker as there
    /// are places for, which is the pin's `EnsureAsyncWorker` in the frame's own
    /// terms: a worker starts only while the cap is under, and the queue keeps
    /// the rest.
    fn name_fill(&mut self) {
        while self.name_places.load(Ordering::Acquire) < NAME_REQUEST_PLACES {
            let Some(job) = self.name_queue.pop_front() else {
                return;
            };
            self.name_waiters.fetch_sub(1, Ordering::AcqRel);
            self.name_places.fetch_add(1, Ordering::AcqRel);
            let (asker, query_id) = (job.asker, job.query_id);
            if !self.name_send(job) {
                // The worker could not take it, so no answer will come to give
                // the place back: return it here and let the next waiting
                // request run in its place, the pin's own `finally` giving its
                // slot back when a body cannot run (`DrainAsyncQueue`
                // 3516-3522 at Pin10). A Q485 job's open entry goes with it —
                // no answer will land for it to take — and the other two
                // jobs' queries never joined the set, so the take finds
                // nothing for them.
                self.name_places.fetch_sub(1, Ordering::AcqRel);
                self.open_agent_take(asker, &query_id);
            }
        }
    }

    /// One job to the region's account worker, and whether the queue took it.
    ///
    /// Both routes that leave the frame go through here, so a refusal reports on
    /// `region.account-lookup-jobs` and a closed queue logs its own line
    /// whichever one sent the job: [`Self::name_send`] for the two requests and
    /// [`Self::name_name2key`]'s fallback for `llName2Key`. The two answer a
    /// refusal differently — the requests keep the query key their 100 ms at
    /// 4905 already owes them and raise no event, and `llName2Key` answers the
    /// zero key — and that is the caller's business and not the queue's, so
    /// `caller` names the route in the log line and nothing else. A closed queue
    /// is not this bound and does not report: the limits row says so, and the
    /// frame's own hold on the receiver is what makes it rare.
    fn name_offer(&mut self, caller: &'static str, job: AccountJob) -> bool {
        match self.account_tx.try_send(job) {
            Ok(()) => true,
            Err(tokio::sync::mpsc::error::TrySendError::Full(_job)) => {
                refuse(
                    REGION_ACCOUNT_LOOKUP_JOBS,
                    Kind::Hard,
                    ACCOUNT_JOBS as u64,
                    (ACCOUNT_JOBS as u64).saturating_add(1),
                    "account-lookup",
                );
                log::warn!(
                    "ferroan-scene: an account lookup from {caller} was refused at the queue's depth; \
                     the caller answers what a missing account answers and no lookup runs"
                );
                false
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_job)) => {
                log::warn!(
                    "ferroan-scene: an account lookup from {caller} was dropped; no account worker holds the queue"
                );
                false
            }
        }
    }

    /// One job of one of the four requests to the region's account worker, and
    /// whether the queue took it.
    ///
    /// A job the queue took is counted on `NameRequestStats::entered`, the
    /// recording's `async-cap` observable, and that count is scoped to the four
    /// requests — Q484b's two and Q485's two — and not to `llName2Key`: the pin
    /// routes `llName2Key` to the service lane and not to the async lane
    /// (`Shim_llName2Key` is `Defer`, `SyscallShim.cs` 6286-6290 at Pin10), so
    /// counting its job there would mix two lanes in one number. The cap's own
    /// readout is `region.name-request-places`.
    fn name_send(&mut self, job: AccountJob) -> bool {
        if !self.name_offer("a name request", job) {
            return false;
        }
        self.name_entered.fetch_add(1, Ordering::AcqRel);
        true
    }

    /// Gives back the place a `ByKey`, `Facts` or `UserKey` lookup held, and
    /// runs the next request waiting for one.
    ///
    /// Only the four requests' lookups hold a place — Q484b's two and Q485's
    /// two: the pin routes `llName2Key` to the service lane and not to the
    /// async lane
    /// (`Shim_llName2Key` is `Defer`, `SyscallShim.cs` 6286-6290 at Pin10), so
    /// its lookup is counted against `ServiceCallThreads` there and against the
    /// bridge's one-call-in-flight rule here, which is the stricter of the two.
    fn name_place_freed(&mut self) {
        // A place the frame never took cannot be given back: a duplicate answer
        // would drive the count negative and free a place that was never held.
        let _ = self
            .name_places
            .try_update(Ordering::AcqRel, Ordering::Acquire, |held| {
                held.checked_sub(1)
            });
        self.name_fill();
    }

    /// `llName2Key` (`LSLSystemAPI.cs` 5169-5192): the name→key lookup.
    ///
    /// The whitespace guard answers the zero key with no lookup at all (5172).
    /// The split takes the first and the last part of `name.Trim()` on `' '`
    /// and `'.'`, at most two parts, empty ones dropped, and a name with no
    /// second part answers `"Resident"` as its last (5173-5175) — the probe
    /// behind those three lines is in `docs/found/Q484b.md`. A name made only
    /// of spaces and dots splits to nothing and the pin raises on it; this
    /// module refuses the call, as the module doc records.
    ///
    /// Then the in-region scan (5177-5186): every presence that is not a child
    /// agent, its two name parts equal to the split's under
    /// `StringComparison.InvariantCultureIgnoreCase`, in the pin's walk order.
    /// The first match answers and nothing else runs.
    ///
    /// Then the account fallback (5188-5191), which is the leg that leaves the
    /// frame: `GetUserAccount(scopeID, firstName, lastName)` and its
    /// `PrincipalID`, or the zero key for a null account.
    fn name_name2key(&mut self, call: &SceneCall) -> SceneAnswer {
        let Some(asker) = call.item else {
            return SceneAnswer::Failed("llName2Key arrived without the script's item".into());
        };
        let Some(raw) = call.args.texts.first() else {
            return SceneAnswer::Value(SceneValue::Key(NAME_ZERO_KEY.to_vec()));
        };
        let name = String::from_utf8_lossy(raw);
        // 5172: `string.IsNullOrWhiteSpace(name)`.
        if name.trim().is_empty() {
            return SceneAnswer::Value(SceneValue::Key(NAME_ZERO_KEY.to_vec()));
        }
        let Some((first, last)) = name_split(&name) else {
            // 5174's `parts[0]` on the empty array the pin's split answers for
            // a separator-only name: the pin raises `IndexOutOfRangeException`
            // and the script stops there. The refusal stops it here.
            return SceneAnswer::Failed(
                "llName2Key: the name holds nothing but spaces and dots, which the pin's split \
                 leaves no first part for"
                    .into(),
            );
        };
        // 5177-5186: the in-region scan, the pin's fast path.
        if let Some(found) = self.name_find_presence(&first, &last) {
            return SceneAnswer::Value(SceneValue::Key(found.to_string().into_bytes()));
        }
        // 5188-5191: the account fallback, and the one leg that leaves the
        // frame. A region with no account service answers the pin's null
        // service — the zero key — and answers it now.
        if self.account_names.is_none() {
            return SceneAnswer::Value(SceneValue::Key(NAME_ZERO_KEY.to_vec()));
        }
        let owner_part = self.scene_owner_local(&call.owner);
        // The reply the call owes is parked exactly as Q376's synchronous
        // notecard read parks one (`frame.rs` 26484-26491): the handler takes
        // the arm's sender out of the scene reply slot, so the arm has nothing
        // to answer with and the script thread waits for the worker instead of
        // for the call. At most one is parked, as Q376's is, because the
        // bridge admits one scene call at a time.
        let Some(reply) = self.scene_reply_slot.take() else {
            return SceneAnswer::Failed("llName2Key arrived without a reply to answer".into());
        };
        if self.pending_name_reply.is_some() {
            log::warn!(
                "ferroan-scene: an llName2Key account lookup is already parked; this one answers the zero key"
            );
            let _ = reply.send(SceneAnswer::Value(SceneValue::Key(NAME_ZERO_KEY.to_vec())));
            return SceneAnswer::Failed(
                "a parked llName2Key lookup has no answer of its own".into(),
            );
        }
        let job = AccountJob {
            query: AccountQuery::ByName(first, last),
            scope: self.sim_geo.scope_id,
            // `llName2Key` draws no query: the pin's body returns a value and
            // raises no event (5169-5192), so nothing carries an id.
            query_id: [0; 16],
            part: owner_part.unwrap_or(0),
            asker,
        };
        // The same queue, and the same report, as the two requests' jobs:
        // `Self::name_offer` refuses on `region.account-lookup-jobs` for either
        // route and logs a closed queue for neither, so `llName2Key`'s fallback
        // no longer answers a full queue in silence the way it did.
        if self.name_offer("llName2Key", job) {
            self.pending_name_reply = Some(reply);
            // Unreachable while the slot was taken: the arm finds nothing
            // to send. Q376's parked read answers the same way.
            SceneAnswer::Failed("a parked llName2Key lookup has no answer of its own".into())
        } else {
            let _ = reply.send(SceneAnswer::Value(SceneValue::Key(NAME_ZERO_KEY.to_vec())));
            SceneAnswer::Failed(
                "an llName2Key lookup the queue did not take has no answer of its own".into(),
            )
        }
    }

    /// The presence leg's one lookup: the frame's own facts for `key`, as
    /// [`Self::name_presence_parts`] reads them and
    /// [`crate::name_requests::NamePresence::child`] marks them. Q484b's two
    /// requests answer the name from it, Q485's `DATA_ONLINE` the child mark
    /// and Q485's `DATA_NAME` the name (16787-16796).
    pub(super) fn name_presence_of(&self, key: Uuid) -> Option<NamePresence> {
        let avatar = self.presences.get(&key)?;
        let (first, last) = self.name_presence_parts(key, avatar);
        Some(NamePresence {
            key,
            first,
            last,
            child: avatar.body.child_agent(),
        })
    }

    /// `ScenePresence.Firstname` and `.Lastname` for one presence, read the way
    /// [`Self::presence_name`] joins them: an NPC's seat look, a viewer's look,
    /// and an empty pair for a presence that carries neither.
    ///
    /// Q484a's reach answers the joined name alone, which is what its three
    /// getters need; `llName2Key` compares the two parts apart at 5182-5183, so
    /// this row reads them apart. The same split Q571b's
    /// `find_presence_by_name` runs.
    fn name_presence_parts(&self, agent: Uuid, avatar: &Avatar) -> (String, String) {
        if let Some(seat) = &avatar.npc {
            return (seat.look.first_name.clone(), seat.look.last_name.clone());
        }
        if let Some(viewer) = self.viewers.get(&agent) {
            return (
                viewer.link.look.first_name.clone(),
                viewer.link.look.last_name.clone(),
            );
        }
        (String::new(), String::new())
    }

    /// The in-region scan (5177-5186): the first non-child presence whose two
    /// name parts equal the arguments under the invariant culture's case
    /// folding, walking the presences in sorted agent-id order.
    ///
    /// The pin's `ForEachScenePresence` walks its own presence dictionary and
    /// takes the first match; Ferroan's walk order is the canonical one, as
    /// Q571b's named match records, so a duplicate name resolves to one
    /// presence on every run here. The fold is `dotnet_lower_invariant` on both
    /// sides, the tree's reading of the pin's `InvariantCultureIgnoreCase`
    /// (Q469's collision filter runs the same pair through it), and not
    /// `eq_ignore_ascii_case`, which would refuse the non-ASCII names the
    /// recording carries.
    ///
    /// Q485's `llRequestUserKey` scan (21045-21051) shares this reach for its
    /// in-region reading — the scan moves the sleep only, never what the event
    /// tells — with the pin's `OrdinalIgnoreCase` there and the invariant fold
    /// here recorded in `docs/found/Q485.md`.
    pub(super) fn name_find_presence(&self, first: &str, last: &str) -> Option<Uuid> {
        let first = crate::bot::dotnet_lower_invariant(first);
        let last = crate::bot::dotnet_lower_invariant(last);
        let mut agents: Vec<Uuid> = self.presences.keys().copied().collect();
        agents.sort_unstable();
        for agent in agents {
            let avatar = &self.presences[&agent];
            if avatar.body.child_agent() {
                continue;
            }
            let (avatar_first, avatar_last) = self.name_presence_parts(agent, avatar);
            if crate::bot::dotnet_lower_invariant(&avatar_first) == first
                && crate::bot::dotnet_lower_invariant(&avatar_last) == last
            {
                return Some(agent);
            }
        }
        None
    }

    /// The prim-wide delivery, which is Q375's fan-out under the name it
    /// carries: `PostDataserverToPrim` (`PhloxEngine.cs` 2137-2163) on the
    /// asker's prim, every script item of it in the pin's order, the asker's own
    /// copy unmarked and the others' marked. This row shares it rather than
    /// writing a second, as the dispatch asks.
    fn name_fanout(&self, part: u32, asker: Uuid, query: &Uuid, name: &str) {
        self.notecard_fanout(part, None, asker, query.as_bytes(), name);
    }

    /// The account worker's answer, on `Request::AccountFetched`.
    ///
    /// The `ByKey` answer is the two requests' event and rides the prim-wide
    /// fan-out, or finds the part gone and posts nothing; the `ByName` answer
    /// is `llName2Key`'s parked reply and answers the key the pin's fallback
    /// would, the principal id or the zero key; the `Facts` and `UserKey`
    /// answers are Q485's two requests' events, posted on the owed-ness reading
    /// the pin's `TryRemove` gives (19538-19546): an asker the open set still
    /// holds the query for is owed it and hears its own copy unmarked, and one
    /// the set no longer holds — reset or state change since — is skipped while
    /// the prim's other scripts still hear it marked. An answer whose job the
    /// frame can no longer place is dropped, which ends the wait with the
    /// bridge's own refusal rather than a hang, as Q376's dropped reply does.
    pub(super) fn account_resolved(&mut self, job: AccountJob, answer: AccountAnswer) {
        // The place the lookup held comes back before the answer is delivered,
        // so a request waiting for it runs while the fan-out is posted and not
        // after it: the pin's worker gives its slot back in the `finally` that
        // carries the return whatever the body answered (`DrainAsyncQueue`
        // 3516-3522 at Pin10). Only the four requests' lookups hold one; see
        // [`Self::name_place_freed`].
        if matches!(
            job.query,
            AccountQuery::ByKey(_) | AccountQuery::Facts(..) | AccountQuery::UserKey(..)
        ) {
            self.name_place_freed();
        }
        match (job.query, answer) {
            (AccountQuery::ByKey(_), AccountAnswer::Name(account)) => {
                let Some((first, last)) = account else {
                    // 4917-4925: no account, so the query is owed nothing and
                    // no event is raised. The key went back at 4905 already.
                    return;
                };
                self.notecard_fanout(
                    job.part,
                    None,
                    job.asker,
                    &job.query_id,
                    &format!("{first} {last}"),
                );
            }
            (AccountQuery::ByName(..), AccountAnswer::Key(account)) => {
                let Some(reply) = self.pending_name_reply.take() else {
                    log::warn!(
                        "ferroan-scene: an llName2Key account answer came back with no parked call to answer"
                    );
                    return;
                };
                let key = account.unwrap_or_else(Uuid::nil);
                let _ = reply.send(SceneAnswer::Value(SceneValue::Key(
                    key.to_string().into_bytes(),
                )));
            }
            (AccountQuery::Facts(_, code), AccountAnswer::Facts(account)) => {
                // 19538-19546: the owed-ness reading the module doc gives. An
                // asker the open set still holds the query for is owed the
                // answer and the fan-out posts to its copy unmarked; one that
                // was reset or changed state since is skipped, and the prim's
                // other scripts still hear it marked.
                let owed = self.open_agent_take(job.asker, &job.query_id);
                let skip = if owed { None } else { Some(job.asker) };
                let text = agent_data_answer(code, account.as_ref());
                self.notecard_fanout(job.part, skip, job.asker, &job.query_id, &text);
            }
            (AccountQuery::UserKey(..), AccountAnswer::Key(account)) => {
                // 21032-21034: the principal id, or the zero key for the null
                // account, on the same owed-ness reading as the arm above.
                let owed = self.open_agent_take(job.asker, &job.query_id);
                let skip = if owed { None } else { Some(job.asker) };
                let key = account.unwrap_or_else(Uuid::nil).to_string();
                self.notecard_fanout(job.part, skip, job.asker, &job.query_id, &key);
            }
            (query, answer) => {
                // A worker that answered the wrong query. It cannot happen over
                // the region's own client, whose two forms are one trait method
                // each, so this is the wiring's bug and is logged rather than
                // answered: the parked call, if there is one, is left for the
                // answer that matches it.
                log::warn!(
                    "ferroan-scene: an account answer did not match its query ({query:?} answered {answer:?})"
                );
            }
        }
    }
}

/// The key argument the pin's `UUID.TryParse` reads at 4902, or `None` for the
/// text that does not parse. Q485's `llRequestAgentData` reads the same parse
/// at 16770, and its unparseable leg posts the empty answer the way 4902's
/// does.
///
/// The parse is OpenMetaverse's and not Rust's — the same helper Q484a's
/// `name_fact_key` runs and Q495's `llGetOwnerKey` runs before it — so the two
/// rows cannot drift on what a key is. What this one does **not** do is what
/// `name_fact_key` does: it does not refuse the zero key, because 4902 tests
/// the parse alone and the three bodies that test `key == UUID.Zero` beside it
/// (4307, 4882, 4896) are not this row's.
pub(super) fn name_request_key(call: &SceneCall) -> Option<Uuid> {
    let target = call.args.texts.first()?;
    let text = String::from_utf8_lossy(target);
    crate::objects::omv_uuid_parsed(&text)
}

/// `name.Trim().Split(new[] { ' ', '.' }, 2, StringSplitOptions.RemoveEmptyEntries)`
/// at 5173, and the `"Resident"` default at 5175.
///
/// The probe behind the three rules this carries is in `docs/found/Q484b.md`,
/// measured on .NET 10 at the pin's own runtime:
///
/// - a leading separator produces no empty first part, so `".Nora"` splits to
///   one part and answers `"Resident"` as its last;
/// - the first separator ends the first part and everything after it is the
///   second part **verbatim**, separators and inner spaces included, so
///   `"Nora A Present"` answers `"A Present"` and `"a.b.c"` answers `"b.c"`;
/// - a name with nothing but separators splits to **nothing at all**, which is
///   the array 5174's `parts[0]` raises on, and is answered as `None` here.
///
/// A tab is not a separator and stays inside the part it falls in
/// (`"Nora\tPresent"` answers one part), and the trim is the Unicode one the
/// pin's `Trim()` runs.
fn name_split(name: &str) -> Option<(String, String)> {
    let trimmed = name.trim();
    let bytes = trimmed.as_bytes();
    let mut index = 0usize;
    // The leading separators, which `RemoveEmptyEntries` drops.
    while index < bytes.len() && is_name_separator(bytes[index]) {
        index += 1;
    }
    if index >= bytes.len() {
        return None;
    }
    let first_end = index;
    while index < bytes.len() && !is_name_separator(bytes[index]) {
        index += 1;
    }
    let first = &trimmed[first_end..index];
    // The separators between the two parts, which `RemoveEmptyEntries` drops
    // too: `"Nora  Present"` and `"Nora..Present"` both answer `"Present"`.
    while index < bytes.len() && is_name_separator(bytes[index]) {
        index += 1;
    }
    if index >= bytes.len() {
        return Some((first.to_owned(), NAME2KEY_DEFAULT_LAST.to_owned()));
    }
    // `count: 2` makes the last part the remainder, separators and all.
    Some((first.to_owned(), trimmed[index..].to_owned()))
}

/// One of the two separators the pin's split names at 5173.
fn is_name_separator(byte: u8) -> bool {
    byte == b' ' || byte == b'.'
}

#[cfg(test)]
mod tests {
    //! The split's own rules, and TB408.
    //!
    //! These two are the whole of the row's coverage of `name_split`, and the
    //! gap beside them is deliberate: the `SceneAnswer::Failed` arm is straight
    //! mapping from the `None` these tests pin, but its string is mapped by no
    //! test and should not be. It is Ferroan's own text and not the pin's — the
    //! pin raising `IndexOutOfRangeException` there — so naming it in an
    //! assertion would decode the implementation's output as its own expectation.
    //! The arm is driven through a real `Scene` by the recording's replay in
    //! `tests/name_requests_scene_replay.rs`, which asserts the variant and not
    //! the text. What is asserted below is therefore the function's output and
    //! not the answer the call returns.

    use super::*;

    /// The pair the pin's `parts[0]` and `parts[1]` answer for each name, the
    /// second `"Resident"` where 5175 supplies it. The rules are the three the
    /// module doc records and the .NET 10 probe at the pin's own runtime behind
    /// them: a leading separator produces no empty first part, the first
    /// separator ends the first part and `count: 2` leaves the remainder
    /// verbatim, and the separators between the two parts are dropped.
    #[test]
    fn the_split_is_the_one_the_pin_measured() {
        let cases: [(&str, &str, &str); 10] = [
            // One part, so 5175's default answers the last.
            ("Nora", "Nora", "Resident"),
            (".Nora", "Nora", "Resident"),
            // The first separator ends the first part; the remainder is verbatim.
            ("Nora.Present", "Nora", "Present"),
            ("Nora A Present", "Nora", "A Present"),
            ("Nora Present Extra", "Nora", "Present Extra"),
            ("a.b.c", "a", "b.c"),
            // The separators between the two parts are dropped too.
            ("Nora  Present", "Nora", "Present"),
            ("Nora..Present", "Nora", "Present"),
            // The trim is the pin's `Trim()`.
            ("  Nora Present  ", "Nora", "Present"),
            // A tab is not one of the two separators at 5173, so it stays inside
            // the part it falls in and the name has no second part.
            ("Nora\tPresent", "Nora\tPresent", "Resident"),
        ];
        for (input, first, last) in cases {
            assert_eq!(
                name_split(input),
                Some((first.to_owned(), last.to_owned())),
                "`{input:?}` does not split the way the pin's 5173 splits it"
            );
        }
    }

    /// TB408, recorded at
    /// `docs/tranquillity-bugs/tb408-llname2key-separator-only-name.md`: a name
    /// made only of separators splits to **no parts at all**, so 5174's
    /// `parts[0]` raises `IndexOutOfRangeException` at the pin before the body's
    /// own scan and before `NeedsService`'s copy of the same split can answer,
    /// and the script stops there. `name_split` answers `None` for it and
    /// `name_name2key` refuses the call, which stops the script here instead.
    ///
    /// The empty and whitespace-only names are not in the list and the reason is
    /// 5172's `string.IsNullOrWhiteSpace` guard at 368-370, which answers the
    /// zero key before the split is reached: `name_split` would answer `None`
    /// for them too, and a reader of the refusal arm needs to know which of the
    /// two routes an empty name takes. The pin's recording cannot carry the
    /// separator-only case either — the harness's run helper requires every
    /// script to reach `Waiting` and to say every case, and a script the pin
    /// faults does neither — so this is the only test either side has of it.
    #[test]
    fn a_separator_only_name_has_no_first_part() {
        for input in [".", " . ", "..", ". . .", " . . "] {
            assert_eq!(
                name_split(input),
                None,
                "`{input:?}` is separator-only, and the pin's 5173 split answers \
                 no parts for it"
            );
            assert!(
                !input.trim().is_empty(),
                "`{input:?}` is whitespace-only, so 5172's guard answers it and \
                 not the refusal"
            );
        }
    }
}
