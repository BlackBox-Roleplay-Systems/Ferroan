// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//     (HandleUUIDNameRequest, GetUser, AddUser, AddCreatorUser, IsResidentAwaitingAccount)
//   Source/OpenSim.Region.CoreModules/Framework/ServiceThrottle/ServiceThrottleModule.cs (Enqueue)
//   Source/OpenSim.Framework.Monitoring/JobEngine.cs (the 5000-job bound, two workers)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs (SendNameReply)
//   KanikaBreed/OpenSim-Tranquillity @ c401bceecd1684832ae8ba86a31b5ee01a4ded7b
// AddCreatorUser was read again at 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// That file matches c401bceecd outside the Jolt module.
// The per-circuit bound, the cache bound and the reply bound are new Rust.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Avatar names for `UUIDNameRequest`.
//!
//! A cached entry that has been looked up is answered at once, including an
//! id the lookup did not find, which answers `Unknown` and the id: C# answers
//! that cached miss although its first lookup sent nothing (TB89), and
//! Ferroan copies both so every region on a grid answers alike (D73). Any other
//! id waits for a lookup on one region queue served by two workers: the
//! account service, then GridUser. A found id is answered; an id neither
//! service knows gets no reply and is cached as unknown. A resident whose
//! names came with its arrival and whose account is missing is answered with
//! those names and stays untried. Entries last 30 minutes after a lookup and
//! an hour after an arrival, and the purge that drops them runs on a timer
//! task of its own, on the pin's 120-second schedule, which no name request or
//! picker listing moves. A Hypergrid creator is kept with no expiry until that
//! lookup replaces it. The lookups never run on the circuit or the frame
//! thread.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use ferroan_diag::{
    Kind, REGION_NAME_CACHE, REGION_NAME_CACHE_PURGE, REGION_NAME_CIRCUIT_LOOKUPS,
    REGION_NAME_LOOKUPS, drop_bound,
};
use ferroan_protocol::msgs::{UUIDNameReply, uuid_name_reply};
use tokio::sync::{Semaphore, mpsc};
use tokio::time::Instant;
use uuid::Uuid;

/// `JobEngine.m_jobQueue`, a `BlockingCollection` of 5000 (`JobEngine.cs`
/// line 66). A job past it is not recorded. The queue really holds 5,001:
/// `serve_lookups` holds one job while it waits for a worker.
pub const MAX_NAME_LOOKUPS: usize = 5000;
/// `new JobEngine("ServiceThrottle", "ServiceThrottle", 5000, 2)`: two
/// lookups at a time. The 5000 there is the worker's idle timeout in ms.
const LOOKUP_WORKERS: usize = 2;
/// Lookups one circuit may have waiting. C# has no per-client bound.
pub const MAX_CIRCUIT_LOOKUPS: usize = 512;
/// Cached ids. `ExpiringCacheOS` has no entry bound.
pub const MAX_NAME_CACHE: usize = 8192;
/// `GetUser` adds a looked-up entry for 1,800,000 ms.
const LOOKED_UP_FOR: Duration = Duration::from_millis(1_800_000);
/// `AddUser` keeps a local arrival for `LOCALEXPIRE`, 3,600,000 ms.
const ARRIVAL_FOR: Duration = Duration::from_millis(3_600_000);
/// `ExpiringCacheOS`'s purge interval, the constructor argument
/// `UserManagementModule.cs` 65 gives the name cache: 120,000 ms, clamped up to
/// `MINEXPIRECHECK` 500 at `ExpiringCacheOS.cs` 61. It is the period the pin's
/// `Purge` timer runs on (`:101-144`, rescheduled at `:138`) and not a time to
/// live, so an entry whose stamp has passed stays in `m_values` — and so stays
/// visible to `GetUserData`'s scan over `m_userCacheByID.Values` (`:311`) —
/// until that timer next fires. [`serve_purge`] is this side's timer, and the
/// interval is also its re-poll while the timer is disarmed. Reported under
/// `region.name-cache-purge` with the entries one sweep dropped.
pub const NAME_CACHE_PURGE: Duration = Duration::from_millis(120_000);
/// `Util.StringToBytes256` keeps 255 bytes with the terminator.
const NAME_FIELD: usize = 255;

