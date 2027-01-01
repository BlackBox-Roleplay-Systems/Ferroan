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
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The inventory detach's own module (Q571h, P2.13f1): the three ways a worn
//! attachment leaves an avatar, of which two leave the save job the frame hands
//! the region's worker and the third — the moved-away delete — writes nothing.
//!
//! This file exists while `frame.rs` is being split (Q795), the way
//! [`super::scene_detach`] (Q571d) and [`super::scene_attachments`] (Q571b) do:
//! the row's new scene methods land here and `frame.rs` carries only the `mod`
//! line, the declarations, the dispatch arms in name order and the call sites.
//!
//! The port of `Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! at Pin10 `7dbaf74dd6` is this module's upper half —
//! `DeRezAttachments` (546–574), `DeleteAttachmentsFromScene` (576–592),
//! `DetachSingleAttachmentToInv` (916–977), `UpdateDetachedObject` (1242–1277)
//! and the two client-event handlers that reach the inventory form,
//! `Client_OnObjectDetach` (1505–1516) and `Client_OnDetachAttachmentIntoInv`
//! (1518–1534). Its lower half, `UpdateKnownItem` (1028–1108), is the
//! region's worker (`crates/ferroan-region/src/attachment_save.rs`), because
//! every write it makes is a service call and the frame thread does not block
//! on HTTP (D6); the permission fold that worker's serializer-side write
//! computes lives in [`crate::attachment_save`].
//!
//! A method this module's neighbours reach — the frame's `fn send`, the
//! inbound apply in [`super::inbound`] and the tests beside this file — is
//! `pub(super)`, the visibility [`super::scene_detach`] gives its own.

use std::time::Instant;

use super::attachment_changes::AttachmentChange;
use super::scene_detach::SCRIPT_PERMISSIONS_TO_REMOVE;
use super::*;

impl Scene {
    /// `ScenePresence.Name` (`ScenePresence.cs` 1200–1202), the two parts
    /// [`Self::presence_name_parts`] already answers, for the module's two
    /// debug lines and the wearer refusal's warning. An absent presence answers
    /// the empty string.
    fn wearer_name(&self, agent: Uuid) -> String {
        self.presences
            .get(&agent)
            .map_or_else(String::new, |avatar| {
                let (first, last) = self.presence_name_parts(agent, avatar);
                format!("{first} {last}")
            })
    }

    /// The region name the pin's lines read off `m_scene.Name` and
    /// `m_scene.RegionInfo.RegionName` (`AttachmentsModule.cs` 555, 583, 922
    /// and 955): the same `sim_name` field the frame's own region-name reads
    /// use.
    fn region_display_name(&self) -> String {
        self.region_info.sim_name.clone()
    }

    // --- the exits an avatar leaves by (Q571h) ------------------------------

