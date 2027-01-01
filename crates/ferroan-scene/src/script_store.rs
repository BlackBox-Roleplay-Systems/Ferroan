// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/StateManager.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's saved-script store: the payloads the stop's save wrote, kept
//! for the restart's walk to restore from (Q802, P4.27c).
//!
//! The frame's exit hook writes the store when the run loop ends: it asks the
//! script thread for every held session's payload and hands this store to the
//! command as its writer, so the loop is what lands the answers here, one entry
//! per item the save carried. A wait past [`SAVE_BOUND`] reports on
//! `script.save-bound` and the hook gives the wait up, but the command stays
//! queued with its writer beside it, so a stop whose script was slow still
//! lands its entries once the drive in flight returns; only a drive that never
//! returns lands nothing. The region's next start reads them
//! back through [`ScriptStore::take`] from its walk of the stored scripts: an
//! entry whose item still starts and whose asset still matches is the session
//! the script resumes inside; one written under another asset is dropped and
//! the script starts fresh — the pin's row rules (`StateManager.LoadState`
//! keys the item id and discards the row under another asset,
//! `StateManager.cs` 518-530) read the same way. An entry for an item the
//! region no longer holds goes to the walk's closing prune, and a stopped
//! item's is not taken at all but left standing for the restart that can read
//! it. The one entry dropped with no fresh start behind it is a restore the
//! engine refuses, which leaves the item running no script that generation;
//! the pin rejects the row and starts the script fresh there
//! (`PhloxExecutionScheduler.cs` 339-347), and `docs/found/Q802.md` records
//! why Ferroan does not, and the bound parity that keeps the refusal out of
//! reach today.
//!
//! The store is the process's own, not the pin's database. The pin's rows
//! live in `ScriptEngines/Phlox/state/script_state.db`, which outlives the
//! process and is written continuously by the state manager's flush thread;
//! Ferroan's entries are written only when a save answers, live only in the
//! memory of the process that wrote them, and are consumed by the restart
//! that reads them. A region restart inside one process — the shape Q819 gave
//! the region — carries the scripts' state across the stop; a whole process's
//! exit carries nothing, and the next process's first start begins every
//! script fresh. A save that crosses its bound is late and not lost: the hook
//! gives the wait up at [`SAVE_BOUND`], the command stays queued with the store
//! as its writer, and the entries land when the drive in flight returns — a
//! drive that never returns lands nothing.
//!
//! The store needs no bound of its own, but the bound it has is not
//! `script.region-held`. An entry exists only when a save carried it, and a
//! save carries at most the 64 sessions the thread holds; an entry leaves only
//! when the walk takes it or the prune drops an item the region no longer
//! holds. A stopped item's, a failed fetch's and a missing asset's entry
//! therefore stands across generations, so the count is bounded by the LSL
//! items the region holds and not by the sessions it holds at a stop. That
//! count is what `object.task-items` caps — `region.objects` times
//! `MAX_TASK_ITEMS` (`objects.rs`'s `note_region_items`) — and the retained
//! bytes are it times `STATE_BYTES` (8 MiB, `script.state-bytes`), plus, per
//! entry, the three figures the save wrote beside the payload (Q799): the
//! owner's flag, the engine's kill text and the sleep's remaining milliseconds.
//! The text is the engine's own message, which the shim cuts at its fixed
//! 512-byte buffer (`script.regex-kill-bytes`) before it reaches the session at
//! all, and the remainder is one whole-millisecond figure read off the sleep
//! heap, so neither adds a bound the store does not already carry.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use ferroan_scripting::SavedScript;
use uuid::Uuid;

/// One region's saved scripts, keyed by the item id the session was held by.
#[derive(Default)]
pub struct ScriptStore {
    saved: Mutex<HashMap<Uuid, SavedScript>>,
}

