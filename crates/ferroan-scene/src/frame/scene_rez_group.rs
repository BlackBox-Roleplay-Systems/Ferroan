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
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.Inventory.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q851: one planned rez group of several parts, installed while the region
//! runs.
//!
//! The pin's door is `InventoryAccessModule.RezObject`'s placement loop
//! (944–1135 at Pin10 `7dbaf74dd6`): for every group `Scene.GetObjectsToRez`
//! returned (`Scene.Inventory.cs` 3138–3225), `ResetIDs` (1080), `SetGroup`
//! (1097), the position write (1110), then `Scene.AddNewSceneObject(group,
//! true, false)` (1111) — one call for the whole group, however many parts it
//! holds — and, off the attachment branch, `CreateScriptInstances` (1114),
//! `ResumeScripts` (1115) and `ScheduleGroupForUpdate(PrimUpdateFlags
//! .FullUpdatewithAnimMatOvr)` (1117). The plan half of that lives in
//! [`crate::inventory_rez`], which walks every part; what was missing was the
//! insert half, and [`Scene::rez_inventory`] refused a group of more than one
//! part until Q851.
//!
//! The insert is the way the other two post-startup multi-part routes already
//! take — `Scene::take_incoming` for a crossing object (Q78) and
//! [`oar_objects_place`](super::oar_objects::Scene::oar_objects_place) for an
//! archive — because the pin reaches all three through the same
//! `SceneGraph.AddSceneObject` (444–534) and the same
//! `SceneObjectGroup.AttachToScene` (2378–2412):
//!
//! * `SceneGraph.AddSceneObject` clamps every part's scale (474–487) and
//!   `AttachToScene` allocates the local ids — the root first, then the
//!   children in `PartsInLinkOrder` — with each child's `ParentID` the new
//!   root's (2378–2412), which is the id block below;
//! * the physics bodies come from one mark on the root:
//!   `SceneObjectGroup.ApplyPhysicsToParts` (3163–3188) re-applies a group of
//!   more than one part from the root, to the root and then to every member,
//!   and [`StoredScene::commit_link`](crate::stored_scene::StoredScene::commit_link)
//!   stamps the root dirty, so [`sync_prim_bodies`](super::run::Scene::sync_prim_bodies)
//!   rebuilds the group's one compound from `physics_prims(root)`, which walks
//!   every member;
//! * the client updates are one schedule per part, flushed in link order:
//!   `ScheduleGroupForUpdate` (4096–4115) marks the root and every child and
//!   `SceneObjectGroup.Update` sends `RootPart` first and then
//!   `PartsInLinkOrder`. [`link::plan_arrival`] is that schedule with the
//!   `FullUpdatewithAnimMatOvr` word, and
//!   [`Scene::offer_scheduled`] sends it, one full update per part, to every
//!   open viewer at once;
//! * persistence needs no call of its own: the committed group is a runtime
//!   linkset root, which [`StoredScene::live_roots`] yields and
//!   [`crate::persist::save_groups`] writes part by part keyed by the part
//!   `uuid` with the root's group id, so the group is there after a restart.
//!
//! Two divergences from the single-part rez, both in favour of the pin's own
//! 1117 schedule: the group takes its offer word from [`link::plan_arrival`]
//! rather than from [`rezzed_update_flags`](crate::stored_scene::rezzed_update_flags),
//! and no delayed second offer is queued on `rez_follow`, which the single-part
//! path uses for a viewer that already took the first block. The second is the
//! finding [docs/found/Q851.md](../../../../docs/found/Q851.md) records. The pin
//! sends one schedule per group here too, and the two words are derived
//! differently: the arrival schedule reads the animation bit off the group's
//! first part and the material bit off the part's materials, while
//! `rezzed_update_flags` reads both off the part's own shape and gates the
//! material bit on a non-empty override list that is not a probe.
//! [`StoredScene::request_update`](crate::stored_scene::StoredScene::request_update)
//! recomputes the material bit from the part's materials whenever a viewer
//! asks, as the arrival schedule does.
//!
//! An attachment of several parts comes through the same door:
//! `GetObjectsToRez`'s `isSingleObject || isAttachment` arm
//! (`Scene.Inventory.cs` 3158–3180) deserialises the asset whole, exactly as a
//! single object's does, so a linked asset rezzed into a hand is one
//! group of several parts, and the seat takes the root. The pin refuses a
//! *coalesced* asset for an attachment (`InventoryAccessModule.cs`
//! 917–922, "You can't attach multiple objects to one spot"), which
//! [`crate::inventory_rez::plan_rez`] already answers; a single linked asset
//! is not that case and is seated here.

