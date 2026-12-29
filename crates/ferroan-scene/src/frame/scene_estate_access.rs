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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (the allow add branch 960-993 and the allow remove branch 995-1013 of
//       ExecDeltaRequests, the flush's allow-and-ban reply 877-884)
//   Source/OpenSim.Framework/EstateSettings.cs
//     (EstateUsersCount 319-322, AddEstateUser 324-331, RemoveEstateUser
//       333-336, RemoveBan 448-452, HasAccess 455-461)
//   Source/OpenSim.Framework/Constants.cs (MaxEstateAccessIds 37,
//     EstateAccessLimits 99-107)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate allow list delta's frame half (Q619): the allow branch the
//! region's gate routes here runs against the live estate model — the cap,
//! `EstateSettings.AddEstateUser`'s own skips, the ban row the add takes away
//! and the remove — and answers the branch's alert, the flag that queues the
//! flush's allow-and-ban lists, and the two fan-out flags Q719's verdict
//! reduces.
//!
//! The pin's worker mutates its one live `EstateSettings` object
//! (`Scene.RegionInfo.EstateSettings`, `EstateManagementModule.cs` 915) and
//! its idle flush answers with the lists as they stand after the whole batch
//! ran (877–884). Ferroan's live model is the frame's
//! [`crate::region_info::EstateInfo`], installed before logins and owned by
//! the frame thread, exactly as the ban branch's is
//! ([`super::scene_estate_bans`]); the two branches run in the pin's order —
//! the allow branch at 960 before the ban branch at 1067 — so one delta
//! carrying bits 4 and 64 for one target commits the allow entry, then the
//! ban row and the removal of that entry, and the viewer sees the pair the
//! flush reads last. The frame's single thread is the serializer the pin's
//! worker thread is.
//!
//! [`Self::estate_access_list_delta`] is the branch, in the pin's order:
//!
//! - **Add (bit 4, 960–993).** The cap first —
//!   `Constants.EstateAccessLimits.AllowedAccess` 500 (`Constants.cs` 101,
//!   which is `Constants.MaxEstateAccessIds`, 37) against
//!   `EstateUsersCount()` (`EstateSettings.cs` 319–322) — alerting `Estate
//!   Allowed users list is full` once per delta where the pin's batch alerts
//!   once per run (`sentAllowedFull`, 852 and 962–968; the divergence
//!   docs/found/Q617.md records for the manager cap and docs/found/Q618.md
//!   for the ban cap) and reporting the refusal under
//!   [`estate.max-access`](../../../../docs/limits/estate.max-access.md), the
//!   observed value the count the list would have reached. A refusal commits
//!   nothing and queues nothing: the `else` at 970–992 holds the whole of the
//!   branch's work.
//! - **`AddEstateUser`'s own skips (324–331).** A zero id returns and a
//!   duplicate is not added again, so neither alerts and the reply still
//!   queues — the pin's `changed[thisEstateID] = thisSettings` (988) and
//!   `sendAllowedOrBanList[remote_client] = invoice` (990–991) sit outside
//!   both tests. There is no "already on the list" sentence on this path,
//!   which is the ban branch's (1084–1092) and not this one's.
//! - **The ban row goes with the add (987).** `RemoveBan` (448–452) removes
//!   *every* row carrying the id, iterating a copy, so the retain form is the
//!   port and not a shortcut. The handler does not read what it removed and
//!   sends no alert for a miss, so a target that was not banned leaves the
//!   ban list untouched and the add commits as usual.
//! - **Remove (bit 8, 995–1013).** `RemoveEstateUser` (333–336) at 1008, a
//!   miss silent, then the same two lines: `changed` (1009) and the queued
//!   reply (1011–1012). No cap, no alert, no target read — the branch is the
//!   add's minus both.
//! - **The reply (877–884).** The branch answers [`EstateBranchSends::queued`]
//!   and not the packets: the pin's `sendAllowedOrBanList` is one dictionary
//!   keyed by the client (845), so the allow branch and the ban branch write
//!   the same entry for the same delta and the flush sends the pair once,
//!   reading the live lists after both ran (876). The frame's arm holds that
//!   one build through
//!   [`crate::estate::estate_allowed_or_ban_packets`].
//!
//! The all-estates fan-out (Q719) rides this branch's flags: bits 1 and 2
//! (920, `doOtherEstates`) make the pin's worker walk
//! `Scene.EstateDataService.GetEstatesByOwner` over the owner's other estates
//! with the same two ops per estate (972–984 add, 997–1006 remove), and
//! [`EstateBranchSends::ran_add`] and [`EstateBranchSends::ran_remove`] say
//! whether each loop would run. The live model stays this branch's alone;
//! the region's fan-out worker applies the two ops store-side, one bounded
//! write per touched estate. Nor is the store swap this branch's: the pin's
//! flush persists the changed settings (871) before it sends, and Ferroan
//! writes no store row for this estate — the estate store's write path is the
//! P2.0e4.w4 row's and the reopen P5.16e's (docs/found/Q619.md records it, as
//! docs/found/Q618.md records the same for the ban lists and docs/found/
//! Q617.md for the manager list).

use super::*;

use crate::estate::{
    ALLOW_FULL_ALERT, ESTATE_ACCESS_LIMIT, EstateAccessListDelta, EstateBranchSends,
};

impl Scene {
    /// The allow branch one delta asks the frame to run (Q619), against the
    /// live [`crate::region_info::EstateInfo`] the region installed at
    /// startup. The gate has already answered the outer gate (11149), the
    /// owner drop (816–817) and the loop recheck (927–933); what remains
    /// reads and writes the model, and the answer is the branch's alert, the
    /// flag that queues the flush's pair and the two fan-out flags (Q719) —
    /// [`EstateBranchSends`].
    ///
    /// The branch reads no permission of the target's, unlike the ban add's
    /// administrator read (1068), so it needs nothing from the gate's
    /// permissions side: an estate manager who is not the owner may change
    /// the allow list, because the owner-only gate (1206–1210) tests only the
    /// manager bits and the comment at 1202–1205 says so.
    pub(super) fn estate_access_list_delta(
        &mut self,
        delta: &EstateAccessListDelta,
    ) -> EstateBranchSends {
        let mut alerts = Vec::new();
        let mut queued = false;
        // The fan-out flags (Q719): the pin's `doOtherEstates` loops (972–
        // 984 add, 997–1006 remove) sit inside the structures below, so the
        // flags say whether each loop would run for the owner's other
        // estates — that the loop ran, not that a list moved: `changed[...]`
        // (982, 1004) is written whatever the two list ops stored.
        let mut ran_add = false;
        let mut ran_remove = false;
        let mut changed = false;
        let estate = &mut self.region_info.estate;
        if delta.add {
            if estate.allowed.len() >= ESTATE_ACCESS_LIMIT {
                // 960–970: `EstateUsersCount() >= 500`. The pin's
                // `sentAllowedFull` deduplicates across a batch; Ferroan
                // answers one delta, so every full delta alerts — the
                // divergence docs/found/Q617.md records for the manager cap
                // and docs/found/Q618.md for the ban cap. The refusal is the
                // reproduced pin cap's and reports under `estate.max-access`
                // as the ban cap reports under `estate.max-bans` (AGENTS §6),
                // the observed value the count the list would have reached.
                ferroan_diag::refuse(
                    ferroan_diag::ESTATE_MAX_ACCESS,
                    ferroan_diag::Kind::Hard,
                    ESTATE_ACCESS_LIMIT as u64,
                    (estate.allowed.len() + 1) as u64,
                    "estate",
                );
                alerts.push(ALLOW_FULL_ALERT.to_owned());
            } else {
                // 972: the pin's fan-out loop runs here, before this
                // estate's own ops (986–987) — the flag says the loop ran
                // (Q719).
                ran_add = true;
                // `AddEstateUser` (324–331) at 986: the zero id and the
                // duplicate are both skipped, silently, and the cap needs no
                // re-read — this branch's structure passed it a moment ago on
                // the same thread, and the pin's own method re-reads the same
                // count.
                if !delta.target.is_nil() && !estate.allowed.contains(&delta.target) {
                    estate.allowed.push(delta.target);
                }
                // `RemoveBan` (448–452) at 987: every row with the id, a miss
                // and no alert.
                estate.bans.retain(|ban| ban.banned != delta.target);
                // 988 and 990–991: the changed settings and the queued reply.
                // Q723 stores the row 988 marks changed, off the frame thread,
                // through the region's estate writer.
                changed = true;
                queued = delta.need_reply;
            }
        }
        if delta.remove {
            // 997: the pin's fan-out loop runs here too (997–1006, before
            // this estate's own op at 1008), with no refusal ahead of it —
            // the flag says the loop ran (Q719).
            ran_remove = true;
            // `RemoveEstateUser` (333–336) at 1008: `List.Remove` takes the
            // first occurrence and a miss is silent. The add's duplicate rule
            // keeps at most one, so the first is the only.
            if let Some(position) = estate.allowed.iter().position(|id| *id == delta.target) {
                estate.allowed.remove(position);
            }
            // 1009 and 1011–1012: the changed settings and the queued reply,
            // found or not.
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

    /// One remote-admin edit of the allow list (P5.77b, Q698), against the same
    /// live [`crate::region_info::EstateInfo`] the branch above runs against.
    ///
    /// `XmlRpcAccessListClear`, `XmlRpcAccessListAdd` and
    /// `XmlRpcAccessListRemove` (`RemoteAdminPlugin.cs` 1977–2096) build a
    /// `List<UUID>` from `EstateSettings.EstateAccess`, run their one operation
    /// over it and assign the array back (1991, 2038, 2087). They never call
    /// `AddEstateUser` or `RemoveEstateUser`, so the 500 cap, the zero-id skip
    /// and the `RemoveBan` row the module's add takes with it are all absent
    /// from the pin's route — a nil id is an entry like any other, and a banned
    /// user stays banned. The duplicate rule is not one of the absent ones: the
    /// add body carries it itself, an `if (!accessControlList.Contains(uuid))`
    /// at 2032–2035, and this port reproduces that test rather than the
    /// helper's, so an id a request repeats is appended once and counted once.
    /// The one absent rule this port carries is the cap, run on the add's
    /// append: the pin's route grows the list without bound while the viewer's
    /// branch refuses past 500, and one list under two doors with two rules is
    /// the divergence
    /// [docs/decisions/D-Q698-the-remote-admin-add-carries-the-cap.md](../../../../docs/decisions/D-Q698-the-remote-admin-add-carries-the-cap.md)
    /// records. It reports under
    /// [`estate.max-access`](../../../../docs/limits/estate.max-access.md)
    /// where the branch above alerts; the zero-id skip and the ban row stay
    /// absent, as the pin's route holds them.
    ///
    /// The answer is the count the pin's reply carries: `addedUsers` (2011,
    /// 2035, 2043) for an add, `removedUsers` (2060, 2084, 2092) for a remove,
    /// and zero for a clear, whose body writes no count member. Under the cap
    /// the add's answer is the pin's; when the cap drops an id the answer
    /// counts what was appended and not what was asked for, the one member the
    /// reply can no longer carry the pin's value in.
    ///
    /// The store is Q723's admission, run whether or not the edit moved an
    /// entry. The pin assigns and stores on the clear unconditionally (1991,
    /// 1993–1994) and on the add and the remove inside their own
    /// `Contains("users")` guard (2013 and 2062; 2038, 2039–2040 and 2087,
    /// 2088–2089), so a request that names no `users` stores nothing and the
    /// caller skips this door for it. `RegionInfo.Persistent` guards the store
    /// and a Ferroan region configuration does not carry it.
    /// [`Self::admit_estate_write`] admits nothing for a region the store holds
    /// no row for, which is the fresh-grid case docs/found/Q723.md already
    /// records.
    pub(super) fn estate_access_edit(&mut self, edit: &crate::estate::EstateAccessEdit) -> usize {
        let estate = &mut self.region_info.estate;
        let answer = match edit {
            crate::estate::EstateAccessEdit::Clear => {
                // 1991: `EstateSettings.EstateAccess = new UUID[]{}`.
                estate.allowed.clear();
                0
            }
            crate::estate::EstateAccessEdit::Add(ids) => {
                // 2032–2035: `if (!accessControlList.Contains(uuid))` then add
                // and count. The duplicate rule is the live list's own, read
                // before each append, so an id the request repeats once is
                // counted once.
                //
                // The cap runs on the append, in the shape
                // `AddEstateUser`'s own rule takes (`EstateSettings.cs`
                // 324–331, `Constants.EstateAccessLimits.AllowedAccess`): an id
                // the full list would not take is dropped, counted in nothing,
                // and the request reports once under
                // [`estate.max-access`](../../../../docs/limits/estate.max-access.md)
                // with the observed value the count the list would have
                // reached, as the branch above reports its refusal. The pin's
                // route bypasses the helper and so bypasses the cap too (2029–
                // 2038 assign the array directly); carrying it here is the
                // recorded divergence
                // [docs/decisions/D-Q698-the-remote-admin-add-carries-the-cap.md](../../../../docs/decisions/D-Q698-the-remote-admin-add-carries-the-cap.md),
                // and it is what bounds the list the remote admin's own
                // `admin_acl_list` reads before its per-entry account-service
                // lookups (AGENTS §6).
                let mut added = 0usize;
                let mut dropped = 0usize;
                for id in ids {
                    if !estate.allowed.contains(id) {
                        if estate.allowed.len() >= ESTATE_ACCESS_LIMIT {
                            dropped += 1;
                            continue;
                        }
                        estate.allowed.push(*id);
                        added += 1;
                    }
                }
                if dropped > 0 {
                    ferroan_diag::refuse(
                        ferroan_diag::ESTATE_MAX_ACCESS,
                        ferroan_diag::Kind::Hard,
                        ESTATE_ACCESS_LIMIT as u64,
                        (estate.allowed.len() + dropped) as u64,
                        "estate",
                    );
                }
                added
            }
            crate::estate::EstateAccessEdit::Remove(ids) => {
                // 2081–2084: `if (accessControlList.Contains(uuid))` then
                // `List.Remove`, which takes the first occurrence, then count.
                let mut removed = 0usize;
                for id in ids {
                    if let Some(position) = estate.allowed.iter().position(|held| held == id) {
                        estate.allowed.remove(position);
                        removed += 1;
                    }
                }
                removed
            }
        };
        // No raiser on the job: the pin's access flush raises at 873 and this
        // arm has none of its own yet (Q719's row, not Q720's), so the walk's
        // other estates and this estate's row both land with the estate's other
        // regions unnotified. Recorded rather than silently widened here.
        self.admit_estate_write(false);
        answer
    }
}
