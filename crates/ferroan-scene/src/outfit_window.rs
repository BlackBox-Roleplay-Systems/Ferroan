// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The window the frame thread's live outfit map is read through (Q917 FIX 1).
//!
//! The pin keeps a viewer's outfit on its presence — `ScenePresence.Appearance`,
//! the backing field and the property (`ScenePresence.cs` 479-489 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — and every reader of it is on
//! the presence's own thread: `Client_OnAvatarNowWearing` folds a packet into it
//! (`AvatarFactoryModule.cs` 1344), `SetAppearanceAssets` updates it in place
//! (940-1002) and `Client_OnRequestWearables` sends what it holds when the four
//! second delay expires (1275-1288). Ferroan splits those three readers across
//! two threads. The fold and the write stay on the frame thread (D6), but the
//! wearables reply is sent by the circuit's own serve task, which never sees the
//! `Scene`, and the save worker's asset resolution lands on this map from the
//! worker's own task (Q917 FIX 4).
//!
//! This is the one map both threads reach, and it is the frame's map rather
//! than a copy of it: `Scene::now_wearing` *is* an [`OutfitWindow`], so the
//! circuit's reply, the frame's save queue and the save worker read the same
//! rows and cannot drift. [`crate::frame::LiveGodFlags`] is the same shape for
//! the same reason — one value, built once beside the scene, cloned into the
//! handle and handed out — and takes the same poison-tolerant lock: a writer
//! that finds the map poisoned leaves it alone rather than panicking a serve
//! task, as [`LiveGodFlags::set`](crate::frame::LiveGodFlags) does.
//!
//! Every mutation here is one lock held across the whole read-modify-write —
//! [`fold`](Self::fold), [`resolve`](Self::resolve) — because there are now two
//! threads that write. The frame thread folds a viewer's list and stamps a
//! resolution the worker reported; the worker stamps the resolution its own job
//! made. A reader that took the rows, dropped the lock and wrote them back
//! would lose the other thread's write in the gap, which is why
//! [`Scene::now_wearing`](crate::frame) folds through [`Self::fold`] rather than
//! reading and replacing.
//!
//! Nothing here bounds, refuses, truncates, drops or delays, so `docs/LIMITS.md`
//! ties no limit id to it. What it holds is bounded where it comes from: one
//! entry per attached viewer, and each entry the stored rows the region posted
//! between attach and arrival folded with the viewer's own `AgentIsNowWearing`
//! lists, which `avatar.rows` bounds at 4,096 slots and `AvatarWearable.Add`
//! (160-161) bounds at five items a slot. The [`Outfit::seed`] a failed login
//! read leaves (Q917 FIX 3) is a second copy of those same rows and carries the
//! same bound; a departure takes the entry, seed and all.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::now_wearing::{Wearing, merge_now_wearing};

/// What the window holds for one agent, as a save job carries it (Q917 FIX 3).
#[derive(Clone, Debug, Default)]
pub struct Outfit {
    /// The rows the viewer's last `AgentIsNowWearing` folded into.
    pub rows: Vec<ferroan_services::avatar::WearableLayers>,
    /// The rows the fold started from, when it did not start from a stored read.
    ///
    /// `None` is a login whose `getavatar` answered: the rows are the stored
    /// ones and a save writes them back wholesale, as the pin's presence holds
    /// exactly what the service holds. `Some` is a login whose read failed
    /// (`LLLoginService.cs` 1070-1073's `new AvatarAppearance()`) or waited out
    /// `region.appearance-save-wait` and may be one the previous session's write
    /// has not reached, and the baseline is then the admitted appearance or the
    /// constructor's own. A save carrying it keeps every slot the viewer's list
    /// did not name from the row it reads at save time, which is what
    /// `MergeNowWearing` 1391-1396 does on the presence and what the presence
    /// holds because the pin's own read did not fail.
    pub seed: Option<Vec<ferroan_services::avatar::WearableLayers>>,
}

/// One agent's entry: the rows, and the baseline they were folded into.
#[derive(Clone, Debug, Default)]
struct Entry {
    rows: Vec<ferroan_services::avatar::WearableLayers>,
    seed: Option<Vec<ferroan_services::avatar::WearableLayers>>,
}

/// The frame thread's live outfit map, shared with the region's circuits and
/// with the appearance-save worker.
///
/// One entry per attached viewer: the rows the region posted between its attach
/// and its arrival, folded with every later `AgentIsNowWearing` that viewer
/// sent, and stamped with the assets the save worker resolved. A departure takes
/// the entry with the viewer.
#[derive(Clone, Debug, Default)]
pub struct OutfitWindow {
    outfits: Arc<Mutex<HashMap<Uuid, Entry>>>,
}

