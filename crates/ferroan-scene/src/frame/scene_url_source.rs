// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q844a's URL-source install pair: the region hands the frame its
//! [`UrlHostSource`] — the supply behind the bridge the engine's four URL calls
//! reach (`crates/ferroan-region/src/url_host.rs`, P4.F3.9) — and the frame
//! boxes one bridge per session at each start, over the three ids the pin's
//! `RequestURL` reads off the script's host.
//!
//! This file is the row's own, declared by the one `mod scene_url_source;`
//! line beside `mod scene_key_value;` in the parent, by the same busy-file
//! rule: `frame.rs` carries only the [`Request::UrlSource`] variant and the arm
//! that calls [`Scene::url_bridge`] below.
//!
//! The pair is Q445's in shape and not in mechanism, and the difference is
//! where the bridge is used. The service source goes to the script thread,
//! which holds it and boxes a door per session at its own admission; the URL
//! bridge is a start's argument and not a thread's state — `Command::RegionStart`
//! takes it in its URL slot and the session reads nothing else off it — so the
//! source stays as scene state here and the frame loop reads it at the start.
//! There is no thread-side call, and the install window is Q445's own: before
//! the script walk starts an item.

use std::sync::Arc;

use ferroan_scripting::{UrlHost, UrlHostSource, UrlSeat};

use super::*;

impl TerrainFrame {
    /// The region's URL bridges behind one box per session (Q844a), installed
    /// before the script walk starts an item: every region start after this
    /// boxes its session's bridge from the source and hands it to the script
    /// thread as that start's URL slot, which is where the engine's
    /// `llRequestURL`, `llRequestSecureURL`, `llGetFreeURLs` and
    /// `llReleaseURL` reach the region's module (`UrlModule.cs` 223-456).
    ///
    /// A frame the region never installs one on passes no bridge, and the
    /// session then answers the pin's missing-module returns — `UUID.Zero` from
    /// `llRequestURL` and `llRequestSecureURL` and 0 from `llGetFreeURLs`
    /// (`LSLSystemAPI.cs` 15396, 15405, 15420), and an `llReleaseURL` that
    /// removes nothing, the null-conditional at 15414. Those are not the
    /// module's denials — `UrlModule.cs` 227-231 and 286-351 are what an
    /// installed module answers, and one the `[Network]` gate left off is
    /// installed and denies every grant with them.
    pub fn set_url_source(
        &self,
        source: Arc<dyn UrlHostSource>,
    ) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::UrlSource { source, reply })?;
        Ok(answer)
    }
}

impl Scene {
    /// The URL bridge for one session's start (Q844a), or `None` for the pin's
    /// no-module path. Only two answers are `None`, and both are the region's:
    /// one that installed no source, and one whose source refused the seat.
    ///
    /// A session with no root is not one of them. `group` is the key the pin
    /// charges the URL to (`UrlModule.cs` 243), and a member whose root the
    /// scene no longer holds has none to give — `live_item` answers `None` for
    /// it — so the seat carries the nil group and the bridge still runs, because
    /// the pin's module is enabled and its grant is not conditional on a root.
    /// The nil key is the module's own per-group count, which the release of
    /// that same URL clears, so charging it costs the region nothing the pin
    /// would have spent. The gate facts beside these are a different case and do
    /// answer `None` here: they drive the session's host, which the pin refuses
    /// without a root, and the URL does not.
    ///
    /// The three ids are the seat, and the caller reads them off the parts it
    /// re-read for the gate facts: the item's own id, the part the script runs
    /// in and the root's UUID.
    pub(super) fn url_bridge(
        &self,
        item: Uuid,
        part: Uuid,
        group: Uuid,
    ) -> Option<Arc<dyn UrlHost>> {
        self.url_source
            .as_ref()?
            .host(UrlSeat { item, part, group })
    }
}