/// A first and a last name as the reply carries them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserName {
    pub first: String,
    pub last: String,
}

impl UserName {
    pub fn new(first: impl Into<String>, last: impl Into<String>) -> Self {
        Self {
            first: first.into(),
            last: last.into(),
        }
    }

    /// Only what the wire can carry is kept, so a service cannot make the
    /// cache hold more than two 255-byte fields per id.
    fn clamped(self) -> Self {
        Self {
            first: clamp(self.first),
            last: clamp(self.last),
        }
    }
}

fn clamp(text: String) -> String {
    let bytes = crate::arrival::string_to_bytes(&text, NAME_FIELD);
    let end = bytes.len().saturating_sub(1);
    String::from_utf8_lossy(bytes.get(..end).unwrap_or_default()).into_owned()
}

pub type NameFuture = Pin<Box<dyn Future<Output = Option<UserName>> + Send>>;

/// The grid services `GetUser` asks. `None` is a miss or a failed call.
pub trait NameSource: Send + Sync + 'static {
    /// `UserAccountService.GetUserAccount`: the account's first and last name.
    fn account(&self, id: Uuid) -> NameFuture;
    /// `GridUserService.GetGridUserInfo`, its universal identifier parsed and
    /// checked against this grid as `GetUser` does. `None` leaves it unknown.
    fn grid_user(&self, id: Uuid) -> NameFuture;
}

/// `UserData`, the fields name replies read.
#[derive(Clone, Debug)]
struct Entry {
    name: UserName,
    tried: bool,
    unknown: bool,
    local: bool,
    /// `None` is `NOEXPIRE`: purge removes an entry only when its stamp is
    /// positive and already past.
    expires: Option<Instant>,
}

impl Entry {
    /// `IsResidentAwaitingAccount`.
    fn awaiting_account(&self) -> bool {
        self.local && !self.unknown && !self.tried
    }
}

struct Shared {
    source: Arc<dyn NameSource>,
    cache: Mutex<Retained>,
}

/// `m_values` and `m_expireControl` together with the anchor of the next fire.
/// The two dictionaries the pin keeps in step (`ExpiringCacheOS.cs` 40-41,
/// written together at `:151-160` and `:178-190`) are one map here, because
/// every read of one is a read of the other.
struct Retained {
    entries: HashMap<Uuid, Entry>,
    /// When the next `Purge` is due, and `None` for the pin's disarmed timer.
    /// The pin arms its timer on the first `Add` (`CheckTimer`, `:65-68`, called
    /// from `:162` and `:196`) and disarms it whenever the cache empties
    /// (`Remove` at `:210-211`, `Clear` at `:222`, `Purge` at `:106-110` and
    /// `:135-136`); it reschedules `m_expire` milliseconds after every fire
    /// (`:138`, `:141`). [`serve_purge`] is this side's timer and
    /// [`Retained::purge`] its only caller, so the schedule is set by the adds
    /// and the fires alone: an entry whose stamp has passed is answered until
    /// the pin's next fire would land, whether or not picker traffic touches
    /// the cache in between. A request between two fires lists the retained
    /// entries (`ExpiringCacheOS.cs` 356-372 copies `m_values.Values` with no
    /// expiry test) and moves neither the map nor the schedule.
    purge_due: Option<Instant>,
}