impl ScriptStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Take the stop's save's answers: one entry per payload, each replacing
    /// its item's earlier entry. The last save to answer stands, and a save
    /// whose wait the hook gave up on lands here from the command loop when
    /// its drive in flight returns, like any other's, so a restart reads the
    /// entries the stop that just ran wrote.
    pub fn save(&self, entries: Vec<SavedScript>) {
        let mut guard = match self.saved.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        for entry in entries {
            guard.insert(entry.item, entry);
        }
    }

    /// The restart's walk takes one item's entry: the payload leaves the
    /// store with the walk, restored or dropped, so an item the walk passes
    /// over never restores twice.
    pub fn take(&self, item: Uuid) -> Option<SavedScript> {
        let mut guard = match self.saved.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        guard.remove(&item)
    }

    /// Drop one item's entry and answer whether one went (Q841). The frame's
    /// drain calls this at the unload of an item that left a prim still in the
    /// scene, which is the pin's `QueueUnloadDelete` arm (`DoUnload`,
    /// `PhloxExecutionScheduler.cs` 1276 at Pin10 `7dbaf74dd6`): that row can
    /// never be restored, because the item is gone from the inventory and the
    /// prim is here. Without it an entry written by an earlier stop would stand
    /// for a restart that finds the item back under the same id — an import or
    /// a copy after the delete — and restore a session the delete ended, which
    /// the walk's own [`Self::prune`] cannot catch, `keep` holding the item
    /// again by then.
    pub fn forget(&self, item: Uuid) -> bool {
        let mut guard = match self.saved.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        guard.remove(&item).is_some()
    }

    /// Drop every entry whose item is not in `keep`, and answer how many went.
    /// The walk calls this with the item id of every LSL item the stored groups
    /// hold, whether the start begins it fresh or restores it or answers it
    /// `Stopped`, `FetchFailed` or `MissingAsset`, so the only entry that goes
    /// is one for an item the region no longer holds; a stopped item's, a
    /// failed fetch's and a missing asset's payload stands for the restart that
    /// can read it.
    pub fn prune(&self, keep: &HashSet<Uuid>) -> usize {
        let mut guard = match self.saved.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        let before = guard.len();
        guard.retain(|item, _| keep.contains(item));
        before - guard.len()
    }

    /// The entries the store holds, for the tests and the walk's own count.
    pub fn len(&self) -> usize {
        let guard = match self.saved.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        guard.len()
    }

    /// Whether the store holds no entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_scripting::SavedLifecycle;

    fn entry(item: u128, asset: u128) -> SavedScript {
        SavedScript {
            item: Uuid::from_u128(item),
            asset: Uuid::from_u128(asset),
            state: vec![item as u8; 4],
            lifecycle: SavedLifecycle::fresh(),
            sleep_rest_ms: None,
        }
    }

    #[test]
    fn a_new_store_holds_nothing() {
        let store = ScriptStore::new();
        assert_eq!(store.len(), 0);
        assert!(store.is_empty());
        assert_eq!(store.take(Uuid::from_u128(1)), None);
    }

    #[test]
    fn a_save_lands_one_entry_per_item_and_a_take_removes_it() {
        let store = ScriptStore::new();
        store.save(vec![entry(1, 10), entry(2, 20)]);
        assert_eq!(store.len(), 2);
        // A later save replaces the item's earlier entry, so the last
        // answering save stands.
        store.save(vec![entry(1, 11)]);
        assert_eq!(store.len(), 2);
        let taken = store.take(Uuid::from_u128(1)).expect("the entry stands");
        assert_eq!(taken.asset, Uuid::from_u128(11));
        // Taking removes the entry: an item never restores twice.
        assert_eq!(store.take(Uuid::from_u128(1)), None);
        assert_eq!(store.len(), 1);
        assert!(!store.is_empty());
    }

    #[test]
    fn a_prune_drops_every_entry_outside_the_keep_set_and_answers_how_many() {
        let store = ScriptStore::new();
        store.save(vec![entry(1, 10), entry(2, 20), entry(3, 30)]);
        let keep: HashSet<Uuid> = [Uuid::from_u128(2)].into_iter().collect();
        assert_eq!(store.prune(&keep), 2);
        assert_eq!(store.len(), 1);
        assert_eq!(
            store.take(Uuid::from_u128(2)).map(|entry| entry.item),
            Some(Uuid::from_u128(2))
        );
        // An empty keep set drops everything.
        store.save(vec![entry(4, 40)]);
        assert_eq!(store.prune(&HashSet::new()), 1);
        assert!(store.is_empty());
    }
}
