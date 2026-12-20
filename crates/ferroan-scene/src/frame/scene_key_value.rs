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
//! keeps its scene-side methods out of `frame.rs`, which carries only the
//! `Request::ServiceSource` variant and the arm that calls
//! [`Scene::install_service_source`] below. It is not a Q795 move: the row
//! adds no `impl Scene` banner group, and the pair here is the whole of its
//! scene side.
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