impl Retained {
    /// `ExpiringCacheOS.Purge` (`:101-144`), which removes a key only when its
    /// stamp is positive and already past — `expire > 0 && expire < now` at
    /// `:117-118` — so a `NOEXPIRE` entry, `None` here, is never dropped.
    /// [`serve_purge`] is its only caller, and it calls it at the due time with
    /// the execution-time clock the pin reads at `:112`.
    ///
    /// Returns the number of entries the sweep dropped, which is what
    /// `region.name-cache-purge` reports. The sweep is bounded twice over: at
    /// most once per [`NAME_CACHE_PURGE`], and at most `MAX_NAME_CACHE` entries
    /// in one pass.
    fn purge(&mut self, now: Instant) -> usize {
        // A disarmed timer is `m_purgeTimer == null`, and a due one is the fire
        // [`serve_purge`] sleeps to. A wake that lands after the cache emptied
        // and a fresh `Add` re-armed finds the new, later due here and stays a
        // no-op until it arrives: a re-arm is always one interval past a time
        // at or after the old fire, so no fire is missed by waiting it out.
        if !self.purge_due.is_some_and(|due| now >= due) {
            return 0;
        }
        // `Purge`'s own guard (`:106-110`): an empty cache disarms and the
        // sweep does nothing.
        if self.entries.is_empty() {
            self.purge_due = None;
            return 0;
        }
        let before = self.entries.len();
        // `at >= now` and not `at > now`, because the pin removes a key only
        // when `expire < now` (`:117-118`) and a stamp equal to the clock is
        // therefore still kept.
        self.entries
            .retain(|_, entry| entry.expires.is_none_or(|at| at >= now));
        // `:121-141`: the timer goes away with the last stamped key and is
        // otherwise rescheduled from this fire, not from the one before it.
        self.purge_due = (!self.entries.is_empty()).then(|| next_due(now));
        before - self.entries.len()
    }

    /// `CheckTimer` (`:65-68`), whose `??=` at `:67` arms the timer only while
    /// it is disarmed: an armed timer keeps the schedule `Purge` set and is not
    /// moved by an `Add`. Called after every write, as `:162` and `:196` do.
    fn arm(&mut self, now: Instant) {
        if self.purge_due.is_none() {
            self.purge_due = Some(next_due(now));
        }
    }

    /// `Remove`'s and `Clear`'s disarm (`:210-211`, `:222`): the timer is armed
    /// only while the cache holds something, so the next `Add` arms it afresh
    /// and the first sweep after that is one interval past the add.
    fn disarm_if_empty(&mut self) {
        if self.entries.is_empty() {
            self.purge_due = None;
        }
    }
}

/// One interval past `now`, and `now` itself past the clock's own end: a
/// deadline that cannot be written is one that is already due, and the sweep
/// then runs at every wake of [`serve_purge`] rather than not at all.
fn next_due(now: Instant) -> Instant {
    now.checked_add(NAME_CACHE_PURGE).unwrap_or(now)
}

/// Report a sweep that dropped something, under its own id. A drop here is the
/// end of an entry's life and not a refusal, and the pin's `Purge` logs nothing
/// either; the readout exists so the interval and the count are visible rather
/// than so a loss is reported.
fn report_purge(dropped: usize) {
    if dropped == 0 {
        return;
    }
    drop_bound(
        REGION_NAME_CACHE_PURGE,
        Kind::Soft,
        u64::try_from(NAME_CACHE_PURGE.as_millis()).unwrap_or(u64::MAX),
        u64::try_from(dropped).unwrap_or(u64::MAX),
        "names",
    );
}

impl Shared {
    fn get(&self, id: Uuid) -> Option<Entry> {
        let now = Instant::now();
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        // No sweep here: the interval-gated purge is [`serve_purge`]'s alone
        // and runs at the fire, so a request between two fires answers what
        // the cache retains. The single-entry test below is this path's own
        // and pre-dates the watcher; it is stricter than the pin's
        // two-argument `TryGetValue` (`ExpiringCacheOS.cs` 286-294, the pure
        // read `UserManagementModule.cs` 212 uses), which answers a stamp that
        // has passed, and `a_looked_up_entry_lasts_30_minutes` pins it.
        let answer = match cache.entries.get(&id) {
            Some(entry) if entry.expires.is_none_or(|at| at > now) => Some(entry.clone()),
            Some(_) => {
                cache.entries.remove(&id);
                cache.disarm_if_empty();
                None
            }
            None => None,
        };
        drop(cache);
        answer
    }

