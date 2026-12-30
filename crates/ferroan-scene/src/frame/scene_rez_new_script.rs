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
// The parcel rule and the may-run-here walk are ported from
// Source/Phlox.ScriptEngine/PhloxEngine.cs and
// Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs, both of which carry a
// second notice:
//
// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
// Copyright (c) 2015, InWorldz Halcyon Developers
//
// under the same BSD-3-Clause terms (see licenses/Halcyon.txt and
// licenses/OpenSimulator-BSD-3-Clause.txt).
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//     (ParcelAllowsScripts 1487-1494 with the owner test at 1489, the
//      AllowOtherScripts test at 1490 and the group clause at 1492-1493;
//      ScriptMayRunHere 1510-1526 with GetLandObjectClippedXY at 1519 and the
//      ParcelAllowsScripts call at 1520; HasOrIsLoading 2112-2113; the
//      transient-suspend comment at 2247-2250; RequestResume 2275 inside
//      ResumeScript 2273-2277)
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//     (EvaluateParcelRule at 404 for an owner change and at 594 for every
//      start, ArrivalChange 619-638 whose default answer is 0, the
//      deleted-part early return at 2762-2763 and PauseForParcel 2778-2794)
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
// The texts are licenses/OpenSimulator-BSD-3-Clause.txt and licenses/Halcyon.txt.
//
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q897's (P5.103a) new-script arm: the viewer's `RezScript` (304) put into an
//! object's Contents, in its own file per the row's busy-file rule as Q856's
//! task-inventory door is. `frame.rs` carries only the `mod` line, the two
//! `TerrainFrame` fields, the bound, the `Request::RezNewScript` variant and its
//! dispatch arm; the fork, the gate, the write, the viewer update and this
//! arm's four doors live here.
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
//! Two things the pin runs on this path have no Ferroan counterpart and are not
//! faked: `InvalidateEffectivePerms` and `AggregateInnerPerms` (2734 and
//! `SceneObjectPartInventory.cs` 1106), whose Ferroan reading is the mask the
//! permissions module computes per question rather than a stored one; and
//! `EventManager.TriggerNewScript` (2737), which no module in this repository
//! subscribes to.
//!
//! A third, `part.ParentGroup.ResumeScripts()` (2739), had none when this module
//! was written and Q897's independent review of 29 December 2026 carried it over:
//! [`Scene::resume_group_scripts`] is it now, and the held-start door the
//! region's worker walks a seed through is the counterpart of *2732* and not of
//! this — the two are different acts and the pin runs both. The difference is the
//! one the review names: starting the new item alone drops the sibling event an
//! existing script in the same linkset is owed when its owner changed.
//!
//! The order the pin keeps is the order this keeps. `AddInventoryItem` (2731)
//! lands the row and fires `Changed.INVENTORY` (1104) only when it landed
//! (`if(!added) return;`, 1098-1099); `CreateScriptInstance` (2732) then reads
//! the part's items again and refuses with "TaskItem ID {0} could not be found"
//! (500-509) when the add did not; `ResumeScripts` (2739) walks the group before
//! anything reaches a viewer; and only then `RezScript`'s
//! `partWhereRezzed?.SendPropertiesToClient` (2584), which runs after
//! `RezNewScript` has returned, reaches one viewer — the one that sent the
//! packet — and runs whatever the add did. So the write, the seed's answer and
//! the group's resume are one step, the changed event rides a landed add alone,
//! and the properties reply runs on every path that resolved a part.

use super::*;

use ferroan_diag::{Kind, refuse};

use crate::rez_script::{RezScriptAnswer, RezScriptJob};

