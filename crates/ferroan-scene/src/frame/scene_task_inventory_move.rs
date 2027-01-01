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
//     (HandleMoveTaskInventory 10643-10650, the door, and its registration at
//      8613; the three reads it makes are `AgentData.FolderID` 10647,
//      `InventoryData.LocalID` 10648 and `InventoryData.ItemID` 10649)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanCopyObjectInventory 2273-2309, the gate, and GroupMemberPowers
//      546-560, the membership read its last arm makes)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (ClientMoveTaskInventoryItem 2082-2114, MoveTaskInventoryItem 2056-2073,
//      RemoveNonCopyTaskItemFromPrim 2028-2047 and AddInventoryItem 711-715,
//      which is the unconditional reply; CreateAgentInventoryItemFromTask
//      1950-2023 is ported once, in `crate::buy::agent_item_from_task`, and
//      this module calls it rather than carrying a second copy)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (3689: `client.OnMoveTaskItem += ClientMoveTaskInventoryItem`, the wiring
//      the door's event reaches, and the `-=` at 3813)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (OwnerID 1540: the addressed part's own owner, which 1989's fold reads
//      and which is not the root's whenever a child part is named)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The task-inventory move's frame half (Q915, P5.117): a `MoveTaskInventory`
//! (288) post reaches [`Scene::apply_move_task_inventory`], which runs the
//! pin's `ClientMoveTaskInventoryItem` (`Scene.Inventory.cs` 2082-2114) and
//! admits one [`MoveTaskItemJob`](crate::inventory_ops::MoveTaskItemJob) onto
//! the region's inventory worker.
//!
//! The split is the one Q854 and Q855 give the viewer's own inventory
//! operations and the one every scene write here follows: the circuit decodes
//! and posts, the frame thread runs every step that reads the scene, the
//! region's worker makes the one service call (D39: the frame thread does no
//! I/O), and the answer comes back through the frame's request channel. What
//! runs here and not on the worker is the whole of the pin's 2084-2113 — the
//! zero-item refusal, the two lookups with their two distinct warnings,
//! `CanCopyObjectInventory` (2273-2309) and `CreateAgentInventoryItemFromTask`'s
//! transfer check and mask fold (1950-2023) — because all of it reads the
//! store, and the store's lock is the frame thread's.
//!
//! What runs there and not here is the pin's 2067 and 2069, inside
//! `MoveTaskInventoryItem` (2056-2073): `AddInventoryItem` (the service add and
//! the `UpdateCreateInventoryItem` it owes the mover whatever the add answered,
//! 711-715) and then `RemoveNonCopyTaskItemFromPrim` (2028-2047), the row
//! leaving the part when it cannot be copied. The order is the pin's and not a
//! convenient one — 2069 follows 2067 and not precedes it — so the removal rides
//! [`Self::apply_move_task_item_done`], the frame's half of the worker's
//! completion, and not this method.
//!
//! Two things this module does not carry, both recorded rather than invented:
//!
//! - `Scene.AddInventoryItem`'s `ChangePlacement` packets (674-688) have no
//!   Ferroan path, so an item the service places somewhere other than the
//!   folder the packet named is logged and not announced. That is the
//!   divergence [`add_inventory_item`](crate) already carries for Q212's take
//!   and Q683's buy, and Q915 inherits it rather than adding a second one.
//! - `RemoveNonCopyTaskItemFromPrim`'s LSL branch (2038-2042) lowers the
//!   group's active-script count, which Ferroan keeps no counterpart of. The
//!   script's own end does happen: `remove_task_items` records it through
//!   Q841's `record_script_ends`, as `docs/found/Q452.md` and
//!   `scene_inventory_edits.rs` both record for the four other callers of the
//!   same store door.
//!
//! The gate lives here and not in `crate::object_permissions`, on the precedent
//! Q856 set for the inventory-edit gate
//! ([`can_edit_object_inventory`](super::scene_task_inventory_file)):
//! `ObjectAction` carries the actions the region's own permission module
//! answers, and `CanCopyObjectInventory` is a fifth shape of its own — the
//! owner-or-administrator rule, the worn-object refusal, the deeded-group rule
//! and a `EveryonePermissions` fallback that no `ObjectAction` arm reads in
//! that order.

