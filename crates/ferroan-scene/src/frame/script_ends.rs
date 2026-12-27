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
/// frame thread, which is the difference a viewer cannot see: nothing in the
/// two reads the script's state back, because object XML leaving Ferroan
/// carries no script state (Q274) and the pin's own save arm (`StateManager.cs`
/// 410-441) has nothing to save here either.
///
/// The frame never waits for the script thread. The release of the two holds
/// the frame thread owns runs first, because the pin makes both before the
/// unload is posted, and the post itself is
/// [`ScriptThread::end_scripts`](ferroan_scripting::ScriptThread::end_scripts),
/// the command channel's non-blocking send: a full queue comes back as
/// [`StatsError::Backlog`] and the batch goes back on the store's list, ahead
/// of any end recorded while the frame held it, to be retried on the next
/// iteration. The list stays inside `MAX_PENDING_SCRIPT_ENDS` across that
/// retry — the put-back is merged under the bound, not added to it — so an end
/// that does not fit is refused through `script.exit-pending` and the older
/// end is the one that stays. That bound is the backlog's and not the batch's:
/// the store records a departure's ends whole, so a group holding more script
/// rows than the bound posts all of them here on a thread that is taking
/// commands, and only a refused post can leave an end behind. None is waited
/// for either way. A thread that has stopped takes [`StatsError::Closed`]: the
/// region is closing, the sessions go with it and the frame's own release has
/// already run.
pub(super) fn drain_script_ends(scene: &mut Scene) {
    let ends = scene.objects.take_script_ends();
    if ends.is_empty() {
        return;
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
        // merged under its bound, so the thread sees them before any end
        // recorded since. `frame/tests/script_end_post_replay.rs` drives this
        // arm through a real refusal.
        Err(StatsError::Backlog) => scene.objects.push_script_ends(ends),
        Err(StatsError::Closed) => {
            log::debug!("ferroan-scene: the script thread has stopped; {items:?} end with it");
        }
    }
}