    /// `AttachmentsModule.DeRezAttachments` (546–574): every attachment the
    /// presence wears is saved back to the inventory and leaves the scene, as
    /// `Scene.RemoveClient` raises it at `Scene.cs` 4081–4083 for every agent
    /// that is not a child.
    ///
    /// The pin's two branches — an NPC at 562–566 with `string.Empty` for the
    /// scripted state, everyone else at 567–571 with
    /// `PrepareScriptInstanceForSave(sog, false)` — differ only in that state,
    /// and `UpdateDetachedObject` recomputes `saveChanged` from the presence
    /// type at 1250–1251, which is what makes the NPC branch write nothing.
    /// One loop therefore serves both here, and Ferroan captures no scripted
    /// state at all (`docs/found/Q571h.md`), which is the only thing the two
    /// branches differ in.
    ///
    /// 548's `!Enabled` gate, 557's empty-list return and 560's lock are all
    /// here; 553–555's debug line names the count, the wearer and the region,
    /// and 572's `sp.ClearAttachments()` is [`Self::clear_attachments`], which
    /// lifts the presence list and the group-side registry together.
    ///
    /// The order inside the lock is the pin's: [`Self::update_detached_object`]
    /// per group and the clear once past every group, because 572 sits outside
    /// its `foreach`. A group whose save job the queue refused still leaves the
    /// scene and the list — the pin's own answer, since its
    /// `UpdateInventoryItemAsset` discards both service results
    /// (`InventoryAccessModule.cs` 431–438) and `UpdateKnownItem` tests neither.
    pub(super) fn derez_attachments(&mut self, agent: Uuid) {
        // 548–549: `if (!Enabled) return;`. The pin does not run this at all
        // while the module is unregistered (`Scene.cs` 4083 reaches it through
        // `AttachmentsModule?.`), and Ferroan's exits reach it either way, so
        // this is the answer the ground detach's gate gives for the same case.
        if !self.attachments.enabled() {
            return;
        }
        // 551: `sp.GetAttachments()`, the presence-side list, in insertion
        // order and copied.
        let attachments = self.attachments_of(agent);
        // 553–555: the debug line, under the module's own level.
        if self.attachments.debug_level() > 0 {
            tracing::debug!(
                "[ATTACHMENTS MODULE]: Saving {} attachments for {} in {}",
                attachments.len(),
                self.wearer_name(agent),
                self.region_display_name()
            );
        }
        // 557–558: nothing worn, nothing done, and the lock is not taken.
        if attachments.is_empty() {
            return;
        }
        // 560: the lock is structural, the frame loop owning the scene, as it
        // is for the ground detach.
        // 1250–1251: `saveChanged`, computed once for the whole pass. Its
        // second conjunct — `m_scene.UserManagementModule is null ||
        // IsLocalGridUser(sp.UUID)` — has no Ferroan counterpart, the scene
        // holding no user-management module, so it reduces to the first
        // (`docs/found/Q571h.md`).
        let save_changed = self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.presence != crate::npc::PresenceType::Npc);
        // 564–571: one `UpdateDetachedObject` per worn group. The copy is
        // iterated because `remove_group` retires the runtime maps the
        // presence list's roots resolve through, and the pin's own list is a
        // copy too (`ScenePresence.cs` 5882–5886).
        for attachment in &attachments {
            // The state 1257's delete reads, taken here because nothing between
            // this loop and the delete lifts it: 572's clear is past the loop,
            // and the pin's `RemoveAttachment` (5991–5996) runs on neither of
            // the two exits that reach this one.
            let worn = self.attachment_at_delete(attachment.root_local_id);
            self.update_detached_object(agent, attachment.root_local_id, save_changed, worn);
        }
        // 572: `sp.ClearAttachments()`. Every group above has already left, so
        // this lifts the presence list and finds no registry entry to lift.
        self.clear_attachments(agent);
    }

    /// `AttachmentsModule.DeleteAttachmentsFromScene` (576–592): every
    /// attachment leaves the scene and **nothing is written to the inventory**
    /// — the pin's 586–589 loop deletes and 591 clears, with no
    /// `UpdateDetachedObject` between them. `ScenePresence.HasMovedAway`
    /// raises it at both of its arms, `ScenePresence.cs` 7590 for a near hop
    /// (first, before the parcel-hide return at 7592–7593) and 7626 for a far
    /// hop (last, past the kill loops at 7616–7624), and both pass `silent`.
    ///
    /// The pin's `silent` argument has no Ferroan counterpart:
    /// `DeleteSceneObject` (`Scene.cs` 2923–2926) forwards it to 2934, whose
    /// only use of it is `group.DeleteGroupFromScene(silent)` at 2977. Both of
    /// the pin's call sites pass `true`, which is what 583's line prints here,
    /// and Ferroan carries the distinction in which of its two delete paths
    /// runs: the silent one is this method, and
    /// [`StoredScene::remove_group`] broadcasts nothing, while the non-silent
    /// one at 1257 is [`Self::update_detached_object`], which sends the kill
    /// itself. A removal reaches the viewers only through those packets, which
    /// [`Self::moved_away`] raises after this call on the near arm and before
    /// it on the far one.
    ///
    /// No storage delete is queued, and that is the pin's own answer rather
    /// than an omission: `AttachToAgent` already deleted the group's row when
    /// the object was worn (`AttachmentsModule.cs` 1130, ported at
    /// [`Self::attach_to_agent`]), so a worn attachment has no stored row left
    /// to delete. 585's read and 591's clear are here, and there is no
    /// empty-list early return because the pin has none.
    pub(super) fn delete_attachments_from_scene(&mut self, agent: Uuid) {
        // 578–579: `if (!Enabled) return;`, as above.
        if !self.attachments.enabled() {
            return;
        }
        // 581–583: the debug line, which interpolates `silent`.
        if self.attachments.debug_level() > 0 {
            tracing::debug!(
                "[ATTACHMENTS MODULE]: Deleting {} attachments from scene {}, silent = true",
                self.wearer_name(agent),
                self.region_display_name()
            );
        }
        // 585–589: the loop. A copy is iterated because `remove_group`
        // retires the runtime maps the next root's presence entry resolves
        // through, and the pin's own list is a copy too.
        let attachments = self.attachments_of(agent);
        // Every group's part UUIDs, read before the loop for the reason
        // `retire_task_inventory_files` gives: the map resolves through the
        // runtime maps this loop retires one root at a time.
        let part_uuids: HashSet<Uuid> = attachments
            .iter()
            .flat_map(|attachment| self.part_uuids_of_group(attachment.root_local_id))
            .collect();
        for attachment in &attachments {
            // 588 is the two-argument `DeleteSceneObject`, whose `removeScripts`
            // is true (`Scene.cs` 2923-2926), so the group's `Control` records
            // end with it; the items are read before the removal hides the parts.
            let leaving = self.leaving_group_items(attachment.root_local_id);
            self.objects.remove_group(attachment.root_local_id);
            self.retire_control_records(&leaving);
        }
        self.retire_task_inventory_files(&part_uuids);
        // 591: `sp.ClearAttachments()`.
        self.clear_attachments(agent);
    }

    /// `UpdateDetachedObject` (1242–1277), the one helper both exits reach:
    /// the group leaves the scene, three fields are cleared and, when the
    /// wearer is saved for, the item the group came from is rewritten.
    ///
    /// The pin's order is 1257's delete first and the writes after it, so that
    /// "updates can't cause HUD artefacts" (1253–1255). Ferroan inverts the
    /// first step only: the snapshot the save serializes is taken **before**
    /// [`StoredScene::remove_group`], because that door retires every
    /// per-root runtime map the snapshot reads — `link_meta`, which carries
    /// `FromItemID`, included — and the un-attach writes at 1262 and 1269 land
    /// on the snapshot rather than on the scene, the group having left it.
    /// Nothing between the two orders is observable: the pin writes fields of
    /// a group no longer in its scene, and Ferroan writes fields of a copy.
    ///
    /// 1257's delete broadcasts as well as removing, and
    /// [`Self::kill_derezed_group`] is that broadcast. It runs where the pin
    /// runs it — ahead of 1261–1263 — so the group is still an attachment
    /// while 3039–3041's skip is tested, and `worn` carries the state the
    /// pin's own delete still reads.
    ///
    /// `save_changed` is the caller's read of 1250–1251, computed once per
    /// exit rather than once per group as the pin computes it, because it
    /// reads only the presence and no group state changes between the two.
    ///
    /// 1261's `so.AttachedAvatar = UUID.Zero` has no Ferroan field (Q571a
    /// records the same for the ground detach's 868), 1263's
    /// `so.IsAttachment = false` is what [`StoredScene::remove_group`] retires
    /// the attachment registry with, and 1275's `RemoveScriptInstances(true)`
    /// and 1276's `Dispose()` are Q450's: Ferroan holds no script instance to
    /// stop and no group to dispose, and `remove_group` retires the group's
    /// runtime state with it. The record 1275 ends has one Ferroan counterpart
    /// all the same — `Scene::control_records` holds the pin's `Control` word
    /// per item rather than on the instance — so this door retires those too.
    /// Q799's review FIX names the object doors; these are the same defect by
    /// the same reasoning. The pin's instance is where the word lives, so
    /// removing the instance ends it there, and Ferroan holds the word apart
    /// from any instance and so has to end it here.
    ///
    /// 1045's `FromItemID.IsZero()` guard is read here rather than in the
    /// worker because the frame already has the value — `group_meta` answers
    /// it before the group leaves — and a job carrying the nil id could not be
    /// read back at 1058. 1042's `m_invAccessModule is null` is the scene's
    /// own no-channel arm in [`Self::post_attachment_save`], and 1051's
    /// `sp.IsNPC` is unreachable once 1250 has excluded the NPC.
    fn update_detached_object(
        &mut self,
        agent: Uuid,
        root: u32,
        save_changed: bool,
        worn: AttachmentAtDelete,
    ) {
        // 1045's read, taken before the group leaves: `FromItemID` rides on
        // `runtime.link_meta`, which `remove_group` retires. The contents cache
        // is keyed by the same parts, so their UUIDs are read here too.
        let from_item = self.objects.group_meta(root).0;
        let part_uuids = self.part_uuids_of_group(root);
        // 1257 and 1262 and 1269, in the order Ferroan can run them: the
        // snapshot with the un-attach writes already on it. A save the wearer
        // is not saved for takes no snapshot, because 1265's gate would refuse
        // it and the pin's serialize at 1067 runs inside that gate.
        let snapshot = if save_changed && !from_item.is_nil() {
            self.objects.attachment_save_snapshot(root)
        } else {
            None
        };
        // 1257's broadcast, ahead of the delete it belongs to, so the prims the
        // viewers hold are still on the scene when the kill names them.
        self.kill_derezed_group(root, agent, worn);
        // 1257: `m_scene.DeleteSceneObject(so, false, false)`. No storage
        // delete, for the reason `delete_attachments_from_scene` gives. The
        // delete stops the instances and 1275 removes them, which ends the
        // group's `Control` records; their items are read before the removal
        // hides the parts.
        let leaving = self.leaving_group_items(root);
        self.objects.remove_group(root);
        self.retire_task_inventory_files(&part_uuids);
        self.retire_control_records(&leaving);
        // 1265–1272: the save, only when the wearer is saved for and the group
        // came from the inventory.
        if let Some(group) = snapshot {
            self.post_attachment_save(agent, from_item, group);
        }
    }

    /// The group's attachment state as 1257's delete reads it, taken before
    /// [`Self::remove_attachment`] can retire it. See [`AttachmentAtDelete`].
    fn attachment_at_delete(&self, root: u32) -> AttachmentAtDelete {
        AttachmentAtDelete {
            attached: self.objects.is_attachment(root),
            point: self.objects.attachment_point(root),
        }
    }

    /// `SceneObjectGroup.DeleteGroupFromScene` (3034–3047) with `silent` false:
    /// the kill 1257's delete owes every viewer, and the only one a worn
    /// attachment gets, because a worn attachment has no stored row for the
    /// interest path to emit a removal from (`delete_attachments_from_scene`
    /// gives the same for the silent delete).
    ///
    /// [`ViewerFeed::kill_object`] is the pin's pair — 3044's immediate
    /// `SendKillObject` and 3046's queued `PrimUpdateFlags.Kill`, which
    /// `LLClientView.ProcessEntityUpdates` coalesces into the next kill packet
    /// (`LLClientView.cs` 5055–5060, flushed at 5788–5793). A ground delete
    /// sends the same pair through [`Self::kill_object_everywhere`], so the two
    /// paths no longer differ on the wire. The root alone is named, as 3037's
    /// `part == m_rootPart` restricts it.
    ///
    /// 3039–3041's skip is `worn`'s three conjuncts: the group is an
    /// attachment, this viewer is not the wearer, and the point is a private
    /// HUD one ([`crate::attachments::is_private_attachment_point`], the range
    /// `HasPrivateAttachmentPoint` 467–474 gives). The wearer is the `agent`
    /// argument, Ferroan's group side carrying no `AttachedAvatar` (Q571a
    /// records the same departure for the ground detach's 868). 3046's queued
    /// half carries a second test of its own — `SendEntityUpdate` withholds a
    /// private HUD's updates from every client but the `OwnerID`'s
    /// (`LLClientView.cs` 4905) — which lands on the same viewer for a worn
    /// attachment, whose owner is its wearer.
    fn kill_derezed_group(&self, root: u32, wearer: Uuid, worn: AttachmentAtDelete) {
        let others_hud =
            worn.attached && crate::attachments::is_private_attachment_point(worn.point);
        for (other, _) in self.viewer_order() {
            if others_hud && other != wearer {
                continue;
            }
            if self.is_open(&other)
                && let Some(viewer) = self.viewers.get(&other)
            {
                viewer.link.feed.kill_object(root);
            }
        }
    }

    // --- the viewer-driven inventory form (Q571h) ---------------------------

    /// `AttachmentsModule.Client_OnObjectDetach` (1505–1516), reached from
    /// packet 113 (`ObjectDetach`), whose handler `HandleObjectDetach`
    /// (`LLClientView.cs` 9424–9435) invokes once per block of the packet's
    /// variable `ObjectData`. The pin's two guards are here: 1507's `!Enabled`
    /// and 1510's `remoteClient.SceneAgent is not ScenePresence sp`, which
    /// Ferroan reads as an absent presence and which logs nothing. 1513's
    /// `GetGroupByPrim` is [`StoredScene::root_local`], which resolves a
    /// linkset member to its root as `part.ParentGroup` does, and 1514's null
    /// test is that read's `None`.
    pub(super) fn client_on_object_detach(&mut self, agent: Uuid, local_id: u32, now: Instant) {
        if !self.attachments.enabled() {
            return;
        }
        if !self.presences.contains_key(&agent) {
            return;
        }
        let Some(root) = self.objects.root_local(local_id) else {
            return;
        };
        self.detach_single_attachment_to_inv(agent, root, now);
    }

    /// `AttachmentsModule.Client_OnDetachAttachmentIntoInv` (1518–1534),
    /// reached from packet 397 (`DetachAttachmentIntoInv`), whose handler
    /// `HandleDetachAttachmentIntoInv` (`LLClientView.cs` 9402–9412) checks
    /// `ObjectData.AgentID` against the client's own agent and invokes with the
    /// item id. 397's `ObjectData` is a `Single` block, so one post carries one
    /// item (`message_template.msg` 8589–8595).
    ///
    /// 1525–1532 walk the presence's attachments and detach the FIRST whose
    /// `FromItemID` equals the packet's and is not zero, then return. The nil
    /// test at 1528 is why a temp attachment is never matched: its item id is
    /// zero and 932's branch would take it.
    pub(super) fn client_on_detach_attachment_into_inv(
        &mut self,
        agent: Uuid,
        item: Uuid,
        now: Instant,
    ) {
        if !self.attachments.enabled() {
            return;
        }
        if !self.presences.contains_key(&agent) {
            return;
        }
        // 1525: the copy the loop walks, for the reason `derez_attachments`
        // gives.
        let attachments = self.attachments_of(agent);
        for attachment in &attachments {
            let from_item = self.objects.group_meta(attachment.root_local_id).0;
            if from_item == item && !from_item.is_nil() {
                self.detach_single_attachment_to_inv(agent, attachment.root_local_id, now);
                return;
            }
        }
    }

    /// `AttachmentsModule.DetachSingleAttachmentToInv` (916–977), in the pin's
    /// order: the wearer refusal (918–925), the two clears (927–928), the temp
    /// branch (932–950), the debug line (952–955), then under the
    /// `AttachmentsSyncLock` (965) the appearance detach and its save queue
    /// (970–972), the presence lift (974) and [`Self::update_detached_object`]
    /// (975).
    ///
    /// 918's `so.AttachedAvatar.NotEqual(sp.UUID)` is read the way the ground
    /// form's 839 is: Ferroan's group side carries no wearer (Q571a), so the
    /// presence's list is the read and a root is listed at most once, which
    /// makes the membership test the field comparison. The pin's warning names
    /// five values — the group's name, the wearer's name, the wearer's uuid,
    /// `so.AttachedAvatar` and the region name — and Ferroan's line carries the
    /// four it has, the group-side wearer field having none
    /// (`docs/found/Q571h.md`).
    ///
    /// The temp branch at 932–950 is the second of the two places this row
    /// writes nothing: a group with no item id leaves the appearance and the
    /// presence, the scene object is deleted and the group disposed, and no
    /// asset is stored and no item written, because "If this didn't come from
    /// inventory, it also shouldn't go there on detach. It's likely a temp
    /// attachment." (930–931). The pin's `PrepareScriptInstanceForSave(so,
    /// true)` at 934 has no Ferroan counterpart, as it has none at 963.
    ///
    /// 938's `DetachAttachment(so.FromItemID)` on that branch searches for the
    /// nil id and finds nothing, so `changed` is false and no appearance save
    /// is queued; the transcription keeps the call because the pin makes it.
    pub(super) fn detach_single_attachment_to_inv(&mut self, agent: Uuid, root: u32, now: Instant) {
        // 918–925: the wearer refusal, and its warning.
        if !self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.attachments.holds(root))
        {
            let name = self
                .objects
                .group_parts(root)
                .map_or_else(String::new, |(part, _)| part.name.clone());
            tracing::warn!(
                "[ATTACHMENTS MODULE]: Tried to detach object {name} from {} {} but it is not on that avatar's attachment list in {}",
                self.wearer_name(agent),
                agent,
                self.region_display_name()
            );
            return;
        }
        // 930–932 reads the item id first, because the gate below is asked for a
        // group with an item id only: "If this didn't come from inventory, it
        // also shouldn't go there on detach. It's likely a temp attachment."
        let from_item = self.objects.group_meta(root).0;
        // Q887's review FIX 1: the change bound's gate stands in front of the
        // script-permission and camera clears below, not behind them. A take-off
        // the record cannot carry must leave the item on with its control and
        // camera permissions intact: 927 strips two permission bits from every
        // part of the group and 928 clears the follow-cam property, and the gate
        // at the lift refused only after both had run — so an item that stayed on
        // lost the two permissions and its camera for nothing. The temporary
        // branch is not asked: a nil item id matches no record, records nothing
        // and must not be refused, and the pin runs the two clears before the
        // temp branch anyway, so a temp attachment loses the two bits exactly as
        // the ground form's does.
        if !from_item.is_nil() && !self.admits_attachment_change(agent) {
            return;
        }
        // 927: `so.RemoveScriptsPermissions(4 | 2048)`, over every part of the
        // group, as the ground detach's 898 runs it. The pin runs it before
        // the temp branch, so a temp attachment loses the two bits too.
        self.objects
            .remove_scripts_permissions(root, SCRIPT_PERMISSIONS_TO_REMOVE);
        // 928: `ClearScriptedCamera(sp, so)`, whose `?.` Ferroan's `send`
        // swallows the same way.
        self.send_clear_follow_cam_properties(agent, root);
        if from_item.is_nil() {
            // 934: `PrepareScriptInstanceForSave(so, true)` — no counterpart.
            // 936–943: the lock, the appearance detach (which finds no record
            // for a nil item and answers none), the save queue behind it and
            // the presence lift. Q887's record is not here and cannot be: the
            // lift searches by item, and no record with a nil item can exist
            // to be found. The pin answers a zero item by removing that point's
            // list and returning whether one left (645–646), never by storing
            // one, and `AppearanceAttachments::set_attachment` in
            // `scene_detach.rs` is that same branch at its 139–141, which the
            // login replay reaches through `Self::load` alike. This arm
            // therefore records nothing, for the reason it lifts nothing, and
            // the queue behind the answer stays where the pin puts it.
            let lifted = self
                .presences
                .get_mut(&agent)
                .and_then(|avatar| avatar.appearance_attachments.detach_attachment(from_item));
            if lifted.is_some() {
                self.queue_appearance_save(agent, now);
            }
            // The state 945's delete reads, taken before the lift below, for
            // the reason `AttachmentAtDelete` gives. The parts' UUIDs are read
            // before that same delete, for the reason
            // `retire_task_inventory_files` gives.
            let worn = self.attachment_at_delete(root);
            let part_uuids = self.part_uuids_of_group(root);
            self.remove_attachment(agent, root);
            // 945: `m_scene.DeleteSceneObject(so, false, false)` — its
            // broadcast at 3039–3047, and no storage delete for the reason
            // `delete_attachments_from_scene` gives.
            self.kill_derezed_group(root, agent, worn);
            // 946–947: `RemoveScriptInstances(true)` and `Dispose()`. Q450 holds
            // that Ferroan keeps no script instance to remove here, but the
            // instance is where the pin's `Control` word lives, so 946's end has
            // one counterpart in the records the group's items carried; they are
            // read before the removal hides the parts.
            let leaving = self.leaving_group_items(root);
            self.objects.remove_group(root);
            self.retire_task_inventory_files(&part_uuids);
            self.retire_control_records(&leaving);
            return;
        }
        // 952–955: the debug line, which names the group, the local id, the
        // item and the wearer.
        if self.attachments.debug_level() > 0 {
            let name = self
                .objects
                .group_parts(root)
                .map_or_else(String::new, |(part, _)| part.name.clone());
            tracing::debug!(
                "[ATTACHMENTS MODULE]: Detaching object {name} {root} (FromItemID {from_item}) for {} in {}",
                self.wearer_name(agent),
                self.region_display_name()
            );
        }
        // 957–963: "Scripts MUST be snapshotted before the object is removed
        // from the scene because doing otherwise will clobber the run flag" —
        // the reason `update_detached_object` takes its snapshot before the
        // group leaves. `PrepareScriptInstanceForSave(so, true)` has no Ferroan
        // counterpart, and neither has the pin's own note that the snapshot
        // runs outside the lock.
        // 965: the lock is structural, as it is for the ground detach.
        // 970–972: the appearance detach and the save queue behind it. The
        // record Q887 keeps is behind the same answer, and the point it carries
        // is the one the lifted record sat at. The change bound's gate is not
        // here: Q887's review FIX 1 moved it above, in front of the two clears,
        // so a take-off the record cannot carry is refused before the item that
        // stays on loses its control and camera permissions.
        let lifted = self
            .presences
            .get_mut(&agent)
            .and_then(|avatar| avatar.appearance_attachments.detach_attachment(from_item));
        if let Some(point) = lifted {
            self.note_attachment_change(agent, AttachmentChange::taken_off(point, from_item));
            self.queue_appearance_save(agent, now);
        }
        // 974: `sp.RemoveAttachment(so)` — the presence list, the group-side
        // registry and the root's point byte. The pin's 5991–5996 lifts the
        // list alone and leaves the wearer, the point and the mark for 975's
        // delete to read; Ferroan's lift retires all three, so `worn` is taken
        // before it.
        let worn = self.attachment_at_delete(root);
        self.remove_attachment(agent, root);
        // 975: `UpdateDetachedObject(sp, so, scriptedState)`.
        let save_changed = self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.presence != crate::npc::PresenceType::Npc);
        self.update_detached_object(agent, root, save_changed, worn);
    }

    /// 1096–1105 as one job to the region's save worker: `UpdateKnownItem`'s
    /// remaining half — the read-back, the six flag bits, the permission fold,
    /// the new asset, the repointed item and the viewer's create-update reply
    /// — every one of which is a service call or a frame post, and the frame
    /// thread runs none of them (D6).
    ///
    /// A full queue is this queue's own bound and reports it as one: a
    /// wearer's logout posts one job per worn attachment, up to
    /// [`crate::attachments::MAX_AGENT_ATTACHMENTS`] per presence, so the
    /// depth is outside input and the job past
    /// [`crate::attachment_save::ATTACHMENT_SAVE_JOBS`] is dropped and reported
    /// under `region.attachment-save-jobs` with the agent whose save was lost
    /// ([docs/limits/region.attachment-save-jobs.md](../../../../docs/limits/region.attachment-save-jobs.md)).
    /// A queue with no worker and a closed one are not that bound and no queue
    /// depth was measured, so those two drop the job with their own line
    /// carrying the item and the reason rather than borrow the id and an
    /// invented observed value, as [`super::scene_detach`]'s `post_item_delete`
    /// does for the ground detach's delete.
    ///
    /// 1030's `HasGroupChanged` gate and 1040's clear are not here and cannot
    /// be: Ferroan carries `timeLastChanged` and no `m_hasGroupChanged` bool,
    /// the same departure the repo records twice for the pin's
    /// `HasInventoryChanged` (`stored_scene.rs` 7622 and 7850). Every save this
    /// row posts therefore writes, where the pin writes only for a group some
    /// earlier edit marked; `docs/found/Q571h.md` records it for the manager.
    fn post_attachment_save(&self, agent: Uuid, item: Uuid, group: crate::ObjectGroup) {
        let Some(tx) = &self.attachment_save_tx else {
            // No save worker holds the receiver: the region has no inventory
            // service URI, the shape `post_item_delete`'s first arm takes.
            tracing::warn!(
                "ferroan-scene: the attachment-save queue has no worker; the inventory save of attachment item {item} for {agent} was dropped without one"
            );
            return;
        };
        let job = crate::attachment_save::AttachmentSave { agent, item, group };
        match tx.try_send(job) {
            Ok(()) => {}
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                let who = agent.to_string();
                hit(&Hit {
                    id: REGION_ATTACHMENT_SAVE_JOBS,
                    kind: Kind::Hard,
                    configured: crate::attachment_save::ATTACHMENT_SAVE_JOBS as u64,
                    observed: crate::attachment_save::ATTACHMENT_SAVE_JOBS as u64 + 1,
                    action: Action::Drop,
                    route: "attachment-save-jobs",
                    agent_id: Some(&who),
                });
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                tracing::warn!(
                    "ferroan-scene: the attachment-save queue is closed; the inventory save of attachment item {item} for {agent} was dropped without a save worker"
                );
            }
        }
    }
}

/// The group's attachment state at 1257's delete, as
/// `DeleteGroupFromScene`'s skip at 3039–3041 reads it.
///
/// Ferroan takes it before the call rather than reading it there. The pin's
/// `RemoveAttachment` (`ScenePresence.cs` 5991–5996) lifts the presence list
/// only and leaves the wearer, the point and the attach mark alone, so at 975's
/// delete and at 945's both still answer; Ferroan's
/// [`Scene::remove_attachment`] lifts the group-side registry and the root's
/// point byte with the list entry, so by then neither read is there. The two
/// differ on the inventory detach, whose 974 lift runs before 975, and on the
/// temp branch, whose 942 lift runs before 945.
#[derive(Clone, Copy)]
struct AttachmentAtDelete {
    /// 1149's `IsAttachment`, as the group-side registry answers it.
    attached: bool,
    /// 1146's `AttachmentPoint`, which `HasPrivateAttachmentPoint`
    /// (`SceneObjectGroup.cs` 467–474) ranges over.
    point: u8,
}
