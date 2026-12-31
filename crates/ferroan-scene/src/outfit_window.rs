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
//! (160-161) bounds at five items a slot. The [`Outfit::named`] slot types a
//! failed login read leaves behind (Q917 FIX 3) are the same lists read as
//! indices: one `u8` per packet entry, at most 256 of them per entry, which is
//! the packet's own reach and not a figure this module chose.
//!
//! A departure takes the entry, seed and all — except while that viewer's last
//! row write is still queued or in flight, when [`depart`](Self::depart) leaves
//! the entry standing and marks it, and the save worker's [`settled`](Self::settled)
//! takes it when the count reaches zero. That is the only retention here and it
//! adds no bound of its own: an entry stands retained exactly while an agent has
//! a write in flight, and those are the jobs `region.appearance-saves` bounds at
//! 64, so the retained entries are bounded by the same figure the queue already
//! reports and no second limit id is tied to this module.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::now_wearing::{Wearing, merge_now_wearing};

/// What the window holds for one agent, as a save job carries it (Q917 FIX 3).
#[derive(Clone, Debug, Default)]
pub struct Outfit {
    /// The rows the viewer's last `AgentIsNowWearing` folded into.
    pub rows: Vec<ferroan_services::avatar::WearableLayers>,
    /// The slot types the viewer has listed since the login, and never inferred
    /// from the rows (Q917 FIX 3).
    ///
    /// `AvatarFactoryModule.MergeNowWearing` adds **every** `wear.Type` it is
    /// handed to `listedTypes` at `AvatarFactoryModule.cs` 1379, before it looks
    /// at the item, skips a listed slot at 1388 and applies the listed items at
    /// 1405 — so a slot listed with no item is listed and empty, which is the
    /// pin's own clear ("Add() ignores UUID.Zero, so a Zero entry clears", 1401).
    /// This is that set, kept for the login rather than read back off the two
    /// layers: the pin's `listedTypes` lives and dies with one call to
    /// `MergeNowWearing`, and a Ferroan save runs a five second timer later over
    /// rows the resolution has since rewritten, so a slot the viewer never named
    /// reads as named the moment an inventory asset lands in it.
    ///
    /// A save made against a baseline that was not a stored read (`unreadable`)
    /// takes these slots from the avatar, empty ones included, and every other
    /// slot from the row it reads at save time. What the resolution fills in is
    /// not added here: `SetAppearanceAssets` rewrites the asset leg of a slot
    /// (`AvatarFactoryModule.cs` 970) and says nothing about whether the viewer
    /// listed it.
    pub named: HashSet<u8>,
    /// Whether these rows are **not** a read of the record (Q917 FIX 3).
    ///
    /// `false` is a login whose `getavatar` answered: the rows are the stored
    /// ones and a save writes them back wholesale, as the pin's presence holds
    /// exactly what the service holds. `true` is a login whose read failed
    /// (`LLLoginService.cs` 1070-1073's `new AvatarAppearance()`) or waited out
    /// `region.appearance-save-wait` and may be one the previous session's write
    /// has not reached, and the baseline is then the admitted appearance or the
    /// constructor's own. A save carrying it keeps every slot [`Outfit::named`]
    /// does not hold from the row it reads at save time, which is what
    /// `MergeNowWearing` 1391-1396 does on the presence and what the presence
    /// holds because the pin's own read did not fail.
    pub unreadable: bool,
}

