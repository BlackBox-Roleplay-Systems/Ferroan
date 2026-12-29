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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (execExpDeltaRequests 1312-1571: the `changed` and `sendExperienceLists`
//       dictionaries 1318-1319, `sentAllowedFull` 1323, the idle flush's store
//       loop 1336-1342 and reply loop 1344-1347, the `IsActive` skip
//       1359-1361, the request's reads 1363-1372, the loop recheck and its
//       alert 1376-1382, the owner walk 1384-1405, the key add 1407-1438, the
//       key remove 1440-1458, the allowed add 1460-1491, the allowed remove
//       1493-1511, the blocked add 1516-1547 and the blocked remove
//       1549-1567; SendEstateExperienceLists 1302-1310, the flush's one reply)
//   Source/OpenSim.Framework/EstateSettings.cs
//     (AddAllowedExperience 482-489, RemoveAllowedExperience 491-495,
//       KeyExperiencesCount 497-500, AddKeyExperience 502-509,
//       RemoveKeyExperience 511-515, BlockedExperiencesCount 517-520,
//       AddBlockedExperience 522-530 with the reused cap's comment at 526-529
//       and RemoveBlockedExperience 532-536: the three add methods' zero-id and
//       duplicate skips, the three removes' first-occurrence-and-silent-miss,
//       and the three count methods the caps read)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate Experience delta's frame half (Q720): the six branches the pin's
//! **second** estate delta worker runs, against the live
//! [`crate::region_info::EstateInfo`], in its own file per the busy-file rule
//! the row binds and the way Q795c split this file's `impl Scene` banner groups
//! into `frame/scene_<area>.rs`.
//!
//! The pin's worker is `execExpDeltaRequests`
//! (`EstateManagementModule.cs` 1312–1571), which shares nothing with the
//! access worker but the `EstateSettings` objects it mutates: its own queue
//! (1279), its own running flag and lock (1268–1269), its own `changed` and
//! `sendExperienceLists` dictionaries (1318–1319) and its own idle flush
//! (1334–1356). Its six branches are the three lists' add and remove pairs, run
//! in one pass over one request in the order 1407 (key add), 1440 (key remove),
//! 1460 (allowed add), 1493 (allowed remove), 1516 (blocked add), 1549 (blocked
//! remove), and one request can carry any of the six bits.
//!
//! What the gate has already answered before this runs: the outer gate
//! (`LLClientView.cs` 11157, `CanIssueEstateCommand(agentId, false)`), the loop
//! recheck (1376–1382) and the fan-out facts (1369, 1384–1405). What is left
//! here reads and writes the model: the three caps (1409, 1462, 1518), the one
//! `sentAllowedFull` flag the whole worker run shares (1323), the three list
//! methods' own zero and duplicate skips (`EstateSettings.cs` 482–489,
//! 502–509, 522–530) and the three removes' silent miss (491–495, 511–515,
//! 532–536).
//!
//! Two things are **recorded** here and not run, because the pin records them
//! and runs them at its 500 ms idle flush (1329, 1334–1356): the
//! `changed[thisEstateID]` entry (1433, 1454, 1486, 1507, 1542, 1563) that makes
//! it store the row at 1339 — Q723's door, admitted by
//! [`Scene::experience_flush_due`] — and the `sendExperienceLists[remote_client]`
//! entry (1436, 1457, 1489, 1510, 1545, 1566) that makes it answer the three
//! lists at 1344–1345 with the invoice the client last named. Both live on
//! [`ExperienceBatch`], and the frame's tick is the timeout.
//!
//! There is no owner drop here, unlike the access delta's (816–817): the estate
//! owner is a manager of its own estate like any other, so a delta naming it
//! commits. There is no parcel mirror either — no parcel edit reads an
//! Experience list — and no store row of this region's own is written here:
//! the pin's flush persists the changed settings (1339) and Ferroan admits one
//! write through the region's estate writer, off this thread.
//!
//! Nor is the fan-out: the per-estate loops (1419–1430, 1442–1451,
//! 1472–1483, 1495–1504, 1528–1539, 1551–1560) would run with the same two ops
//! per estate as the access worker's, and [`EstateBranchSends::ran_add`] and
//! [`EstateBranchSends::ran_remove`] say whether each would run. The region's
//! fan-out worker applies them store-side, one bounded write per touched
//! estate, as Q719 does for the access delta.

use super::*;

use crate::estate::{
    ESTATE_EXPERIENCE_LIMIT, EXPERIENCE_ALLOWED_FULL_ALERT, EXPERIENCE_BLOCKED_FULL_ALERT,
    EstateBranchSends, EstateExperienceCircuit, EstateExperienceListDelta,
};

/// Which of the estate's three Experience lists one branch acts on (Q720).
/// The three share one cap constant and one `sentAllowedFull` flag and differ
/// in nothing else but the list, the add bit and the remove bit, so one
/// function runs all six branches and this says which.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExperienceList {
    /// `l_KeyExperiences` (`EstateSettings.cs` 289–295), the "trusted" list
    /// the viewer's layout calls it (6577). Bits 4 and 8 (1407, 1440).
    Key,
    /// `l_AllowedExperiences` (281–287). Bits 16 and 32 (1460, 1493).
    Allowed,
    /// `l_BlockedExperiences` (297–305), the block-wins tier of the admission
    /// ladder. Bits 64 and 128 (1516, 1549).
    Blocked,
}

