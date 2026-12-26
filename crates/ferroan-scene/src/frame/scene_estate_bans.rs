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
//     (the ban add branch 1067-1157 and the ban remove branch 1159-1200 of
//       ExecDeltaRequests, the flush's allow-and-ban reply 877-884)
//   Source/OpenSim.Framework/EstateSettings.cs
//     (RemoveEstateUser 333-336, IsEstateManagerOrOwner 376-379, IsBanned
//       399-428, EstateBansCount 430-433, AddBan 435-441, RemoveBan
//       448-452, HasAccess 455-461, the DenyMinors and DenyAnonymous
//       getters 235-239 and 155-159, DoDenyMinors and DoDenyAnonymous
//       307-308)
//   Source/OpenSim.Framework/Constants.cs (EstateAccessLimits 99-107)
//   Source/OpenSim.Framework/Util.cs (UnixTimeSinceEpoch 1143-1148)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendBannedUserList 6621-6633)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (TeleportClientHome
//     3854-3866, CloseAgent 5286-5355, the leg the ban add's send-home
//     rides at 1138-1150 of the module above)
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/
//     EntityTransferModule.cs (TeleportHome 1679-1757, what the pin's
//     TeleportClientHome answers)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate ban delta's frame half (Q618): the ban branch the region's
//! gate routes here runs against the live estate model — the cap, the
//! duplicate, `EstateSettings.AddBan`'s own fold, the allow entry, the two
//! removals — and answers the branch's alerts, the flag that queues the
//! flush's allow-and-ban lists, the two fan-out flags Q719's verdict
//! reduces, and the root agent's send-home.
//!
//! The pin's worker mutates its one live `EstateSettings` object
//! (`Scene.RegionInfo.EstateSettings`, `EstateManagementModule.cs` 915) and
//! its idle flush answers with the lists as they stand after the whole batch
//! ran (877–884). Ferroan's live model is the frame's
//! [`crate::region_info::EstateInfo`], installed before logins and owned by
//! the frame thread: the ban lists commit there in request order, so the
//! frame's single thread is the serializer the pin's worker thread is, and
//! the flush's "live list at flush time" is this method's post-commit read.
//! The gate ([`ferroan_region`'s `StaffGate`]) answers the one read only the
//! permissions side holds — `IsAdministrator(target)` at 1068 — and routes
//! the rest here; the cap, the duplicate, the access-list and deny-flag
//! reads all need the model.
//!
//! [`Self::estate_ban_delta`] is the branch, in the pin's order:
//!
//! - **Add (bit 64, 1067–1157).** The administrator refusal (1068–1072, the
//!   gate's answer), then the cap — `Constants.EstateAccessLimits.EstateBans`
//!   500 (`Constants.cs` 103) — alerting `Estate Ban list is full` once per
//!   delta where the pin's batch alerts once per run (the divergence
//!   docs/found/Q617.md records for the manager cap, and docs/found/Q618.md
//!   for this one) and reporting the refusal under `estate.max-bans`, then
//!   the duplicate — `User is already on the region ban
//!   list` (1084–1092, 1152). A new ban builds the row the pin builds at
//!   1126–1133: the target, the requesting agent as banner, the host columns
//!   the pin pins to `0.0.0.0` (which the Ferroan row does not carry at all —
//!   [`crate::estate_store::EstateBan`] drops them, the store writing empty
//!   host columns and the load reading `0.0.0.0` back, TB213's shape) and
//!   `Util.UnixTimeSinceEpoch()` as the stamp (1143–1148), read through the
//!   frame's wall-clock seam (Q510) so a replay pins the instant.
//! - **`AddBan`'s own fold (435–441).** `IsBanned(target, 32)` refuses the
//!   add when the target is neither estate staff nor on the access list and
//!   the `DenyAnonymous` getter (155–159: `DoDenyAnonymous && m_DenyAnonymous`)
//!   is set — `(32 & 4) == 0` at 418–423. `DenyMinors` never refuses: the
//!   handler's flag word is 32 and `(32 & 32) != 0` (411–417), which is what
//!   the call's `//Ignore age-based bans` comment says. When the fold
//!   refuses, the pin's `AddBan` adds nothing and the handler's leg after
//!   it runs the same either way, so Ferroan stores nothing and carries on
//!   exactly like the pin. TB213's load-side data loss is D145's and not
//!   this row's; the load keeps every row.
//! - **The allow entry goes with the add (1134).** `RemoveEstateUser`
//!   (333–336) takes the target off the access list whatever `AddBan` stored
//!   — the pin runs it unconditionally inside the not-duplicate branch.
//! - **The send-home leg (1138–1150).** `GetScenePresence(target)`; a null
//!   presence does nothing, a child agent is left (the row names it), and a
//!   root agent is sent home through the frame's server-teleport door
//!   ([`crate::server_teleport`], Q482c) — `ServerTeleport::Home`, the spec
//!   `Scene.TeleportClientHome` (3854–3866) reduces to when the entity
//!   transfer module answers. The pin kicks and closes the agent when that
//!   call answers false (1146–1150); Ferroan's split puts the call's own
//!   checks on the circuit seat, which answers delivery only, and no merged
//!   row provides a frame-to-circuit close — docs/found/Q618.md records the
//!   divergence, the leg the circuit's `TeleportFailed` sentences (Q482c)
//!   still carry being the pin's.
//! - **Remove (bit 128, 1159–1200).** No administrator read, no cap: the
//!   first matching row decides `alreadyInList` (1166–1175), `RemoveBan`
//!   (448–452) takes every row with the id, and the miss alerts `User is not
//!   on the region ban list` (1194). The reply queues whenever the branch
//!   runs and `needReply` holds (1198–1199), found or not.
//! - **The reply (877–884).** The flush answers one client's allow-and-ban
//!   entry with `SendEstateList(invoice, AllowedAccess, es.EstateAccess,
//!   es.EstateID)` and `SendBannedUserList(invoice, es.EstateBans,
//!   es.EstateID)` — the allow list unfiltered, the ban list through
//!   `SendBannedUserList`'s zero-id drop (6621–6633; a Rust row is never
//!   null, so the zero test is the whole of what is left). The add branch
//!   queues the entry only when neither refusal fired (1155–1156). Since
//!   Q619 the branch answers the entry's flag and not the packets: the
//!   allow branch (960–1013) writes the same dictionary entry for the same
//!   client, and the flush reads the live lists after both ran, so the
//!   frame's arm builds the pair once through
//!   [`crate::estate::estate_allowed_or_ban_packets`].
//!
//! The store swap is not this row's: the pin's flush persists the changed
//! settings (871) before it sends, and Ferroan writes no store row for this
//! estate — the estate store's write path is the P2.0e4.w4 row's, the reopen
//! P5.16e's (docs/found/Q618.md records it, as docs/found/Q617.md records
//! the same for the manager list). The all-estates fan-out (Q719) rides this
//! branch's flags: bits 1 and 2 (920, `doOtherEstates`) make the pin's
//! worker walk `Scene.EstateDataService.GetEstatesByOwner` over the owner's
//! other estates with the same ops per estate — the add's, with each estate's
//! own row built at 1107–1115 (1097–1121), and the remove's at 1179–1188 —
//! and [`EstateBranchSends::ran_add`] and [`EstateBranchSends::ran_remove`]
//! say whether each loop would run. The live model stays this branch's
//! alone; the region's fan-out worker applies the ops store-side, one
//! bounded write per touched estate, stamping its rows with the verdict's
//! one reading.

