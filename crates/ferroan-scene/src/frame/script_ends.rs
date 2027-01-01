// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/Phlox.ScriptEngine/PhloxScriptLoader.cs
//   Source/Phlox.ScriptEngine/StateManager.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The end of an object's scripts (Q841): the drain the frame loop runs over
//! the script ends the store recorded, and the two releases the frame thread
//! owns that run before the post to the script thread.

use super::scene_state::Scene;
use super::*;
use ferroan_scripting::{ScriptUnload, StatsError};

/// End the scripts of every object that has left the scene, and of every
/// script item that has left a prim's contents (Q841).
///
/// The loop runs this in the iteration the end arrived in, straight behind the
/// inbound drain and the physics hand-off, so a delete, a take, a return, a
/// crossing and an attachment detach end their scripts on the frame that
/// carried them. The pin's route is asynchronous from the scene thread —
/// `PhloxEngine.OnRemoveScript` (`PhloxEngine.cs` 843-867 at Pin10
/// `7dbaf74dd6`) posts onto `PhloxScriptLoader.m_PendingUnloads` and
/// `PhloxMasterScheduler` drains it — and Ferroan's is one frame later on the
/// frame thread, which is the difference a viewer cannot see.
///
/// The two do not leave the same thing behind, and the drain names which arm
/// each end is rather than reducing them to one outcome: the pin's `DoUnload`
/// deletes the saved row of an item that left a prim still in the scene and
/// queues a save of it for an item left in a departing group
/// (`PhloxExecutionScheduler.cs` 1276 at Pin10 `7dbaf74dd6`), because a derez,
/// a take or a crossing may bring the item back with the same id. Ferroan's
/// [`ScriptStore`](crate::script_store::ScriptStore) carries the same row, and
/// the delete arm runs here while the save arm has no reader yet and is
/// blocked on the row that owns one.
///
/// The frame never waits for the script thread. The release of the two holds
/// the frame thread owns runs first, because the pin marks the items and makes
/// both before the unload is posted, and the post itself is
/// [`ScriptThread::end_scripts`](ferroan_scripting::ScriptThread::end_scripts),
/// the command channel's non-blocking send.
///
/// A post that comes back [`StatsError::Backlog`], and a batch past
/// `MAX_PENDING_SCRIPT_ENDS`, is not put back on the store's list: the ends go
/// as one retirement debt owed on the shared runtime through
/// [`SharedRuntime::owe_retirement_sweep`], which the worker reads and clears at
/// the top of every pass of its own and before it takes a command, so a full
/// queue guarantees passes rather than refusals. Nothing is lost by dropping the
/// batch, and that is what makes the debt a bound where a put-back was not. The
/// drain lets every end go above, before any post, and the record it keeps is the
/// pin's own (`PhloxEngine.m_LetGo`, `PhloxEngine.cs` 874-906 at Pin10
/// `7dbaf74dd6`) — so the thread recovers the ends from the record rather than
/// from a second list, and a departure recorded while the queue refuses costs the
/// runtime one flag and not one row per item.
///
/// That record is a count per item and not a set, and the count is what closes
/// Q841's fourth round. `SharedRuntime::let_go` raises the item's number by one
/// per end and is the only thing that raises it, so two departures of one item
/// with one unload between them leave one standing where a set lost it; and
/// where the post was refused the drain raises [`SharedRuntime::let_go_unposted`]
/// beside it, so the pass takes off exactly the ends it is owed and never an end
/// a queued batch will answer. The debt and the record's number are different
/// questions — the flag says a pass must run, the number says what it owes — and
/// neither grows with every departure.
///
/// What the drain records is the pin's decision and not only the item (Q841's
/// fifth review's FIX 1). [`SharedRuntime::let_go`] answers whether this
/// departure raised a count, and the answer travels beside the item in the
/// [`ScriptUnload`](ferroan_scripting::ScriptUnload) both carriers read: the
/// batch's own unload takes one off only where it is `true`, and
/// [`SharedRuntime::let_go_unposted`] raises `owed` only for the ends that are.
/// The pin carries the same decision inside the request it posts
/// (`PhloxUnloadRequest.LetGo`, `PhloxScriptLoader.cs` 277-279 at Pin10
/// `7dbaf74dd6`) and reads it in `PerformUnload`'s `finally` before it lowers
/// the count (425-441 at Pin10 `7dbaf74dd6`), so an unload answers only a count
/// its own departure raised. Without the answer the batch names every item that
/// left, an unmarked end queued behind a marked one clears the marked one's
/// number — a replacement's only mark — and the object's script then runs its
/// first slice with the region having let it go.
///
/// One post per iteration, and no second post beside it (Q841's sixth review).
/// This file gave an owed sweep the slot a batch would have taken, on the
/// reasoning that a batch posted beside it took every slot a queue that freed one
/// now and then offered and left the sweep refused forever, and the departures
/// recorded in between stood in the record with no session and no posting behind
/// them. That was a priority between two posts on one channel, and the ruling is
/// that the debt must not be on the channel at all: as long as it competes for a
/// slot, some producer can win. So the frame posts the batch and nothing else,
/// and the debt is a flag beside the record which costs no slot, cannot be
/// refused, and is read by the worker at the top of every pass before it takes a
/// command.
///
/// The pass is not "every item the region has let go", which is what this file
/// said of it before and what `crates/ferroan-scene/README.md` said at the
/// revision the fifth review's NIT was raised against, whose module-list
/// paragraph then carried "going instead as one `retire_marked` sweep, a
/// payloadless command that ends every item the region has let go and clears
/// each of their marks". Main struck that clause at `4c6c3d5b66` and this
/// branch's first merge of `origin/main` (`ed80a6c1eb`) carried the strike in,
/// so the file names neither the sweep nor any script end now: `grep -c -F
/// retire_marked` and `grep -c -F 'let go'` over it both answer **0**, `grep
/// -niE 'marked|sweep|retire'` answers only line 7 and there about the
/// temporary-objects deadline, and this branch's own diff over it is empty.
/// There is no stale guide left to correct and the line is off limits here in
/// any case. The pass reads the owed number per item and takes off exactly
/// that, in `retire_owed_scripts` in `crates/ferroan-scripting/src/thread.rs`,
/// so an end whose batch is still queued is answered by that batch and not
/// twice, and an end whose departure raised nothing is owed nothing and the
/// pass passes it. One order is kept from
/// the route it replaced. A sweep that ran as a command ran behind the loads
/// posted before it, and one that runs at the top of a pass runs ahead of them,
/// so an owed end of an item that still has a load posted stays owed and puts the
/// flag back — [`SharedRuntime::posted_load_outstanding`] is the question it puts
/// to every item before it answers it — and the load's own command brings the
/// next pass. Answering it there would take a count off an item whose session
/// does not exist yet, and the object's script would then run its first slice
/// with the region having let it go.
///
/// What bounds the record is the carrier and not the admission (Q841's fifth
/// review's FIX 2), and the two claims have to be kept apart. [`SharedRuntime::let_go`]
/// keeps an item only where an admission record or a posted load stands (Q841's
/// review FIX A), so a row whose script never ran and has no load queued behind
/// it costs this drain its two releases and nothing else and never enters the
/// record; that half is true and is a bound on what **raises** an entry. It is
/// not a bound on how many entries **stand**, and this file said it was until the
/// review measured otherwise: an entry outlives both the session and the posting,
/// because nothing but an unload lowers the count, so a load the queue refused
/// leaves its departure standing with neither behind it. A queue that keeps
/// refusing therefore grows the record with each departure the drain could not
/// post, and the only thing that answers them is a pass that reads the debt. The
/// debt costs no slot of the queue a producer keeps full, so a pass is
/// guaranteed and the record's standing length is bounded by posted loads plus
/// held sessions — the bound the ruling names, and the one
/// `docs/limits/script.exit-pending.md` states.
///
/// The pin's own list is
/// unbounded, `m_PendingUnloads` taking every `PostUnloadRequest` and never
/// dropping one (`PhloxScriptLoader.cs` 277-284 at Pin10 `7dbaf74dd6`), so the
/// bound is Ferroan's and it bounds the work the frame retains and copies, not
/// the work the pin does. Every end's two frame-side releases and the delete
/// arm's row run before any of this, whichever post carries it, and an end
/// dropped here would name a session that keeps running with its timers, its
/// listens and its taken controls — this row's own fault.
///
/// None is waited for either way. A thread that has stopped takes
/// [`StatsError::Closed`]: the region is closing, the sessions go with it, the
/// frame's own release has already run and the marks go with the runtime.
pub(super) fn drain_script_ends(scene: &mut Scene) {
    let ends = scene.objects.take_script_ends();
    // This iteration's ends and nothing else. A debt an earlier iteration owes
    // is not a reason to run here: the script thread reads it at the top of
    // every pass of its own and answers it there, with no slot of the command
    // channel and no frame iteration behind it (Q841's sixth review), so a
    // frame with no ends recorded has nothing to do and nothing to post.
    if ends.is_empty() {
        return;
    }
    // The item is let go before anything is released, in the pin's own order:
    // `OnRemoveScript` marks it (`PhloxEngine.cs` 855-863 at Pin10
    // `7dbaf74dd6`) and only then runs `ReleaseCoreHoldsOnRemove` and posts the
    // unload, so from the mark on the instance runs nothing from its next
    // timeslice on and sets nothing up under the item's id. The mark is the
    // shared cell the script thread reads before a drive and the frame reads
    // inside the call it is answering, which is what stops a script that
    // removed its own item from registering a listen on the surviving prim
    // between the release below and the post further down.
    //
    // Only an admitted item is kept (Q841's review FIX A). A row whose script
    // never ran has no session to guard and no end to owe, so the two releases
    // below still run for it and the record skips it: keeping every departure
    // grew the set with each refusal this drain could not post.
    // The marking decision is taken here, once per departure, and carried beside
    // the item into both carriers (Q841's review FIX 1). [`ScriptUnload`] is
    // Ferroan's end of the pin's `PhloxUnloadRequest`, which carries the same
    // decision the engine computed once per removal and passed into the request
    // it posted (`PhloxEngine.cs` 855 and 866 at Pin10 `7dbaf74dd6`,
    // `PhloxScriptLoader.cs` 277-279 and 437-441 at Pin10 `7dbaf74dd6`): the
    // item that left, and whether this departure raised a count for it.
    //
    // One call per item and not a second read afterwards, because the decision
    // is the one the read answers and not one a later read would give — the
    // inversion the guard's own comment refuses. `let_go` answers it, and the
    // answer is what travels: an end of a row the thread never held, and an end
    // whose load was refused before the departure was recorded, both travel
    // unmarked, because neither stands behind a session or a count for the
    // unload to answer.
    //
    // The copy is sized from the batch the store handed over, and nothing here
    // adds a size of its own: the batch is bounded by the store's contents and
    // the admission caps, and the row bounds the post below and not this copy.
    let mut unloads: Vec<ScriptUnload> = Vec::with_capacity(ends.len());
    match scene.script_runtime.as_ref() {
        Some(runtime) => {
            for (_, item) in &ends {
                unloads.push(ScriptUnload {
                    item: *item,
                    marked: runtime.let_go(*item),
                });
            }
        }
        // No record beside the thread, so no end was recorded and none is
        // marked: every unload below ends its session and takes no count off.
        None => unloads.extend(ends.iter().map(|(_, item)| ScriptUnload::unmarked(*item))),
    }
    // The unload's state outcome, the pin's two arms read off the store where
    // the pin reads `ItemLeftItsPrim` off the inventory: an item that left a
    // prim still in the scene can never be restored, so its row goes, and an
    // item left in a departing group may come back with the same id.
    //
    // The save arm has no Ferroan outcome and is blocked on the row that owns
    // one. The pin writes the session's state at the unload
    // (`StateManager.cs` 410-441 at Pin10 `7dbaf74dd6`) into `script_state.db`,
    // which outlives the process and is read by a crossing's arrival and by a
    // switch back; Ferroan's store is written only when the region stops and
    // read only by that stop's restart walk (`src/script_store.rs`), so a write
    // here would have no reader, and object XML leaving Ferroan carries no
    // script state either (Q274). P4.22 owns the between-events store a
    // crossing reads (`docs/plans/PHASE4-SCRIPTING.md`, "Between-events store,
    // and object XML"), which is why this arm is recorded as blocked and not as
    // one outcome with the delete arm.
    let deletes: Vec<Uuid> = ends
        .iter()
        .filter(|(part, item)| scene.objects.item_left_its_prim(*part, *item))
        .map(|(_, item)| *item)
        .collect();
    if let Some(store) = scene.script_clock.store.as_ref() {
        for item in &deletes {
            store.forget(*item);
        }
    }
    // The pin's core holds, released inside `DeleteSceneObject` before
    // `PostUnloadRequest` is posted: `ReleaseCoreHoldsOnRemove`
    // (`PhloxEngine.cs` 915-927) takes the controls off every root presence
    // that holds the script's and then the region's HTTP door, and
    // `ReleaseScriptResources` (`LSLSystemAPI.cs` 807-839) forgets the item's
    // listens first of all. Both are scene state the frame thread owns alone
    // (D39), so both run here and neither waits.
    for (part, item) in &ends {
        scene.scene_script_end(*part, *item);
        scene.scene_listen_release(Some(*item), true);
    }
    let Some(thread) = scene.script_clock.thread.as_ref() else {
        // No script thread: the region's frame did not start one, so no
        // session was ever held and there is nothing to end. The frame's own
        // two releases have run above.
        return;
    };
    // The same cell `let_go` above wrote, and set beside `thread` at the one
    // place the frame installs both, so a thread in hand always has the record
    // beside it.
    let runtime = scene.script_runtime.clone();
    // Nothing recorded, so nothing posted: a debt an earlier iteration owes is
    // not a reason to run here, because the script thread reads it at the top of
    // every pass of its own and answers it there, with no slot of the command
    // channel and no frame iteration behind it (Q841's sixth review).
    if unloads.is_empty() {
        return;
    }
    // One post per iteration, and the debt owed beside the record rather than
    // as a command of the same channel (Q841's sixth review).
    //
    // The batch is the one post this drain makes, and the sweep is not a post at
    // all: it is one atomic flag in the shared runtime, which the script thread
    // reads and clears at the top of every pass of its own. That is the whole of
    // the fix. The sweep used to be `ScriptThread::retire_marked`, a command
    // costing a slot of the very channel the batch competes on, and the frame
    // processes its inbound work — loads and starts included — before this drain
    // runs, so a producer that keeps posting took the slot the retry needed and
    // the sweep was refused for as long as the queue stayed full. The review
    // measured it at 512 failed loads and 512 refused attempts leaving 512
    // distinct ids in the record. A flag needs no slot, so no producer can win
    // against it and a full queue guarantees passes.
    //
    // The order the queued command kept for free is given back deliberately.
    // That sweep ran behind the loads already on the channel; this one runs
    // ahead of them, so an owed end whose item still has a load posted stays
    // owed — the sweep skips it and puts the flag back — and the load's own
    // command brings the pass that answers it. `retire_owed_scripts` in
    // `crates/ferroan-scripting/src/thread.rs` is where that rule lives.
    //
    // The record is raised *before* the flag, and the order matters: a pass that
    // ran in between would find the owed figure and answer it, and a flag raised
    // first would then be cleared with the debt still standing and no second
    // raise to put it back. Both halves are idempotent, so a sweep already owed
    // covers the ends a later refusal records too.
    //
    // Nothing is put back on the store's list. The ends go as the debt and the
    // debt costs one `bool` beside the record and not one row per item, which is
    // what makes it a bound where the old put-back was not. `script.command-queue`
    // is the readout that says a queue is wedged; this is not a second one.
    //
    // What the drain does **not** do is cap the record. `let_go` keeps an item
    // only where an admission record or a posted load stands, so a refused cap
    // would answer `false`, the end would travel unmarked, and an item whose
    // session is held and whose batch is refused too would then be owed nothing
    // and unknown to the pass — a script left running with its timers, its
    // listens and its taken controls. The bound that would hold is on admission,
    // and it belongs to the row that owns admission rather than to this drain.
    let owed = |runtime: &ferroan_scripting::SharedRuntime| {
        runtime.let_go_unposted(&unloads);
        runtime.owe_retirement_sweep();
    };
    if unloads.len() > crate::stored_scene::MAX_PENDING_SCRIPT_ENDS {
        // Past the figure the batch goes as the debt and not as an itemised
        // post: the figure bounds the post and the copy of the ids it costs, and
        // one sweep carries every end this batch recorded. The record says which
        // ends are owed, per item, and that is the half the sweep reads — without
        // it the sweep would take every marked item, including the ends a queued
        // batch from an earlier iteration is still owed, and that batch's own
        // take-off would then land on a count no end raised.
        match runtime.as_ref() {
            Some(runtime) => owed(runtime),
            // A thread in hand always has the record beside it, installed at the
            // one place the frame sets both, so this arm is unreachable by
            // construction and said rather than dropped: without a record there
            // is no debt to owe and no pass to read it, so these ends would
            // never be answered.
            None => log::error!(
                "ferroan-scene: a script thread is installed with no shared runtime \
                 beside it, so the {} ends of a batch past {} cannot be owed to a \
                 retirement debt and will never be answered",
                unloads.len(),
                crate::stored_scene::MAX_PENDING_SCRIPT_ENDS
            ),
        }
    } else {
        match thread.end_scripts(&unloads) {
            Ok(()) => {}
            // `send_reserved` already refused and reported `script.command-queue`
            // for this attempt. The batch is not put back on the store's list:
            // the record above is of it and the debt below carries it.
            Err(StatsError::Backlog) => match runtime.as_ref() {
                Some(runtime) => owed(runtime),
                // Unreachable by construction, for the reason the arm above
                // gives, and said for the same reason: a refused batch with no
                // record beside the thread is an end this drain cannot carry.
                None => log::error!(
                    "ferroan-scene: a script thread is installed with no shared \
                     runtime beside it, so the {} refused ends cannot be owed to \
                     a retirement debt and will never be answered",
                    unloads.len()
                ),
            },
            Err(StatsError::Closed) => {
                log::debug!(
                    "ferroan-scene: the script thread has stopped; {unloads:?} end with it"
                );
            }
        }
    }
}