impl OutfitWindow {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hold `rows` for `agent` as the baseline the viewer's first
    /// `AgentIsNowWearing` folds into, and remember that baseline when it is not
    /// a stored read (`unreadable`).
    ///
    /// The frame thread calls this between attach and arrival, from
    /// [`TerrainFrame::stored_wearables`](crate::TerrainFrame::stored_wearables).
    /// A second seed for the agent replaces the first, as the pin holds one
    /// appearance per presence, and clears the earlier baseline with it: the new
    /// rows are what the next fold starts from.
    pub fn seed(
        &self,
        agent: Uuid,
        rows: Vec<ferroan_services::avatar::WearableLayers>,
        unreadable: bool,
    ) {
        if let Ok(mut map) = self.outfits.lock() {
            map.insert(
                agent,
                Entry {
                    seed: unreadable.then(|| rows.clone()),
                    rows,
                },
            );
        }
    }

    /// Fold one `AgentIsNowWearing` list into the rows held for `agent`, and
    /// report whether the fold moved anything.
    ///
    /// One lock across the read, the fold and the write, so a resolution the
    /// worker stamps at the same instant is not lost between the two. The fold
    /// itself is [`merge_now_wearing`], unchanged: a slot the viewer listed is
    /// replaced by exactly the listed items and one it did not name keeps what
    /// it holds (`AvatarFactoryModule.cs` 1391-1396).
    pub fn fold(&self, agent: Uuid, now: &[Wearing]) -> bool {
        let Ok(mut map) = self.outfits.lock() else {
            // A poisoned map leaves the rows alone, as every other writer here
            // does, and reports no change: a fold that stored nothing must not
            // arm a save for rows the frame does not hold.
            return false;
        };
        let entry = map.entry(agent).or_default();
        let (merged, changed) = merge_now_wearing(&entry.rows, now);
        entry.rows = merged;
        changed
    }

    /// Stamp the assets one save resolved onto the rows held for `agent`
    /// (Q917 FIX 4), and report whether anything was stamped.
    ///
    /// The pin's `SetAppearanceAssets` writes them onto the presence's own
    /// appearance — `appearance.Wearables[i].Add(itemID, baseItem.AssetID)` at
    /// `AvatarFactoryModule.cs` 970, over the appearance `SaveAppearance`'s 921
    /// hands it — so they outlive the save that resolved them and the next save
    /// reads them back from there. This is that write, made from the worker's own
    /// task: a job already in the queue has to see it, and the frame thread's
    /// inbound queue is not where a queued job looks.
    ///
    /// An item the held rows no longer list is left alone rather than added, as
    /// the pin reads its live presence and a wearable the viewer took off is gone
    /// from the list `Add` would write to. The baseline is left alone with it:
    /// the seed is what the fold started from and a resolved asset is not part of
    /// that.
    pub fn resolve(&self, agent: Uuid, resolved: &[(Uuid, Uuid)]) -> bool {
        if resolved.is_empty() {
            return false;
        }
        let Ok(mut map) = self.outfits.lock() else {
            return false;
        };
        let Some(entry) = map.get_mut(&agent) else {
            return false;
        };
        // Collected first: `add` takes the layer's mutable borrow, and a layer
        // holds at most five items (`AvatarWearable.Add` 160-161).
        let named: HashMap<Uuid, Uuid> = resolved.iter().copied().collect();
        let mut stamped = false;
        for row in &mut entry.rows {
            let stamps: Vec<ferroan_services::avatar::AppearanceItem> = row
                .items()
                .iter()
                .filter_map(|worn| {
                    named
                        .get(&worn.item)
                        .map(|asset| ferroan_services::avatar::AppearanceItem {
                            item: worn.item,
                            asset: *asset,
                        })
                })
                .collect();
            if stamps.is_empty() {
                continue;
            }
            for stamp in stamps {
                row.add(stamp);
            }
            stamped = true;
        }
        stamped
    }

    /// The asset the held rows name for `item`, and zero for one they do not
    /// hold (Q917 FIX 4). `AvatarWearable.GetAsset` (221-224) is the same answer
    /// read off the presence, and the "KEEP the slot" leg (974-991) keeps it
    /// where an inventory lookup misses.
    #[must_use]
    pub fn asset_of(&self, agent: Uuid, item: Uuid) -> Uuid {
        self.outfits
            .lock()
            .map(|map| {
                map.get(&agent).map_or(Uuid::nil(), |entry| {
                    entry
                        .rows
                        .iter()
                        .find_map(|layer| {
                            layer
                                .items()
                                .iter()
                                .find(|worn| worn.item == item)
                                .map(|worn| worn.asset)
                        })
                        .unwrap_or(Uuid::nil())
                })
            })
            .unwrap_or(Uuid::nil())
    }

    /// Drop the entry for `agent`. The frame thread calls this at departure,
    /// beside the viewer and the presence it leaves with.
    pub fn remove(&self, agent: Uuid) {
        if let Ok(mut map) = self.outfits.lock() {
            map.remove(&agent);
        }
    }