use super::*;

use super::scene_permission_facts::PermissionFacts;
use super::scene_state::{TaskMoveWait, TaskWait};
use crate::client_flags::OBJECT_MANIPULATE;
use crate::inventory_ops::{MoveSlot, MoveTaskItemJob, OpJob};
use ferroan_diag::REGION_TASK_MOVE_QUEUED;
use ferroan_types::PERM_COPY;
use std::collections::VecDeque;

/// What one `MoveTaskInventory` post came to, as
/// [`Scene::apply_move_task_inventory`] answers it. The four arms are the pin's
/// four exits from 2084-2113 and each is answered differently: nothing, a
/// warning, an alert, or a job.
enum MoveTaskOutcome {
    /// 2098-2106: the part holds no such row. The pin warns and returns, and
    /// tells the viewer nothing.
    NoItem,
    /// 2108-2109: `CanCopyObjectInventory` (2273-2309) answered false. Silent,
    /// as the pin's bare `return` is — no alert, no log, and the row stays.
    Refused,
    /// 1964-1968 through 2112-2113: `CreateAgentInventoryItemFromTask` refused
    /// the transfer and set `message`, which `SendAgentAlertMessage(message,
    /// false)` puts on the mover's screen. The text is the pin's own.
    NoTransfer(&'static str),
    /// 2062: the copy the mover's inventory is about to be given, as
    /// `MoveTaskInventoryItem` holds it after the build and before 2066 sets
    /// its folder — the folder is the packet's and travels beside it. The
    /// row's fate is not decided here: the pin reads the row, the bypass flag
    /// and the copy mask at 2030/2034/2036 after the add at 2067, so
    /// [`Self::apply_move_task_item_done`] re-reads them over the row as the
    /// completion finds it and the job carries no decision of its own.
    Built(crate::buy::AgentTaskItem),
}

impl Scene {
    /// A viewer's `MoveTaskInventory` (288, Q915): one item out of one prim's
    /// contents into the folder the packet named. `agent` is the mover — the
    /// circuit's authenticated agent — and is the `remoteClient.AgentId` every
    /// step below reads; nothing in the packet names an agent, and
    /// `valid_packet_ids` has already compared the packet's `AgentData.AgentID`
    /// and `SessionID` against the circuit's own. `generation` is not the packet's
    /// either: it is the admission generation the region made for the circuit this
    /// drag arrived on, stamped into the post by that circuit before it left
    /// (Q915's design, point 1), and it decides both which queue the drag joins and
    /// whether it joins one at all.
    ///
    /// `LLClientView.HandleMoveTaskInventory` (10643-10650) reads
    /// `AgentData.FolderID`, `InventoryData.LocalID` and
    /// `InventoryData.ItemID` and invokes `OnMoveTaskItem`; `Scene.cs` 3689
    /// wires that to `Scene.ClientMoveTaskInventoryItem`
    /// (`Scene.Inventory.cs` 2082-2114). One post, one job at most, and the
    /// answer is the worker's `UpdateCreateInventoryItem` rather than anything
    /// posted here: the pin's own handler returns void and its only direct
    /// reply to the viewer is the alert 2113 sends on a refused build.
    pub(super) fn apply_move_task_inventory(
        &mut self,
        agent: Uuid,
        local_id: u32,
        item_id: Uuid,
        folder: Uuid,
        generation: Uuid,
    ) {
        // The drag's circuit must be the circuit that seats the viewer, and the
        // frame can only tell the two apart by this generation (Q915's design,
        // points 1 and 3). The pin's handler is queued on the *receiving* client's
        // own `JobEngine` (`LLClientView.cs` 786, one engine per view at 555), so
        // the identity is the circuit's and not the packet's; Ferroan's circuit
        // stamps it where the packet is handled and not where it is read. The frame
        // cannot recover it later: admission signals the departing circuit to stop
        // (`simulation.rs` 1256) and seats the replacement at 2149 without waiting
        // for the old receive loop, which can still handle one buffered datagram
        // before it polls the stop again. A drag whose generation is not the seated
        // one — a late drag of the circuit that has just been replaced, or one of a
        // viewer the scene does not hold — is refused here and builds nothing, in
        // silence: the pin's closed circuit has ended its engine's processing loop
        // (`JobEngine.cs` 221) and disposed its waiting queue (123), so its handler
        // never runs at all and there is no alert to send. Reading the seated
        // generation off the presence rather than off the packet is the whole of
        // the check; nothing below derives a circuit from the seat.
        if self.presences.get(&agent).map(|avatar| avatar.owner) != Some(generation) {
            return;
        }
        // The pin's per-circuit `JobEngine` (`JobEngine.cs` 75, concurrency one)
        // runs one `MoveTaskInventory` handler to 2069's removal before the next
        // queued packet's handler looks the row up at 2098, so a second drag out of
        // the same prim cannot build a second item from a row the first has not yet
        // taken. Ferroan posts the job to the region's worker and the removal lands
        // on a later frame turn, so a drag for a viewer with a move still out is
        // held here and re-run when that completion drains it
        // (`region.task-move-queued`); the held drag then re-runs against the row
        // as the completion left it — gone for a non-copy row the first job took —
        // exactly as the pin's serialized handler's 2098 lookup would. The queue is
        // the seated circuit's own and bounded by 16, and a drag past the bound is
        // refused in silence, the same answer a refused gate gives, because the
        // pin's own queue is the circuit's packet buffer and not a Ferroan one.
        //
        // One circuit's queue cannot use up another's (Q915's design, point 2), and
        // not because the bound is counted per drag: the queue *is* the circuit's.
        // A seat change drops the departed generation's waiting drags at the moment
        // it happens (`frame.rs`'s `Pose` and `ViewChild` arms), so the replacement
        // starts from an empty queue of its own 16 while the departed circuit's move
        // is still out, and a drag of any other generation never reaches this bound
        // at all — it is refused above.
        if !self.admit_task_wait(
            agent,
            generation,
            TaskWait::Move {
                local_id,
                item_id,
                folder,
            },
        ) {
            return;
        }
        // 2084-2086: `if (itemId.IsZero()) return;`, whose own comment is "Can't
        // move a null item". The packet's item id is a uuid and not a name, so
        // there is nothing to look up and nothing to tell.
        if item_id.is_nil() {
            return;
        }
        // 2087-2096: `GetSceneObjectPart(primLocalId)`, and the null answer warns
        // "Move of inventory item … from prim with local id … failed because the
        // prim could not be found". The three words the gate and the fold read
        // off it come from the store's own borrows through
        // [`Self::with_target_attachment`], the same door Q856's gate uses, so no
        // part is copied to read four of its fields (`docs/found/Q856.md`).
        // `target.root` is `part.ParentGroup` and `target.part` is the addressed
        // part, which is the split 2278 and 2282 make of them and the owner
        // 1989 reads off the part.
        let attachment = self.objects.is_attachment(local_id);
        let Some((root_owner, root_group, part_owner)) =
            self.with_target_attachment(local_id, attachment, |target| {
                (
                    target.root.owner_id,
                    target.root.group_id,
                    target.part.owner_id,
                )
            })
        else {
            tracing::warn!(
                "ferroan-scene: a viewer asked to move task item {item_id} out of prim {local_id} and the prim could not be found"
            );
            return;
        };
        // The four region-side facts the gate and the fold read, all taken before
        // the walk below: the first three take the store's lock, and a body handed
        // to `with_task_inventory_source` runs inside that lock and must be pure
        // (`stored_scene.rs` 12729-12734). The fourth is the gate's membership
        // read, and Q876's facts door is where it comes from: the pin asks the
        // group service at check time (`GroupMemberPowers` 546-560, the answer
        // 2299-2300 reads), so a grant or a revocation after login moves the
        // answer, where the viewer's frozen login-rights map would not.
        let bypass = self.objects.bypass_permissions();
        let propagate = self.objects.propagate_permissions();
        let administrator = self.is_administrator(agent);
        let facts = self.permission_facts(agent);
        // 2098-2106, then the gate and the build, in one walk of the part's task
        // inventory. The pin resolves the part once (2087) and reads the row
        // through it (2098); `with_task_inventory_source` answers the same
        // resolution order, so one walk covers both and the row is borrowed
        // rather than copied — a clone of a row carries its name and description
        // with it, which is what Q856's review measured. The pin reads the same
        // row a third time inside the gate at 2295 and a fourth inside the build
        // at 1952, both from the part it already resolved; neither can answer
        // differently here, because nothing between the four writes the store.
        let outcome = self
            .objects
            .with_task_inventory_source(local_id, |_, _, items| {
                let Some(task) = items.iter().find(|row| row.item_id == item_id) else {
                    return MoveTaskOutcome::NoItem;
                };
                if !Self::can_copy_object_inventory(
                    agent,
                    root_owner,
                    root_group,
                    attachment,
                    administrator,
                    bypass,
                    &facts,
                    task,
                ) {
                    return MoveTaskOutcome::Refused;
                }
                // 2062 → 1950-2023. `part_owner` is the addressed part's own owner
                // and not its root's: 1989 reads `part.OwnerID`, and
                // `SceneObjectPart.OwnerID` (1540) is the part's own field, set at
                // 486 for every part as it rez's, so a child part owned by someone
                // other than its root's owner folds against the child. That is the
                // same argument `crate::buy::agent_item_from_task` takes, and Q683's
                // contents buy reaches it through the snapshot's root owner because
                // a contents buy moves a whole group.
                match crate::buy::agent_item_from_task(task, agent, part_owner, propagate) {
                    Ok(item) => MoveTaskOutcome::Built(item),
                    Err(message) => MoveTaskOutcome::NoTransfer(message),
                }
            });
        let Some(outcome) = outcome else {
            // The part answered nothing here either, though 2087's walk found
            // it. Neither door can see the other's answer and nothing between
            // the two runs, so this is the pin's 2088-2096 read a second time;
            // it warns and returns rather than reaching the job.
            tracing::warn!(
                "ferroan-scene: a viewer asked to move task item {item_id} out of prim {local_id} and the prim could not be found"
            );
            return;
        };
        match outcome {
            MoveTaskOutcome::NoItem => {
                // 2098-2106: the warning the pin's own log line carries, and
                // nothing sent — 2105 returns before `MoveTaskInventoryItem`.
                tracing::warn!(
                    "ferroan-scene: a viewer asked to move task item {item_id} out of prim {local_id} and the inventory item could not be found"
                );
            }
            // 2108-2109: `CanCopyObjectInventory` answered false and the pin
            // returns without a word to the viewer. Silence is the behaviour, so
            // the gate's refusals are not logged either: a stranger dragging at
            // a worn object is ordinary traffic and not a fault.
            MoveTaskOutcome::Refused => {}
            MoveTaskOutcome::NoTransfer(message) => {
                // 2112-2113: `remoteClient.SendAgentAlertMessage(message, false)`.
                // The second argument is `modal`, so this is the non-modal shape
                // [`AvatarPacket::AgentAlert`] and not `AgentAlertModal`; the
                // circuit adds the leading slash a non-modal alert carries. The
                // only message 1950-2023 can set here is the transfer one,
                // because the row was found at 2098 and 1953-1961's "Item not
                // found" arm is past.
                self.send(&agent, AvatarPacket::AgentAlert(message.to_owned()));
            }
            MoveTaskOutcome::Built(item) => {
                // 2067 and 2069, on the worker and then on the frame's next
                // application of its completion, which is the only place 2069's
                // removal can run: the pin's 2069 follows 2067 and not precedes
                // it, and the store's lock is this thread's. The place in
                // `region.inventory-op-jobs` is reserved here, before the job is
                // posted, as Q854's moves, Q855's removals, Q683's buys and Q212's
                // takes all reserve theirs — but it bounds the jobs the region has
                // admitted and not yet answered, and not the work above this line:
                // the gate has already borrowed the viewer's group-membership map
                // and copied the single power it reads, and the fold above has
                // already built `item`, so a region at the bound declines to post
                // this one and tells the viewer nothing, having spent the walk and
                // the build for it. The pin has no queue to fill and its 2067
                // cannot fail for want of one.
                let Some(slot) = MoveSlot::take(&self.inventory_op_waiting) else {
                    return;
                };
                // The viewer's move is in flight once the post lands, and a drag
                // that arrives while it is out is deferred at the top of this
                // handler rather than admitted a second item from the row the
                // removal has not yet taken. A post the channel refuses leaves no
                // move out, so the next drag admits and the queue is not opened;
                // the refused job's own drop frees the place it reserved.
                //
                // The job and the queue it opens both carry the circuit's own
                // admission generation (Q915's design, points 1 and 4), and neither
                // carries a number this scene issued: the generation is the
                // circuit's identity, made once at admission
                // (`simulation.rs` 1279-1345) and never reused, so a completion of
                // a circuit that has closed — or that a re-arrival has replaced —
                // finds no queue of its own to drain, as the pin disposes the
                // closed circuit's queue with the circuit (`JobEngine.cs` 107, 123,
                // 221). The entry is taken rather than replaced when one already
                // stands, because the drain re-runs a drag from inside it and the
                // drags behind that one must survive.
                if super::send_inventory_op(
                    OpJob::MoveTaskItem(MoveTaskItemJob {
                        actor: agent,
                        local_id,
                        item_id,
                        item,
                        folder,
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

    /// The completion of one admitted move: `RemoveNonCopyTaskItemFromPrim`
    /// (2028-2047), which the pin runs at 2069 **after** `AddInventoryItem`'s
    /// 2067 and not before it, so the row leaves the part only once the copy has
    /// been given to the service and its reply queued.
    ///
    /// 2030-2036's reads are the pin's own and run here, over the row as the
    /// completion finds it: the pin re-reads the row from the part,
    /// `Permissions.BypassPermissions()` and the copy mask at
    /// 2030/2034/2036 after the add, so a write landing between the admission
    /// and this completion changes the answer — a script's
    /// `llSetInventoryPermMask` (the Q448 door) can give a locked row its Copy
    /// bit or take a copyable row's away mid-flight — and the job carries no
    /// decision of its own. Ferroan keeps the pin's two bypass fields as the
    /// one stored boolean, so the flag read here is the same one 2276's gate
    /// reads, and it is read before the walk below because the walk's body runs
    /// inside the store's lock and must be pure.
    ///
    /// The steps after the removal are Q448's and Q799's, over the same
    /// store door [`StoredScene::remove_task_items`] (`SceneObjectPartInventory.
    /// RemoveInventoryItem` 1472-1514) the pin's 2044 reaches: the record ends
    /// with the item, `TriggerScriptChangedEvent(Changed.INVENTORY)` (1499) rides
    /// `post_part_changed` after the walk, and the removal's `ScheduleFullUpdate`
    /// (1494) rides one full-update offer.
    pub(super) fn apply_move_task_item_done(&mut self, local_id: u32, item_id: Uuid) {
        // Read before the walk below: the body handed to
        // `with_task_inventory_source` runs inside the store's lock and must be
        // pure (`stored_scene.rs` 12729-12734).
        let bypass = self.objects.bypass_permissions();
        // 2030-2036, over the row as the completion finds it. A row the part no
        // longer holds answers false, as the pin's 2030-2032 null does: nothing
        // runs either way.
        let Some(removal) = self
            .objects
            .with_task_inventory_source(local_id, |_, _, items| {
                items
                    .iter()
                    .find(|row| row.item_id == item_id)
                    .is_some_and(|task| crate::buy::removes_from_prim(task, bypass))
            })
        else {
            // The part resolves to nothing here though 2087's walk found it
            // when the job was admitted — a delete or a hide in between — and
            // the row is gone with it.
            return;
        };
        if !removal {
            // 2034-2036: the item can be copied, or permissions are bypassed,
            // and the row stays in the part. The mover has their copy either way.
            return;
        }
        if self
            .objects
            .remove_task_items(local_id, std::slice::from_ref(&item_id))
            == 0
        {
            // The part no longer holds the row the walk above just found. Both
            // walks run on this thread and nothing between them writes the
            // store, so this is defensive; were it to fire, the pin's own
            // 2030-2032 null is the same nothing.
            return;
        }
        self.retire_control_records(std::slice::from_ref(&item_id));
        self.post_part_changed(local_id, Self::CHANGED_INVENTORY);
        self.offer_edit(&[Offer::Full(local_id)]);
    }

    /// Whether this circuit may admit one task-inventory operation now (Q938).
    ///
    /// `true` means nothing is out for this circuit and the caller admits its
    /// operation. `false` means the operation was held in the circuit's queue, or
    /// refused at that queue's bound, and the caller must return without posting
    /// anything: the row it names is still in the part until the operation in
    /// flight removes it, and a second one built from that row would be the pin's
    /// second handler running against a row its predecessor had not yet taken
    /// (`JobEngine.cs` 75 runs one handler to the end before the next).
    ///
    /// The queue is the seated circuit's own and both handlers share it (Q938):
    /// the pin registers 287 and 288 on the same per-view `JobEngine`
    /// (`LLClientView.cs` 555, 8612-8613), so a delete deferred behind a drag and
    /// a drag deferred behind a delete both re-run against the row as the
    /// completion left it. `generation` is the circuit's admission generation,
    /// already checked against the seat by the caller; an entry standing under
    /// another generation is that entry's own to answer and is left alone here.
    ///
    /// A queue past [`TASK_MOVE_QUEUED`] refuses in silence and reports
    /// `region.task-move-queued`, the same answer a refused gate gives, because
    /// the pin's own queue is the circuit's packet buffer and not a Ferroan one.
    pub(super) fn admit_task_wait(
        &mut self,
        agent: Uuid,
        generation: Uuid,
        wait: TaskWait,
    ) -> bool {
        let Some(entry) = self.task_move_waits.get_mut(&agent) else {
            return true;
        };
        if !entry.in_flight {
            return true;
        }
        // A backstop, and not the refusal above: the seated generation the caller
        // checked is the generation every entry was made under, because a seat
        // change drops the departed circuit's entry at the moment it happens
        // (`frame.rs`'s `Pose` and `ViewChild` arms). An entry that nevertheless
        // stands under another generation belongs to a circuit whose own operation
        // is out, and the drain below would refuse this circuit's re-run against
        // it forever, so this operation is admitted rather than held behind a
        // queue that can never drain.
        if entry.generation != generation {
            return true;
        }
        if entry.pending.len() >= TASK_MOVE_QUEUED {
            refuse(
                REGION_TASK_MOVE_QUEUED,
                Kind::Hard,
                TASK_MOVE_QUEUED as u64,
                (entry.pending.len() + 1) as u64,
                "task-move-queued",
            );
            return false;
        }
        entry.pending.push_back(wait);
        false
    }

    /// Give one circuit's deferred task operations their turn, run when the frame
    /// applies the completion of the operation that was in flight (Q915, widened by
    /// Q938: the queue carries [`TaskWait::Remove`] beside [`TaskWait::Move`],
    /// because the pin registers 287 on the same per-view `JobEngine` as 288 —
    /// `LLClientView.cs` 555, the two handlers queued at 8612-8613 — and one engine
    /// runs one handler to the end before the next). The pin's
    /// per-circuit `JobEngine` (`JobEngine.cs` 75) ran that handler to 2069's
    /// removal before the next queued packet's handler, so the operation deferred
    /// behind it now re-runs against the row as the completion left it: gone for a
    /// non-copy row the job took, and 2098-2106's silence answers, exactly as the
    /// pin's serialized handler would find; left in the part when the add threw,
    /// and the re-run admits against it as the pin's next handler would. A drag
    /// deferred behind a delete therefore meets the row 1931 took out and a delete
    /// deferred behind a drag meets the row the drag's 2069 left, and both answer
    /// the silence rather than building a second item from a row the first had not
    /// taken. The in-flight flag is cleared first, so the re-run's own queue check
    /// admits it rather than deferring it again; a re-run that builds a job sets the
    /// flag back and the drain stops, its next operation waiting on that job's
    /// completion, and a re-run that posts nothing (a row gone, a refusal, a
    /// refused build) lets the drain carry on to the one behind. The entry leaves
    /// once no operation is queued and none is out.
    ///
    /// The drain looks at one circuit's queue and at no other's (Q915's design,
    /// point 4): an operation already in flight finishes, as the pin's running
    /// handler does, and its completion re-runs the waiting operations of the
    /// generation it was admitted under. `generation` is that circuit's admission
    /// generation, carried by the job the worker answers; an entry whose generation
    /// is another's belongs to a circuit this completion is not part of, and the
    /// drain leaves it alone —
    /// which is also what happens when the seat has moved on and the departed
    /// circuit's queue was dropped at the moment it did, so there is no entry to
    /// drain. No operation carries a circuit of its own, because the whole queue
    /// belongs to one: the re-run below passes this same generation back, and both
    /// doors re-check it against the seat, [`Self::apply_move_task_inventory`] and
    /// [`Self::apply_remove_task_inventory`]. The
    /// in-flight operation's own removal is gated by neither; it ran in
    /// [`Self::apply_move_task_item_done`] before this, so the operation still
    /// finishes.
    ///
    /// The completion's place in `region.inventory-op-jobs` is freed before this
    /// runs, so the first re-run that admits a job takes a freed place and not a
    /// full bound reporting `region.inventory-op-jobs` for a queue only draining.
    pub(super) fn drain_queued_task_moves(&mut self, actor: Uuid, generation: Uuid) {
        let Some(entry) = self.task_move_waits.get(&actor) else {
            return;
        };
        // Not this circuit's queue: a completion of a departed circuit, or of an
        // older move with a newer one still out. Leave the entry — and any seated
        // circuit's queue — alone.
        if entry.generation != generation {
            return;
        }
        // The move that just landed is over: this circuit has no job out, so the
        // re-runs below admit rather than defer.
        if let Some(wait) = self.task_move_waits.get_mut(&actor) {
            wait.in_flight = false;
        }
        loop {
            // Read the next deferred drag and end the borrow before the re-run
            // below takes `&mut self` again. An entry neither in flight nor holding
            // a drag has served its purpose and leaves.
            let next = {
                let Some(wait) = self.task_move_waits.get_mut(&actor) else {
                    return;
                };
                if wait.in_flight {
                    // A re-run posted a job; the rest wait on its completion.
                    return;
                }
                wait.pending.pop_front()
            };
            match next {
                Some(TaskWait::Move {
                    local_id,
                    item_id,
                    folder,
                }) => {
                    // The re-run is this circuit's own drag under this circuit's own
                    // generation, which the admission re-checks against the seat.
                    self.apply_move_task_inventory(actor, local_id, item_id, folder, generation);
                }
                Some(TaskWait::Remove { local_id, item_id }) => {
                    // The re-run is this circuit's own delete under this circuit's
                    // own generation (Q938), against the row as the completion it was
                    // held behind left it.
                    self.apply_remove_task_inventory(actor, local_id, item_id, generation);
                }
                None => {
                    self.task_move_waits.remove(&actor);
                    return;
                }
            }
        }
    }

    /// `PermissionsModule.CanCopyObjectInventory` (2273-2309): whether this
    /// agent may copy `item` out of `local_id`'s contents.
    ///
    /// The pin's order, and its two refusals that say nothing. The pin's own
    /// signature is `(UUID itemID, UUID objectID, UUID userID)` and it resolves
    /// all three itself — `GetSceneObjectPart(objectID)` at 2278, `part.
    /// ParentGroup` at 2282, `part.Inventory.GetInventoryItem(itemID)` at 2295 —
    /// because `ClientMoveTaskInventoryItem` 2108 hands it ids and not parts.
    /// This takes the resolved facts instead: the caller has already walked the
    /// part (2087) and already found the row (2098), and re-resolving either
    /// inside the gate would cost a second walk of the same lock for the same
    /// answers. `ClientMoveTaskInventoryItem` reaches the method through
    /// `Scene.Permissions.CanCopyObjectInventory` (`Scene.Permissions.cs`
    /// 1100-1112), whose multicast answers false on the first handler that
    /// refuses and true when none objects; Ferroan has the one handler, so the
    /// walk is the whole of it.
    ///
    /// 2276 is the bypass return — `if (m_bypassPermissions) return
    /// m_bypassPermissionsValue;` — and Ferroan keeps the pin's two bypass
    /// fields as the one stored boolean, so bypass on answers the stored value,
    /// which is this `bypass`, and runs nothing else; that is the reading Q856's
    /// gate gives at `scene_task_inventory_file.rs`. 2279-2280 and 2283-2284's
    /// two null answers are the caller's `None` and not this function's:
    /// `with_linkset_parts` (`stored_scene.rs` 12439-12495) answers nothing for a
    /// hidden part, a part with no entry and a part whose root or link order
    /// cannot be resolved, which is both of the pin's nulls in one.
    ///
    /// 2299-2300 is `ulong powers = 0; if(GroupMemberPowers(sog.GroupID, userID,
    /// ref powers))` (546-560), whose `GroupsModule is null` and null-membership
    /// answers both read as `false` with `powers` left at zero; Ferroan's source
    /// of powers is Q876's facts door, which reads the viewer's pushed group
    /// membership at check time exactly as the pin reads the service, so a grant
    /// after login admits and a revocation refuses again — the frozen
    /// login-rights map a mid-session change does not touch is not read here. A
    /// viewer no push names answers `None`, the pin's own null at 549-550.
    /// `friend_grant` is not consulted: 2273-2309 reads no friend rule, and the
    /// one place the pin's permissions code does — `GetObjectPermissions` 969 —
    /// is behind `CanEditObjectInventory` and not behind this.
    #[allow(clippy::too_many_arguments)]
    fn can_copy_object_inventory(
        agent: Uuid,
        root_owner: Uuid,
        root_group: Uuid,
        attachment: bool,
        administrator: bool,
        bypass: bool,
        facts: &PermissionFacts<'_>,
        item: &InventoryItem,
    ) -> bool {
        // 2276
        if bypass {
            return true;
        }
        // 2286-2287: `if(sog.OwnerID.Equals(userID) || IsAdministrator(userID))
        // return true;`
        if root_owner == agent || administrator {
            return true;
        }
        // 2289-2290: `if(sog.IsAttachment) return false;` — a worn object's
        // contents are not the wearer's to take, whoever it is deeded to.
        if attachment {
            return false;
        }
        // 2292-2293: `if(sog.GroupID.IsZero() || sog.GroupID.NotEqual(sog.
        // OwnerID)) return false;` — only a group deeded to its own owner answers
        // here, so an unclaimed object of another's and a group-owned one whose
        // deed names someone else are both refused before any membership is read.
        if root_group.is_nil() || root_group != root_owner {
            return false;
        }
        // 2299-2306: the membership read, then the two powers that admit.
        let Some(powers) = facts.group_powers(root_group) else {
            // 546-560: no membership data answers false and leaves powers zero.
            return false;
        };
        // 2302-2303: `if((powers & (ulong)GroupPowers.ObjectManipulate) != 0)
        // return true;`
        // 2305-2306: `if((ti.EveryonePermissions & (uint)PermissionMask.Copy)
        // != 0) return true;` — the group's manage power, or the item's own copy
        // bit to a member who holds neither.
        powers & OBJECT_MANIPULATE != 0 || item.everyone_permissions & PERM_COPY != 0
    }
}