impl ExperienceList {
    /// The list's own count, its cap and its full-list alert, read off the live
    /// model. The cap is the one constant for all three: the pin's
    /// `AddBlockedExperience` reuses the allowed limit
    /// (`EstateSettings.cs` 526–529) and its worker tests `AllowedExperiences`
    /// against the blocked count too (1518, 1534).
    fn shape(self, estate: &crate::region_info::EstateInfo) -> (usize, usize, &'static str) {
        match self {
            Self::Key => (
                estate.key_experiences.len(),
                ESTATE_EXPERIENCE_LIMIT,
                EXPERIENCE_ALLOWED_FULL_ALERT,
            ),
            Self::Allowed => (
                estate.allowed_experiences.len(),
                ESTATE_EXPERIENCE_LIMIT,
                EXPERIENCE_ALLOWED_FULL_ALERT,
            ),
            Self::Blocked => (
                estate.blocked_experiences.len(),
                ESTATE_EXPERIENCE_LIMIT,
                EXPERIENCE_BLOCKED_FULL_ALERT,
            ),
        }
    }

    /// The list itself, mutable, for the two arms' ops.
    fn list(self, estate: &mut crate::region_info::EstateInfo) -> &mut Vec<Uuid> {
        match self {
            Self::Key => &mut estate.key_experiences,
            Self::Allowed => &mut estate.allowed_experiences,
            Self::Blocked => &mut estate.blocked_experiences,
        }
    }
}

/// How many distinct `(agent, circuit)` pairs one batch may hold an owed reply
/// for (Q720), reported as
/// [`estate.experience-replies`](../../../../docs/limits/estate.experience-replies.md).
///
/// One entry is one client owed the flush's `setexperience`, so a client
/// contributes one and not one per request: the pin's `sendExperienceLists` is
/// keyed by the client object (`EstateManagementModule.cs` 1319 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and every branch overwrites the
/// entry it finds (1436, 1457, 1489, 1510, 1545, 1566). Neither the pin nor this
/// batch bounded it before the bound went in: the batch is cleared only at the
/// flush, the flush runs at the first frame tick past its 500 ms deadline, and
/// every admitted request pushes that deadline out (1328–1329), so a frame that
/// stops answering — or a burst arriving from enough distinct connections —
/// holds entries for the life of the region.
///
/// Four thousand ninety-six, the count `region.experience-permission-cache`
/// keeps for the region's distinct agents and the figure `estate.list-rows`
/// gives one stored id list. A region's agents are a hundred by default —
/// `RegionInfo.cs` 698, `AgentCapacity = config.GetInt("MaxAgents", 100)` — and
/// one agent holds a second entry only by replacing its session or its circuit
/// inside one burst, so no region reaches this and a hit on it reads as a frame
/// that is not answering rather than as a busy one.
///
/// The entry past the bound is refused and not evicted: every entry the list
/// holds is a live owed reply and none is expired or stale, and the clients
/// already listed are still answered when the flush runs, so the refusal costs
/// the newest viewer its reply and not the run's.
pub(super) const MAX_EXPERIENCE_REPLIES: usize = 4096;

