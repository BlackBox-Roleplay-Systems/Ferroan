// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q445's service-source install pair: the region hands the frame its
//! [`ServiceDoorSource`] — the supply behind Q273a's per-session door — and
//! the frame hands it to the script thread, whose admission boxes every
//! session's key-value bodies over it (`crates/ferroan-scripting`'s
//! `key_value` module registers the six at the region start).
//!
//! This file is the row's own, declared by the one `mod scene_key_value;`
//! line beside `mod scene_state;` in the parent: the row's busy-file rule
//! keeps its methods out of `frame.rs`, which carries only the
//! `Request::ServiceSource` variant and the arm that calls
//! [`Scene::install_service_source`] below, and the `Request::ScriptThreadHandle`
//! variant, its arm and [`TerrainFrame::script_thread_handle`] — which this row's
//! review round opened out of `#[cfg(test)]` so the read-back below can post
//! through them from an integration test in another crate. All three are
//! crate-private, `Request` being a `pub(crate)` enum, so opening them grew no
//! shipping surface. It is not a Q795 move: the row adds no `impl Scene` banner
//! group.
//!
//! The install window is the one Q460's grid install names
//! (`crates/ferroan-region/src/startup.rs`): before the script walk starts an
//! item. The thread-side call blocks the frame thread until the script thread
//! takes the command, and a thread mid-drive would wait for a drive that
//! waits for this loop — the region installs while no session exists, and the
//! arm logs a take the thread refused.

use std::sync::Arc;

use ferroan_scripting::ServiceDoorSource;

use super::*;

impl TerrainFrame {
    /// The region's services behind one door per session (Q445), installed
    /// before the script walk starts an item: every region start after this
    /// boxes its session's door from the source and registers the six
    /// key-value bodies over it (`thread.rs`'s admission). A frame the region
    /// never installs one on boxes the no-services door per session, whose
    /// answers are the pin's missing-module returns — the wiki-form
    /// key-value calls `0,12` and the SL forms their wrapper defaults.
    pub fn set_service_source(
        &self,
        source: Arc<dyn ServiceDoorSource>,
    ) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::ServiceSource { source, reply })?;
        Ok(answer)
    }

    /// The held region-start session `item`'s run state by name and its posted
    /// queue's depth, or `None` when the run released the session (Q445): the
    /// frame-level read-back of the settling a recording's `state` and `queue`
    /// lines carry. The two facts are [`ScriptThread::session_state`]'s own —
    /// the pin's harness reads them off its scheduler (`RunStateOf`, the
    /// posted `EventQueue` count) — and the frame's thread-level replays read
    /// them by holding the thread; this is the same reading for a replay that
    /// holds the frame and no thread, in another crate's test.
    ///
    /// It is here and not in `frame.rs` by the row's busy-file rule, which the
    /// split carries: `frame.rs` takes no method from this row. It is public
    /// and not `#[cfg(test)]` because its reader is an integration test in
    /// another crate (`crates/ferroan-region/tests/key_value_replay.rs`),
    /// which compiles this crate as a dependency, so `cfg(test)` would hide
    /// the method — the reason [`TerrainFrame::reprioritize_settings`] and
    /// `parcels.rs`'s `test_parcel_cover` and `test_parcel_dwell` are exported
    /// the same way. `#[doc(hidden)]` is that export's other half: this is a
    /// test seam and not a region input, so the generated API does not
    /// advertise it.
    ///
    /// The caller blocks on the frame for the handle and then on the thread
    /// for the reading, the order the thread-level replays use, so the frame
    /// thread never waits on the script thread here — which a drive's sink
    /// must not do (`RegionNote`'s own rule). Call it off a tokio worker:
    /// [`Pending::blocking_wait`] panics on one.
    #[doc(hidden)]
    pub fn script_session_state(
        &self,
        item: Uuid,
    ) -> Result<Option<(String, usize)>, TerrainError> {
        let thread = self
            .script_thread_handle()?
            .blocking_wait()?
            .ok_or(TerrainError::Thread)?;
        let state = thread.session_state(item)?;
        Ok(state.map(|state| (state.runstate.name().to_owned(), state.queue.len())))
    }
}

impl Scene {
    /// The request arm's half of [`TerrainFrame::set_service_source`]: the
    /// source onto the script thread, as the scene bridge and the gate are
    /// (`run.rs`'s start installations). A frame whose worker has no thread
    /// answers `false`, and a thread that has closed answers the same; the
    /// arm warns and the region starts without the supply, as Q460's grid
    /// install warns.
    pub(super) fn install_service_source(&self, source: Arc<dyn ServiceDoorSource>) -> bool {
        match self.script_clock.thread.as_ref() {
            Some(thread) => thread.set_service_source(source).is_ok(),
            None => false,
        }
    }
}
