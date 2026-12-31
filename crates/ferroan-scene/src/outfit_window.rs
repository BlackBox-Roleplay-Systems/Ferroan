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
//! same bound.
//!
//! A departure takes the entry, seed and all — except while that viewer's last
//! row write is still queued or in flight, when [`depart`](Self::depart) leaves
//! the entry standing and marks it, and the save worker's [`settled`](Self::settled)
//! takes it when the count reaches zero. That is the only retention here and it
//! adds no bound of its own: an entry stands retained exactly while an agent has
//! a write in flight, and those are the jobs `region.appearance-saves` bounds at
//! 64, so the retained entries are bounded by the same figure the queue already
//! reports and no second limit id is tied to this module.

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

/// One agent's entry: the rows, the baseline they were folded into, and whether
/// the viewer it belongs to has left while its last row write was still in
/// flight (Q917 finding 6).
#[derive(Clone, Debug, Default)]
struct Entry {
    rows: Vec<ferroan_services::avatar::WearableLayers>,
    seed: Option<Vec<ferroan_services::avatar::WearableLayers>>,
    /// Set by [`OutfitWindow::depart`] and cleared by the next
    /// [`OutfitWindow::seed`]: the viewer is gone, the entry is standing only
    /// for the write in flight, and [`OutfitWindow::settled`] takes it when that
    /// write is the last one.
    departed: bool,
}