/// What one worker run of the pin's estate Experience delta has owed at its idle
/// flush and not yet run (Q720), held on the frame between two deltas.
///
/// The pin's `execExpDeltaRequests` (`EstateManagementModule.cs` 1312–1571 at
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) is a thread-pool task the
/// first request of a burst starts (1281–1299) and a 500 ms `TryTake` that comes
/// back empty ends (1329, 1352–1355). Its six branches run per request and
/// mutate the live `EstateSettings` there and then, but it **records** two
/// things and runs them at the timeout: the estates whose settings moved (1318,
/// stored at 1338–1339) and the clients owed a reply, each with the invoice it
/// last named (1319, answered at 1344–1345 by `SendEstateExperienceLists`
/// 1305–1310, which reads the three lists **at send time**). It shares one
/// `sentAllowedFull` across the whole run (1323) and never resets it inside the
/// loop, so a burst that finds two lists full alerts once and not twice.
///
/// Ferroan holds no worker thread of its own: the frame's loop is the worker and
/// [`Scene::experience_flush_due`] is the timeout. So the branches still run per
/// request against the live model and the alerts still go out inline (1380,
/// 1414, 1467, 1523), but the store and the reply wait here. A burst of two
/// requests from one client stores once and answers once, with both edits and
/// with the second request's invoice — which is what the pin does and what
/// answering each request as it arrives cannot do, because the first reply would
/// carry an intermediate snapshot under the first invoice.
#[derive(Default)]
pub(super) struct ExperienceBatch {
    /// The pin's `changed` dictionary (1318), which is what makes its flush
    /// store at 1339. It is keyed by estate id there because the worker's
    /// `doOtherEstates` walk (1384–1405) mutates the owner's **other** estates
    /// and puts each in the same dictionary (1424, 1477, 1533); this frame holds
    /// one estate and its walk is the region's fan-out worker's (Q719), so the
    /// only key this dictionary can take is this estate's id, and one flag says
    /// it. The pin stores one settings object per key and Ferroan admits one row
    /// per flag, which is the same count.
    store_pending: bool,
    /// The three Experience lists `(key, allowed, blocked)` as they stood when
    /// this batch last marked the estate changed, and what the flush stores —
    /// not what the live model holds when the flush runs (Q720). The pin's
    /// `changed` dictionary is given the settings object the branches edited
    /// (1433, 1454, 1486, 1507, 1542, 1563) and stores that object (1339), so an
    /// incoming estate update replacing `Scene.RegionInfo.EstateSettings` between
    /// the last delta and the flush cannot take the accepted edit out of what is
    /// stored. Ferroan holds no object, so it holds the three lists the branches
    /// edited. `None` is a batch that marked nothing.
    ///
    /// Each list is bounded where it comes from, at a stated figure and not by
    /// argument about provenance. The add branches refuse past
    /// `ESTATE_EXPERIENCE_LIMIT` — 8 ids, the pin's 1409, 1462 and 1518, under
    /// [`estate.max-experiences`](../../../../docs/limits/estate.max-experiences.md)
    /// — so one run's own additions cannot grow them. The only path that puts
    /// more than those 8 into a list is the store's, and
    /// [`estate.list-rows`](../../../../docs/limits/estate.list-rows.md) bounds
    /// it at **4096 ids a list** and refuses a longer row rather than truncating
    /// it: every read fetches `LIST_ROWS + 1` and refuses past the cap
    /// (`crates/ferroan-scene/src/estate_store.rs`, SQLite, MySQL and PostgreSQL
    /// alike) and every write runs the same test over all seven lists before it
    /// reaches the driver. So **4096 is the figure these three lists inherit**
    /// and the one this copy is bounded by, enforced in that module and not
    /// here: the retained triple is three lists' worth of at most 4096 ids, and
    /// the only writers of the live model's three lists are `Default` (empty,
    /// `crates/ferroan-scene/src/region_info.rs` 545-549), `EstateInfo::from_stored`
    /// (the store's own row, `:589`, bounded on load) and the three add branches
    /// above.
    ///
    /// One batch holds **one** such triple — this field is an `Option` assigned
    /// and never appended, so a changed delta refreshes it and drops the one it
    /// replaced — and the retained bytes are therefore three lists' worth and not
    /// one per request. The fan-out worker does not enlarge them either: it reads
    /// and writes stored rows
    /// (`crates/ferroan-region/src/estate_fanout.rs`) and never the live model,
    /// and `estate_row_for_write` overlays the model **onto** a row for the
    /// store (`crates/ferroan-scene/src/estate_write.rs`), never a row back into
    /// the model.
    retained: Option<(Vec<Uuid>, Vec<Uuid>, Vec<Uuid>)>,
    /// The pin's `sendExperienceLists` dictionary (1319): the invoice each
    /// client last named, in the order the clients first asked. The pin's entry
    /// is overwritten and never appended (1436, 1457, 1489, 1510, 1545, 1566),
    /// so a client in the burst answers once and with its latest invoice; a
    /// dictionary with no removal enumerates in insertion order, as this `Vec`
    /// does.
    ///
    /// Each entry is `(agent, circuit, invoice)` and the whole circuit is part
    /// of the key, because the pin's key is the **client object** and not the
    /// agent (`Dictionary<IClientAPI, UUID>`, 1319): an agent whose session was
    /// replaced inside the burst is two clients there and two replies, and an
    /// agent-keyed key would let the second overwrite the first's entry and
    /// answer the replacement under the old invoice. The circuit is the session
    /// **and** the generation, for the reason [`EstateExperienceCircuit`]'s
    /// document names: a replayed admission can keep the session and replace the
    /// circuit, and a session-only key would coalesce the two into one entry and
    /// answer the replacement under the retired circuit's invoice. The flush
    /// re-reads the circuit before it sends, so an entry whose circuit is no
    /// longer current is dropped there rather than answered on whichever feed
    /// holds the agent.
    ///
    /// The list is bounded at [`MAX_EXPERIENCE_REPLIES`] entries, reported as
    /// [`estate.experience-replies`](../../../../docs/limits/estate.experience-replies.md)
    /// (AGENTS.md §6, which asks for a bound on every retained set and a readout
    /// for every hit): the pin's dictionary caps nothing and is cleared only at
    /// its flush, and so is this, whose deadline every admitted request pushes
    /// out. One entry is one client and not one request, so the count is of
    /// distinct `(agent, circuit)` pairs.
    replies: Vec<(Uuid, EstateExperienceCircuit, Uuid)>,
    /// The pin's `sentAllowedFull` (1323): at most one full-list alert for the
    /// whole run, and gone when the run ends.
    sent_full: bool,
    /// The 500 ms `TryTake` (1329), restarted by every request the branches
    /// ran. `None` is the idle worker — no run in flight — and a flush with no
    /// deadline does nothing.
    deadline: Option<Instant>,
}