/// `Changed.INVENTORY` (`SceneObjectPart.cs` 47-65's enum, the member at 50):
/// the flag `AddInventoryItem`'s not-allowed-drop branch fires through
/// `TriggerScriptChangedEvent` (`SceneObjectPartInventory.cs` 1104), and the
/// one of this row's two viewer-facing writes the scripts of the prim can
/// hear. `frame/scene_inventory_edits.rs` holds the same value as an
/// associated constant of its own `impl Scene`, and `changed.rs` records the
/// rule for a flag raised from more than one place — `CHANGED_OWNER` is
/// declared once per raiser on purpose — but two associated constants of
/// one inherent impl collide however far apart the modules declaring them are,
/// so this one is a module constant and not an associated one.
const CHANGED_INVENTORY: i32 = 1;

/// `Changed.OWNER` (`SceneObjectPart.cs` 48-65's enum, the member at 57): the
/// flag [`Self::resume_group_scripts`] posts for a script whose owner moved,
/// the pin's `engine.PostScriptEvent(item.ItemID, "changed", … Changed.OWNER)`
/// (`SceneObjectPartInventory.cs` 2029). A module constant for the reason
/// `CHANGED_INVENTORY` above gives, and a third raiser of the same flag,
/// declared here for the same per-raiser reason `changed.rs` records — beside
/// `frame/scene_object_owner.rs` and `frame/scene_script_attach.rs`.
const CHANGED_OWNER: i32 = 128;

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
    /// `source`, `sink` and `layout` answer exactly as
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
    ///
    /// **The parcel is not a parameter** (Q897 FIX 1). The other three start
    /// doors take the caller's answer, and this one reads it inside the frame's
    /// handler — after the re-read and before the session is driven, which is
    /// the pin's own point, `EvaluateParcelRule` at the load's completion
    /// (`PhloxExecutionScheduler.cs` 594). A caller's answer would have to
    /// travel here as a first request and arrive at the handler as a second,
    /// and a land reset landing in that gap was spent on a decision already
    /// taken: the script started paused over land that now allowed it. The
    /// frame holds the parcel map (D39) and reads it where the start is
    /// handled, so there is no gap. A false answer still lands the item and
    /// holds its events queued — [`RegionScriptOutcome::Paused`] and
    /// `PauseForParcel` (`PhloxExecutionScheduler.cs` 2778-2800).
    pub fn start_new_script(
        &self,
        item: RegionScriptItem,
        source: &[u8],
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
            parcel: ParcelDecision::ReadHere,
            sink,
            layout,
            reply,
        })?;
        Ok(answer)
    }
}

