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
/// the command channel's non-blocking send: a full queue comes back as
/// [`StatsError::Backlog`] and the batch goes back on the store's list, ahead
/// of any end recorded while the frame held it, to be retried on the next
/// iteration. The put-back retains the whole batch, the older end leading: the
/// pin's own list is unbounded, `m_PendingUnloads` taking every
/// `PostUnloadRequest` and never dropping one (`PhloxScriptLoader.cs`
/// 277-284 at Pin10 `7dbaf74dd6`), and an end dropped here would name a
/// session that keeps running with its timers, its listens and its taken
/// controls — this row's own fault. `MAX_PENDING_SCRIPT_ENDS` is therefore a
/// readout and not a bound: the merged length is reported through
/// [`ferroan_diag::observe`](ferroan_diag::observe) under `script.exit-pending`
/// as a high water, and
/// what stops the list growing without end is the store's own contents, since
/// an end is recorded only for a row that has left. None is waited for either
/// way. A thread that has stopped takes [`StatsError::Closed`]: the region is
/// closing, the sessions go with it, the frame's own release has already run
/// and the marks go with the runtime.
pub(super) fn drain_script_ends(scene: &mut Scene) {
    let ends = scene.objects.take_script_ends();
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
    let items: Vec<Uuid> = ends.iter().map(|(_, item)| *item).collect();
    let Some(thread) = scene.script_clock.thread.as_ref() else {
        // No script thread: the region's frame did not start one, so no
        // session was ever held and there is nothing to end. The frame's own
        // two releases have run above.
        return;
    };
    match thread.end_scripts(&items) {
        Ok(()) => {}
        // `send_reserved` already refused and reported `script.command-queue`
        // for this attempt; the ends go back at the front of the store's list,
        // the whole batch retained, so the thread sees them before any end
        // recorded since. `frame/tests/script_end_post_replay.rs` drives this
        // arm through a real refusal.
        Err(StatsError::Backlog) => scene.objects.push_script_ends(ends),
        Err(StatsError::Closed) => {
            log::debug!("ferroan-scene: the script thread has stopped; {items:?} end with it");
        }
    }
}