impl ExperienceBatch {
    /// The pin's idle interval: the 500 ms `TryTake` at 1329 waits for the next
    /// request before it runs the flush at 1334–1356.
    pub(super) const IDLE: Duration = Duration::from_millis(500);

    /// One request reached the branches: restart the pin's wait, as `TryTake`
    /// (1328–1329) waits its interval from the moment it is called and so every
    /// item it takes pushes the flush out by the same interval.
    fn touch(&mut self, now: Instant) {
        self.deadline = Some(now + Self::IDLE);
    }

    /// The pin's `sendExperienceLists[remote_client] = invoice` (1436, 1457,
    /// 1489, 1510, 1545, 1566): a client already in the burst takes the
    /// **latest** invoice and keeps the place it first asked in, so the flush
    /// answers it once (1344–1345) and not once per request.
    ///
    /// The lookup is by agent **and** circuit, the two halves of the pin's
    /// `remote_client` key: a second circuit of the same agent inside one burst
    /// — a second session, or a replayed admission that kept the session and
    /// replaced the circuit — is a different client there, gets its own entry
    /// and is answered with its own invoice, and overwrites nothing the first
    /// circuit asked for.
    ///
    /// A client already listed overwrites and reports nothing: the bound counts
    /// **entries** and not requests, so the flood this guards against is one
    /// arriving from enough distinct connections and not one arriving fast from
    /// one. Past [`MAX_EXPERIENCE_REPLIES`] the fresh entry is refused and
    /// reported, and the entries already listed stand — the flush still answers
    /// them, so what the refusal costs is the newest viewer's reply and not the
    /// run's.
    fn queue_reply(&mut self, agent: Uuid, circuit: EstateExperienceCircuit, invoice: Uuid) {
        if let Some(entry) = self
            .replies
            .iter_mut()
            .find(|(seated, seated_circuit, _)| *seated == agent && *seated_circuit == circuit)
        {
            entry.2 = invoice;
            return;
        }
        if self.replies.len() >= MAX_EXPERIENCE_REPLIES {
            // AGENTS.md §6: a retained set sized from outside carries a bound and
            // a readout, and the readout is the only place a refused reply shows.
            // The observed value is the count the list would have reached, as the
            // sibling estate caps report theirs.
            ferroan_diag::refuse(
                ferroan_diag::ESTATE_EXPERIENCE_REPLIES,
                ferroan_diag::Kind::Hard,
                MAX_EXPERIENCE_REPLIES as u64,
                (MAX_EXPERIENCE_REPLIES + 1) as u64,
                "estate",
            );
            return;
        }
        self.replies.push((agent, circuit, invoice));
    }

    /// How many replies the batch owes, for the bound's own witness — the same
    /// shape `ExperienceDoor::in_flight` is in the region, and for the same
    /// reason: a count nothing else reads cannot be told from a bound that never
    /// fires.
    #[cfg(test)]
    pub(super) fn pending_replies(&self) -> usize {
        self.replies.len()
    }
}

impl Scene {
    /// The pin's worker's two **dequeue-time** questions over one posted request
    /// (Q720), asked here and not only where the region answered them at
    /// ingress. The pin's queue is a queue of its own and so is this frame's
    /// request channel, and a request that waited in either long enough can meet
    /// a client that has gone or a requester that has lost the rights; the pin
    /// asks both at dequeue (`EstateManagementModule.cs` 1359–1360 and
    /// 1376–1382 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and so
    /// does this.
    ///
    /// `None` is the request that passes: run
    /// [`Self::estate_experience_delta`]. `Some(verdict)` discards it, and the
    /// verdict carries no branch flag and no fan-out facts, so the region's
    /// worker walks nothing and the store admission never happens — the pin's
    /// `continue` leaves its batch alone the same way.
    ///
    /// A frame with no door installed runs the pre-Q720 shape and answers `None`
    /// for every request, which is what a bare scene's tests and the
    /// recorded-row replay run.
    ///
    /// The second question is asked **only** where the gate's payload carries no
    /// alert of its own. The region's staff gate runs the same recheck at
    /// ingress and raises the same sentence there (1380, through
    /// `StaffGate::estate_experience_delta`), so a request that failed both
    /// would send it twice where the pin sends it once. A request that arrives
    /// carrying the alert has already been refused once, and the pin's own
    /// answer for such a request is the alert and nothing else.
    pub(super) fn estate_experience_gate(
        &mut self,
        agent: Uuid,
        circuit: EstateExperienceCircuit,
        send: &crate::estate::EstateExperienceDeltaSend,
    ) -> Option<crate::estate::EstateExperienceVerdict> {
        let door = self.experience_door.as_ref()?;
        if !door.circuit_current(agent, circuit) {
            // 1359–1360: `remote_client = req.remote_client; if
            // (!remote_client.IsActive) continue;`. The client went while the
            // request waited, and the pin discards it without a word — no
            // branch, no alert, no reply and no store — so the next request in
            // the batch is the one that reaches the flush.
            //
            // The question names the **circuit** and not only the agent, because
            // 1359 tests the object the request carries (1271–1277) and not the
            // agent's presence: an agent that logged out and back in inside the
            // wait has a live session and a dead client, and the pin discards. An
            // agent-keyed answer would say yes to the replacement and apply the
            // old request to it, editing the lists the new session never asked
            // for and then answering the new connection under the old invoice.
            //
            // And the circuit is the session **and** the generation, because a
            // replayed admission can preserve the Presence session id while
            // replacing the circuit (Q720's review): the row the region holds
            // then names the same session under a generation the retired
            // circuit never had, and a session-only answer would let the
            // retired circuit's queued edit through onto its replacement.
            return Some(self.experience_discarded());
        }
        if send.alert.is_some() {
            // The gate's own refusal, already on its way to the viewer's feed.
            return None;
        }
        // 1376–1382: the recheck, whose failure sends
        // `Method EstateAccess Failed, you don't have permissions` and then the
        // same `continue`. The sentence is the region's constant and this crate
        // holds no copy of it, so the door carries it.
        let text = door.lost_rights_alert(agent)?;
        self.send(&agent, AvatarPacket::Alert(text.to_owned()));
        Some(self.experience_discarded())
    }

