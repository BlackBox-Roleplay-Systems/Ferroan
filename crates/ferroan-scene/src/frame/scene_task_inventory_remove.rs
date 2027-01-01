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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleRemoveTaskInventory 10637-10641, the door, and its registration at
//      8612; the two reads it makes are `InventoryData.ItemID` 10639 and
//      `InventoryData.LocalID` 10640, and SendObjectPropertiesReply 6202-6205,
//      which is what 1943's `SendPropertiesToClient` reaches)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanEditObjectInventory 1390-1403, the gate, which is CanEditObjectByIDs
//      1333-1346 to the character; the port of that pair is
//      `ObjectAction::EditById` and this module reaches it through
//      `can_edit_object_inventory` rather than carrying a second copy)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (RemoveTaskInventory 1899-1944, MoveTaskInventoryItem 2056-2073,
//      RemoveNonCopyTaskItemFromPrim 2028-2047 and AddInventoryItem 711-715,
//      which is the unconditional reply; CreateAgentInventoryItemFromTask
//      1950-2023 is ported once, in `crate::buy::agent_item_from_task`, and
//      this module calls it rather than carrying a second copy)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (3687: `client.OnRemoveTaskItem += RemoveTaskInventory`, the wiring the
//      door's event reaches, and the `-=` at 3811)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.Inventory.cs
//     (RemoveInventoryItem 254-264, which 1939 reaches through the addressed
//      part, and InvalidateEffectivePerms 274-278, which 1940 reaches)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (RemoveInventoryItem 1472-1514, the store door 1939 and 2044 both reach)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (SendPropertiesToClient 2094-2097 and OwnerID 1540, the addressed part's
//      own owner, which 1989's fold reads and which is not the root's whenever a
//      child part is named)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The task-inventory delete's frame half (Q938, P5.120): a
//! `RemoveTaskInventory` (287) post reaches [`Scene::apply_remove_task_inventory`],
//! which runs the pin's `Scene.RemoveTaskInventory` (`Scene.Inventory.cs`
//! 1899-1944) up to its 1922 and admits one
//! [`RemoveTaskItemJob`](crate::inventory_ops::RemoveTaskItemJob) onto the
//! region's inventory worker.
//!
//! The split is the one Q915 gave the task-inventory move and the one every scene
//! write here follows: the circuit decodes and posts, the frame thread runs every
//! step that reads the scene, the region's worker makes the service calls (D39:
//! the frame thread does no I/O), and the answer comes back through the frame's
//! request channel. What runs here and not on the worker is the whole of the
//! pin's 1901-1922 before the move — the prim and group lookups,
//! `CanEditObjectInventory` (1909), the row lookup (1912) and
//! `CreateAgentInventoryItemFromTask`'s transfer check and mask fold (1950-2023,
//! reached through `crate::buy::agent_item_from_task`) — because all of it reads
//! the store, and the store's lock is the frame thread's.
//!
//! What runs there and not here is the pin's 1916 and the inside of 2056-2073:
//! the Trash-folder read, `AddInventoryItem` (the service add and the
//! `UpdateCreateInventoryItem` it owes the remover whatever the add answered,
//! 711-715), and `RemoveNonCopyTaskItemFromPrim` (2028-2047). The removals ride
//! [`Self::apply_remove_task_item_done`] in the pin's order and not before it,
//! because 1931's re-check reads the row **after** 1922's add and not when the
//! packet arrived.
//!
//! Two removals run over this row and not one, and the difference is worth
//! stating because it is what the completion does. 2069's
//! `RemoveNonCopyTaskItemFromPrim` takes the row out only when permissions are
//! not bypassed and the row cannot be copied, and it fires the script's own end
//! when it does (2038-2042); 1931-1941 then re-reads the row and takes out
//! whatever is left — a copyable row, or any row under bypass — without firing it.
//! Over both, the row always leaves the part, and Ferroan's completion removes it
//! once and unconditionally, which is the same observable outcome. What the two
//! arms differ in is only the script end, and Ferroan has no
//! `RemoveScriptEvents` counterpart on any path (`docs/found/Q466.md` records the
//! gap and the walk it costs), so there is nothing here to gate.
//!
//! Two things this module does not carry, all recorded rather than invented:
//!
//! - The pin has no null check between its 1916 Trash read and its 1922 move:
//!   `destFolder.ID` throws a `NullReferenceException` for an agent the service
//!   answers no Trash folder for, and the handler ends with nothing stored and
//!   nothing replied. Ferroan's worker reads that as the threw completion, which
//!   frees the job's place, releases the circuit's queue and runs no removal.
//!   [`docs/found/Q938.md`](../../../docs/found/Q938.md) records it.
//! - 1940's `InvalidateEffectivePerms` (`SceneObjectGroup.Inventory.cs` 274-278)
//!   marks the group's cached owner mask stale. Ferroan recomputes the fold from
//!   the parts whenever it answers one and caches no mask across a removal, so
//!   there is no flag to set; the same absence Q915's completion carries.
//!
//! The gate is Q856's and not a second port of it:
//! [`can_edit_object_inventory`](super::scene_task_inventory_file) is
//! `CanEditObjectInventory` (1390-1403), the method 1909 calls, and this module
//! reaches it through the same door Q856's file request does.

