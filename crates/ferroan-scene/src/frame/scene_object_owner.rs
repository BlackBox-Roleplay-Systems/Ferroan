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
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `ObjectOwner` handlers (Q757, P5.6b): the region's post into the frame's
//! inbound queue and the frame's apply behind it — `TerrainFrame::object_owner`
//! and `Scene::apply_object_owner`, with `Scene::owner_plan` resolving the
//! packet's two branches.
//!
//! This file exists while `frame.rs` is being split (Q795c): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line and the
//! dispatch arm, per the busy-file rule the dispatcher set for this item, the
//! way [`super::scene_parcel_ownership`] does for Q746's. The port of the pin's
//! `Scene.ObjectOwner` body (`Scene.Inventory.cs` 3581–3653), of its deed gate
//! (`PermissionsModule.cs` 1198–1235 behind `Scene.Permissions.cs` 1017–1033)
//! and of the two branches' part writes is [`crate::object_owner`]; the store's
//! half — the group's clone, the revised wire CRC and the persistence stamp —
//! is `StoredScene::object_owner`.

use super::*;

use crate::object_owner::OwnerPlan;

/// `Changed.OWNER` (`SceneObjectPart.cs` 48–65's enum, the member at 57): the
/// flag `Scene.Inventory.cs` fires per part through `TriggerScriptChangedEvent`
/// — at 3614 on the god branch and at 3641 on the deed's — and the only post of
/// it this row makes. [`super::scene_script_attach`] carries the same value for
/// Q478's temp wearer under its own associated const; an associated const on
/// `Scene` collides across two modules, so this row's sits at module scope the
/// way [`super::scene_return_objects`] puts its `SlConst` rows.
const CHANGED_OWNER: i32 = 128;

impl TerrainFrame {
    /// `ObjectOwner` (Q757): the region's post, carrying the header's new owner
    /// and group and every local id the packet listed in its own order. One
    /// inbound slot, no answer; a full queue drops it, as the packet's other
    /// posts do.
    pub fn object_owner(
        &self,
        agent: Uuid,
        owner_id: Uuid,
        group_id: Uuid,
        local_ids: Vec<u32>,
    ) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectOwner {
            agent,
            owner_id,
            group_id,
            local_ids,
        })
    }
}

impl Scene {
    /// `Scene.ObjectOwner` (`Scene.Inventory.cs` 3581–3653, Q757): the packet's
    /// own gate, one branch per distinct group, and the second walk that
    /// answers the asker.
    ///
    /// Every size on this path comes from the packet and is bounded where it
    /// enters. The id list is the format's `ObjectData` Variable block
    /// (`message_template.msg` 2203–2205), whose count is one byte, so a post
    /// carries at most 255 ids; the dedupe walk holds one root per distinct
    /// group, so at most 255 of them, and its membership scan is the 255×255
    /// that bound allows. The per-group work reads the group's own id list, and
    /// every listed id must resolve to a part the region holds, so the whole
    /// pass is bounded by `region.objects` (100,000) and each group by
    /// `region.linkset-prims` (`crate::objects::MAX_LINKSET_PRIMS`, 10,000);
    /// the offer list is one entry per part of that group. The post itself
    /// rides `region.scene-inbound`, whose 256-deep queue refuses it like the
    /// other inbound posts do.
    ///
    /// No bound here is new, so no new limit id is owed: the 255 is the wire
    /// format's own count byte, which the circuit documents the same way at
    /// every other Variable list it copies (`circuit.rs` 551–553, 3418–3419,
    /// 3489–3490), and the two region bounds above already hold rows.
    pub(super) fn apply_object_owner(
        &self,
        agent: Uuid,
        owner_id: Uuid,
        group_id: Uuid,
        local_ids: &[u32],
    ) {
        // 3584–3588: a caller who is not a god and names an owner is refused
        // before either walk runs, so no group is touched and the asker gets no
        // properties either — the pin's `return`, not a `continue`. What it
        // reads is `Permissions.IsGod(remoteClient.AgentId)`, the administrator
        // rule, and not the presence's god mark [`Self::is_god_mode`] holds.
        if !owner_id.is_nil() && !self.is_god(agent) {
            return;
        }
        // 3592–3600: the dedupe walk. The pin compares `SceneObjectGroup`
        // references; Ferroan's key is the root local id the store resolves a
        // listed id to, which is what `part.ParentGroup` answers.
        let mut roots: Vec<u32> = Vec::new();
        for &local_id in local_ids {
            // 3594–3596: an id the region does not have — gone, hidden or never
            // admitted — is skipped, as `GetSceneObjectPart`'s null is.
            if self.objects.view(local_id).is_none() {
                continue;
            }
            let Some(root) = self.objects.root_local(local_id) else {
                continue;
            };
            // 3598–3599: `!groups.Contains(part.ParentGroup)`.
            if roots.contains(&root) {
                continue;
            }
            roots.push(root);
        }
        // 3602–3644: one branch per distinct group, in the order the list named
        // it. The pin walks a `List<SceneObjectGroup>` and so does this.
        for &root in &roots {
            let Some(plan) = self.owner_plan(agent, root, owner_id, group_id) else {
                // 3621–3622: the gate refused, and the pin's `continue` skips
                // this group's writes while the second walk still answers the
                // asker below.
                continue;
            };
            // The store's half: the plan over the group's clone, every part's
            // wire CRC revised by the branch's own steps, and the stamp that
            // carries a new owner across a restart.
            if self.objects.object_owner(root, &plan).is_none() {
                continue;
            }
            let Some(ids) = self.objects.group_local_ids(root) else {
                continue;
            };
            // 3614 and 3641: the owner-changed event on every part of the
            // group, the root included, because both branches walk `sog.Parts`
            // (695), which is the whole linkset in insertion order with the
            // root first (2900).
            for &id in &ids {
                self.post_part_changed(id, CHANGED_OWNER);
            }
            // 3617 and 3635: `ScheduleGroupForFullUpdate` (`SceneObjectGroup.cs`
            // 4047–4063), a full update per part to every viewer — the root and
            // every other part, so the list carries the whole group and not the
            // root alone the way the buy path's does.
            let offers: Vec<Offer> = ids.iter().map(|id| Offer::Full(*id)).collect();
            self.offer_edit(&offers);
        }
        // 3646–3652: the second walk runs over the **raw** list, duplicates
        // kept, so a packet naming one prim twice asks for its properties twice
        // and an id the region does not have is skipped again. Ferroan's
        // property feed keeps one slot per local id, so the repetition lands
        // once where the pin sends twice; `docs/found/Q757.md` records that and
        // the three other words the pin carries and Ferroan does not.
        for &local_id in local_ids {
            self.offer_properties(agent, local_id);
        }
    }

