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
//     (the group add branch 1015-1045 and the group remove branch 1047-1064 of
//       ExecDeltaRequests, sentGroupsFull at 854 and 1019-1023, the worker's
//       reads at 910-933, and the flush's group reply 891-895)
//   Source/OpenSim.Framework/EstateSettings.cs
//     (l_EstateGroups 274, EstateGroups 275-279, EstateGroupsCount 338-341,
//       AddEstateGroup 343-350, RemoveEstateGroup 352-355, GroupAccess 472-475)
//   Source/OpenSim.Framework/Constants.cs (EstateAccessCodex.AllowedGroups 94,
//     EstateAccessLimits.AllowedGroups 99-107, the literal 63 at 102)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate allowed-groups delta's frame half (Q620): the group branch the
//! region's gate routes here runs against the live estate model — the cap,
//! `EstateSettings.AddEstateGroup`'s own skips and the remove — and answers the
//! branch's alert, the flag that queues the flush's code-2 list, and the two
//! fan-out flags Q719's verdict reduces.
//!
//! The pin's worker mutates its one live `EstateSettings` object
//! (`Scene.RegionInfo.EstateSettings`, `EstateManagementModule.cs` 922) and its
//! idle flush answers with the list as it stands after the whole batch ran
//! (891–895). Ferroan's live model is the frame's
//! [`crate::region_info::EstateInfo`], installed before logins and owned by the
//! frame thread, exactly as the allow branch's is
//! ([`super::scene_estate_access`]) and the ban branch's
//! ([`super::scene_estate_bans`]); the three run in the pin's worker's order —
//! allow at 960, group at 1015, ban at 1067 — so one delta carrying bits 16 and
//! 64 for one target commits the group entry, then the ban row, and the viewer
//! sees the pair of replies the flush reads in its own order (877–884, then
//! 891–895). The frame's single thread is the serializer the pin's worker thread
//! is.
//!
//! [`Self::estate_group_delta`] is the branch, in the pin's order:
//!
//! - **Add (bit 16, 1015–1045).** The cap first —
//!   `Constants.EstateAccessLimits.AllowedGroups` 63 (`Constants.cs` 102, a
//!   literal and not `MaxEstateAccessIds`) against `EstateGroupsCount()`
//!   (`EstateSettings.cs` 338–341) — alerting `Estate Allowed groups list is
//!   full` once per delta where the pin's batch alerts once per run
//!   (`sentGroupsFull`, 854 and 1019–1023; the divergence docs/found/Q617.md
//!   records for the manager cap, Q618.md for the ban cap and Q619.md for the
//!   allow cap) and reporting the refusal under
//!   [`estate.max-groups`](../../../../docs/limits/estate.max-groups.md), the
//!   observed value the count the list would have reached. A refusal commits
//!   nothing and queues nothing: the `else` at 1025–1044 holds the whole of the
//!   branch's work, `sendGroups[remote_client] = invoice` (1043) inside it.
//! - **`AddEstateGroup`'s own skips (343–350).** A zero id returns and a
//!   duplicate is not added again, so neither alerts and the reply still
//!   queues — the pin's `changed[thisEstateID] = thisSettings` (1041) and
//!   `sendGroups[remote_client] = invoice` (1043) sit outside both tests. There
//!   is no "already on the list" sentence on this path, which is the ban
//!   branch's (1084–1092) and not this one's, and — unlike the allow add (987)
//!   — the group add takes nothing else away: no ban row, no other list.
//! - **Remove (bit 32, 1047–1064).** `RemoveEstateGroup` (352–355) at 1060, a
//!   miss silent, then the same two lines: `changed` (1061) and the queued
//!   reply (1063). No cap, no alert, no target read — the branch is the add's
//!   minus both.
//! - **The reply, and why this payload carries no `needReply` (919).** The
//!   allow and ban branches gate their write on `needReply` (990–991,
//!   1011–1012, 1155–1156, 1198–1199); the group branches do not. 1043 sits
//!   inside the cap's `else` and 1063 at the end of the remove's body, and
//!   neither reads the flag, so a delta carrying bit 1024 still answers with
//!   the code-2 list. That is the row's own closing case — "the group reply
//!   sent even when the no-reply bit is set" — and [`EstateGroupsDelta`] has no
//!   field to condition it on. The branch answers
//!   [`EstateBranchSends::queued`] and not the packets: the pin's `sendGroups`
//!   is a dictionary of its own (848), distinct from `sendAllowedOrBanList`
//!   (846) and `sendManagers` (847), so the group reply is a third `SendEstateList`
//!   the flush makes after the other two, reading `es.EstateGroups` (894) at
//!   `Constants.EstateAccessCodex.AllowedGroups` (94). The frame's arm holds
//!   that build through [`crate::estate::estate_list_packets`].
//!
//! What a group on the list *lets a member do* is not this file's and is not
//! ported anywhere in Ferroan: the pin's consumer is `Scene.AuthorizeUser`'s
//! estate leg (`Scene.cs` 4737–4795), which after the ban, `PublicAccess` and
//! `HasAccess` tests reads `RegionInfo.EstateSettings.EstateGroups` (4752),
//! collects the agent's own memberships through `m_groupsModule.GetMembershipData`
//! (4764) and admits the agent when any estate group is among them, refusing
//! everyone else with `Denied access to private region {0}: You do not have
//! access to that region.` (4792–4793). Ferroan's admission path ports none of
//! those four legs — no `IsBanned`, no `PublicAccess`, no `HasAccess` and no
//! group test — so there is nothing here to hang a group test on, and porting
//! this one leg alone would give the region an entry check the pin does not
//! have. docs/found/Q620.md records the absence and the row that would own it;
//! the shipped region's groups are off anyway (`RegionServerDefaults.ini` 2708,
//! `[Groups]` with `Enabled = false` at 2709), which is why the leg is
//! unreachable rather than merely untested.
//!
//! The all-estates fan-out (Q719) rides this branch's flags: bits 1 and 2
//! (920, `doOtherEstates`) make the pin's worker walk
//! `Scene.EstateDataService.GetEstatesByOwner` over the owner's other estates
//! with the same op per estate (1027–1038 add, 1049–1058 remove), and
//! [`EstateBranchSends::ran_add`] and [`EstateBranchSends::ran_remove`] say
//! whether each loop would run. The live model stays this branch's alone;
//! the region's fan-out worker applies the op store-side, one bounded write
//! per touched estate. Nor is the store swap this branch's: the pin's flush
//! persists the changed settings (871) before it sends, and Ferroan writes no
//! store row for this estate — the estate store's write path is the P2.0e4.w4
//! row's and the reopen P5.16e's (docs/found/Q620.md records it, as Q619.md,
//! Q618.md and Q617.md record the same for the allow list, the ban lists and
//! the manager list).

