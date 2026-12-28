// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The end of an object's scripts (Q841): the drain the frame loop runs over
//! the script ends the store recorded, and the two releases the frame thread
//! owns that run before the post to the script thread.

use super::scene_state::Scene;
use super::*;
use ferroan_scripting::StatsError;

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
/// not one row per item. That record is the admitted items and not the
/// departures (Q841's review FIX A), and FIX 1 and FIX 2 count the two states a
/// posted load passes through beside it: `SharedRuntime::let_go` reads the
/// admission record and the posted-load count and keeps an id only where one of
/// the two stands, so a row whose script never ran and has no load queued behind
/// it costs this drain its two releases and nothing else, and the set never
/// exceeds the sessions the script thread holds, which already carry their own
/// bound, and the loads the command queue and the mailbox can hold outstanding.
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
    let mut owed = scene.objects.take_script_retire_sweep();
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
    if let Some(runtime) = scene.script_runtime.as_ref() {
        for (_, item) in &ends {
            runtime.let_go(*item);
        }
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
    if !ends.is_empty() {
        if ends.len() > crate::stored_scene::MAX_PENDING_SCRIPT_ENDS {
            // Past the figure the batch goes as the sweep and not as an
            // itemised post: the figure bounds the post and the copy of the ids
            // it costs, and one sweep carries every end the marks name — this
            // batch's included — in a single queue slot.
            owed = true;
        } else {
            let items: Vec<Uuid> = ends.iter().map(|(_, item)| *item).collect();
            match thread.end_scripts(&items) {
                Ok(()) => {}
                // `send_reserved` already refused and reported
                // `script.command-queue` for this attempt. The batch is not put
                // back on the store's list: the marks above are the record of it
                // and the sweep below carries it, so a queue that keeps refusing
                // leaves one flag owed and not a list that grows with every
                // departure. `frame/tests/script_end_post_replay.rs` drives this
                // arm through a real refusal.
                Err(StatsError::Backlog) => owed = true,
                Err(StatsError::Closed) => {
                    owed = false;
                    log::debug!(
                        "ferroan-scene: the script thread has stopped; {items:?} end with it"
                    );
                }
            }
        }
    }
    if owed {
        match thread.retire_marked() {
            Ok(()) => {}
            // Still owed: the queue is full, so the sweep is retried on the next
            // iteration of the frame loop, which runs this every frame.
            Err(StatsError::Backlog) => scene.objects.owe_script_retire_sweep(),
            Err(StatsError::Closed) => {}
        }
    }
}