    /// The branch the packet took for one group, or `None` where the pin answers
    /// no.
    ///
    /// The god branch (3604–3618) carries no gate of its own: `CanDeedObject`
    /// never runs on it, because 3584–3588 has already refused a caller who is
    /// not a god and names an owner. `SetGroup` (6597–6617) has no permission
    /// check either, so the branch writes whatever group the packet named, a nil
    /// group included, and un-groups the linkset.
    ///
    /// The deed branch (3619–3643) runs [`crate::object_owner::can_deed_object`]
    /// first. Its memberships come from the login-time cache the region fetched
    /// asynchronously when the presence was created, so the frame never waits
    /// for the group service: an unreachable one leaves the map empty and the
    /// gate answers no, which is the brief's own reading of
    /// `GroupMemberPowers` (562–574).
    fn owner_plan(
        &self,
        agent: Uuid,
        root: u32,
        owner_id: Uuid,
        group_id: Uuid,
    ) -> Option<OwnerPlan> {
        let groups = self.login_groups(agent);
        // Two `None`s mean the same thing here, so they flatten into one:
        // `with_target`'s own, where the store cannot resolve the root into a
        // linkset, and the closure's, where the pin answers no — the
        // `GetSceneObjectPart` null at 3594–3596 and the refused gate at
        // 3621–3622. Both are the caller's `continue`.
        self.with_target(root, |target| {
            if !owner_id.is_nil() {
                return Some(OwnerPlan::SetOwner {
                    owner: owner_id,
                    group: group_id,
                });
            }
            let context = crate::object_owner::DeedContext {
                agent,
                mode: self.permission_mode,
                // `m_bypassPermissionsValue` (`PermissionsModule.cs` 82), whose
                // initializer is true and whose only writer is the permissions
                // console's setter, which this row does not port. Every other
                // gate in the crate reads it the same way.
                bypass_value: true,
                // `sp.IsGod` (1214), the presence's god mark, and not the
                // administrator rule 3584 read.
                is_god: self.is_god_mode(agent),
                // `sp is null || sp.IsDeleted` (1203–1204), behind the facade's
                // own `client.SceneAgent is null` (1022–1023). Ferroan's
                // presence list holds no deleted presence, so `Active` is the
                // whole of the test.
                present: self.presence_state(agent) == PresenceState::Active,
                memberships: &|group| groups.get(&group).copied(),
            };
            crate::object_owner::can_deed_object(&context, target.root, &target.masks, group_id)
                .then_some(OwnerPlan::Deed { group: group_id })
        })
        .flatten()
    }
}