use super::scene_state::{TaskMoveWait, TaskWait};
use super::*;
use crate::inventory_ops::{MoveSlot, OpJob, RemoveTaskItemJob};
use std::collections::VecDeque;

/// What one admitted delete's walk over the part's task inventory answered.
///
/// Three arms, and not the pin's four outcomes between 1912 and 1922: the gate's
/// refusal (1910) is not here, because 1909 runs before 1912 and the gate is
/// answered before the walk starts, so a stranger is turned away without the walk
/// running at all. What is left carries the answer its own line gives — a row no
/// part holds is silence (1913), a refused build is the viewer's own alert
/// (1927-1928) and a built copy is the job.
enum RemoveTaskOutcome {
    /// 1912-1914: `group.GetInventoryItem(localID, itemID)` answered null. The
    /// pin returns without a word, so nothing is logged and nothing is sent.
    NoItem,
    /// 1922-1928: `MoveTaskInventoryItem` returned null because
    /// `CreateAgentInventoryItemFromTask` (1950-2023) refused, and 1926-1927 warn
    /// and send the message the build set.
    NoTransfer(&'static str),
    /// The copy 2062 built, which the job carries to the worker.
    Built(crate::buy::AgentTaskItem),
}

impl Scene {
    /// The pin's `Scene.RemoveTaskInventory` (`Scene.Inventory.cs` 1899-1944) up
    /// to its 1922, and the job 2056-2073 admits.
    ///
    /// The order is the pin's and every return in it is a return the pin makes:
    /// the circuit's generation against the seat, the prim, the group, the gate,
    /// the row, and then the build. The first four answer nothing at all — 1903,
    /// 1907, 1910 and 1914 are four bare `return`s and the only one of them the
    /// pin logs is none — so a refusal here posts nothing and tells the viewer
    /// nothing, and the one message a delete can send is 1927's alert over a
    /// refused build.
    ///
    /// `generation` is the circuit's own admission generation, stamped by the
    /// circuit before the post left it and not derived here, for the reason
    /// [`Self::apply_move_task_inventory`] gives. The two handlers share one queue
    /// per circuit, because the pin registers 287 and 288 on the same per-view
    /// `JobEngine` (`LLClientView.cs` 555, 8612-8613) and one queue is what that
    /// means: a delete deferred behind a drag re-runs against the row as the
    /// drag's completion left it, and a drag deferred behind a delete likewise.
    pub(super) fn apply_remove_task_inventory(
        &mut self,
        agent: Uuid,
        local_id: u32,
        item_id: Uuid,
        generation: Uuid,
    ) {
        // The delete's circuit must be the circuit that seats the viewer, and the
        // frame can only tell the two apart by this generation. The pin's handler
        // is queued on the *receiving* client's own `JobEngine` (`LLClientView.cs`
        // 8612, one engine per view at 555) and a closed circuit's engine is
        // stopped and its queue disposed (637, `JobEngine.cs` 123, 221), so its
        // handler never runs at all and there is no alert to send.
        if self.presences.get(&agent).map(|avatar| avatar.owner) != Some(generation) {
            return;
        }
        // The circuit's queue, shared with 288: a delete that arrives while one of
        // this circuit's operations is out is held here and re-run when that
        // operation's completion drains it (`region.task-move-queued`), against
        // the row as the completion left it — gone for a row the first took, and
        // 1913's silence answers, exactly as the pin's serialized handler's 1912
        // lookup would.
        if !self.admit_task_wait(agent, generation, TaskWait::Remove { local_id, item_id }) {
            return;
        }
        // 1901-1907: `GetSceneObjectPart(localID)` and then `part.ParentGroup`.
        // The pin logs nothing on either null and answers both with a bare return,
        // so this warns where the pin is silent — the same warning Q915's move
        // carries for the same lookup at 2087-2096, and for the same reason: a
        // local id the region has no part for is a viewer asking about something
        // it cannot see, and the log is the only place that is written down.
        // `target.root` is `part.ParentGroup` and `target.part` is the addressed
        // part, which is the split 1905 and 1912 make of them and the owner 1989
        // reads off the part.
        let attachment = self.objects.is_attachment(local_id);
        let Some((_, part_owner)) = self.with_target_attachment(local_id, attachment, |target| {
            (target.root.group_id, target.part.owner_id)
        }) else {
            tracing::warn!(
                "ferroan-scene: a viewer asked to delete task item {item_id} from prim {local_id} and the prim could not be found"
            );
            return;
        };
        // 1909: `Permissions.CanEditObjectInventory(part.UUID, remoteClient.AgentId)`.
        // The gate is Q856's port of `PermissionsModule.CanEditObjectInventory`
        // (1390-1403) and it resolves the part and its group itself, which is why
        // the walk below needs only the addressed part's own owner and not the
        // root's. It runs before the row is looked up, as 1909 runs before 1912,
        // so a stranger is turned away without the region learning whether the row
        // exists.
        if !self.can_edit_object_inventory(agent, local_id) {
            return;
        }
        // The one region-side fact the build reads, taken before the walk below:
        // the walk's body runs inside the store's lock and must be pure
        // (`stored_scene.rs` 12729-12734). `propagate_permissions` is the pin's
        // `Permissions.PropagatePermissions()`, which 1993 reads to choose between
        // the folded and the direct copy.
        let propagate = self.objects.propagate_permissions();
        // 1912, then the build, in one walk of the part's task inventory. The pin
        // resolves the part once (1901) and reads the row through its group
        // (1912); `with_task_inventory_source` answers the same resolution order,
        // so one walk covers both and the row is borrowed rather than copied — a
        // clone of a row carries its name and description with it, which is what
        // Q856's review measured. The pin reads the same row a second time inside
        // the build at 1952, from the part it already resolved; it cannot answer
        // differently here, because nothing between the two writes the store.
        let outcome = self
            .objects
            .with_task_inventory_source(local_id, |_, _, items| {
                let Some(task) = items.iter().find(|row| row.item_id == item_id) else {
                    return RemoveTaskOutcome::NoItem;
                };
                // 1922 → 2062 → 1950-2023. `part_owner` is the addressed part's own
                // owner and not its root's: 1989 reads `part.OwnerID`, and
                // `SceneObjectPart.OwnerID` (1540) is the part's own field, so a
                // child part owned by someone other than its root's owner folds
                // against the child. That is the same argument
                // `crate::buy::agent_item_from_task` takes and the one Q915's move
                // makes at its 2062.
                match crate::buy::agent_item_from_task(task, agent, part_owner, propagate) {
                    Ok(item) => RemoveTaskOutcome::Built(item),
                    Err(message) => RemoveTaskOutcome::NoTransfer(message),
                }
            });
        let Some(outcome) = outcome else {
            // The part answered nothing here either, though 1901's walk found it.
            // Neither door can see the other's answer and nothing between the two
            // runs, so this is the pin's 1901-1903 lookup read a second time; it warns and
            // returns rather than reaching the job.
            tracing::warn!(
                "ferroan-scene: a viewer asked to delete task item {item_id} from prim {local_id} and the prim could not be found"
            );
            return;
        };
        match outcome {
            // 1913-1914: the row no part holds, and the pin returns without a word.
            RemoveTaskOutcome::NoItem => {}
            RemoveTaskOutcome::NoTransfer(message) => {
                // 1924-1928: the pin logs the build's message and then
                // `remoteClient.SendAgentAlertMessage(message, false)`. The second
                // argument is `modal`, so this is the non-modal shape
                // [`AvatarPacket::AgentAlert`] and not `AgentAlertModal`; the
                // circuit adds the leading slash a non-modal alert carries. The
                // only message 1950-2023 can set here is the transfer one, because
                // the row was found at 1912 and 1953-1961's "Item not found" arm is
                // past.
                tracing::warn!(
                    "ferroan-scene: a viewer's delete of task item {item_id} from prim {local_id} failed: {message}"
                );
                self.send(&agent, AvatarPacket::AgentAlert(message.to_owned()));
            }
            RemoveTaskOutcome::Built(item) => {
                // 1916 and 2067, on the worker, and 1931-1943 on the frame's next
                // application of its completion — the only place they can run,
                // because the pin's 1931 follows 1922 and not precedes it and the
                // store's lock is this thread's. The place in
                // `region.inventory-op-jobs` is reserved here, before the job is
                // posted, as Q854's moves, Q855's removals, Q683's buys and Q212's
                // takes all reserve theirs — but it bounds the jobs the region has
                // admitted and not yet answered, and not the work above this line:
                // the build has already folded the row's masks, so a region at the
                // bound declines to post this one and tells the viewer nothing,
                // having spent the walk and the build for it. The pin has no queue
                // to fill and its 2067 cannot fail for want of one.
                let Some(slot) = MoveSlot::take(&self.inventory_op_waiting) else {
                    return;
                };
                // The viewer's delete is in flight once the post lands, and an
                // operation that arrives while it is out is deferred at the top of
                // this handler rather than admitted a second one from the row the
                // removal has not yet taken. A post the channel refuses leaves no
                // job out, so the next delete admits and the queue is not opened;
                // the refused job's own drop frees the place it reserved.
                //
                // The job and the queue it opens both carry the circuit's own
                // admission generation, and neither carries a number this scene
                // issued: the generation is the circuit's identity, made once at
                // admission (`simulation.rs` 1279-1345) and never reused, so a
                // completion of a circuit that has closed — or that a re-arrival
                // has replaced — finds no queue of its own to drain, as the pin
                // disposes the closed circuit's queue with the circuit
                // (`JobEngine.cs` 107, 123, 221). The entry is taken rather than
                // replaced when one already stands, because the drain re-runs a
                // deferred operation from inside it and the ones behind that must
                // survive.
                if super::send_inventory_op(
                    OpJob::RemoveTaskItem(RemoveTaskItemJob {
                        actor: agent,
                        local_id,
                        item_id,
                        item,
                        slot,
                        generation,
                    }),
                    &self.inventory_op_tx,
                ) {
                    let wait = self
                        .task_move_waits
                        .entry(agent)
                        .or_insert_with(|| TaskMoveWait {
                            generation,
                            in_flight: false,
                            pending: VecDeque::new(),
                        });
                    wait.in_flight = true;
                }
            }
        }
    }