    /// The verdict a discarded request answers: this estate's id and owner, read
    /// from the live model, with no branch flag and no fan-out facts. The
    /// region's worker returns at its `verdict.fan_out` test
    /// (`estate_fanout.rs`'s `fan_out_experiences`), so nothing is walked, and
    /// the two ids are here rather than nil so a future consumer of the verdict
    /// reads this estate and not a zero.
    fn experience_discarded(&self) -> crate::estate::EstateExperienceVerdict {
        crate::estate::EstateExperienceVerdict {
            fan_out: None,
            key_add: false,
            key_remove: false,
            allowed_add: false,
            allowed_remove: false,
            blocked_add: false,
            blocked_remove: false,
            estate_id: self.region_info.estate.estate_id,
            owner: self.region_info.estate.owner,
        }
    }

    /// One `estateexperiencedelta` delta's whole frame half (Q720): the three
    /// Experience list branches in the pin's worker's own order and the alerts
    /// they raise, which the pin sends inline (1380, 1414, 1467, 1523) and so
    /// does this, and the two things the pin **records** for its idle flush — the
    /// store (1318, stored at 1338–1339) and the reply carrying this request's
    /// invoice (1319, 1436) — answering the
    /// [`crate::estate::EstateExperienceVerdict`] the region's fan-out worker
    /// walks with.
    ///
    /// This is the arm's body and lives here and not in `frame.rs` for the
    /// reason the row binds that file to declarations and call sites: the
    /// recorded-row replay in `frame/tests/estate_experiences.rs` runs **this**
    /// method and not a copy of it, so the replay cannot drift from the arm and
    /// a mutation in either reddens the other. What runs here and what waits for
    /// [`Self::experience_flush_due`] is the pin's own split of its worker: the
    /// branches and their alerts are per request, the store and the reply are per
    /// worker run.
    ///
    /// One reply per client per run and not one per request: the flush's
    /// dictionary holds one invoice per client (1319, 1436) and the viewer
    /// replaces all three lists from that one packet (`LLClientView.cs`
    /// 6576–6579), so a delta carrying a key bit and an allowed bit answers once
    /// with both lists as they now stand, and two deltas from one client inside
    /// one interval answer once with both edits and the later invoice. The
    /// pin's `sentAllowedFull` (1323) is shared by all three add branches of one
    /// request **and by every request in the run**, and never reset inside the
    /// loop, so at most one full-list alert rides in `alerts` across a burst.
    /// That per-worker-run scope is the one the three id caps record as a
    /// divergence (docs/found/Q617.md, Q618, Q619); the batch gives it back.
    pub(super) fn estate_experience_delta(
        &mut self,
        agent: Uuid,
        circuit: EstateExperienceCircuit,
        send: &crate::estate::EstateExperienceDeltaSend,
    ) -> crate::estate::EstateExperienceVerdict {
        // `queued` cannot be true without a payload and every payload carries
        // the request's one invoice, so the flush's reply echoes it (6573).
        let invoice = send.invoice();
        let mut alerts = Vec::new();
        let mut queued = false;
        // The fan-out flags (Q719's shape, Q720's worker): each branch answers
        // whether its `doOtherEstates` loop would run for the owner's other
        // estates (1384–1405, then 1419, 1442, 1472, 1495, 1528, 1551), and the
        // verdict below carries the six for the region's fan-out worker.
        let mut key_add = false;
        let mut key_remove = false;
        let mut allowed_add = false;
        let mut allowed_remove = false;
        let mut blocked_add = false;
        let mut blocked_remove = false;
        // Q723: the pin's `changed` dictionary (1318), which is what makes its
        // flush store at 1339. It is a different flag from the reply's — a delta
        // carrying bit 1024 changes the three lists and stores the row while
        // queuing no packet, and a branch that alerted a full list changes
        // nothing and stores nothing — so each branch answers it separately.
        // There is no manager gate's own flag here: the experience delta has no
        // owner-only gate (1281–1299 has no counterpart of 1202–1262).
        let mut estate_changed = false;
        // The pin's `sentAllowedFull` (1323) is one flag for the whole worker
        // run and not for one request, so it lives on the batch and is read here
        // and written back after the three branches: a local borrowed out of
        // `self` cannot outlive the `&mut self` the branches take.
        let mut sent_full = self.experience_batch.sent_full;
        if let Some(key) = &send.key {
            let sends = self.estate_experience_list_delta(key, ExperienceList::Key, &mut sent_full);
            alerts.extend(sends.alerts);
            queued |= sends.queued;
            key_add = sends.ran_add;
            key_remove = sends.ran_remove;
            estate_changed |= sends.changed;
        }
        if let Some(allowed) = &send.allowed {
            let sends =
                self.estate_experience_list_delta(allowed, ExperienceList::Allowed, &mut sent_full);
            alerts.extend(sends.alerts);
            queued |= sends.queued;
            allowed_add = sends.ran_add;
            allowed_remove = sends.ran_remove;
            estate_changed |= sends.changed;
        }
        if let Some(blocked) = &send.blocked {
            let sends =
                self.estate_experience_list_delta(blocked, ExperienceList::Blocked, &mut sent_full);
            alerts.extend(sends.alerts);
            queued |= sends.queued;
            blocked_add = sends.ran_add;
            blocked_remove = sends.ran_remove;
            estate_changed |= sends.changed;
        }
        self.experience_batch.sent_full = sent_full;
        for text in &alerts {
            self.send(&agent, AvatarPacket::Alert(text.clone()));
        }
        if let Some(text) = &send.alert {
            self.send(&agent, AvatarPacket::Alert(text.clone()));
        }
        // The `setexperience` reply the flush owes (1344–1345) is **recorded**
        // and not sent, with this request's invoice taking the place of any the
        // same client named earlier in the run (1436, 1457, 1489, 1510, 1545,
        // 1566). `queued` cannot be true without an invoice, and every payload
        // carries the request's one.
        if let Some(invoice) = queued.then_some(invoice).flatten() {
            // Keyed by agent **and** circuit, as the pin's dictionary is keyed by
            // the client object (1319): two circuits of one agent inside one
            // burst — two sessions, or a replayed admission that kept the
            // session and replaced the circuit — are two entries and not one,
            // and neither answers the other's invoice. The flush asks each
            // entry's own circuit again before it sends (1344–1345), so the
            // retired circuit's entry is dropped there and the live one is
            // answered alone: two clients at 1319, one reply on the wire that a
            // viewer can still read.
            // `a_replaced_circuit_of_one_agent_gets_its_own_reply_and_answers_alone`
            // reads both halves off the viewer's feed, and a key that compared
            // the session alone folds the two into one entry - which the flush
            // then drops - and answers nobody.
            self.experience_batch.queue_reply(agent, circuit, invoice);
        }
        // Q720: the fan-out facts carry the administrator flag the gate computed
        // where the circuit answered the packet, and the region's worker filters
        // every estate it walks with that copy — `estate_fanout.rs`'s
        // `walk_eligible`, which is 1400's condition. The pin reads the flag at
        // dequeue (1376) and filters with the value it read there, so the flag is
        // re-asked here, at consumption, and the copy overwritten before the
        // verdict takes it. A requester who lost the flag inside the idle
        // interval but still manages this estate then walks only the estates they
        // manage or own, and not every estate the owner holds. A frame with no
        // door installed never asks and keeps the ingress flag, as
        // [`crate::estate::EstateExperienceDoor`]'s document names.
        let mut fan_out = send.fan_out.clone();
        if let Some(door) = self.experience_door.as_ref()
            && let Some(facts) = fan_out.as_mut()
        {
            facts.is_admin = door.is_administrator(agent);
        }
        // The verdict: the pin reads this estate's id and owner before its loops
        // (1372, 1387) and walks the owner's other estates from the store, so
        // the worker re-reads nothing the frame holds. The estate reads come
        // from the live model after the branches ran — the pin's precede its
        // loops but follow nothing the loops write. There is no stamp: an
        // Experience list holds ids and no timestamps, so unlike the access
        // verdict this carries no `now`.
        let verdict = crate::estate::EstateExperienceVerdict {
            fan_out,
            key_add,
            key_remove,
            allowed_add,
            allowed_remove,
            blocked_add,
            blocked_remove,
            estate_id: self.region_info.estate.estate_id,
            owner: self.region_info.estate.owner,
        };
        // Q723: the flush's store (1339) is **recorded** and not admitted here.
        // The pin's dictionary holds the changed settings objects and its flush
        // stores them (1338–1339) and raises `TriggerEstateInfoChange` once
        // after the loop (1341); the raiser rides the job the flush admits, so
        // the region's writer raises it after the store lands and not on this
        // thread. Without it a second region serving this estate keeps the lists
        // it loaded and writes them back on its next estate edit
        // (`EstateModule.cs` 206-214 through `EstateConnector.cs` 109-128).
        if estate_changed {
            self.experience_batch.store_pending = true;
            // Q720: the pin's dictionary is given the object the branches edited
            // (1433, 1454, 1486, 1507, 1542, 1563) and stores **that object** at
            // 1339, so an incoming estate update replacing the model between this
            // delta and the flush cannot take the accepted edit out of what is
            // stored. Ferroan holds no object, so it holds the three lists the
            // branches left on the model. Refreshed at every changed delta of the
            // run, which is the same accumulation a reference to the live object
            // gives: the last one wins.
            let estate = &self.region_info.estate;
            self.experience_batch.retained = Some((
                estate.key_experiences.clone(),
                estate.allowed_experiences.clone(),
                estate.blocked_experiences.clone(),
            ));
        }
        // The pin's wait restarts on every request the branches ran (1328–1329),
        // whether or not that request left anything owed: a cap refusal sets no
        // `changed` entry and queues no reply, and still restarts the timer and
        // takes its run's `sentAllowedFull` with it.
        self.experience_batch.touch(Instant::now());
        verdict
    }

