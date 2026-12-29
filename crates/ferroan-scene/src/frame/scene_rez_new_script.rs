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
//     (RezScript 2575-2585, RezNewScript 2655-2659 and 2667-2742)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (AddInventoryItem 1072-1108 and CreateScriptInstance 454-564, whose
//      order this door keeps)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanCreateObjectInventory 2445-2470)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (CanCreateObjectInventory 1086-1098, the handler fan-out the gate runs
//      through and answers true when nothing is subscribed)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleRezScript 10652-10686 and its registration 8615)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The texts are licenses/OpenSimulator-BSD-3-Clause.txt.
//
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q897's (P5.103a) new-script arm: the viewer's `RezScript` (304) put into an
//! object's Contents, in its own file per the row's busy-file rule as Q856's
//! task-inventory door is. `frame.rs` carries only the `mod` line, the two
//! `TerrainFrame` fields, the bound, the `Request::RezNewScript` variant and its
//! dispatch arm; the fork, the gate, the write, the viewer update and the four
//! doors the region's worker reaches live here.
//!
//! The act is one packet and two arms, and [`Scene::apply_rez_new_script`]
//! carries the first. `Scene.RezScript` (`Scene.Inventory.cs` 2575-2585) forks
//! on `itemBase.ID.IsZero()`: a zero id is the viewer's "New Script" and goes to
//! `RezNewScript` (2667-2742), any other id goes to
//! `RezScriptFromAgentInventory` (2594-2647), which reads the agent's own
//! inventory through `InventoryService.GetItem` and is a later row's — the row
//! names it open, and the fork stays in the scene rather than in the decoder so
//! that arm is witnessed here and not dropped at the wire. It is not logged:
//! dragging an existing script into an object is a normal viewer action, and a
//! line per drag would train an operator to ignore the one that matters.
//!
//! Three things the pin runs on this path have no Ferroan counterpart and are
//! not faked: `InvalidateEffectivePerms` and `AggregateInnerPerms` (2734 and
//! `SceneObjectPartInventory.cs` 1106), whose Ferroan reading is the mask the
//! permissions module computes per question rather than a stored one;
//! `EventManager.TriggerNewScript` (2737), which no module in this repository
//! subscribes to; and `ParentGroup.ResumeScripts` (2739), whose counterpart is
//! the held-start door the region's worker walks a seed through, so a script
//! this row admits is started through it and not resumed.
//!
//! The order the pin keeps is the order this keeps. `AddInventoryItem` (2731)
//! lands the row and fires `Changed.INVENTORY` (1104) only when it landed
//! (`if(!added) return;`, 1098-1099); `CreateScriptInstance` (2732) then reads
//! the part's items again and refuses with "TaskItem ID {0} could not be found"
//! (500-509) when the add did not; and only `RezScript`'s
//! `partWhereRezzed?.SendPropertiesToClient` (2584) reaches the viewers, and it
//! runs whatever the add did. So the write and the seed's answer are one step,
//! the changed event rides a landed add alone, and the properties update runs
//! on every path that resolved a part.

use super::*;

use ferroan_diag::{Kind, refuse};

use crate::rez_script::{RezScriptAnswer, RezScriptJob};

/// `Changed.INVENTORY` (`SceneObjectPart.cs` 47-65's enum, the member at 50):
/// the flag `AddInventoryItem`'s not-allowed-drop branch fires through
/// `TriggerScriptChangedEvent` (`SceneObjectPartInventory.cs` 1104), and the
/// one of this row's two viewer-facing writes the scripts of the prim can
/// hear. `frame/scene_inventory_edits.rs` holds the same value as an
/// associated constant of its own `impl Scene`, and `changed.rs` records the
/// rule both follow for a flag raised from two places — `CHANGED_OWNER` is
/// declared twice on purpose, once per raiser — but two associated constants of
/// one inherent impl collide however far apart the modules declaring them are,
/// so this one is a module constant and not an associated one.
const CHANGED_INVENTORY: i32 = 1;