/// One agent's entry: the rows, the slots the viewer listed to fold into them,
/// whether those rows came off a read of the record at all, and whether the
/// viewer they belong to has left while its last row write was still in flight
/// (Q917 finding 6).
#[derive(Clone, Debug, Default)]
struct Entry {
    rows: Vec<ferroan_services::avatar::WearableLayers>,
    /// The slot types every `AgentIsNowWearing` since the login listed, added to
    /// and never taken away. See [`Outfit::named`].
    named: HashSet<u8>,
    /// See [`Outfit::unreadable`].
    unreadable: bool,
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
    /// `AgentIsNowWearing` folds into, and remember whether that baseline came
    /// off a read of the record at all (`unreadable`).
    ///
    /// The frame thread calls this between attach and arrival, from
    /// [`TerrainFrame::stored_wearables`](crate::TerrainFrame::stored_wearables).
    /// A second seed for the agent replaces the first, as the pin holds one
    /// appearance per presence, and clears the earlier one with it: the new rows
    /// are what the next fold starts from. It also clears the departure a
    /// previous session's close left standing, because the entry now belongs to a
    /// viewer who is here: a write the previous session queued is no reason to
    /// take the new session's outfit away from it when it lands.
    ///
    /// And it empties [`Outfit::named`] with both, because the set is the one a
    /// login's packets built: a viewer who arrives has listed nothing yet, and
    /// the previous session's listings are not this session's. The pin reaches
    /// the same place without a step of its own, because `listedTypes`
    /// (`AvatarFactoryModule.cs` 1376) is a local of `MergeNowWearing` and dies
    /// with the call.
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
                    named: HashSet::new(),
                    rows,
                    unreadable,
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
    ///
    /// The list's slot types are added to [`Outfit::named`] beside it, every one
    /// of them and before the fold looks at an item, as `MergeNowWearing` adds
    /// every `wear.Type` to `listedTypes` at `AvatarFactoryModule.cs` 1379. A
    /// slot listed with no item is therefore named and empty, which is the clear
    /// the pin's own comment at 1401 describes, and a slot named here stays named
    /// for every save this login queues — which is the half the layer comparison
    /// this replaces could not carry (Q917 FIX 3).
    ///
    /// Added to and never taken away: a viewer who lists a slot and then takes
    /// the item off has still listed the slot, and the pin's `listedTypes` says
    /// the same, so the row's own item does not come back over the clear.
    pub fn fold(&self, agent: Uuid, now: &[Wearing]) -> bool {
        let Ok(mut map) = self.outfits.lock() else {
            // A poisoned map leaves the rows alone, as every other writer here
            // does, and reports no change: a fold that stored nothing must not
            // arm a save for rows the frame does not hold.
            return false;
        };
        let entry = map.entry(agent).or_default();
        entry.named.extend(now.iter().map(|worn| worn.slot));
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
    /// from the list `Add` would write to. [`Outfit::named`] is left alone with
    /// them: a resolved asset is the inventory's answer about an item and not a
    /// statement that the viewer listed the slot, which is the distinction Q917
    /// FIX 3 turns on and the reason this stamps rows and not the set.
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

    /// Every item in `wearables` carrying the asset this window holds for it in
    /// its own slot (Q917 FIX 4), and the snapshot's own asset where it holds
    /// none.
    ///
    /// This is the leg the pin does not have to write, because the pin's
    /// `SetAppearanceAssets` mutates the presence it is handed
    /// (`AvatarFactoryModule.cs` 970) and the presence outlives one save. When
    /// `GetRootFolder` answers null (944) the whole resolution loop is inside the
    /// `if`, so the `else` at 999-1002 logs "appearance isn't going to work" and
    /// **rewrites nothing**: the appearance goes on to 923's `SetAppearance`
    /// carrying the asset an earlier save's 970 put on it. A port that answers a
    /// missing root with the job's own snapshot writes the zero the viewer sent
    /// for that item over the asset the save before it stored, which is the
    /// erasure the "KEEP the slot" leg (974-991) exists to stop and reached
    /// through the root lookup instead of through a refused item.
    ///
    /// The slot is an argument for the reason [`asset_in_slot`] gives: one item
    /// id under two wearable types keeps each slot's own asset. One lock across
    /// the whole set rather than one per item, which is the difference between a
    /// snapshot of the map and a map that moved underneath a long loop.
    #[must_use]
    pub fn preserve_resolved(
        &self,
        agent: Uuid,
        wearables: &[ferroan_services::avatar::WearableLayers],
    ) -> Vec<ferroan_services::avatar::WearableLayers> {
        let Ok(map) = self.outfits.lock() else {
            return wearables.to_vec();
        };
        let Some(entry) = map.get(&agent) else {
            return wearables.to_vec();
        };
        wearables
            .iter()
            .enumerate()
            .map(|(slot, layer)| {
                let mut next = ferroan_services::avatar::WearableLayers::default();
                for worn in layer.items() {
                    let held = entry
                        .rows
                        .get(slot)
                        .map_or(Uuid::nil(), |rows| rows.get_asset(worn.item));
                    next.add(ferroan_services::avatar::AppearanceItem {
                        item: worn.item,
                        asset: if held.is_nil() { worn.asset } else { held },
                    });
                }
                next
            })
            .collect()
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
    /// A crossed admission calls this twice, and the second call is the one it
    /// acts on. The first is **before** it reads the stored row's replacement,
    /// because the save worker settles its last job the moment the write's HTTP
    /// call returns and [`settled`] takes a departed entry with it, so an
    /// admission that looked only afterwards could find the entry gone and read
    /// the write as having landed before the service copied the row it was about
    /// to be handed. The second is **after** the reply, and it asks the question
    /// the first cannot: has the entry gone, so that the row in hand is the
    /// settled record and there is nothing left to lay over it with [`lay_over`]?
    /// [`resolve`] stamps the asset leg before the worker raises the settle
    /// counter and before [`settled`] takes the entry, so an entry still standing
    /// after a counter that moved is the stamped one (Q917 FIX 6). An agent whose
    /// write settled before the admission started answers `None`, which is the
    /// same answer as before this retention existed: the write landed, the stored
    /// row is the fresh one, and there is nothing to lay over it.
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
    /// All three under one lock, which is what lets a job pair one session's
    /// rows with the slots that session listed rather than with a fold landing
    /// between two reads.
    #[must_use]
    pub fn held(&self, agent: Uuid) -> Option<Outfit> {
        self.outfits.lock().ok().and_then(|map| {
            map.get(&agent).map(|entry| Outfit {
                rows: entry.rows.clone(),
                named: entry.named.clone(),
                unreadable: entry.unreadable,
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
    /// (`TerrainFrame::stored_wearables`), and it empties the slot set with it:
    /// the listings the first session's packets made are not this session's, and
    /// the pin's own `listedTypes` (`AvatarFactoryModule.cs` 1376) is a local of
    /// one `MergeNowWearing` call and dies with it.
    #[test]
    fn a_second_seed_replaces_the_first() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(2);
        window.seed(agent, vec![layer(1)], false);
        window.fold(
            agent,
            &[
                Wearing {
                    item: Uuid::from_u128(7),
                    slot: 4,
                },
                Wearing {
                    item: Uuid::nil(),
                    slot: 6,
                },
            ],
        );
        window.seed(agent, vec![layer(2), layer(3)], true);
        assert_eq!(window.get(agent), Some(vec![layer(2), layer(3)]));
        let held = window.held(agent).expect("the entry is there");
        assert!(
            held.unreadable,
            "the unreadable seed says the rows are not a read of the record"
        );
        assert!(
            held.named.is_empty(),
            "the reseed emptied the slots the previous session's packets listed"
        );
    }

    /// Q917 FIX 3: the slots the viewer listed, as the packet said them and not
    /// as the rows read back. A zero item names its slot and empties it — the
    /// pin's `MergeNowWearing` adds every `wear.Type` to `listedTypes` at
    /// `AvatarFactoryModule.cs` 1379 before it looks at an item, and its own
    /// comment at 1401 says "Add() ignores UUID.Zero, so a Zero entry clears" —
    /// a resolution stamped into the rows adds nothing to the set, and a slot
    /// named stays named across the next packet, which lists something else.
    #[test]
    fn the_listed_slots_are_the_packets_own_and_the_resolution_adds_nothing() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(3);
        window.seed(agent, vec![layer(1), layer(2), layer(3)], false);
        let held = window.held(agent).expect("the entry is there");
        assert!(held.named.is_empty(), "an arrival has listed nothing");
        assert!(
            !held.unreadable,
            "a seed off a stored read says so, and a save writes it wholesale"
        );

        // The shirt, and a clear: slot six named with no item.
        assert!(window.fold(
            agent,
            &[
                Wearing {
                    item: Uuid::from_u128(1),
                    slot: 4,
                },
                Wearing {
                    item: Uuid::nil(),
                    slot: 6,
                },
            ]
        ));
        let held = window.held(agent).expect("the entry is there");
        assert_eq!(
            held.named,
            HashSet::from([4, 6]),
            "both slots the packet named, the zero item's one included"
        );
        assert!(
            held.rows[6].items().is_empty(),
            "and the clear emptied the slot the fold merged"
        );

        // The resolution the worker stamps. An asset landing in a slot says the
        // inventory knows the item, not that the viewer listed the slot.
        assert!(window.resolve(agent, &[(Uuid::from_u128(2), Uuid::from_u128(0xa5))]));
        let held = window.held(agent).expect("the entry is there");
        assert_eq!(
            held.named,
            HashSet::from([4, 6]),
            "what the resolution fills in does not count as named"
        );

        // The next packet names another slot, and the first two stay named.
        window.fold(
            agent,
            &[Wearing {
                item: Uuid::from_u128(3),
                slot: 8,
            }],
        );
        let held = window.held(agent).expect("the entry is there");
        assert_eq!(held.named, HashSet::from([4, 6, 8]));

        // A seed takes them away: a viewer who arrives has listed nothing yet.
        window.seed(agent, vec![layer(9)], false);
        assert!(
            window
                .held(agent)
                .expect("the entry is there")
                .named
                .is_empty()
        );
    }

    /// Q917 FIX 4's root-lookup exits: the asset the window holds for an item in
    /// its own slot, and the snapshot's own where it holds none. One lock across
    /// the whole set, so the answer is a snapshot of the map and not a map read
    /// item by item under a caller's loop.
    #[test]
    fn a_root_lookup_exit_keeps_the_asset_the_window_holds() {
        let window = OutfitWindow::new();
        let agent = Uuid::from_u128(4);
        let shirt = Uuid::from_u128(1);
        let pants = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(3);
        // The snapshot a queued job carries: the two items at the assets the
        // viewer's packet sent, which is zero for both, and a third item at a
        // slot the window's rows do not reach.
        let mut snapshot = vec![WearableLayers::default(); 9];
        snapshot[4].add(AppearanceItem {
            item: shirt,
            asset: Uuid::nil(),
        });
        snapshot[5].add(AppearanceItem {
            item: pants,
            asset: Uuid::nil(),
        });
        snapshot[8].add(AppearanceItem {
            item: stranger,
            asset: Uuid::from_u128(0xb7),
        });
        // What the window holds: the shirt resolved by the save before this one
        // and stamped, the pants still at zero, and nothing at slot eight.
        let mut held_rows = vec![WearableLayers::default(); 9];
        held_rows[4].add(AppearanceItem {
            item: shirt,
            asset: Uuid::from_u128(0xa558),
        });
        held_rows[5].add(AppearanceItem {
            item: pants,
            asset: Uuid::nil(),
        });
        window.seed(agent, held_rows, false);
        let held = window.held(agent).expect("the entry is there");

        let kept = window.preserve_resolved(agent, &snapshot);
        assert_eq!(kept.len(), snapshot.len(), "one layer per layer given");
        assert_eq!(
            kept[4].items(),
            held.rows[4].items(),
            "the item the window holds an asset for takes it, which is the asset the preceding save's 970 wrote onto the presence"
        );
        assert_eq!(
            kept[5].items(),
            snapshot[5].items(),
            "an item the window holds no asset for keeps the snapshot's own"
        );
        assert_eq!(
            kept[8].items(),
            snapshot[8].items(),
            "a slot the window's rows do not reach keeps the snapshot's own"
        );
        assert_eq!(
            window.preserve_resolved(Uuid::from_u128(5), &snapshot),
            snapshot,
            "an agent the window holds nothing for changes nothing"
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