    /// The pin's idle flush (1334–1356): the stores the batch recorded, then the
    /// replies it recorded, in that order, at the first frame past the batch's
    /// 500 ms deadline. The frame's loop calls this from its tick, which is the
    /// stand-in the pin's `TryTake` timeout gets here, as the appearance, freeze,
    /// nav-poll and parcel-info deadlines above are.
    ///
    /// The reply is built from the live model **now** and not when it was
    /// recorded, because that is what `SendEstateExperienceLists` does (1305–
    /// 1310 reads `Scene.RegionInfo.EstateSettings` at send time) and it is the
    /// whole of the fix: a burst of a key add and an allowed add from one client
    /// answers once, with both edits and with the second request's invoice,
    /// where answering each request as it arrives would put an intermediate
    /// snapshot on the wire under the first invoice. The three lists travel in
    /// the viewer's own order — blocked, then key, then allowed
    /// (`LLClientView.cs` 6577, 6598–6614), the counts at blocks 2, 3 and 4 and
    /// the estate id at block 0 (6589–6594) — and the pin sends no more than one
    /// packet at any list length (6580–6582: `5 + numberIDs` blocks, no
    /// batching), so this is one packet per client too.
    ///
    /// The run ends here whatever the batch holds, and the taken batch is the
    /// pin's three dictionaries cleared at 1347–1349 with `sentAllowedFull` gone
    /// from them: the next request starts a fresh run, as 1354–1355 does when the
    /// queue is empty at the timeout. The pin's other exit at the timeout — the
    /// `continue` at 1352–1353, which keeps `sentAllowedFull` when the queue is
    /// **not** empty — has no counterpart here and cannot: the frame drains its
    /// inbound channel before it ticks, so no request can arrive between the take
    /// below and the sends, and a request posted during the flush is the next
    /// iteration's and starts its own interval.
    pub(super) fn experience_flush_due(&mut self, now: Instant) {
        if self
            .experience_batch
            .deadline
            .is_none_or(|deadline| now < deadline)
        {
            return;
        }
        let ExperienceBatch {
            store_pending,
            retained,
            replies,
            ..
        } = std::mem::take(&mut self.experience_batch);
        if store_pending {
            // 1338–1339: the pin stores every changed settings object, and what
            // it stores is the object the branches edited (Q720) — so the flush
            // admits the three lists this run retained and not the ones the live
            // model holds now, which a reload landing inside the idle interval
            // may have replaced. `retained` is written wherever `store_pending`
            // is, in the one `if` in [`Self::estate_experience_delta`], so the
            // `None` arm is the shape's own guard and stores the live model as
            // every other estate write does. One estate here is one admission,
            // and the raiser rides the job (1341, Q720).
            match retained {
                Some(lists) => self.admit_estate_experience_write(true, lists),
                None => self.admit_estate_write(true),
            }
        }
        // The flush answers the **connection** the request arrived on and not
        // whichever connection holds the agent when the flush runs (Q720). The
        // pin's `sendExperienceLists` is keyed by the client object (1319) and
        // `SendEstateExperienceLists` stamps the packet with that object's own
        // `AgentId` and `SessionId` (`LLClientView.cs` 6571–6572 at Pin10
        // `7dbaf74dd6`), so a session replaced inside the idle interval is a
        // different client there and gets no reply to the old request's invoice.
        // Ferroan resolves a send by agent, so the same question is asked again
        // here and an entry whose circuit is no longer current is dropped. The
        // circuit is the session **and** the generation, so a replayed admission
        // that kept the session and replaced the circuit is dropped here too
        // rather than answered on the replacement's feed under the retired
        // circuit's invoice. The store above is **not** dropped with it: the
        // pin's 1339 precedes its 1344–1345 and nothing between the two reads
        // the client, so the edit this run accepted is still stored and the
        // replacement viewer is simply not answered under an invoice it never
        // sent.
        let door = self.experience_door.clone();
        for (agent, circuit, invoice) in replies {
            if let Some(door) = door.as_ref()
                && !door.circuit_current(agent, circuit)
            {
                continue;
            }
            // 1344–1345, through `SendEstateExperienceLists` 1305–1310.
            let estate = &self.region_info.estate;
            for packet in crate::estate::estate_experience_packets(
                agent,
                invoice,
                estate.estate_id,
                &estate.blocked_experiences,
                &estate.key_experiences,
                &estate.allowed_experiences,
            ) {
                self.send(&agent, AvatarPacket::EstateExperienceList(Box::new(packet)));
            }
        }
    }