use super::*;

impl Scene {
    /// One planned rez group of several parts, installed as a runtime linkset
    /// and offered to every open viewer at once (Q851).
    ///
    /// `seeds` takes the `on_rez` seeds of **every** part's task inventory, in
    /// the group's part order and each part's own inventory order: the pin's
    /// `CreateScriptInstances` (`SceneObjectGroup.Inventory.cs` 63–82) loops
    /// all parts and each part's `CreateScriptInstances`
    /// (`SceneObjectPartInventory.cs` 369–387) loops that prim's script items.
    /// The worker starts them through [`TerrainFrame::start_rez_script`] after
    /// this answer, naming the part `uuid` the seed carries.
    ///
    /// The answer is the pin's own: `false` is the seat refusing
    /// (`AttachObjectInternal` 613–746, which `RezSingleAttachmentFromInventoryInternal`
    /// calls at 1359), and the pin then leaves the answer null, the item
    /// unclaimed and the group lifted again (1368–1374).
    pub(super) fn rez_linked_group(
        &mut self,
        agent: Uuid,
        group: ObjectGroup,
        selected: bool,
        attachment: Option<inventory_rez::AttachmentRez>,
        seeds: &mut Vec<RegionScriptItem>,
    ) -> bool {
        let ObjectGroup {
            from_item_id,
            rez_parameter,
            mut parts,
        } = group;
        // `plan_rez` skips a group with no root, so this never fires; the shape
        // keeps the answer total.
        if parts.is_empty() {
            return true;
        }

        // `AddSceneObject`'s `m_clampPrimSize` loop (SceneGraph.cs 474–487)
        // clamps every part's scale with the non-physical bounds, and
        // `AttachToScene`'s `ApplyPhysicsToParts` → `ApplyPhysics` →
        // `AddToPhysics` → `ClampScale` (SceneObjectGroup.cs 3163–3188,
        // SceneObjectPart.cs 5039–5042) then clamps the parts that receive an
        // actor from the **root's** effective flags; `clamp_new_group` is that
        // pair, and a child's own physics flag plays no part in the choice of
        // bound. The region's object bound is not spent here: the plan already
        // asked `CanRezObject` for the whole rez's part count, and a second
        // spend would report `region.objects` twice for one refusal.
        //
        // The attachment half is passed, not inferred (Q851). The pin sets
        // `group.IsAttachment` before insertion (`InventoryAccessModule.cs`
        // 1094, ahead of `AddNewSceneObject` at 1120), and `IsAttachmentCheckFull`
        // (`SceneObjectGroup.cs` 816–819) reads that flag first: a first wear of
        // a chest attachment has a root whose stored shape carries no attachment
        // point, so the shape alone answers false and the child would be clamped
        // to the physical bound — 20 m measured 10 m in the probe. The plan
        // already knows the answer, and this is the one add path that does.
        //
        // The ground arm answers `Some(false)`, which is the inference's own
        // answer here and not an override of it, so the flag cannot suppress a
        // clamp the pin would skip. `plan_rez`'s `ClearPartAttachmentData` leg
        // (`InventoryAccessModule.cs` 1082–1120, ported at `inventory_rez.rs`)
        // has already zeroed every part's state byte by the time a ground rez
        // reaches this call when the root is a prim, and a root that is not a
        // prim fails 819's first clause either way; `None` and `Some(false)`
        // therefore coincide on that arm and differ only where the plan cannot
        // reach, which is the wear.
        self.objects
            .clamp_new_group(&mut parts, Some(attachment.is_some()));

        // `AttachToScene` (SceneObjectGroup.cs 2378–2412) allocates the local
        // ids: the root first, whose `ParentID` takes 0, then the children in
        // `PartsInLinkOrder`'s stable order, each child's `ParentID` the new
        // root's. `link::parts_in_order` is that order as indices, so the ids
        // and the offer below walk one and the same permutation.
        let order = link::parts_in_order(&parts);
        let root_id = self.local_ids.allocate();
        parts[0].local_id = root_id;
        parts[0].parent_id = 0;
        for &index in order.iter().skip(1) {
            parts[index].local_id = self.local_ids.allocate();
            parts[index].parent_id = root_id;
        }

        // `ScheduleGroupForUpdate(PrimUpdateFlags.FullUpdatewithAnimMatOvr)`
        // (1117), which `ScheduleGroupForUpdate` (4096–4115) skips whole while
        // no client is connected.
        let watching = self.viewers.keys().any(|viewer| self.is_open(viewer));
        let schedules = link::plan_arrival(&parts, watching);

        // `AddNewSceneObject` (1111) with `sendClientUpdates` false, so the
        // commit installs the group and offers nothing; the root takes the
        // `Rezzed` stamp `commit_duplicate` writes for a group the region made
        // this session. `1084–1088`'s `RezSelected` arm sets two things and the
        // commit and the line after it are those two: `group.IsSelected = true`
        // is the `set_selected` below, and `group.RootPart.CreateSelected = true`
        // is the flag the commit builds the root's block with, so the owner's
        // first block carries `CreateSelected` and a later one does not
        // (`LLClientView.cs` 7580–7587 clears it after the owner's). `selected`
        // is already the pin's `RezSelected && !attachment` (`plan_rez`, 802),
        // and an attachment arm below takes no offer at all.
        let meta = (from_item_id, rez_parameter);
        self.commit_new_group(&parts, &schedules, meta, selected);
        self.objects.stamp_rezzed(root_id);
        if selected {
            self.objects.set_selected(root_id, true);
        }

        for part in &parts {
            for item in &part.items {
                if item.inv_type == INV_TYPE_LSL {
                    seeds.push(RegionScriptItem {
                        item_id: item.item_id,
                        part_id: part.uuid,
                        asset_id: item.asset_id,
                    });
                }
            }
        }

        // `InventoryAccessModule.cs` 1092–1095's `else` arm and 1119–1120's
        // add with `sendClientUpdates` false: the comment at 1101–1107 is that
        // scheduling a full update here makes some clients fail to display the
        // attachment, because the seat sends the group's own update later. So
        // the attachment arm takes no offer, as the single-part arm above it
        // does.
        //
        // The seed loop above runs on this path too, and that is the pin's own
        // order and not a divergence: the pin's 1114 `CreateScriptInstances`
        // sits inside `if (!attachment)`, so its rez starts nothing here and the
        // attach's `ResumeScripts` — what 1359's `resumeScripts` true asks for,
        // at 735 — does. `ResumeScripts` has no asynchronous door for the frame
        // thread (D6), so the seeds ride the worker after this answer instead,
        // and the order the pin keeps — seat, then create — holds exactly as the
        // single-part arm's does (Q571e).
        let Some(attachment) = attachment else {
            self.offer_scheduled(&parts, &schedules);
            return true;
        };
        // No `set_from_item` as the single-part arm has one, and the id the
        // seat reads back is already there: that arm's `insert_runtime` carries
        // no group metadata, while `commit_new_group` above wrote
        // `(from_item_id, rez_parameter)` through `commit_link`'s
        // `link_meta.insert(root, meta)`. A second write of the same pair is
        // what `1307–1308`'s `so.FromItemID = item.ID` asks the *plan* for, and
        // [`crate::inventory_rez::plan_rez`] ran it.
        if !self.attach_object_internal(
            agent,
            root_id,
            attachment.point,
            false,
            true,
            true,
            attachment.append,
        ) {
            self.lift_failed_attachment(agent, root_id);
            return false;
        }
        true
    }
}