    /// [`RegionNames::cached_users`], the pin's `m_userCacheByID.Values` walk
    /// (`UserManagementModule.cs` 309-319 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`). One lock for the whole scan,
    /// the lock [`Shared::get`] takes, so a lookup that lands mid-scan is either
    /// in it or not and never half-read.
    fn cached_users(&self) -> Vec<(Uuid, String, String)> {
        let cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let users = cache
            .entries
            .iter()
            // `data.Id.IsZero() || data.IsUnknownUser` (315-316): the pin skips
            // both, and the zero id is reachable here because `add_arrival` and
            // `add_creator` take whatever id the caller hands them.
            .filter(|(id, entry)| !id.is_nil() && !entry.unknown)
            // No expiry test, because `Values` has none (`ExpiringCacheOS.cs`
            // 356-372 copies `m_values.Values` straight into its answer) and the
            // pin's scan therefore answers an entry whose stamp has passed until
            // the next `Purge` fires (`:117-118`, applied at `:127-131`). Expiry
            // is enforced by [`serve_purge`] at the fire and nowhere else: the
            // scan removes nothing and moves no schedule.
            .map(|(id, entry)| (*id, entry.name.first.clone(), entry.name.last.clone()))
            .collect();
        drop(cache);
        users
    }

    fn put(&self, id: Uuid, mut entry: Entry, lasts: Option<Duration>) {
        let now = Instant::now();
        entry.expires = lasts.map(|lasts| now + lasts);
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        // No interval-gated sweep here either: [`serve_purge`] owns that, and
        // the fire it runs at is the pin's schedule and no write moves it.
        if !cache.entries.contains_key(&id) && cache.entries.len() >= MAX_NAME_CACHE {
            // The cap's own sweep, which is not interval-gated: a full cache
            // gives up its expired entries at once whatever the last purge did,
            // as `region.name-cache`'s row states.
            cache
                .entries
                .retain(|_, kept| kept.expires.is_none_or(|at| at > now));
            if cache.entries.len() >= MAX_NAME_CACHE
                && let Some(victim) = cache
                    .entries
                    .iter()
                    .min_by_key(|(key, kept)| (evict_at(kept.expires, now), **key))
                    .map(|(key, _)| *key)
            {
                cache.entries.remove(&victim);
                let configured = MAX_NAME_CACHE as u64;
                drop_bound(
                    REGION_NAME_CACHE,
                    Kind::Hard,
                    configured,
                    configured.saturating_add(1),
                    "names",
                );
            }
        }
        cache.entries.insert(id, entry);
        cache.arm(now);
        drop(cache);
    }

    /// [`RegionNames::expire`]: one entry's deadline, written where `Add` would
    /// have written it, and the deadline the entry held before.
    ///
    /// `ExpiringCacheOS` keeps the stamp in a dictionary beside the value
    /// (`m_expireControl`, `ExpiringCacheOS.cs` 40-41) and `Add` writes both
    /// together (`:151-160`, `:178-190`), clamping any positive expiry up to the
    /// cache's own interval (`:184`) and writing `NOEXPIRE` — `int.MinValue`,
    /// `:187` — for an expiry of zero. So no argument to `Add` can produce a stamp
    /// already behind the run, and the pin's own probe reaches that state by writing
    /// `m_expireControl[key]` directly. This is the same write.
    ///
    /// Only the stamp moves. The entry's names, its three flags and the schedule
    /// [`Retained::arm`] set are left as they were, as a control-table write leaves
    /// `m_purgeTimer` where `CheckTimer` (`:65-68`) put it; the pin writes no timer
    /// there either. An entry that is not held answers the outer `None` and nothing
    /// is written, and the inner `None` of an answer is that entry's own `NOEXPIRE`.
    fn expire(&self, id: Uuid, at: Option<Instant>) -> Option<Option<Instant>> {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        cache
            .entries
            .get_mut(&id)
            .map(|entry| std::mem::replace(&mut entry.expires, at))
    }