impl TerrainFrame {
    /// One `RezScript` (304) off the circuit, bound for the region's
    /// new-script worker (Q897, P5.103a). The worker asks
    /// [`Self::rez_new_script_apply`] for the gate and the write and then
    /// fetches and starts the script, because the frame thread does no I/O
    /// (D6, D39) and the script's text is an asset.
    ///
    /// A full queue refuses and reports [`ferroan_diag::REGION_REZ_NEW_SCRIPT_JOBS`];
    /// a closed one, with no worker, drops the job with a log line. Either way
    /// nothing is put into the object's Contents and the viewer is told nothing,
    /// which is the pin's answer for a region that cannot do the act: its
    /// `OnRezScript` is null and `HandleRezScript` returns at 10654-10655
    /// before it reads the packet.
    pub fn rez_new_script(&self, job: RezScriptJob) -> Result<(), TerrainError> {
        match self.rez_new_script_tx.try_send(job) {
            Ok(()) => {}
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                refuse(
                    REGION_REZ_NEW_SCRIPT_JOBS,
                    Kind::Hard,
                    REZ_NEW_SCRIPT_JOBS as u64,
                    REZ_NEW_SCRIPT_JOBS as u64 + 1,
                    "rez new script",
                );
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(job)) => {
                log::warn!(
                    "ferroan-scene: no new-script worker; script {} was not put into the object",
                    job.name
                );
            }
        }
        Ok(())
    }

    /// The region's new-script worker takes this once.
    pub fn rez_new_script_inbox(&self) -> Option<tokio::sync::mpsc::Receiver<RezScriptJob>> {
        self.rez_new_script_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
    }

    /// The gate and the write for one [`RezScriptJob`], on the frame thread:
    /// the post the region's worker makes before it fetches, and the answer
    /// carries the seed to start or nothing to start (Q897, P5.103a).
    ///
    /// The two are one round trip and not two, because the pin's order will not
    /// split: `RezNewScript` gates, writes and returns the part (2667-2742) and
    /// `CreateScriptInstance` reads the row the write landed (2732, over
    /// `SceneObjectPartInventory.cs` 500-509), so a seed that named an item the
    /// write refused would have to be caught between the two or not at all. A
    /// stopped frame answers [`TerrainError::Stopped`] and the worker starts
    /// nothing, which is the state a shutdown leaves the region in.
    pub fn rez_new_script_apply(
        &self,
        agent: Uuid,
        job: RezScriptJob,
    ) -> Result<Pending<RezScriptAnswer>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::RezNewScript {
            agent,
            job: Box::new(job),
            reply,
        })?;
        Ok(answer)
    }

    /// Start one script the viewer put into an object's Contents, on the
    /// region's script thread (Q897, P5.103a). The load posts `state_entry` and
    /// **no** `on_rez`: `RezNewScript` calls
    /// `CreateScriptInstance(taskItem, 0, false, DefaultScriptEngine, 1)`
    /// (`Scene.Inventory.cs` 2732) and `PostOnRez` is false there, so the one
    /// fact that tells this door apart from the agent-inventory rez's
    /// ([`Self::start_rez_script`]) is the post and not the arrival change —
    /// both carry `StateSource.NewRez`, whose `ArrivalChange` is 0
    /// (`PhloxExecutionScheduler.cs` 619-638). [`NEW_SCRIPT_ARRIVAL`] is that
    /// shape, and the start parameter is 0 as the pin passes.
    ///
    /// `source`, `parcel_allows`, `sink` and `layout` answer exactly as
    /// [`Self::start_region_script`]'s do, including the re-read: the frame
    /// answers [`RegionScriptOutcome::Stopped`] for a part, item or
    /// `ScriptRunning` flag the live layers no longer hold — which is the add's
    /// refusal arriving here, the pin's "TaskItem ID {0} could not be found"
    /// (`SceneObjectPartInventory.cs` 500-509) — and
    /// [`RegionScriptOutcome::MissingAsset`] for an empty source, the grid's
    /// missing default script asset (`SceneObjectPartInventory.cs` 533-543).
    ///
    /// The item must already be stored. The re-read walks
    /// `scene.objects.live_item(item.part_id, item.item_id)`, so this is called
    /// after [`Self::rez_new_script_apply`] has landed the row and never before.
    pub fn start_new_script(
        &self,
        item: RegionScriptItem,
        source: &[u8],
        parcel_allows: bool,
        sink: RegionSink,
        layout: EngineLayout,
    ) -> Result<Pending<RegionScriptOutcome>, TerrainError> {
        let (reply, answer) = pending();
        if let Err(error) = ferroan_scripting::admit_source_len(source.len()) {
            let _ = reply.send(RegionScriptOutcome::Refused(error.to_string()));
            return Ok(answer);
        }
        self.request(Request::StartRegionScript {
            item,
            source: source.to_vec(),
            arrival: NEW_SCRIPT_ARRIVAL,
            parcel_allows,
            sink,
            layout,
            reply,
        })?;
        Ok(answer)
    }
}