    /// What the window holds for `agent`, or `None` when it holds nothing — a
    /// viewer that has not arrived, one that has left, or a window this process
    /// never filled.
    #[must_use]
    pub fn held(&self, agent: Uuid) -> Option<Outfit> {
        self.outfits.lock().ok().and_then(|map| {
            map.get(&agent).map(|entry| Outfit {
                rows: entry.rows.clone(),
                seed: entry.seed.clone(),
            })
        })
    }

    /// The rows held for `agent`, or `None` when the frame holds none. A caller
    /// that has a list to fall back on uses it; the circuit's reply falls back
    /// to the seated snapshot, which is the pin's own null-presence leg
    /// (`AvatarFactoryModule.cs` 1286-1287).
    #[must_use]
    pub fn get(&self, agent: Uuid) -> Option<Vec<ferroan_services::avatar::WearableLayers>> {
        self.held(agent).map(|outfit| outfit.rows)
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
        window.seed(agent, vec![layer(1)], false);
        assert_eq!(handle.get(agent), Some(vec![layer(1)]));
        window.remove(agent);
        assert_eq!(handle.get(agent), None);
        assert!(handle.is_empty(), "the departure took the entry");
    }

    /// A second seed for the same agent replaces the first, as the pin holds one
    /// appearance per presence and a second stored-row post replaces the first
    /// (`TerrainFrame::stored_wearables`).
    #[test]
    fn a_second_seed_replaces_the_first() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(2);
        window.seed(agent, vec![layer(1)], false);
        window.seed(agent, vec![layer(2), layer(3)], true);
        assert_eq!(window.get(agent), Some(vec![layer(2), layer(3)]));
        let held = window.held(agent).expect("the entry is there");
        assert_eq!(
            held.seed,
            Some(vec![layer(2), layer(3)]),
            "the unreadable seed keeps the baseline the fold starts from"
        );
    }

    /// Agents stay apart: one viewer's outfit is never another's reply.
    #[test]
    fn one_agents_rows_are_not_another_agents() {
        let window = OutfitWindow::new();
        let first = Uuid::from_u128(10);
        let second = Uuid::from_u128(11);
        window.seed(first, vec![layer(1)], false);
        window.seed(second, vec![layer(2)], false);
        assert_eq!(window.get(first), Some(vec![layer(1)]));
        assert_eq!(window.get(second), Some(vec![layer(2)]));
    }

    /// Q917 FIX 4: a resolution stamped by one task is read by the next, and the
    /// item it names keeps the asset the inventory answered for it. An item the
    /// held rows do not list is left alone rather than added, and an agent the
    /// window holds nothing for stamps nothing.
    #[test]
    fn a_stamped_resolution_is_read_back_and_an_unlisted_item_is_left_alone() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(12);
        window.seed(agent, vec![layer(1)], false);
        let shirt = Uuid::from_u128(1);
        assert!(
            window.resolve(agent, &[(shirt, Uuid::from_u128(0xa557))]),
            "the held row lists the item"
        );
        assert_eq!(window.asset_of(agent, shirt), Uuid::from_u128(0xa557));
        assert!(
            !window.resolve(agent, &[(Uuid::from_u128(99), Uuid::from_u128(7))]),
            "an item the rows do not list is not added"
        );
        assert_eq!(window.asset_of(agent, Uuid::from_u128(99)), Uuid::nil());
        assert!(
            !window.resolve(Uuid::from_u128(13), &[(shirt, Uuid::from_u128(7))]),
            "an agent with no entry stamps nothing"
        );
        assert!(!window.resolve(agent, &[]), "no pairs, no stamp");
    }

    /// Q917 FIX 4: the fold and the stamp are one lock each, so a fold that runs
    /// between two stamps keeps both. The frame thread folds and the worker
    /// stamps, and a reader that took the rows and wrote them back would lose
    /// whichever landed in the gap.
    #[test]
    fn a_fold_between_two_stamps_keeps_both() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(14);
        let shirt = Uuid::from_u128(1);
        let pants = Uuid::from_u128(2);
        let mut both = layer(1);
        both.add(AppearanceItem {
            item: pants,
            asset: Uuid::nil(),
        });
        window.seed(agent, vec![both.clone()], false);
        window.resolve(agent, &[(shirt, Uuid::from_u128(0xa557))]);
        assert!(
            window.fold(
                agent,
                &[Wearing {
                    item: pants,
                    slot: 5
                }]
            ),
            "the pants were not in slot 5"
        );
        let held = window.held(agent).expect("the entry is there");
        assert_eq!(
            held.rows
                .iter()
                .find_map(|layer| layer.items().iter().find(|worn| worn.item == shirt))
                .map(|worn| worn.asset),
            Some(Uuid::from_u128(0xa557)),
            "the fold carries the asset the stamp had put on the item"
        );
        assert_eq!(window.asset_of(agent, shirt), Uuid::from_u128(0xa557));
    }
}