    /// `GetUser`: the names to answer, or `None` for an unknown id.
    async fn get_user(&self, id: Uuid) -> Option<UserName> {
        let mut entry = match self.get(id) {
            Some(entry) if entry.tried => return (!entry.unknown).then_some(entry.name),
            Some(entry) => entry,
            None => Entry {
                name: UserName::new("Unknown", id.to_string()),
                tried: false,
                unknown: true,
                local: false,
                expires: None,
            },
        };
        match self.source.account(id).await {
            Some(name) => {
                entry.name = name.clamped();
                entry.unknown = false;
                entry.local = true;
                entry.tried = true;
            }
            // Left untried so a later request reads the account again.
            None if entry.awaiting_account() => return Some(entry.name),
            None => {}
        }
        if !entry.tried {
            if let Some(name) = self.source.grid_user(id).await {
                entry.name = name.clamped();
                entry.unknown = false;
            }
            entry.tried = true;
        }
        self.put(id, entry.clone(), Some(LOOKED_UP_FOR));
        (!entry.unknown).then_some(entry.name)
    }
}

/// A permanent entry sorts after every timed one, so a full cache drops a
/// lookup or an arrival first. The far stamp is only a sort key.
fn evict_at(expires: Option<Instant>, now: Instant) -> Instant {
    let permanent = Duration::from_secs(20 * 365 * 24 * 60 * 60);
    expires.unwrap_or_else(|| now.checked_add(permanent).unwrap_or(now))
}

struct Job {
    id: Uuid,
    circuit: CircuitNames,
}

/// The region's name cache and its lookup queue. Clones share both.
#[derive(Clone)]
pub struct RegionNames {
    shared: Arc<Shared>,
    jobs: mpsc::Sender<Job>,
}

impl RegionNames {
    /// Start the lookup queue on the current tokio runtime.
    pub fn start(source: Arc<dyn NameSource>) -> Self {
        let shared = Arc::new(Shared {
            source,
            // The pin's constructor leaves `m_purgeTimer` null (`ExpiringCacheOS.cs`
            // 56-62) and `CheckTimer` arms it on the first `Add` (`:65-68`), so
            // this starts disarmed too: the first sweep is one interval past the
            // first name the cache holds, and not one past the region's start.
            cache: Mutex::new(Retained {
                entries: HashMap::new(),
                purge_due: None,
            }),
        });
        let (jobs, rx) = mpsc::channel(MAX_NAME_LOOKUPS);
        tokio::spawn(serve_lookups(Arc::clone(&shared), rx));
        // One purge watcher per region, holding the cache only weakly: it is
        // the pin's `Purge` timer as a task, and the only interval-gated
        // sweeper this side has, so the schedule survives picker traffic and
        // an idle cache alike.
        tokio::spawn(serve_purge(Arc::downgrade(&shared)));
        Self { shared, jobs }
    }

    /// `Scene.CacheUserName` for a resident of this grid: the names its
    /// arrival carried, left for the first lookup to check against the
    /// account. A known entry is kept, as `AddUser` keeps it.
    pub fn add_arrival(&self, id: Uuid, first: &str, last: &str) {
        if self.shared.get(id).is_some_and(|entry| !entry.unknown) {
            return;
        }
        let entry = Entry {
            name: UserName::new(first, last).clamped(),
            tried: false,
            unknown: false,
            local: true,
            expires: None,
        };
        self.shared.put(id, entry, Some(ARRIVAL_FOR));
    }

    /// `AddCreatorUser`. An id already in the cache is left as it was,
    /// including an unknown entry. The insert does not expire; `GetUser`
    /// replaces it with the 30-minute lookup entry.
    pub fn add_creator(&self, id: Uuid, name: UserName, tried: bool, unknown: bool, local: bool) {
        if self.shared.get(id).is_some() {
            return;
        }
        let entry = Entry {
            name: name.clamped(),
            tried,
            unknown,
            local,
            expires: None,
        };
        self.shared.put(id, entry, None);
    }