use super::*;

use crate::estate::{
    BAN_ADMIN_ALERT, BAN_ALREADY_ALERT, BAN_FULL_ALERT, BAN_NOT_LIST_ALERT, ESTATE_BAN_LIMIT,
    EstateBansDelta, EstateBranchSends,
};
use crate::estate_store::EstateBan;

impl Scene {
    /// The ban branch one delta asks the frame to run (Q618), against the
    /// live [`crate::region_info::EstateInfo`] the region installed at
    /// startup. The gate has already answered the outer gate (11149), the
    /// owner drop (816–817) and the permissions read (1068); what remains
    /// reads and writes the model, and the answer is what the requesting
    /// viewer's feed receives — [`EstateBranchSends::alerts`] in the pin's
    /// inline order, [`EstateBranchSends::queued`] the flag that makes the
    /// frame's arm send the flush's two lists, and the two fan-out flags
    /// (Q719) the frame's arm reduces into the verdict.
    ///
    /// The send-home leg runs after both branches: the pin runs it inside
    /// the add branch, before the remove branch (1138–1150 then 1159), and
    /// no synchronous reader of the ban lists sits between the two — the
    /// teleport door queues to the circuit seat, which reads presence and
    /// in-transit state, never the lists — so the order between them is
    /// unobservable and the borrow of the model ends before the door.
    pub(super) fn estate_ban_delta(
        &mut self,
        agent: Uuid,
        delta: &EstateBansDelta,
    ) -> EstateBranchSends {
        let mut alerts = Vec::new();
        let mut queue_reply = false;
        let mut changed = false;
        let mut send_home = false;
        // The fan-out flags (Q719): the pin's `doOtherEstates` loops (1097–
        // 1121 add, 1179–1188 remove) sit inside the structures below, so the
        // flags say whether each loop would run for the owner's other
        // estates — the add's inside all three refusals, the remove's inside
        // the duplicate's hit.
        let mut ran_add = false;
        let mut ran_remove = false;
        // `Util.UnixTimeSinceEpoch()` (1143–1148), the stamp the pin writes
        // into every new row (1114 for the fan-out's, 1130 for this
        // estate's), through the frame's wall-clock seam so a replay pins the
        // instant (Q510's `wall_override`).
        let now = unix_seconds(self.wall_now());
        {
            let estate = &mut self.region_info.estate;
            if delta.add {
                if delta.target_is_admin {
                    // 1068–1072: the gate's `IsAdministrator(target)` answer.
                    alerts.push(BAN_ADMIN_ALERT.to_owned());
                } else if estate.bans.len() >= ESTATE_BAN_LIMIT {
                    // 1074–1081: `EstateBansCount() >= 500`. The pin's
                    // `sentBansFull` deduplicates across a batch; Ferroan
                    // answers one delta, so every full delta alerts — the
                    // divergence docs/found/Q617.md records for the manager
                    // cap, docs/found/Q618.md for this one. The refusal is
                    // the reproduced pin cap's, and reports under
                    // `estate.max-bans` as that cap reports (AGENTS §6),
                    // the observed value the count the list would have
                    // reached, as `groups.max-bans` carries it.
                    ferroan_diag::refuse(
                        ferroan_diag::ESTATE_MAX_BANS,
                        ferroan_diag::Kind::Hard,
                        ESTATE_BAN_LIMIT as u64,
                        (estate.bans.len() + 1) as u64,
                        "estate",
                    );
                    alerts.push(BAN_FULL_ALERT.to_owned());
                } else if estate.bans.iter().any(|ban| ban.banned == delta.target) {
                    // 1084–1092, 1150–1153: already on the list. The reply
                    // still queues (1155–1156 sits outside the duplicate
                    // test).
                    alerts.push(BAN_ALREADY_ALERT.to_owned());
                    queue_reply = delta.need_reply;
                } else {
                    // 1097: the pin's fan-out loop runs here, before this
                    // estate's own row (1123–1135) — the flag says the loop
                    // ran (Q719).
                    ran_add = true;
                    // The new row (1126–1133) through `AddBan`'s own fold
                    // (435–441). The cap needs no re-read: this branch's
                    // structure passed it a moment ago on the same thread,
                    // and the pin's `AddBan` re-reads the same count.
                    let is_staff =
                        delta.target == estate.owner || estate.managers.contains(&delta.target);
                    let on_access = estate.allowed.contains(&delta.target);
                    // The `DenyAnonymous` getter (155–159) folds the stored
                    // bit with the config factor the region installed. The
                    // `DenyMinors` getter never refuses here: the flag word
                    // is 32 and `(32 & 32) != 0` (411–417).
                    let deny_anonymous = estate.do_deny_anonymous && estate.deny_anonymous;
                    // `IsBanned(target, 32)` (399–428): staff short-circuit
                    // false, the access list answers the fold, and nobody
                    // else is refused while the getter is clear. The handler
                    // has already ruled out the ban-list match (405–410).
                    if is_staff || on_access || !deny_anonymous {
                        estate.bans.push(EstateBan {
                            banned: delta.target,
                            banner: agent,
                            time: now,
                        });
                    }
                    // 1134: `RemoveEstateUser` (333–336) — the allow entry
                    // goes with the add whatever `AddBan` stored. `List.Remove`
                    // takes the first occurrence; the pin's `AddEstateUser`
                    // (323–331) keeps no duplicate, and Ferroan's store rows
                    // follow the same list, so the first is the only — the
                    // position form is the port's, not a shortcut.
                    if let Some(position) = estate.allowed.iter().position(|id| *id == delta.target)
                    {
                        estate.allowed.remove(position);
                    }
                    // 1135: the changed settings. Q723 stores the row here,
                    // off the frame thread, through the region's estate writer.
                    changed = true;
                    queue_reply = delta.need_reply;
                    // 1138: the send-home leg, run whether or not `AddBan`
                    // stored the row — the handler does not read the fold.
                    send_home = true;
                }
            }
            if delta.remove {
                // 1166–1175: the first matching row decides `alreadyInList`.
                if estate.bans.iter().any(|ban| ban.banned == delta.target) {
                    // 1179: the pin's fan-out loop runs here, inside the
                    // found row's branch and before this estate's own removal
                    // (1190) — the flag says the loop ran (Q719).
                    ran_remove = true;
                    // `RemoveBan` (448–452) iterates a copy and removes every
                    // matching row, so the retain form is the port.
                    estate.bans.retain(|ban| ban.banned != delta.target);
                    // 1191: the changed settings, and only on the found path —
                    // the miss alerts at 1192–1195 and marks nothing, so Q723
                    // stores no row for it.
                    changed = true;
                } else {
                    // 1192–1195: the miss alerts; the reply queues either way.
                    alerts.push(BAN_NOT_LIST_ALERT.to_owned());
                }
                // 1198–1199: unconditional on this branch.
                queue_reply = delta.need_reply;
            }
        }
        if send_home {
            self.estate_ban_send_home(delta.target);
        }
        // The pin's dictionary entry (845) rather than the pair itself: the
        // allow branch may have queued the same entry for this client in the
        // same delta (991–992, 1011–1012), and the flush reads the live lists
        // after both branches ran (876–884), so the frame's arm builds the
        // pair once from the two flags.
        EstateBranchSends {
            alerts,
            queued: queue_reply,
            ran_add,
            ran_remove,
            changed,
        }
    }