/// `PhloxEngine.ParcelAllowsScripts` (`PhloxEngine.cs` 1487-1494 at Pin10),
/// Halcyon's rule and in the pin's order: the object's owner owns the parcel, or
/// the parcel allows other scripts, or it allows group scripts and the object's
/// group is the parcel's group. No parcel: not allowed. The group test needs the
/// parcel to have a group, as core's `CanRunScript` does, because Halcyon
/// compared zero with zero.
///
/// The two bits are `ParcelFlags`' own — `AllowOtherScripts` 2 and
/// `AllowGroupScripts` 33554432 (`parcels/edit.rs` 79, 113) — and not the `0x4`
/// and `0x8` literals `llScriptDanger`'s body tests (`frame.rs` 1262-1277), which
/// that row records as a mismatch with the enum (TB349). This is the engine's own
/// enum test and it reads the real values.
fn parcel_allows_scripts(parcel: &crate::parcels::Parcel, owner: Uuid, group: Uuid) -> bool {
    use crate::parcels::edit::flags;
    // `land.OwnerID == objectOwner` (1489).
    if parcel.owner == owner {
        return true;
    }
    // `(land.Flags & (uint)ParcelFlags.AllowOtherScripts) != 0` (1490).
    if parcel.flags & flags::ALLOW_OTHER_SCRIPTS != 0 {
        return true;
    }
    // `land.Flags & AllowGroupScripts != 0 && land.GroupID.IsNotZero() &&
    // land.GroupID == objectGroup` (1492-1493).
    parcel.flags & flags::ALLOW_GROUP_SCRIPTS != 0
        && !parcel.group.is_nil()
        && parcel.group == group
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
        // at 2685. The item type is the packet's own -- `HandleRezScript`
        // (`LLClientView.cs` 10676) copies `InventoryBlock.InvType` into the
        // item the gate is handed -- so a request naming no LSL passes 2463 and
        // reaches the write on the mask alone.
        if !self.can_create_object_inventory(agent, local_id, job.inv_type) {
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
        // `part.ParentGroup.ResumeScripts()` (2739), the group-wide walk over
        // the parts the new script landed in, before anything reaches a viewer:
        // `RezScript` runs `SendPropertiesToClient` (2584) only after
        // `RezNewScript` has returned, so the pin's own order puts the walk
        // here and not after the properties reply.
        self.resume_group_scripts(local_id);
        // `partWhereRezzed?.SendPropertiesToClient(remoteClient)` (2584), which
        // `RezScript` runs whatever the add did. `SendPropertiesToClient`
        // (`SceneObjectPart.cs` 2094) is `client.SendObjectPropertiesReply(this)`,
        // and at `LLClientView.cs` 6204 that enqueues `EntityUpdatesPool.Get(entity,
        // 0, false, true)` on **that client's** `m_entityProps` — the connection the
        // packet arrived on, and not a broadcast: `RezNewScript` carries no
        // `ScheduleGroupForFullUpdate`, so nothing else reaches the other viewers.
        // [`Self::offer_properties`] is the same queue, `ViewerFeed::enqueue_object`
        // and the `OBJECT` flag `ProcessEntityPropertyRequests` answers with a
        // `SendObjectPropertiesReply` (`object_properties.rs` 86, 1121-1153). The
        // recording carries it as `entity_props_before` and `entity_props_after`,
        // 0 and 1 on the two cases that resolved a part and 0 and 0 on the two that
        // returned null.
        self.offer_properties(agent, local_id);
        RezScriptAnswer {
            seed: Some(RegionScriptItem {
                item_id,
                part_id: job.part,
                asset_id,
            }),
        }
    }

    /// `part.ParentGroup.ResumeScripts()` (Q897, P5.103a), the walk `RezNewScript`
    /// runs at `Scene.Inventory.cs` 2739 once the new item has landed: every part
    /// of the group (`SceneObjectGroup.Inventory.cs` 609-611) and, in every part,
    /// every LSL item whose pending owner change is still up
    /// (`SceneObjectPartInventory.cs` 1999-2034). The pin reaches it from eleven
    /// places; this row ports the one `RezNewScript` makes and no other, so a flag
    /// set by an owner change waits for the next script this region rez's into the
    /// same group to be heard.
    ///
    /// The two guards are the pin's own and both come first. `m_scene.RegionInfo.
    /// RegionSettings.DisableScripts` (606-607) is [`Self::scripts_enabled`]'s
    /// subject, the live `Scene.m_scripts_enabled` (`Scene.cs` 173): a region with
    /// scripts off walks nothing. `RequestModuleInterfaces<IScriptModule>()`
    /// (2001-2003) answers the empty array for a region that loaded no engine, and
    /// this frame's counterpart of that is no script thread, so `None` returns as
    /// 2003 does.
    ///
    /// The engine loop (2014-2032) has one engine here and one act per item, and
    /// both acts are gated: `engine.ResumeScript(item.ItemID)` (2024) answers
    /// `HasOrIsLoading` (`PhloxEngine.cs` 2112-2113), and an item it declines is
    /// passed over before the post at 2028 and before the clear at 2030. The gate
    /// is [`ferroan_scripting::SharedRuntime::has_or_is_loading`], the pair the
    /// script thread publishes and not a command (Q897 FIX 2). The pin takes the
    /// read on the scene's own thread, where it is a lock read and costs nothing;
    /// Ferroan's sessions belong to the script thread, so the same read as a
    /// command would put this frame's reply behind a drive that may itself be
    /// waiting for the frame — the reset's listen release, the permission end and
    /// every LSL scene call are frame round trips, which is why
    /// `ScriptThread::ask_region_lifecycle` exists and why no production code on
    /// this side calls the blocking `region_lifecycle`. Waiting here would
    /// deadlock the region, so the walk reads what the thread publishes and posts
    /// only for an item the thread can take the event. Deferring the clear to the
    /// thread's answer is still not the alternative — two rezs into one group
    /// before either answer came back would each walk the same item and post the
    /// same event twice, which the pin's single-threaded walk cannot do — and the
    /// published pair is what lets the gate run without deferring it.
    ///
    /// **Two residuals, recorded in `docs/found/Q897.md`.** The pair answers
    /// `IsLoading` for a load posted and not taken up, and `post_changed`
    /// delivers only to a session already held, so an item mid-load is cleared
    /// where its event would still be dropped. That is the pin's own answer for
    /// the same instant — `HasOrIsLoading` is true there — so the divergence is
    /// `post_changed`'s and not the gate's, and closing it needs the thread to
    /// publish its held set beside the marks. The other is a refusal: an `Err`
    /// from `post_changed` leaves the flag standing where the pin ignores the
    /// post's answer and clears, because Ferroan's post crosses a bounded channel
    /// that can be closed or full and the pin's does not, so clearing there would
    /// lose the event with no way to retry it.
    ///
    /// `RequestResume` (2275), the other half of the pin's `ResumeScript`, has no
    /// Ferroan counterpart and is not faked: Ferroan holds no rez-suspend, and the
    /// pin's own comment at `PhloxEngine.cs` 2247-2250 says Phlox scripts are never
    /// rez-suspended, so the only suspend a Ferroan script carries is a parcel's and
    /// the lifecycle read answers it as `parcel_paused`.
    ///
    /// No bound here is new, so no new limit id is owed: the walk is bounded by the
    /// group's own parts and items, which `region.objects` (100,000) and
    /// `region.linkset-prims` (`crate::objects::MAX_LINKSET_PRIMS`, 10,000) already
    /// hold rows for, and the item list is one entry per pending owner change in
    /// that group.
    fn resume_group_scripts(&self, local_id: u32) {
        // `if (m_scene.RegionInfo.RegionSettings.DisableScripts) return;` (606).
        if !self.scripts_enabled {
            return;
        }
        // `RequestModuleInterfaces<IScriptModule>()` (2001), whose empty answer
        // 2002-2003 returns for is this frame's thread-less one.
        let Some(thread) = self.script_clock.thread.as_ref() else {
            return;
        };
        // `new List<TaskInventoryItem>(m_scripts.Values)` (2011) over every part of
        // the group (609-611): the rows whose owner moved and no script has been
        // told yet. An empty walk posts nothing, as 2006-2009 does for a part with
        // no scripts at all.
        let pending = self.objects.owner_changed_scripts(local_id);
        if pending.is_empty() {
            return;
        }
        // The thread's published pair, read once for the walk. `None` is a frame
        // with a script thread and no published state, which cannot answer
        // `HasOrIsLoading` at all; every item is then declined and every flag
        // stands, rather than cleared behind an event no session was told to
        // expect.
        let runtime = self.script_runtime.clone();
        let walked = pending.len();
        let mut told = 0;
        for (part_local_id, item_id) in pending {
            // `if(!engine.ResumeScript(item.ItemID)) continue;` (2024-2026), whose
            // answer is `HasOrIsLoading` (`PhloxEngine.cs` 2112-2113). The pin
            // reads it on the scene's own thread, where it is a lock read; the
            // frame reads the pair the thread publishes instead (Q897 FIX 2),
            // because a command would put this frame's reply behind a drive that
            // may itself be waiting for this frame. An item the thread holds no
            // session for and has no load posted for is declined here exactly
            // where the pin declines it: no event is posted and the flag stands,
            // so the next rez into the group carries it again.
            let resumable = match &runtime {
                Some(runtime) => runtime.has_or_is_loading(item_id),
                None => false,
            };
            if !resumable {
                continue;
            }
            // `engine.PostScriptEvent(item.ItemID, "changed", new Object[] {
            // (int)Changed.OWNER })` (2028). An `Err` is the command channel's
            // refusal — closed or full — and the event never reached the thread,
            // so the flag stands for the next walk. The pin ignores the answer
            // and this one does not; the divergence and its reason are above.
            if let Err(error) = thread.post_changed(item_id, CHANGED_OWNER) {
                log::warn!(
                    "ferroan-scene: the group's owner-change event for item {item_id} did not reach the script thread: {error}"
                );
                continue;
            }
            // `item.OwnerChanged = false;` (2030), run only for an item whose
            // engine accepted the resume; `None` is a part the region dropped
            // between the read and the write, which the pin's snapshot cannot be.
            //
            // The clear names the part that **holds** the item and not the one this
            // rez addressed: the pin's 609-611 calls the per-part 1999 for every
            // part of the group, so a child's row is cleared in the child. Clearing
            // against `local_id` here would find no such row in a linkset root's
            // own inventory and leave the child owed for the next rez.
            let _ = self
                .objects
                .clear_item_owner_changed(part_local_id, item_id);
            told += 1;
        }
        log::debug!(
            "ferroan-scene: a new script into part {local_id} walked {} of its scripts, posted the owner change to {} whose engine accepted the resume and left {} pending",
            walked,
            told,
            walked - told
        );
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
    ///
    /// The item type and the script-creator setting ride in beside the target as
    /// arguments, for the reason
    /// [`ActionPermissions::can_create_object_inventory`] gives: the pin's gate
    /// takes the type from the request (`Scene.Inventory.cs` 2680 into
    /// `PermissionsModule.cs` 2445) and reads the setting from the module's own
    /// field (175-176, tested at 2465), and the region resolves that key once at
    /// startup into the stored scene as it does the editors' (Q846).
    fn can_create_object_inventory(&self, agent: Uuid, local_id: u32, inv_type: i32) -> bool {
        let groups = self.login_groups(agent);
        let presence = self.presence_state(agent);
        let administrator = self.is_administrator(agent);
        let bypass = self.objects.bypass_permissions();
        let attachment = self.objects.is_attachment(local_id);
        let script_editors_admins_only = self.objects.script_editors_admins_only();
        let script_creators_admins_only = self.objects.script_creators_admins_only();
        self.with_target_attachment(local_id, attachment, |target| {
            let actor = ActionPermissions {
                agent,
                is_god: false,
                mode: if bypass {
                    PermissionMode::Bypass
                } else {
                    PermissionMode::Enforce
                },
                // The by-id overload reads the group service and not the
                // client's own membership cache, so `membership` stays empty and
                // `service_group_powers` carries the login-groups map — the pair
                // `can_edit_object_inventory` (`scene_task_inventory_file.rs`
                // 1072-1091) carries for the same object and the same reason.
                // `part_membership` stays empty with it: Q876 fills that slot
                // for `can_select` alone, which reads the addressed part's own
                // group (`object_permissions.rs` 145-154), and this gate asks
                // `CanCreateObjectInventory`, which resolves the part with
                // `GetGroupByPrim` (2455) and so reads the group the object
                // belongs to and never selects.
                membership: None,
                part_membership: None,
                presence,
                administrator,
                bypass_value: bypass,
                script_editors_admins_only,
                service_group_powers: &|group| groups.get(&group).copied(),
                friend_grant: &no_friend_grant,
            };
            actor.can_create_object_inventory(target, inv_type, script_creators_admins_only)
        })
        .unwrap_or(false)
    }

    /// `PhloxEngine.ScriptMayRunHere` for one part (Q897, P5.103a), on the frame
    /// thread: whether the land under the part's group may run a script the group
    /// owns. The engine asks it of every start and of every owner change
    /// (`PhloxExecutionScheduler.cs` 594, 404), and a false answer pauses with
    /// the events queued rather than refusing (`PauseForParcel`, 2778-2800), so
    /// this is the live parcel decision behind [`TerrainFrame::start_new_script`]
    /// and not a gate of its own: the frame's `Request::StartRegionScript` handler
    /// calls it here (Q897 FIX 1), where the start is handled, and no caller hands
    /// an answer in.
    ///
    /// The arms are the engine's, in its order (1510-1526). No part, so no
    /// `ParentGroup`, answers true. An attachment answers true (1513-1514), read
    /// through [`StoredScene::is_attachment`], which resolves the part to its root
    /// and asks the registry — the same reading as `group.IsAttachment`. A region
    /// with no land channel answers true (1516-1517): Ferroan's `None` parcel map
    /// is the pin's null `ILandChannel`, and the engine's own doc says a region
    /// with no land module has no parcel rules. A part the stored scene no longer
    /// holds answers true as well, which is the scheduler's `part?.ParentGroup ==
    /// null || part.ParentGroup.IsDeleted` early return (2762-2763): nothing was
    /// evaluated, so nothing was paused.
    ///
    /// The lookup is the clipped form the engine uses, `GetLandObjectClippedXY`
    /// (1519), under `group.AbsolutePosition` — Ferroan's `group_position` on the
    /// root — and not the truncating `GetLandObject` `llScriptDanger` reads
    /// (`frame/scene_region_identity.rs` 143), so a script rezzed just past a
    /// border or between four-metre cells resolves to the parcel it is clipped
    /// into. Then [`parcel_allows_scripts`] over the part's own owner and group
    /// (1520), which are `part.OwnerID` and `part.GroupID` and not the root's.
    ///
    /// A point the map refuses is the pin's null `LandData` and answers **false**
    /// (1487-1488). That is the opposite of `llScriptDanger`'s null-parcel answer
    /// of 0 and not a contradiction: the engine refuses to run the script, while
    /// the LSL function reports no danger for it.
    ///
    /// The engine's third arm has no counterpart and is not faked:
    /// `ScriptHoldsControls` (1522-1526, 1531-1536) lets a script that holds an
    /// avatar's taken controls run on restricted land, and nothing in this
    /// repository records a script holding controls. So such a script is paused
    /// here where the pin would run it, which is recorded in `docs/found/Q897.md`
    /// and left to the row that ports taken controls.
    pub(super) fn script_may_run_here(&self, part: Uuid) -> bool {
        // `part?.ParentGroup` (1512), read through the scheduler's `HostPart`
        // (2761-2763).
        let Some(local_id) = self.objects.local_of_uuid(part) else {
            return true;
        };
        // `group.IsAttachment` (1514).
        if self.objects.is_attachment(local_id) {
            return true;
        }
        // `m_Scene?.LandChannel` (1516-1517).
        let Some(parcels) = &self.parcels else {
            return true;
        };
        // `api.HostPart` and its `ParentGroup`: the part the item lives in, for
        // the owner and the group, and the root that holds the group's position.
        let Some((host, root)) = self.objects.parts_of(local_id) else {
            return true;
        };
        // `landChannel.GetLandObjectClippedXY(pos.X, pos.Y)` (1519).
        let Some(parcel) =
            parcels.at_metres_clipped(root.group_position[0], root.group_position[1])
        else {
            // `parcel?.LandData` is null and `ParcelAllowsScripts` answers false
            // for a null land (1487-1488).
            return false;
        };
        parcel_allows_scripts(parcel, host.owner_id, host.group_id)
    }
}