    /// [`Shared::expire`] on the public side: write one entry's deadline and
    /// answer the one it held.
    ///
    /// **No production path calls this.** [`RegionNames::add_arrival`] stamps
    /// `ARRIVAL_FOR` and [`RegionNames::add_creator`] stamps `NOEXPIRE`, and those
    /// two are the whole of what the pin's `Add` can produce: the clamp at
    /// `ExpiringCacheOS.cs` 184 raises any positive expiry to the cache's own
    /// interval, so a stamp behind the clock is a state the pin's probe writes into
    /// `m_expireControl` and not a state `Add` reaches. It is public because a test
    /// in another crate needs it and the map is private to this crate
    /// (`names.rs` 170-185): the people search's replay seats its residents as
    /// arrivals and then has to put one behind the clock, because the interval the
    /// case is about is an hour of real clock otherwise.
    ///
    /// What it changes is only when the next [`serve_purge`] fire takes the entry.
    /// [`RegionNames::cached_users`] tests no expiry, because `Values` has none
    /// (`ExpiringCacheOS.cs` 356-372), so an entry whose deadline has passed is
    /// still listed until that fire runs — which is the claim the recording's
    /// `an-expired-entry-is-still-searched-until-a-sweep-takes-it` carries.
    /// [`Shared::get`] is the stricter of the two reads and does drop it.
    pub fn expire(&self, id: Uuid, at: Option<Instant>) -> Option<Option<Instant>> {
        self.shared.expire(id, at)
    }

    /// `m_userCacheByID.Values` as `GetUserData`'s cache pass walks it
    /// (`UserManagementModule.cs` 309-319 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`): one
    /// `(Id, FirstName, LastName)` per entry that is not the zero id and not an
    /// unknown user, with the two names exactly as the cache holds them. The
    /// pin lower-cases each name inside its own `StartsWith` test and adds the
    /// entry unchanged, so the lower-casing belongs to the caller and not here;
    /// a cache that answered lower-cased names would answer a different
    /// `UserData` than the pin's for every other reader of this cache.
    ///
    /// The scan is bounded by [`MAX_NAME_CACHE`], 8,192 entries, whose own
    /// readout is `region.name-cache`; the entry count the picker's reply
    /// carries is bounded again by `region.avatar-picker-rows`.
    ///
    /// **The scan tests no expiry, because the pin's does not.**
    /// `ExpiringCacheOS.Values` (`ExpiringCacheOS.cs` 356-372 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) copies `m_values.Values`
    /// into its answer with no expiry test at all; expiry is enforced only by
    /// the `Purge` timer (`:101-144`, first armed at `:67`, rescheduled at
    /// `:138`), which removes a key once `expire < now` and runs every
    /// `m_expire` milliseconds. The picker's cache is constructed with `120000`
    /// (`UserManagementModule.cs` 65), so an entry whose stamp passed is still
    /// answered for up to 120 seconds after it. This side keeps that schedule
    /// with a timer task of its own: [`RegionNames::start`] spawns
    /// [`serve_purge`], which sleeps to the due time [`Retained::purge_due`]
    /// holds and runs [`Retained::purge`] there with the execution-time clock,
    /// as the pin's timer fires. A picker request between two fires lists the
    /// retained entries and moves neither the map nor the schedule, and an idle
    /// interval keeps an expired resident exactly as long as the pin's timer
    /// keeps him. A sweep that drops entries reports under
    /// `region.name-cache-purge`.
    ///
    /// One smaller difference stays. The pin's `valuesArrayCache` is rebuilt on
    /// every mutation (`:126`, `:161`, `:195`, `:209`, `:225`), so its snapshot
    /// is not frozen — but it *is* a snapshot, and an entry added between two
    /// enumerations does not appear in the array the first one returned. This
    /// scan reads the live cache. [docs/found/Q920.md](../../../docs/found/Q920.md)
    /// records the repair under "The expiry test, repaired".
    ///
    /// The pin adds no id to its `found` set in this pass, so an id the cache
    /// holds twice answers twice there. This cache is keyed by id and holds
    /// each id once, so that divergence is not reachable here.
    pub fn cached_users(&self) -> Vec<(Uuid, String, String)> {
        self.shared.cached_users()
    }