    /// One Experience list's add and remove branches (Q720), against the live
    /// [`crate::region_info::EstateInfo`] the region installed at startup. The
    /// gate has already answered the outer gate (11157), the loop recheck
    /// (1376–1382) and the fan-out facts; what remains reads and writes the
    /// model, and the answer is the branch's alert, the flag that queues the
    /// flush's `setexperience` reply and the two fan-out flags
    /// (Q719's shape) — [`EstateBranchSends`].
    ///
    /// `sent_full` is the pin's `sentAllowedFull` (1323), which one worker run
    /// shares across all three add branches (1411, 1464, 1520): the first list
    /// found full alerts and the other two stay silent for the rest of the run.
    /// The caller holds it for the **run** and not for the one delta — it is
    /// [`ExperienceBatch::sent_full`], read before the three branches and written
    /// back after — so a burst that finds two lists full across two requests
    /// alerts once, as the pin does. The three id caps record their own
    /// divergence from this scope (docs/found/Q617.md for the manager cap, Q618
    /// for the ban cap, Q619 for the allow cap); this flag no longer has it.
    ///
    /// The branch reads no permission of the target's, as the allow, group and
    /// ban branches do not: only the actor's own standing matters, and the gate
    /// answered it.
    pub(super) fn estate_experience_list_delta(
        &mut self,
        delta: &EstateExperienceListDelta,
        list: ExperienceList,
        sent_full: &mut bool,
    ) -> EstateBranchSends {
        let mut alerts = Vec::new();
        let mut queued = false;
        // The fan-out flags (Q719's shape): the pin's `doOtherEstates` loops
        // sit inside the structures below, so the flags say whether each loop
        // would run for the owner's other estates — that the loop ran, not
        // that a list moved: `changed[...]` (1433, 1454, …) is written
        // whatever the two list ops stored.
        let mut ran_add = false;
        let mut ran_remove = false;
        let mut changed = false;
        let estate = &mut self.region_info.estate;
        if delta.add {
            // 1409, 1462, 1518: `KeyExperiencesCount()`,
            // `AllowedExperiencesCount()` and `BlockedExperiencesCount()`
            // against the one cap of 8.
            let (count, limit, full_alert) = list.shape(estate);
            if count >= limit {
                // The refusal is the reproduced pin cap's and reports under
                // `estate.max-experiences` as the three id caps report under
                // their own (AGENTS §6), the observed value the count the list
                // would have reached. The alert is at most one per delta, as
                // `sentAllowedFull` makes it in the pin.
                ferroan_diag::refuse(
                    ferroan_diag::ESTATE_MAX_EXPERIENCES,
                    ferroan_diag::Kind::Hard,
                    limit as u64,
                    (count + 1) as u64,
                    "estate",
                );
                if !*sent_full {
                    *sent_full = true;
                    alerts.push(full_alert.to_owned());
                }
            } else {
                // 1419, 1472, 1528: the pin's fan-out loop runs here, before
                // this estate's own op (1432, 1485, 1541) — the flag says the
                // loop ran (Q719's shape).
                ran_add = true;
                // `AddKeyExperience` (502–509), `AddAllowedExperience`
                // (482–489) and `AddBlockedExperience` (522–530): the zero id
                // and the duplicate are both skipped, silently, and the cap
                // needs no re-read — this branch's structure passed it a moment
                // ago on the same thread, and the pin's own method re-reads the
                // same count.
                let target_list = list.list(estate);
                if !delta.target.is_nil() && !target_list.contains(&delta.target) {
                    target_list.push(delta.target);
                }
                // 1433, 1486, 1542: the changed settings, written whatever the
                // add stored. Q723 stores the row 1339 marks changed, off the
                // frame thread, through the region's estate writer.
                changed = true;
                // 1435–1436, 1488–1489, 1544–1545: the queued reply, inside
                // the not-full `else` and behind `needReply` (1368) — so a
                // refused add answers nothing, as the allow branch's does.
                queued = delta.need_reply;
            }
        }
        if delta.remove {
            // 1442, 1495, 1551: the pin's fan-out loop runs here too, with no
            // refusal ahead of it — the flag says the loop ran (Q719's shape).
            ran_remove = true;
            // `RemoveKeyExperience` (511–515), `RemoveAllowedExperience`
            // (491–495) and `RemoveBlockedExperience` (532–536): `List.Remove`
            // takes the first occurrence and a miss is silent. The add's
            // duplicate rule keeps at most one, so the first is the only.
            let target_list = list.list(estate);
            if let Some(position) = target_list.iter().position(|id| *id == delta.target) {
                target_list.remove(position);
            }
            // 1454, 1507, 1563 and 1456–1457, 1509–1510, 1565–1566: the
            // changed settings and the queued reply, found or not, both behind
            // `needReply`.
            changed = true;
            queued = delta.need_reply;
        }
        EstateBranchSends {
            alerts,
            queued,
            ran_add,
            ran_remove,
            changed,
        }
    }
}