impl Scene {
    /// `RezNewScript`'s body (Q897, P5.103a), on the frame thread: the fork,
    /// the gate, the write and the viewer update, answering the seed the
    /// region's worker starts. The part, the permissions module and the stored
    /// scene do all of it and none of it needs I/O, so this is the frame's half
    /// of the act and the worker's half is the asset fetch and the start.
    ///
    /// The answer is [`RezScriptAnswer::stopped`] on the pin's two `return
    /// null`s and on the arm this row does not carry, and carries a seed
    /// otherwise — **including** when the write refused, because the pin's
    /// `AddInventoryItem` is void and `RezNewScript` returns the part whatever
    /// the add did (2741). The worker's start then finds no task item and
    /// answers [`RegionScriptOutcome::Stopped`], which is the pin's own
    /// "TaskItem ID {0} could not be found" (`SceneObjectPartInventory.cs`
    /// 500-509) and the reason a refusal needs no answer of its own here.
    pub(super) fn apply_rez_new_script(&self, agent: Uuid, job: RezScriptJob) -> RezScriptAnswer {
        // `Scene.RezScript` (2579): a zero id is the viewer's "New Script".
        if !job.item_id.is_nil() {
            // `RezScriptFromAgentInventory` (2594-2647), which reads the
            // agent's inventory through `InventoryService.GetItem` and is the
            // row's open half. Stopped, and not logged: see the module doc.
            return RezScriptAnswer::stopped();
        }
        // `GetSceneObjectPart(itemBase.Folder)` (2670) — "The part ID is the
        // folder ID!" (2669) — and the null the pin returns at 2677.
        let Some(local_id) = self.objects.local_of_uuid(job.part) else {
            return RezScriptAnswer::stopped();
        };
        // `Permissions.CanCreateObjectInventory(itemBase.InvType, part.UUID,
        // agentID)` (2680), over the module's 2445-2470 and the null refusal
        // at 2685.
        if !self.can_create_object_inventory(agent, local_id) {
            return RezScriptAnswer::stopped();
        }
        // `GetDefaultScriptAsset(ref flags)` (2692), the only arm reachable on
        // every layout Ferroan can load.
        let (asset_id, flags) = crate::rez_script::default_script_asset(job.flags);
        // `UUID.Random()` (2707) drawn here so the seed names the row that
        // lands, and the initializer at 2705-2729 over the job's own words.
        let item_id = Uuid::new_v4();
        let item = crate::rez_script::new_script_item(&job, item_id, asset_id, flags);
        // `part.Inventory.AddInventoryItem(taskItem, false)` (2731). The pin
        // fires `Changed.INVENTORY` only when the add landed (1098-1104), so
        // the event rides the landed answer alone.
        let landed = self.objects.add_script_item(local_id, item).is_some();
        if landed {
            self.post_part_changed(local_id, CHANGED_INVENTORY);
        }
        // `partWhereRezzed?.SendPropertiesToClient(remoteClient)` (2584), which
        // `RezScript` runs whatever the add did.
        self.offer_edit(&[Offer::Full(local_id)]);
        RezScriptAnswer {
            seed: Some(RegionScriptItem {
                item_id,
                part_id: job.part,
                asset_id,
            }),
        }
    }

    /// `CanCreateObjectInventory` for one addressed part (Q897, P5.103a): the
    /// gate `RezNewScript` runs at `Scene.Inventory.cs` 2680, over the
    /// permissions module's body at `PermissionsModule.cs` 2445-2470 and the
    /// scene's handler fan-out at `Scene.Permissions.cs` 1086-1098. The gate
    /// itself is [`crate::ActionPermissions::can_create_object_inventory`], and
    /// the three reads around it are the ones `can_edit_object_inventory`
    /// (`frame/scene_task_inventory_file.rs`) takes for the same object: the
    /// login-groups map, the presence, the administrator rule, the region's
    /// bypass pair and the attachment state of the part the request addresses.
    ///
    /// The pin passes `part.UUID` and resolves it with `GetGroupByPrim`
    /// (2455), so the gate reads the **group** the addressed part belongs to and
    /// not the part's own words: `with_target_attachment` hands the body the
    /// store's own borrow of both, and `object_mask`'s root is the group. A
    /// request naming a linkset member is therefore read for the group that
    /// holds it, the resolution the neighbouring gates give.
    ///
    /// `GetGroupByPrim` answering null (2456-2457) is the caller's `None`
    /// target, and the caller has already resolved the part through
    /// `local_of_uuid` — the pin's own order, `GetSceneObjectPart` at 2670
    /// ahead of the gate at 2680 — so a part the world does not have is
    /// refused before this runs and never reaches the mask.
    fn can_create_object_inventory(&self, agent: Uuid, local_id: u32) -> bool {
        let groups = self.login_groups(agent);
        let presence = self.presence_state(agent);
        let administrator = self.is_administrator(agent);
        let bypass = self.objects.bypass_permissions();
        let attachment = self.objects.is_attachment(local_id);
        let script_editors_admins_only = self.objects.script_editors_admins_only();
        self.with_target_attachment(local_id, attachment, |target| {
            let actor = ActionPermissions {
                agent,
                is_god: false,
                mode: if bypass {
                    PermissionMode::Bypass
                } else {
                    PermissionMode::Enforce
                },
                membership: None,
                presence,
                administrator,
                bypass_value: bypass,
                script_editors_admins_only,
                service_group_powers: &|group| groups.get(&group).copied(),
                friend_grant: &no_friend_grant,
            };
            actor.can_create_object_inventory(target)
        })
        .unwrap_or(false)
    }
}