    /// The name `UUIDNameRequest` sends for one id. A looked-up cache entry
    /// is answered here. Anything else waits for `GetUser`. `None` is an id
    /// that stayed unknown, or a lookup the queue refused. Do not call it
    /// from a name lookup: it waits for that same queue.
    pub async fn name_for(&self, id: Uuid) -> Option<UserName> {
        let (circuit, mut replies) = self.circuit();
        match circuit.request(id) {
            Requested::Answered(name) => Some(name),
            Requested::Refused => None,
            Requested::Queued => {
                let deadline = Instant::now() + Duration::from_secs(2);
                loop {
                    match replies.try_recv() {
                        Ok((_, name)) => return Some(name),
                        Err(mpsc::error::TryRecvError::Disconnected) => return None,
                        Err(mpsc::error::TryRecvError::Empty) => {}
                    }
                    if circuit.waiting.load(Ordering::Acquire) == 0 {
                        return match replies.try_recv() {
                            Ok((_, name)) => Some(name),
                            Err(_) => None,
                        };
                    }
                    if Instant::now() >= deadline {
                        return None;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        }
    }

    /// One circuit's handle and the receiver its replies arrive on.
    pub(crate) fn circuit(&self) -> (CircuitNames, mpsc::Receiver<(Uuid, UserName)>) {
        let (replies, rx) = mpsc::channel(crate::circuit::MAX_NAME_REPLIES);
        (
            CircuitNames {
                region: self.clone(),
                replies,
                waiting: Arc::new(AtomicUsize::new(0)),
            },
            rx,
        )
    }
}

async fn serve_lookups(shared: Arc<Shared>, mut rx: mpsc::Receiver<Job>) {
    let workers = Arc::new(Semaphore::new(LOOKUP_WORKERS));
    while let Some(job) = rx.recv().await {
        let Ok(permit) = Arc::clone(&workers).acquire_owned().await else {
            break;
        };
        let shared = Arc::clone(&shared);
        tokio::spawn(async move {
            // `deferedcli.IsActive`: a closed circuit is not looked up for.
            if !job.circuit.replies.is_closed()
                && let Some(name) = shared.get_user(job.id).await
            {
                job.circuit.answer(job.id, name);
            }
            job.circuit.waiting.fetch_sub(1, Ordering::AcqRel);
            drop(permit);
        });
    }
}

/// The pin's `Purge` timer as a task of its own, and this side's only
/// interval-gated sweeper. `ExpiringCacheOS` arms one one-shot timer on the
/// first `Add` (`CheckTimer`'s `??=` at `ExpiringCacheOS.cs` `:67`, called from
/// `:162` and `:196`) and reschedules it `m_expire` milliseconds after every
/// fire (`:138`, `:141`), so the schedule an entry survives on is set by the
/// adds and the fires alone. This task keeps that schedule here: it sleeps to
/// the due time [`Retained::purge_due`] holds and runs [`Retained::purge`]
/// with the execution-time clock the pin reads at `:112`, so a picker request
/// or a name lookup between two fires lists and answers the retained entries
/// and moves nothing.
///
/// While the timer is disarmed — an empty cache (`:106-110`, `:135-136`,
/// `:210-211`, `:222`) — nothing can expire into view, so the task re-polls an
/// interval at a time and a fire is never missed: every (re-)arming sets its
/// due one interval past a time at or after the poll that found the cache
/// empty began, so the re-poll always ends at or before the new due. A wake
/// against a schedule that moved under it is a no-op
/// [`Retained::purge`]'s own due guard makes until the new due arrives, and a
/// re-arm is always later than the due the task last slept to, because
/// emptying and re-arming both happen after it. The task keeps no strong
/// reference across a sleep — the read above takes one and drops it before the
/// `match` — so it holds the cache only through `owner` and ends at the wake
/// after the region's last [`RegionNames`] drops: the lookup queue closes with
/// it, the cache's last strong reference goes with that, and the failed upgrade
/// ends the task without a sweep of a cache nobody owns.
async fn serve_purge(owner: Weak<Shared>) {
    loop {
        // The schedule is read under the lock, and the guard and the strong
        // reference that read needs are both dropped before the `match`: the
        // task then holds the cache only through `owner`, so a region whose last
        // `RegionNames` has gone ends the task at its next wake instead of
        // sweeping an abandoned cache and reporting a purge nobody owns.
        let due = {
            let Some(shared) = owner.upgrade() else {
                return;
            };
            let cache = shared
                .cache
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            cache.purge_due
        };
        match due {
            Some(due) => {
                tokio::time::sleep_until(due).await;
                // The sleep may have outlived the region, and the schedule may
                // have moved under it: re-upgrade, and let `purge`'s due guard
                // turn a wake against a moved schedule into a no-op.
                let Some(shared) = owner.upgrade() else {
                    return;
                };
                let dropped = {
                    let mut cache = shared
                        .cache
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    cache.purge(Instant::now())
                };
                report_purge(dropped);
            }
            // Disarmed: re-poll, an interval at a time.
            None => tokio::time::sleep(NAME_CACHE_PURGE).await,
        }
    }
}

/// What one requested id became.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Requested {
    /// Answered from the cache.
    Answered(UserName),
    /// A lookup will answer it, or not, later.
    Queued,
    /// A bound refused the lookup. No reply will come.
    Refused,
}

#[cfg(test)]
impl RegionNames {
    /// A looked-up entry, as `GetUser` leaves a found id.
    pub(crate) fn cache_found(&self, id: Uuid, name: UserName) {
        let entry = Entry {
            name,
            tried: true,
            unknown: false,
            local: true,
            expires: None,
        };
        self.shared.put(id, entry, Some(LOOKED_UP_FOR));
    }
}

/// One circuit's side of the region names.
#[derive(Clone)]
pub(crate) struct CircuitNames {
    region: RegionNames,
    replies: mpsc::Sender<(Uuid, UserName)>,
    waiting: Arc<AtomicUsize>,
}

impl CircuitNames {
    /// `HandleUUIDNameRequest` for one id.
    pub(crate) fn request(&self, id: Uuid) -> Requested {
        if let Some(entry) = self.region.shared.get(id)
            && entry.tried
        {
            return Requested::Answered(entry.name);
        }
        let waiting = self.waiting.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_CIRCUIT_LOOKUPS {
            self.waiting.fetch_sub(1, Ordering::AcqRel);
            drop_bound(
                REGION_NAME_CIRCUIT_LOOKUPS,
                Kind::Hard,
                MAX_CIRCUIT_LOOKUPS as u64,
                waiting as u64 + 1,
                "names",
            );
            return Requested::Refused;
        }
        let job = Job {
            id,
            circuit: self.clone(),
        };
        match self.region.jobs.try_send(job) {
            Ok(()) => Requested::Queued,
            Err(_) => {
                self.waiting.fetch_sub(1, Ordering::AcqRel);
                drop_bound(
                    REGION_NAME_LOOKUPS,
                    Kind::Hard,
                    MAX_NAME_LOOKUPS as u64,
                    MAX_NAME_LOOKUPS as u64 + 1,
                    "names",
                );
                Requested::Refused
            }
        }
    }

    fn answer(&self, id: Uuid, name: UserName) {
        if let Err(mpsc::error::TrySendError::Full(_)) = self.replies.try_send((id, name)) {
            drop_bound(
                ferroan_diag::REGION_NAME_REPLIES,
                Kind::Hard,
                crate::circuit::MAX_NAME_REPLIES as u64,
                crate::circuit::MAX_NAME_REPLIES as u64 + 1,
                "names",
            );
        }
    }
}

/// `SendNameReply`: one block, names through `Util.StringToBytes256`.
pub(crate) fn name_reply(id: Uuid, name: &UserName) -> UUIDNameReply {
    let mut reply = UUIDNameReply::default();
    reply.uuid_name_block.push(uuid_name_reply::UUIDNameBlock {
        id,
        first_name: crate::arrival::string_to_bytes(&name.first, NAME_FIELD),
        last_name: crate::arrival::string_to_bytes(&name.last, NAME_FIELD),
    });
    reply
}

#[cfg(test)]
#[path = "names_tests.rs"]
pub(crate) mod tests;
