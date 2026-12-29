// Copyright (c) 2026 Ferroan contributors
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
/// as one [`ScriptThread::retire_marked`](ferroan_scripting::ScriptThread::retire_marked)
/// sweep, owed on the store and retried on the next iteration, which is one the
/// frame loop runs every frame. Nothing is lost by dropping the batch, and that
/// is what makes the sweep a bound where a put-back was not. The drain lets
/// every end go above, before any post, and the record it keeps is the pin's own
/// (`PhloxEngine.m_LetGo`, `PhloxEngine.cs` 874-906 at Pin10 `7dbaf74dd6`) — so
/// the thread recovers the ends from the record rather than from a second list,
/// and a departure recorded while the queue refuses costs the store one flag and
/// not one row per item.
///
/// That record is a count per item and not a set, and the count is what closes
/// Q841's fourth round. `SharedRuntime::let_go` raises the item's number by one
/// per end and is the only thing that raises it, so two departures of one item
/// with one unload between them leave one standing where a set lost it; and
/// where the post was refused the drain raises [`SharedRuntime::let_go_unposted`]
/// beside it, so the sweep takes off exactly the ends it is owed and never an
/// end a queued batch will answer. The store's flag and the record's number are
/// different questions — the flag says a sweep must run, the number says what it
/// owes — and neither grows with every departure.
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
/// One post per iteration, and the sweep wins the slot when it is owed (Q841's
/// fifth review's FIX 2): the batch and the sweep cost one slot each of the same
/// channel, so a batch posted beside an owed sweep takes the slot and leaves the
/// sweep to be refused again by the next iteration's fresh batch, and the
/// departures recorded in between stand in the record with no session and no
/// posting behind them. The reasoning, and what the swap does not bound, is at
/// the post itself.
///
/// The sweep is not "every item the region has let go", which is what the
/// paragraph in `crates/ferroan-scene/README.md` above this module's list says
/// and what this file said of it before: it reads the owed number per item and
/// takes off exactly that, in the `Command::RetireMarked` arm of
/// `crates/ferroan-scripting/src/thread.rs`, so an end whose batch is still
/// queued is answered by that batch and not twice, and an end whose departure
/// raised nothing is owed nothing and the sweep passes it.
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
/// post, and the only thing that answers them is the sweep. So the sweep is the
/// post this iteration makes whenever it is owed, below, and the record's length
/// is the retirement work outstanding and not the sessions held.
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
    // Claimed here rather than read, so one iteration posts one sweep and not
    // one per reader, and owed again below if the command is refused. A frame
    // with no ends recorded can still owe one: the sweep is retried on the
    // iteration after the refusal and not only after the next departure.
    let owed = scene.objects.take_script_retire_sweep();
    if ends.is_empty() && !owed {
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
    // The copy is sized from the batch the store handed over, which is the batch
    // `script.exit-pending`'s row bounds and reports; nothing here adds a size
    // of its own.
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
        // session was ever held and there is nothing to end, and the sweep
        // claimed above goes with the region. The frame's own two releases
        // have run above.
        return;
    };
    // The same cell `let_go` above wrote, and set beside `thread` at the one
    // place the frame installs both, so a thread in hand always has the record
    // beside it.
    let runtime = scene.script_runtime.clone();
    // One post per iteration, and the owed sweep wins it (Q841's fifth review's
    // FIX 2). The batch and the sweep each cost a single slot of the same
    // channel, so posting a batch beside an owed sweep is two claims on one
    // place: the batch takes the slot the frame loop offered and the sweep is
    // refused, the flag goes back on the store, and the next iteration offers a
    // fresh batch to the same one slot. A queue that frees a slot every now and
    // then therefore admits batches forever and never the sweep, and every
    // departure recorded in between stands in the record with no session and no
    // posting behind it — the growth the review measured at 512 distinct failed
    // loads. So the sweep is the post this iteration makes whenever it is owed,
    // and the batch is not posted beside it: the ends it would have carried are
    // recorded as owed first, and the sweep reads them, ends each session and
    // takes each number off. Nothing is dropped by the swap, because the sweep
    // is the same unload for the same items — `end_session` per owed item and
    // `let_go_unloaded_n` for the number read — and an unmarked end raised no
    // count and holds no session, so there is nothing for it to answer.
    //
    // That is the progress guarantee: the owed sweep is the post that takes any
    // slot the queue offers, so the record is answered at the first iteration
    // the queue is not full rather than at the first iteration a batch happens
    // not to be. What it does not do is bound the number of ids while the queue
    // is continuously full, and no cap on the record can: `let_go` keeps an item
    // only where an admission or a posted load stands, so a refused cap answers
    // `false`, the end travels unmarked, and an item whose session is held and
    // whose batch is refused too is then owed nothing and unknown to the sweep —
    // a script left running with its timers, its listens and its taken controls.
    // The bound that would hold is on admission, and it belongs to the row that
    // owns admission rather than to this drain.
    let mut sweep = owed;
    if !unloads.is_empty() {
        if sweep || unloads.len() > crate::stored_scene::MAX_PENDING_SCRIPT_ENDS {
            // Past the figure the batch goes as the sweep and not as an
            // itemised post: the figure bounds the post and the copy of the ids
            // it costs, and one sweep carries every end this batch recorded in a
            // single queue slot. The store's flag says a sweep must run; the
            // record now says which ends it is owed, per item, and that is the
            // half the sweep reads. Without it the sweep would take every marked
            // item — including the ends a queued batch from an earlier iteration
            // is still owed — and that batch's own take-off would then land on a
            // count no end raised.
            if let Some(runtime) = runtime.as_ref() {
                runtime.let_go_unposted(&unloads);
            }
            sweep = true;
        } else {
            match thread.end_scripts(&unloads) {
                Ok(()) => {}
                // `send_reserved` already refused and reported
                // `script.command-queue` for this attempt. The batch is not put
                // back on the store's list: the record above is of it and the
                // sweep below carries it, so a queue that keeps refusing leaves
                // one flag owed on the store and one number owed per item, and
                // neither grows with every departure. The per-item number is the
                // sweep's reading of what it owes; the flag is only that a sweep
                // must run. `frame/tests/script_end_post_replay.rs` drives this
                // arm through a real refusal.
                Err(StatsError::Backlog) => {
                    if let Some(runtime) = runtime.as_ref() {
                        runtime.let_go_unposted(&unloads);
                    }
                    sweep = true;
                }
                Err(StatsError::Closed) => {
                    sweep = false;
                    log::debug!(
                        "ferroan-scene: the script thread has stopped; {unloads:?} end with it"
                    );
                }
            }
        }
    }
    if sweep {
        match thread.retire_marked() {
            Ok(()) => {}
            // Still owed: the queue is full, so the sweep is retried on the next
            // iteration of the frame loop, which runs this every frame. The
            // batch's ends go with it rather than being posted beside it, so the
            // retry competes with nothing this drain itself put on the channel.
            Err(StatsError::Backlog) => scene.objects.owe_script_retire_sweep(),
            Err(StatsError::Closed) => {}
        }
    }
}
