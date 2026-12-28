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
//! `sentAllowedFull` flag the three add branches share (1323), the three list
//! methods' own zero and duplicate skips (`EstateSettings.cs` 482–489,
//! 502–509, 522–530), the three removes' silent miss (491–495, 511–515,
//! 532–536), and the `changed[thisEstateID]` entry (1433, 1454, 1486, 1507,
//! 1542, 1563) that makes the flush store at 1339 — Q723's door, admitted by
//! the frame's arm once every branch has run.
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
    EstateBranchSends, EstateExperienceListDelta,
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
        send: &crate::estate::EstateExperienceDeltaSend,
    ) -> Option<crate::estate::EstateExperienceVerdict> {
        let door = self.experience_door.as_ref()?;
        if !door.session_active(agent) {
            // 1359–1360: `remote_client = req.remote_client; if
            // (!remote_client.IsActive) continue;`. The client went while the
            // request waited, and the pin discards it without a word — no
            // branch, no alert, no reply and no store — so the next request in
            // the batch is the one that reaches the flush.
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
    /// Experience list branches in the pin's worker's own order, the recheck's
    /// alert, the flush's one `setexperience` reply and the store admission, in
    /// the pin's order and answering the [`crate::estate::EstateExperienceVerdict`]
    /// the region's fan-out worker walks with.
    ///
    /// This is the arm's body and lives here and not in `frame.rs` for the
    /// reason the row binds that file to declarations and call sites: the
    /// recorded-row replay in `frame/tests/estate_experiences.rs` runs **this**
    /// method and not a copy of it, so the replay cannot drift from the arm and
    /// a mutation in either reddens the other. The pin's worker sends the
    /// recheck's alert inline (1380) and each add branch's full-list alert
    /// inline (1414, 1467, 1523) before it reaches its flush, and the flush
    /// answers the three lists with one `setexperience` each (1344–1345,
    /// `SendEstateExperienceLists` 1305–1310) — the same order on the viewer's
    /// feed, the alerts and then the reply.
    ///
    /// One reply and not three: the flush's dictionary holds one client and one
    /// invoice (1319, 1435), and the viewer replaces all three lists from that
    /// one packet (`LLClientView.cs` 6576–6579), so a delta carrying a key bit
    /// and an allowed bit answers once with both lists as they now stand. The
    /// pin's `sentAllowedFull` (1323) is shared by all three add branches and
    /// never reset inside the loop, so at most one full-list alert rides in
    /// `alerts` here — the divergence from the pin's per-worker-run scope the
    /// three id caps already record (docs/found/Q617.md, Q618, Q619).
    pub(super) fn estate_experience_delta(
        &mut self,
        agent: Uuid,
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
        let mut sent_full = false;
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
        for text in &alerts {
            self.send(&agent, AvatarPacket::Alert(text.clone()));
        }
        if let Some(text) = &send.alert {
            self.send(&agent, AvatarPacket::Alert(text.clone()));
        }
        // The `setexperience` reply the flush owes (1344–1345), built from the
        // live model after the branches ran: blocked, then key, then allowed,
        // the viewer's own order (`LLClientView.cs` 6577, 6598–6614), with the
        // three counts at blocks 2, 3 and 4 and the estate id at block 0
        // (6589–6594). `queued` cannot be true without an invoice, and every
        // payload carries the request's one. The pin sends no more than one
        // packet at any list length (6580–6582: `5 + numberIDs` blocks, no
        // batching), so this is one packet too.
        if let Some(invoice) = queued.then_some(invoice).flatten() {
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
        // The verdict: the pin reads this estate's id and owner before its loops
        // (1372, 1387) and walks the owner's other estates from the store, so
        // the worker re-reads nothing the frame holds. The estate reads come
        // from the live model after the branches ran — the pin's precede its
        // loops but follow nothing the loops write. There is no stamp: an
        // Experience list holds ids and no timestamps, so unlike the access
        // verdict this carries no `now`.
        let verdict = crate::estate::EstateExperienceVerdict {
            fan_out: send.fan_out.clone(),
            key_add,
            key_remove,
            allowed_add,
            allowed_remove,
            blocked_add,
            blocked_remove,
            estate_id: self.region_info.estate.estate_id,
            owner: self.region_info.estate.owner,
        };
        // Q723: the flush's store (1339), as an admission onto the region's
        // estate writer, and after the sends for the reason the access arm's is:
        // the row is built from the live model, every branch of it has to have
        // run first, and the sends read the model and not the store. The pin
        // stores before it sends (1336–1345) and the two orderings cannot be
        // told apart on the wire — the reply carries the lists, not the store —
        // but the store is off this thread either way and a viewer waiting on
        // the reply must not wait on the writer.
        if estate_changed {
            // The raiser rides the job (Q720): the pin calls
            // `TriggerEstateInfoChange` once its flush has stored the changed
            // settings (1341, after the store loop at 1338-1339), and the
            // estate's other regions reload their row from that notification
            // (`EstateModule.cs` 206-214 through `EstateConnector.cs` 109-128).
            // Without it a second region serving this estate keeps the lists it
            // loaded and writes them back on its next estate edit, so the
            // region's writer raises it after the store lands and not here.
            self.admit_estate_write(true);
        }
        verdict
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
    /// Ferroan answers one delta at a time and the caller holds the flag for the
    /// one delta, so a delta that finds two lists full alerts once here where
    /// the pin alerts once per worker run — the divergence the three id caps
    /// already record (docs/found/Q617.md for the manager cap, Q618 for the ban
    /// cap, Q619 for the allow cap).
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