    /// The send-home leg (1138–1150): the pin reads
    /// `Scene.GetScenePresence(target)`, leaves a null presence and a child
    /// agent (`IsChildAgent`, `ScenePresence.cs` 1001 — the raw flag, which
    /// the presence's `Body::child_agent` carries) alone, and sends a root
    /// agent
    /// home through `Scene.TeleportClientHome` (3854–3866). Ferroan's door
    /// is the server-teleport sender (Q482c): the frame checks the presence
    /// and queues [`ServerTeleport::Home`], and the circuit seat runs the
    /// pin's `EntityTransferModule.TeleportHome` checks (1679–1757) and
    /// sends — the same split `llTeleportAgentHome` rides.
    ///
    /// The pin's false leg kicks the agent
    /// (`"Your access to the region was revoked and TP home failed - you
    /// have been logged out."`, 1147) and closes it (`CloseAgent`,
    /// `Scene.cs` 5286–5355). Ferroan's door answers delivery only — the
    /// checks above live on the circuit, whose `TeleportFailed` sentences
    /// Q482c already carries — and no merged row provides a frame-to-circuit
    /// close, so the refusal is logged and the agent stays; docs/found/
    /// Q618.md records the divergence and the rows the close plumbing waits
    /// on.
    fn estate_ban_send_home(&self, target: Uuid) {
        // `GetScenePresence` null: nothing the pin does either (1139). The
        // child test reads the raw flag the pin reads, before the door.
        let root = self
            .presences
            .get(&target)
            .is_some_and(|avatar| !avatar.body.child_agent());
        if !root {
            return;
        }
        if let Err(refusal) = self.server_teleport(target, ServerTeleport::Home) {
            tracing::warn!(
                target = %target,
                refusal = ?refusal,
                "ferroan-scene: the estate ban's send-home was not delivered; the pin kicks \
                 and closes the agent here (EstateManagementModule.cs 1146-1150), which the \
                 frame has no door for (docs/found/Q618.md)"
            );
        }
    }
}
