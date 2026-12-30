// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The window the frame thread's live outfit map is read through (Q917 FIX 1).
//!
//! The pin keeps a viewer's outfit on its presence — `ScenePresence.Appearance`
//! (`ScenePresence.cs` 1239 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — and every reader of it is on
//! the presence's own thread: `Client_OnAvatarNowWearing` folds a packet into it
//! (`AvatarFactoryModule.cs` 1344), `SetAppearanceAssets` updates it in place
//! (940-1002) and `Client_OnRequestWearables` sends what it holds when the four
//! second delay expires (1275-1288). Ferroan splits those three readers across
//! two threads. The fold and the write stay on the frame thread (D6), but the
//! wearables reply is sent by the circuit's own serve task, which never sees the
//! `Scene`.
//!
//! This is the one map both threads reach, and it is the frame's map rather
//! than a copy of it: `Scene::now_wearing` *is* an [`OutfitWindow`], so the
//! circuit's reply and the frame's save queue read the same rows and cannot
//! drift. [`crate::frame::LiveGodFlags`] is the same shape for the same reason
//! — one value, built once beside the scene, cloned into the handle and handed
//! out — and takes the same poison-tolerant lock: a writer that finds the map
//! poisoned leaves it alone rather than panicking a serve task, as
//! [`LiveGodFlags::set`](crate::frame::LiveGodFlags) does.
//!
//! Nothing here bounds, refuses, truncates, drops or delays, so `docs/LIMITS.md`
//! ties no limit id to it. What it holds is bounded where it comes from: one
//! entry per attached viewer, and each entry the stored rows the region posted
//! between attach and arrival folded with the viewer's own `AgentIsNowWearing`
//! lists, which `avatar.rows` bounds at 4,096 slots and `AvatarWearable.Add`
//! (160-161) bounds at five items a slot.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

/// The frame thread's live outfit map, shared with the region's circuits.
///
/// One entry per attached viewer: the rows the region posted between its attach
/// and its arrival, folded with every later `AgentIsNowWearing` that viewer
/// sent. A departure takes the entry with the viewer.
#[derive(Clone, Debug, Default)]
pub struct OutfitWindow {
    outfits: Arc<Mutex<HashMap<Uuid, Vec<ferroan_services::avatar::WearableLayers>>>>,
}

impl OutfitWindow {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hold `rows` for `agent`. The frame thread calls this with the stored
    /// rows between attach and arrival, and with the merged set after every
    /// fold (`AvatarFactoryModule.cs` 1344).
    pub fn set(&self, agent: Uuid, rows: Vec<ferroan_services::avatar::WearableLayers>) {
        if let Ok(mut map) = self.outfits.lock() {
            map.insert(agent, rows);
        }
    }

    /// Drop the entry for `agent`. The frame thread calls this at departure,
    /// beside the viewer and the presence it leaves with.
    pub fn remove(&self, agent: Uuid) {
        if let Ok(mut map) = self.outfits.lock() {
            map.remove(&agent);
        }
    }

    /// The rows held for `agent`, or `None` when the frame holds none — a
    /// viewer that has not arrived, one that has left, or a window this process
    /// never filled. A caller that has a list to fall back on uses it; the
    /// circuit's reply falls back to the seated snapshot, which is the pin's own
    /// null-presence leg (`AvatarFactoryModule.cs` 1286-1287).
    #[must_use]
    pub fn get(&self, agent: Uuid) -> Option<Vec<ferroan_services::avatar::WearableLayers>> {
        self.outfits
            .lock()
            .ok()
            .and_then(|map| map.get(&agent).cloned())
    }

    /// Whether the frame holds an outfit for anybody. A poisoned map answers
    /// `false` rather than `true`: the rows are unknown, and a caller that took
    /// the answer as "nothing is held" would fall back on a list it had already
    /// replaced.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.outfits
            .lock()
            .map(|map| map.is_empty())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_services::avatar::{AppearanceItem, WearableLayers};

    fn layer(item: u128) -> WearableLayers {
        let mut layers = WearableLayers::default();
        layers.add(AppearanceItem {
            item: Uuid::from_u128(item),
            asset: Uuid::from_u128(item + 1),
        });
        layers
    }

    /// One window, two clones: the frame's and the handle's have to be the same
    /// map, which is the property the whole type exists for. Two
    /// `OutfitWindow::new()` calls would be two maps that never meet, and no
    /// test in either crate would see it, since the scene's read the scene and
    /// the region's read the handle.
    #[test]
    fn a_clone_reads_what_the_other_wrote() {
        let window = OutfitWindow::new();
        let handle = window.clone();
        let agent = Uuid::from_u128(917);
        assert!(handle.is_empty(), "a new window holds nothing");
        window.set(agent, vec![layer(1)]);
        assert_eq!(handle.get(agent), Some(vec![layer(1)]));
        window.remove(agent);
        assert_eq!(handle.get(agent), None);
        assert!(handle.is_empty(), "the departure took the entry");
    }

    /// A second `set` for the same agent replaces the first, as the pin holds
    /// one appearance per presence and a second stored-row post replaces the
    /// first (`TerrainFrame::stored_wearables`).
    #[test]
    fn a_second_write_replaces_the_first() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(2);
        window.set(agent, vec![layer(1)]);
        window.set(agent, vec![layer(2), layer(3)]);
        assert_eq!(window.get(agent), Some(vec![layer(2), layer(3)]));
    }

    /// Agents stay apart: one viewer's outfit is never another's reply.
    #[test]
    fn one_agents_rows_are_not_another_agents() {
        let window = OutfitWindow::new();
        let first = Uuid::from_u128(10);
        let second = Uuid::from_u128(11);
        window.set(first, vec![layer(1)]);
        window.set(second, vec![layer(2)]);
        assert_eq!(window.get(first), Some(vec![layer(1)]));
        assert_eq!(window.get(second), Some(vec![layer(2)]));
    }
}