    /// The completion of one admitted delete: the pin's 1931-1943, which the
    /// pin's 1922 runs **after** `MoveTaskInventoryItem`'s add and not before it,
    /// so the row leaves the part only once the copy has been given to the service
    /// and its reply queued.
    ///
    /// 1931's re-read is the pin's own and runs here, over the row as the
    /// completion finds it: the pin re-reads the row through the group after the
    /// add at 1922 and not when the packet arrived at 1912, so a write landing
    /// between the admission and this completion — a script's
    /// `llSetInventoryPermMask`, the Q448 door, giving a locked row its Copy bit
    /// or taking a copyable row's away mid-flight — changes what 1939 takes out,
    /// and the job carries no decision of its own.
    ///
    /// The removal is unconditional, and that is the two arms of the pin adding
    /// up rather than a Ferroan choice: 2069's `RemoveNonCopyTaskItemFromPrim`
    /// took the row out when it could not be copied and 1931 takes out whatever is
    /// left, so between them the row always leaves. The script end the two arms
    /// differ over has no Ferroan counterpart on any path (`docs/found/Q466.md`),
    /// and `remove_task_items` records the item's end through Q841's
    /// `record_script_ends`, as `docs/found/Q452.md` and `scene_inventory_edits.rs`
    /// both record for the four other callers of the same store door.
    ///
    /// The steps after it are Q448's and Q915's, over the same store door
    /// [`StoredScene::remove_task_items`] (`SceneObjectPartInventory.
    /// RemoveInventoryItem` 1472-1514) the pin's 1939 reaches through
    /// `SceneObjectGroup.RemoveInventoryItem` (254-264): the record ends with the
    /// item and `TriggerScriptChangedEvent(Changed.INVENTORY)` (1499) rides
    /// `post_part_changed` after the walk.
    ///
    /// The pin's two last lines are two packets on two queues and not one offer,
    /// and this completion carries them as the two offers they are. 1939's
    /// `RemoveInventoryItem` ends at `ScheduleFullUpdate` (1494), which queues the
    /// part on `m_entityUpdates` and reaches every viewer that sees it; 1943's
    /// `part.SendPropertiesToClient(remoteClient)` (`SceneObjectPart.cs`
    /// 2094-2097) is `LLClientView.SendObjectPropertiesReply` (6202-6205), which
    /// enqueues on `m_entityProps` and leaves as one `ObjectProperties` (Medium 9)
    /// to that one viewer. `InventorySerial` rides the second and not the first
    /// (`message_template.msg` 3687), so a viewer told the row is gone is not told
    /// what number the part is at now unless the second is sent. The two sit on
    /// opposite sides of 1931's `if` and so do the two offers: 1494 is inside
    /// 1472's `if (m_items.Remove(...))` and schedules nothing for a row already
    /// gone, while 1943 is outside 1931's `if` and is owed whatever the re-read
    /// found. `actor` is the remover 1943 names, which
    /// [`Request::RemoveTaskItemDone`] already carries.
    pub(super) fn apply_remove_task_item_done(
        &mut self,
        actor: Uuid,
        local_id: u32,
        item_id: Uuid,
    ) {
        // 1931, over the row as the completion finds it. A row the part no longer
        // holds answers false, as the pin's 1931 null does: the removal is skipped
        // and 1943 still runs, because 1943 sits outside the `if`.
        let present = self
            .objects
            .with_task_inventory_source(local_id, |_, _, items| {
                items.iter().any(|row| row.item_id == item_id)
            })
            .unwrap_or(false);
        if present
            && self
                .objects
                .remove_task_items(local_id, std::slice::from_ref(&item_id))
                > 0
        {
            self.retire_control_records(std::slice::from_ref(&item_id));
            self.post_part_changed(local_id, Self::CHANGED_INVENTORY);
            // 1494, which is inside 1472's `if` and not inside 1931's: the removal
            // is what schedules it, so a row the part no longer holds schedules no
            // update and every viewer that sees the part is left alone.
            self.offer_edit(&[Offer::Full(local_id)]);
        }
        // 1943: `part.SendPropertiesToClient(remoteClient)` →
        // `LLClientView.SendObjectPropertiesReply` (6202-6205), which enqueues the
        // addressed part on `m_entityProps` and leaves as one `ObjectProperties`
        // (Medium 9) to the remover alone. It is not the entity-update queue 1494's
        // `ScheduleFullUpdate` fills and not every viewer's offer, and it carries
        // the part's new `InventorySerial`, which that update does not. It sits
        // outside the `if` above, as 1943 sits outside 1931's.
        self.offer_properties(actor, local_id);
    }
}