/// The frame thread's live outfit map, shared with the region's circuits and
/// with the appearance-save worker.
///
/// One entry per attached viewer: the rows the region posted between its attach
/// and its arrival, folded with every later `AgentIsNowWearing` that viewer
/// sent, and stamped with the assets the save worker resolved. A departure takes
/// the entry with the viewer, unless the departure left a row write in flight —
/// then the entry stands, retained, until the save worker settles that job
/// ([`Self::depart`] and [`Self::settled`]).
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
    /// rows are what the next fold starts from. It also clears the departure a
    /// previous session's close left standing, because the entry now belongs to a
    /// viewer who is here: a write the previous session queued is no reason to
    /// take the new session's outfit away from it when it lands.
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
                    departed: false,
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

    /// The asset the held row at `slot` names for `item`, and zero for a slot
    /// that does not name it (Q917 FIX 4). `AvatarWearable.GetAsset`
    /// (`AvatarWearable.cs` 221-224 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`)
    /// is the same answer read off the presence, and the "KEEP the slot" leg
    /// (`AvatarFactoryModule.cs` 974-991) keeps it where an inventory lookup
    /// misses.
    ///
    /// The slot is an argument and not a search over the rows. The pin never
    /// looks for an item outside the slot it is resolving: `MergeNowWearing`
    /// (`AvatarFactoryModule.cs` 1403-1404) asks `existing[wear.Type]`, the
    /// slot it is filling, and `SetAppearanceAssets` leaves
    /// `appearance.Wearables[i][j]` where it stands. That matters because a
    /// viewer's `AgentIsNowWearing` can list one item id under two wearable
    /// types, and a scan of every layer would answer both slots with the first
    /// one's asset, writing it over the second's in the row the save stores.
    /// [`merge_now_wearing`](crate::now_wearing::merge_now_wearing) reads the
    /// same slot for the same reason, and a slot past the end of the rows
    /// answers zero as the pin's `existing[wear.Type] != null` test at 1403
    /// answers, which is what a row shorter than the job's snapshot leaves.
    #[must_use]
    pub fn asset_in_slot(&self, agent: Uuid, slot: usize, item: Uuid) -> Uuid {
        self.outfits
            .lock()
            .map(|map| {
                map.get(&agent)
                    .and_then(|entry| entry.rows.get(slot))
                    .map_or(Uuid::nil(), |layer| layer.get_asset(item))
            })
            .unwrap_or(Uuid::nil())
    }

    /// A viewer has left: take the entry with them, or hold it for the write
    /// their departure queued (Q917 finding 6).
    ///
    /// The frame thread calls this at departure, beside the viewer and the
    /// presence it leaves with, and `save_in_flight` is the count the same frame
    /// thread raised when it handed that job to the save worker
    /// ([`crate::pending_writes::PendingWrites::queued`]). With none, the entry
    /// goes at once as it always did. With one, the entry stands and is marked:
    /// the pin stores the row inside its own close (`FlushAppearanceSaveOnClose`,
    /// `AvatarFactoryModule.cs` 129-148, into the synchronous 921 and 923) and
    /// so has no moment at which a returning viewer can read a row the session
    /// before it had not written, but this frame thread does no HTTP (D6) and
    /// acknowledges the removal at once. Until the worker settles that job the
    /// service holds the row the session before it left and this entry is the
    /// only thing in the region that knows what the departing viewer wore, so
    /// taking it with the viewer throws the change away for a relog inside
    /// `region.appearance-save-wait`.
    ///
    /// The mark is what [`settled`] reads, and a [`seed`] clears it: an entry
    /// that belongs to a viewer who is here is not taken away by a write the
    /// session before it queued.
    pub fn depart(&self, agent: Uuid, save_in_flight: bool) {
        if let Ok(mut map) = self.outfits.lock() {
            match map.get_mut(&agent) {
                Some(entry) if save_in_flight => entry.departed = true,
                _ => {
                    map.remove(&agent);
                }
            }
        }
    }

    /// The save worker has settled one of `agent`'s jobs: take a retained entry
    /// when that was its last one.
    ///
    /// Called from the worker's own tail after it lowers the count, so a job the
    /// service refused, one whose write failed and one that was written all take
    /// the entry the same way — the row is off the queue either way, and a
    /// refused or failed write leaves the stored row standing, which is then the
    /// right answer again rather than one this window contradicts. `more_queued`
    /// is the count after that lowering: while another job stands, the entry is
    /// still the only thing that knows what the departing viewer wore, and a
    /// departure of a *new* session that raised a job of its own in the gap must
    /// not have this one's tail take it.
    ///
    /// An entry that is not marked is left alone. That is the relog that already
    /// arrived: its own [`seed`] replaced the retained one and cleared the mark,
    /// and the previous session's write landing is no reason to take the new
    /// session's outfit away from it.
    pub fn settled(&self, agent: Uuid, more_queued: bool) {
        if more_queued {
            return;
        }
        if let Ok(mut map) = self.outfits.lock()
            && map.get(&agent).is_some_and(|entry| entry.departed)
        {
            map.remove(&agent);
        }
    }

    /// The rows a retained entry holds, and `None` for every other agent: one
    /// that never stood, one already settled and taken, and one belonging to a
    /// viewer who is here.
    ///
    /// A crossed admission calls this before it reads the stored row's
    /// replacement and lays what comes back over it with [`lay_over`]. An agent
    /// whose write settled while the admission was waiting answers `None`, which
    /// is the same answer as before this retention existed: the write landed, the
    /// stored row is the fresh one, and there is nothing to lay over it.
    #[must_use]
    pub fn retained(&self, agent: Uuid) -> Option<Vec<ferroan_services::avatar::WearableLayers>> {
        self.outfits.lock().ok().and_then(|map| {
            map.get(&agent)
                .filter(|entry| entry.departed)
                .map(|entry| entry.rows.clone())
        })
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

/// Lay the rows a retained entry holds over the stored row an admission read
/// (Q917 finding 6), slot by slot.
///
/// The retained entry is the outfit the departing viewer wore: the stored rows
/// the region posted at its own attach, folded with every `AgentIsNowWearing`
/// since. The stored row a returning admission reads is the row the service
/// holds, and inside `region.appearance-save-wait` that is the row the session
/// before it left. Slot by slot the retained entry answers, **including a slot it
/// holds nothing in**: that is a slot the viewer took something off, the write it
/// queued deleted the service's row for (`AvatarService.SetAvatar`,
/// `AvatarService.cs` 112 at Pin10 `7dbaf74dd6`) and the retained entry is what
/// remembers. A slot the retained entry does not reach because it is the shorter
/// of the two keeps what the service holds, as an unlisted slot keeps what the
/// agent already has in [`merge_now_wearing`], and the result is as wide as the
/// wider of the two.
///
/// An item's asset comes from the retained entry with it, which is zero for an
/// item the viewer put on in its last session: the packet carries no asset and
/// the save resolves it. The worker stamps the resolution onto whatever entry the
/// window holds for that agent when it settles the job
/// ([`OutfitWindow::resolve`], Q917 FIX 4), and the admission's own seed puts an
/// entry there before it can, so the pair is stamped and not lost — the pin's own
/// order, 921 resolving before 923 writes, reached from the other side.
#[must_use]
pub fn lay_over(
    retained: &[ferroan_services::avatar::WearableLayers],
    stored: &[ferroan_services::avatar::WearableLayers],
) -> Vec<ferroan_services::avatar::WearableLayers> {
    let mut laid = stored.to_vec();
    if retained.len() > laid.len() {
        laid.resize_with(
            retained.len(),
            ferroan_services::avatar::WearableLayers::default,
        );
    }
    for (slot, layer) in retained.iter().enumerate() {
        laid[slot] = layer.clone();
    }
    laid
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
        window.depart(agent, false);
        assert_eq!(handle.get(agent), None);
        assert!(handle.is_empty(), "the departure took the entry");
    }

    /// Q917 finding 6, reading (b). A departure whose row write is still queued or
    /// in flight leaves the entry standing and marked, and the save worker's
    /// settling of that agent's last job is what takes it — written, refused or
    /// failed alike, because `settled` reads the count and not the verdict. An
    /// entry that belongs to a viewer who is here is never taken by a settling,
    /// which is the two-quick-relogs case: the second session's seed replaces the
    /// retained entry and clears the mark.
    #[test]
    fn a_departure_holds_the_entry_only_while_its_write_is_in_flight() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(606);
        window.seed(agent, vec![layer(1)], false);

        // No write in flight: the entry goes at once, as it always did.
        window.depart(agent, false);
        assert!(window.retained(agent).is_none());
        assert!(window.is_empty(), "the departure took the entry");
        // An agent the window holds nothing for departs and settles into nothing.
        window.depart(agent, true);
        window.settled(agent, false);
        assert!(window.is_empty());

        // A write in flight: the entry stands, and it stands *retained* — an entry
        // that is not marked is not a retained one, which is what keeps a live
        // viewer's outfit out of a crossing admission's lay-over.
        window.seed(agent, vec![layer(2)], false);
        window.depart(agent, true);
        assert_eq!(window.retained(agent), Some(vec![layer(2)]));
        assert_eq!(
            window.get(agent),
            Some(vec![layer(2)]),
            "the save queue and the wearables reply still read a retained entry"
        );

        // Another of the agent's jobs is still queued, so this settling is not its
        // last and the entry stays.
        window.settled(agent, true);
        assert_eq!(window.retained(agent), Some(vec![layer(2)]));
        // Its last job is settled: the entry goes.
        window.settled(agent, false);
        assert!(window.retained(agent).is_none());
        assert!(window.is_empty(), "the settled write took the entry");

        // Two quick relogs: the first session's departure retains, the second
        // session's arrival seeds over it and clears the mark, and the first
        // session's write then settles. The entry is the second session's.
        window.seed(agent, vec![layer(3)], false);
        window.depart(agent, true);
        window.seed(agent, vec![layer(4)], false);
        window.settled(agent, false);
        assert_eq!(
            window.get(agent),
            Some(vec![layer(4)]),
            "the relog that arrived keeps its own outfit"
        );
        assert!(
            window.retained(agent).is_none(),
            "and it is not a retained entry, so no crossing lays over it"
        );
        window.depart(agent, false);
        assert!(window.is_empty());
    }

    /// Q917 finding 6: the lay-over is slot by slot, and a slot the retained entry
    /// holds nothing in is a slot the departing viewer took something off — the
    /// write it queued deleted the service's row for it
    /// (`AvatarService.cs` 112) — so the row's contents do not come back. A slot
    /// the retained entry does not reach keeps what the service holds, and the
    /// result is as wide as the wider of the two.
    #[test]
    fn lay_over_replaces_every_slot_the_retained_entry_reaches() {
        let retained = vec![layer(7), WearableLayers::default(), layer(2)];
        let stored = vec![layer(1), layer(2), layer(3), layer(5), layer(6)];
        let laid = lay_over(&retained, &stored);
        assert_eq!(laid.len(), stored.len(), "as wide as the wider of the two");
        assert_eq!(
            laid[0].items(),
            layer(7).items(),
            "a slot the retained entry changed"
        );
        assert!(
            laid[1].items().is_empty(),
            "a slot the viewer took something off stays empty"
        );
        assert_eq!(
            laid[2].items(),
            layer(2).items(),
            "a slot the row held something else"
        );
        assert_eq!(
            laid[3].items(),
            stored[3].items(),
            "a slot past the retained entry keeps the row"
        );
        assert_eq!(laid[4].items(), stored[4].items());

        // A retained entry wider than the row grows the result, and a row the read
        // failed to answer is covered whole by the retained entry.
        let grown = lay_over(&retained, &[layer(1)]);
        assert_eq!(grown.len(), retained.len());
        assert_eq!(grown[2].items(), layer(2).items());
        assert_eq!(
            lay_over(&retained, &[]),
            retained,
            "a failed read takes the outfit"
        );
        assert_eq!(
            lay_over(&[], &stored),
            stored,
            "nothing retained lays nothing over"
        );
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
        assert_eq!(
            window.asset_in_slot(agent, 0, shirt),
            Uuid::from_u128(0xa557)
        );
        assert!(
            !window.resolve(agent, &[(Uuid::from_u128(99), Uuid::from_u128(7))]),
            "an item the rows do not list is not added"
        );
        assert_eq!(
            window.asset_in_slot(agent, 0, Uuid::from_u128(99)),
            Uuid::nil()
        );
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
        assert_eq!(
            window.asset_in_slot(agent, 0, shirt),
            Uuid::from_u128(0xa557)
        );
    }

    /// Q917 FIX 4's lookup is per slot, and this is the case a scan of every
    /// layer gets wrong. A viewer's `AgentIsNowWearing` can list one item id
    /// under two wearable types, and the pin keeps each slot's own asset where
    /// the inventory refuses the item: `AvatarWearable.GetAsset`
    /// (`AvatarWearable.cs` 221-224 at Pin10 `7dbaf74dd6`) reads one slot's own
    /// `m_items`, `MergeNowWearing` 1403-1404 asks the slot it is filling, and
    /// `SetAppearanceAssets` 974-991 leaves `appearance.Wearables[i][j]` where
    /// it stands. The expectation is the pinned C#'s and not this port's.
    ///
    /// The second slot answers zero for an item the first holds, which is the
    /// pin's `existing[wear.Type] != null` and `TryGetValue` answering `false`
    /// for a slot that never had it — not the first slot's asset, which is what
    /// a cross-slot scan writes over it.
    #[test]
    fn one_item_under_two_types_keeps_each_slots_own_asset() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(15);
        let coat = Uuid::from_u128(3);
        let mut jacket = WearableLayers::default();
        jacket.add(AppearanceItem {
            item: coat,
            asset: Uuid::from_u128(0xa557),
        });
        let mut undershirt = WearableLayers::default();
        undershirt.add(AppearanceItem {
            item: coat,
            asset: Uuid::from_u128(0xb707),
        });
        let mut rows = vec![WearableLayers::default(); 7];
        rows[3] = jacket;
        rows[6] = undershirt;
        window.seed(agent, rows, false);

        assert_eq!(
            window.asset_in_slot(agent, 3, coat),
            Uuid::from_u128(0xa557),
            "the slot that lists the item first keeps its own asset"
        );
        assert_eq!(
            window.asset_in_slot(agent, 6, coat),
            Uuid::from_u128(0xb707),
            "the slot that lists it second keeps its own, and a scan of every \
             layer would have answered with the first one's"
        );
        assert_eq!(
            window.asset_in_slot(agent, 4, coat),
            Uuid::nil(),
            "a slot between the two holds neither"
        );
        assert_eq!(
            window.asset_in_slot(agent, 9, coat),
            Uuid::nil(),
            "a slot past the end of the rows, as a row shorter than the job's \
             snapshot leaves"
        );
    }
}