use super::*;

use crate::estate::{ESTATE_GROUP_LIMIT, EstateBranchSends, EstateGroupsDelta, GROUP_FULL_ALERT};

impl Scene {
    /// The group branch one delta asks the frame to run (Q620), against the
    /// live [`crate::region_info::EstateInfo`] the region installed at startup.
    /// The gate has already answered the outer gate (11149), the owner drop
    /// (816–817) and the loop recheck (927–933); what remains reads and writes
    /// the model, and the answer is the branch's alert, the flag that queues
    /// the flush's code-2 list and the two fan-out flags (Q719) —
    /// [`EstateBranchSends`].
    ///
    /// The branch reads no permission of the target's, unlike the ban add's
    /// administrator read (1068), so it needs nothing from the gate's
    /// permissions side: an estate manager who is not the owner may change the
    /// allowed-groups list, because the owner-only gate (1206–1210) tests only
    /// the manager bits and the comment at 1202–1205 says so.
    pub(super) fn estate_group_delta(&mut self, delta: &EstateGroupsDelta) -> EstateBranchSends {
        let mut alerts = Vec::new();
        let mut queued = false;
        // The fan-out flags (Q719): the pin's `doOtherEstates` loops (1027–
        // 1038 add, 1049–1058 remove) sit inside the structures below, so the
        // flags say whether each loop would run for the owner's other
        // estates — that the loop ran, not that a list moved: `changed[...]`
        // (1036, 1056) is written whatever `AddEstateGroup`'s two skips
        // stored.
        let mut ran_add = false;
        let mut ran_remove = false;
        let mut changed = false;
        let estate = &mut self.region_info.estate;
        if delta.add {
            if estate.groups.len() >= ESTATE_GROUP_LIMIT {
                // 1017–1024: `EstateGroupsCount() >= 63`. The pin's
                // `sentGroupsFull` deduplicates across a batch; Ferroan answers
                // one delta, so every full delta alerts — the divergence
                // docs/found/Q617.md records for the manager cap, Q618.md for
                // the ban cap and Q619.md for the allow cap. The refusal is the
                // reproduced pin cap's and reports under `estate.max-groups` as
                // the siblings report under their own ids (AGENTS §6), the
                // observed value the count the list would have reached.
                ferroan_diag::refuse(
                    ferroan_diag::ESTATE_MAX_GROUPS,
                    ferroan_diag::Kind::Hard,
                    ESTATE_GROUP_LIMIT as u64,
                    (estate.groups.len() + 1) as u64,
                    "estate",
                );
                alerts.push(GROUP_FULL_ALERT.to_owned());
            } else {
                // 1027: the pin's fan-out loop runs here, before this
                // estate's own op (1040) — the flag says the loop ran (Q719).
                ran_add = true;
                // `AddEstateGroup` (343–350) at 1040: the zero id and the
                // duplicate are both skipped, silently, and the cap needs no
                // re-read — this branch's structure passed it a moment ago on
                // the same thread, and the pin's own method re-reads the same
                // count. Unlike the allow add there is no ban row to take away
                // (987): the group add writes this one list.
                if !delta.target.is_nil() && !estate.groups.contains(&delta.target) {
                    estate.groups.push(delta.target);
                }
                // 1041 and 1043: the changed settings and the queued reply.
                // 1043 reads no `needReply`, so this is unconditional inside
                // the `else`. Q723 stores the row 1041 marks changed, off the
                // frame thread, through the region's estate writer.
                changed = true;
                queued = true;
            }
        }
        if delta.remove {
            // 1049: the pin's fan-out loop runs here too (1049–1058, before
            // this estate's own op at 1060), with no refusal ahead of it —
            // the flag says the loop ran (Q719).
            ran_remove = true;
            // `RemoveEstateGroup` (352–355) at 1060: `List.Remove` takes the
            // first occurrence and a miss is silent. The add's duplicate rule
            // keeps at most one, so the first is the only.
            if let Some(position) = estate.groups.iter().position(|id| *id == delta.target) {
                estate.groups.remove(position);
            }
            // 1061 and 1063: the changed settings and the queued reply, found
            // or not, and again with no `needReply` read.
            changed = true;
            queued = true;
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
