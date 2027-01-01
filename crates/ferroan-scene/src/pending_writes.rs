// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The per-agent count of appearance row writes that are queued or in flight
//! (Q917 FIX 6).
//!
//! The pin writes the row inside the close. `FlushAppearanceSaveOnClose`
//! (`AvatarFactoryModule.cs` 129-148 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) takes the agent out of
//! `m_savequeue` with `TryRemove` (132), warns and gives up when the presence is
//! gone (135-141), skips a child (144-145) and otherwise calls
//! `SaveAppearance(new List<UUID> { agentId })` (148) on its own thread, where
//! 921 resolves the worn items' assets and 923 writes the row — both synchronous
//! connector calls — before the close returns. A relog cannot start before the
//! previous session's row is stored.
//!
//! Ferroan's frame thread does not block on HTTP (D6), so that leg hands the job
//! to the region's save worker and acknowledges the removal at once
//! (`Request::Remove`'s `Leaving` reply). The worker can still be inside the
//! inventory read when the viewer is back and this region's `avatar::load` runs,
//! and the read then answers the row the write has not reached: the new shirt is
//! stored a moment after the login that asked for it read the old one.
//!
//! This is the count that orders the two. The frame thread raises it when it puts
//! a job on the save queue and the save worker lowers it once the job is written,
//! so the next login's appearance read waits for zero. A count rather than a flag
//! because two jobs for one agent can be in flight at once — the timer's own and
//! the close flush's, when the viewer changed again inside the five seconds
//! `APPEARANCE_SAVE_DELAY` was still giving the first — and the worker is one task
//! draining one queue, so the last one written is the last one that matters.
//!
//! [`crate::outfit_window::OutfitWindow`] is the same shape for the same reason:
//! one value, built once beside the scene, cloned into the handle and handed out
//! to the region's tasks. It takes the same lock and recovers from a poisoned one
//! rather than dropping the write, because a thread that panicked mid-count left
//! a number here that a login still has to read, and a login that treated the
//! poison as "nothing is pending" would lose the ordering silently instead of
//! waiting it out.
//!
//! The count itself bounds nothing, refuses nothing and drops nothing, so
//! `docs/LIMITS.md` ties no limit id to it: it holds one entry per agent with a
//! write queued or in flight, and those are the jobs `region.appearance-saves`
//! bounds at 64. **Waiting** for it is a bound and carries its own id,
//! `region.appearance-save-wait` (docs/limits/region.appearance-save-wait.md),
//! which is why [`Self::wait`] takes no deadline of its own: the production
//! caller is a login, and the figure, the readout and the consequence of crossing
//! all belong beside it in the region.
//!
//! The count is also the wrong shape for one question an admission has to answer
//! (Q917 FIX 6). It is a depth, so it reads zero both before a write is queued and
//! after that write has been written, and a write that **starts and finishes
//! inside one admission's read** leaves it at zero at both samples and cannot be
//! told from a row that was always fresh. [`Self::settles`] is the answer to that:
//! a counter per agent, raised once by every write the worker settles and never
//! lowered, so an admission that notes it before its read starts and looks again
//! after the answer sees the write land however short the gap was. It is the
//! "settle counter per avatar" the manager's design ruling for Q917 asks for.
//!
//! Unlike the count, the counter outlives the structure it counts for — the
//! pending entry leaves at zero — so it is a second per-agent map and carries its
//! own bound and its own id, `region.appearance-settles`
//! (docs/limits/region.appearance-settles.md): [`SETTLE_CAP`] entries, the oldest
//! dropped and reported when the map is full. Nothing refuses a write and no login
//! is held by it; what an eviction can cost is one admission's freshness check,
//! and it is reported when it happens rather than left to be inferred.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use ferroan_diag::{Kind, REGION_APPEARANCE_SETTLES, drop_bound};
use tokio::sync::watch;
use uuid::Uuid;

/// One agent's queued writes and the bell that wakes a login waiting on them.
///
/// The count is the answer and the bell is only a wake: [`Self::wait`] reads the
/// count under this lock and never off the watch's value, so nothing here depends
/// on what `send` does while no receiver is subscribed.
type Entry = (u32, watch::Sender<()>);

/// How many agents' settle counters [`PendingWrites`] holds at once
/// (`region.appearance-settles`).
///
/// A counter is worth keeping only until the admission that needs it has looked,
/// and that is one read's flight: `region.appearance-save-wait`'s five seconds
/// plus the avatar client's own 30000 ms budget (`WebUtil.cs` 297). The figure is
/// 64× the deferred write queue `region.appearance-saves` bounds at 64, so an
/// eviction needs that many **distinct** residents to settle a row write between
/// one admission's two samples, inside the window above, and every eviction is
/// reported, so the one admission it can cost knows it happened. The map holds a
/// uuid and a count per agent and the order queue a uuid per agent, so the bound
/// is under half a megabyte at full.
pub const SETTLE_CAP: usize = 4096;

/// The per-agent settle counters, and the order those agents first settled a row.
///
/// The order is what the bound drops from: a counter goes oldest-first, so the one
/// an admission in flight has just need is the last to leave. The two hold the same
/// agents — every agent the counts gain is pushed onto the order, and the only
/// removal from the counts is an eviction, which pops the order's front — so the
/// order never runs dry while the counts are full.
#[derive(Debug, Default)]
struct Settles {
    counts: HashMap<Uuid, u64>,
    order: VecDeque<Uuid>,
}

impl Settles {
    /// Raise `agent`'s counter by one, dropping the oldest when the map is full, and
    /// return the `observed` figure the drop is reported under — `None` when the call
    /// dropped nothing.
    ///
    /// The figure is the number of agents the map held when the bound tripped, and
    /// not the number left after the drop below: the readout says "the map is at its
    /// bound and one more entry is being made"
    /// (`docs/limits/region.appearance-settles.md`), so it is the bound plus one,
    /// which is what `viewer_bakes.rs` reports for the same shape of bounded cache.
    /// Read after the drop it was one **less** than the `configured` figure the same
    /// line carries, and a reader could not tell a hit from a map merely under full.
    ///
    /// Returned rather than reported here so that the drop is made outside this
    /// map's lock: `drop_bound` takes the diagnostics' own, and [`Self::record`]'s
    /// caller keeps the pending and settle maps apart rather than holding two.
    fn record(&mut self, agent: Uuid) -> Option<u64> {
        // Only a first settle of an agent the counts do not hold can grow the map,
        // so the bound is checked there and nowhere else: raising an agent already
        // held cannot evict, and a counter that is raised again after its own was
        // dropped is a first settle as far as the map is concerned.
        //
        // The figure is held and returned at the end and not returned from inside
        // the bound's own arm: the arm evicts and then falls through to the insert
        // below like every other call, and an arm that returned here would report
        // the drop and lose the agent that caused it — which is the one agent the
        // caller has just settled and the one the map exists to count.
        let mut dropped = None;
        if !self.counts.contains_key(&agent) && self.counts.len() >= SETTLE_CAP {
            let observed = u64::try_from(self.counts.len())
                .unwrap_or(u64::MAX)
                .saturating_add(1);
            while self.counts.len() >= SETTLE_CAP {
                match self.order.pop_front() {
                    Some(oldest) => {
                        self.counts.remove(&oldest);
                    }
                    // Unreachable while the two hold the same agents, and the arm
                    // that keeps a broken invariant from spinning here.
                    None => break,
                }
            }
            dropped = Some(observed);
        }
        match self.counts.get_mut(&agent) {
            Some(held) => *held = held.saturating_add(1),
            None => {
                self.order.push_back(agent);
                self.counts.insert(agent, 1);
            }
        }
        dropped
    }
}

/// How many of `agent`'s appearance row writes are queued or in flight.
///
/// Zero is the state a login's appearance read wants. An agent with no entry has
/// none, which is every agent that has never changed its look and every one whose
/// last write has been written.
#[derive(Clone, Debug, Default)]
pub struct PendingWrites {
    pending: Arc<Mutex<HashMap<Uuid, Entry>>>,
    settles: Arc<Mutex<Settles>>,
}

impl PendingWrites {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Raise the count for `agent`: one more job is going onto the save queue.
    ///
    /// The frame thread calls this from `queue_save` **before** `try_send`, so a
    /// worker that takes the job and writes it before the frame thread has
    /// finished the call cannot lower a count that has not been raised yet. A
    /// refused or closed queue lowers it again on the same line, which is why the
    /// caller rolls back rather than leaving the raise behind.
    pub fn begin(&self, agent: Uuid) {
        let mut map = self
            .pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let (count, bell) = map
            .entry(agent)
            .or_insert_with(|| (0, watch::channel(()).0));
        *count = count.saturating_add(1);
        // No receiver yet is the common case and the send is only a wake for one
        // that is already waiting; either way the count above is the answer.
        let _ = bell.send(());
    }

    /// Lower the count for `agent`: the job the worker took has been written,
    /// accepted or refused alike — the row is off the queue either way.
    ///
    /// The entry leaves at zero, which drops its bell and releases every login
    /// waiting on it. A worker that lowers an agent with no entry does nothing,
    /// which is the common case: a job queued for a viewer who never logged out
    /// again.
    ///
    /// And it raises [`Self::settles`] for `agent`. Not for one the entry map had
    /// no count for, which is the early return above: a worker that lowers an agent
    /// nothing was ever queued settled nothing, and a counter raised for it would
    /// mark every later admission of every such agent stale.
    pub fn finish(&self, agent: Uuid) {
        let mut map = self
            .pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let Some((count, bell)) = map.get_mut(&agent) else {
            return;
        };
        *count = count.saturating_sub(1);
        if *count == 0 {
            // Dropping the bell is the wake: a login holding a receiver off it
            // sees the channel close, and one that has not subscribed yet finds
            // no entry.
            map.remove(&agent);
        } else {
            let _ = bell.send(());
        }
        drop(map);
        // The settle is raised under its own lock and not the pending one, so the
        // two maps are never held together and [`Self::wait`] cannot block on a
        // counter. An admission that reads the retained entry between this and the
        // window's own `settled` finds both the entry and a moved counter, and the
        // caller's rule reads a moved counter as "this entry cannot be trusted".
        //
        // The bound's report is made here and not inside [`Settles::record`], for
        // the same reason and one more: `drop_bound` takes the diagnostics' own
        // lock, and a counter map held across that is a third lock held over a call
        // no caller can bound. `record` returns the figure, the guard goes at the
        // end of the match, and this reports it holding nothing.
        let observed = match self.settles.lock() {
            Ok(mut settles) => settles.record(agent),
            // A poisoned counter map loses this settle, as it always has, and loses
            // the report with it: there is no figure to report from a map that
            // could not be locked.
            Err(_) => None,
        };
        if let Some(observed) = observed {
            let configured = u64::try_from(SETTLE_CAP).unwrap_or(u64::MAX);
            drop_bound(
                REGION_APPEARANCE_SETTLES,
                Kind::Hard,
                configured,
                observed,
                "appearance-settles",
            );
        }
    }

    /// How many of `agent`'s appearance row writes the save worker has settled
    /// since this process started (Q917 FIX 6), and zero for one it has not.
    ///
    /// The counter never comes down, so an admission that notes it before its read
    /// starts and reads it again after the answer knows whether a write landed
    /// inside the read however short the gap was — which [`Self::queued`] cannot,
    /// being a depth that reads zero both before a write is queued and after it has
    /// been written. Two admissions of one agent compare their own pair of samples,
    /// so a counter left standing from an earlier login is not this login's fact.
    ///
    /// Bounded by [`SETTLE_CAP`] and reported under `region.appearance-settles`
    /// when the oldest is dropped; an eviction is the one thing that can cost this
    /// answer, and it is logged when it happens.
    #[must_use]
    pub fn settles(&self, agent: Uuid) -> u64 {
        self.settles
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .counts
            .get(&agent)
            .copied()
            .unwrap_or(0)
    }

    /// How many of `agent`'s writes are queued or in flight, and zero for one no
    /// entry holds.
    ///
    /// The count `wait` watches, read without watching it: a login's own bound is
    /// the answer to "has it reached zero", and this is the answer to "how far
    /// from it", which is what a test queueing a second job while the worker is
    /// still inside the first needs in order to know the second is on the queue
    /// rather than still on the frame's timer (Q917 FIX 4). The frame thread
    /// raises it before `try_send`, so a count of two is two jobs the queue has
    /// been handed and not two jobs the timer has armed.
    #[must_use]
    pub fn queued(&self, agent: Uuid) -> u32 {
        self.pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&agent)
            .map_or(0, |(count, _)| *count)
    }

    /// Wait until `agent` has no write queued or in flight.
    ///
    /// Returns as soon as the count reaches zero, or when nothing is held for
    /// `agent` at all. **Unbounded**: a caller with a deadline wraps this in one
    /// of its own, because what a crossing means is the caller's — a login reads a
    /// row the previous session may not have written, and says so.
    ///
    /// The count is read under the same lock as the entry and the bell is only a
    /// wake, so a write that lands between a login's subscribe and its next read
    /// cannot be missed: the send leaves the receiver a version behind, and the
    /// entry leaving under it answers the channel's close.
    pub async fn wait(&self, agent: Uuid) {
        loop {
            let mut bell = {
                let map = self
                    .pending
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                match map.get(&agent) {
                    Some((count, _)) if *count == 0 => return,
                    Some((_, bell)) => bell.subscribe(),
                    None => return,
                }
            };
            if bell.changed().await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The property the type exists for: the frame's count and the login's wait
    /// are one count. Two `PendingWrites::new()` calls would be two counters that
    /// never meet, and no test in either crate would see it, since the scene
    /// raises this one and the region waits on that one.
    #[tokio::test]
    async fn a_clone_waits_on_what_the_other_counted() {
        let writes = PendingWrites::new();
        let handle = writes.clone();
        let agent = Uuid::from_u128(917);
        writes.begin(agent);
        let waited = tokio::time::timeout(Duration::from_millis(50), handle.wait(agent)).await;
        assert!(
            waited.is_err(),
            "a queued write holds the login's read; the count never reached zero"
        );
        writes.finish(agent);
        tokio::time::timeout(Duration::from_millis(50), handle.wait(agent))
            .await
            .expect("the written row released the login");
    }

    /// A login that subscribed before the write landed is woken by it, and one
    /// that arrives after is not kept by a bell nobody will ring. The first is the
    /// race this type exists for; the second is every login whose viewer never
    /// changed its look, which has to be immediate rather than a deadline.
    #[tokio::test]
    async fn a_wait_subscribed_before_the_write_is_woken_by_it() {
        let writes = PendingWrites::new();
        let agent = Uuid::from_u128(918);
        writes.begin(agent);
        let waiting = tokio::spawn({
            let writes = writes.clone();
            async move { writes.wait(agent).await }
        });
        // Let the waiter reach its `changed` before the write is lowered, which is
        // the order the race turns on.
        tokio::task::yield_now().await;
        writes.finish(agent);
        tokio::time::timeout(Duration::from_millis(500), waiting)
            .await
            .expect("the lowered count woke the waiter")
            .unwrap();

        tokio::time::timeout(Duration::from_millis(50), writes.wait(Uuid::from_u128(1)))
            .await
            .expect("no entry, no wait");
    }

    /// Two jobs for one agent: the timer's and the close flush's. The first one
    /// written does not release the login, because the second is still queued.
    #[tokio::test]
    async fn the_last_of_two_writes_is_the_one_that_releases() {
        let writes = PendingWrites::new();
        let agent = Uuid::from_u128(2);
        writes.begin(agent);
        writes.begin(agent);
        writes.finish(agent);
        let held = tokio::time::timeout(Duration::from_millis(50), writes.wait(agent)).await;
        assert!(held.is_err(), "one of the two writes is still queued");
        writes.finish(agent);
        tokio::time::timeout(Duration::from_millis(50), writes.wait(agent))
            .await
            .expect("both written");
    }

    /// Lowering an agent with no entry does nothing and does not panic, which is
    /// what every worker's `finish` for a viewer that logged out before its write
    /// was queued meets.
    #[test]
    fn finishing_an_agent_that_is_not_held_does_nothing() {
        let writes = PendingWrites::new();
        writes.finish(Uuid::from_u128(3));
        writes.begin(Uuid::from_u128(3));
        writes.finish(Uuid::from_u128(3));
        writes.finish(Uuid::from_u128(3));
        assert!(writes.pending.lock().unwrap().is_empty());
    }

    /// How many times `ferroan_diag::metrics()` has reported a drop for one limit
    /// id, and zero when it has not been hit. The readout is process-wide and every
    /// test in this binary shares it, so a test that wants to witness a report
    /// compares its own before and after rather than looking for the id alone.
    fn hits(limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"drop\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The fact FIX 6 turns on (Q917 FIX 6): a write that has been written reads
    /// zero in [`PendingWrites::queued`], exactly as it did before it was queued, so
    /// the two samples an admission takes around its read are the same and the write
    /// is invisible to them. The counter is raised once and never lowered, so the
    /// two samples of it differ however short the gap between them was.
    #[test]
    fn a_written_row_raises_the_counter_the_depth_leaves_at_zero() {
        let writes = PendingWrites::new();
        let agent = Uuid::from_u128(9170);
        assert_eq!(writes.settles(agent), 0, "nothing has settled for it");
        assert_eq!(writes.queued(agent), 0, "nothing is queued for it");

        writes.begin(agent);
        writes.finish(agent);
        assert_eq!(
            writes.queued(agent),
            0,
            "the depth reads zero once the row is written, as it did before"
        );
        assert_eq!(
            writes.settles(agent),
            1,
            "the settle is the fact the depth cannot carry"
        );
    }

    /// A settle is raised only for a lowering that lowered a count. A worker that
    /// lowers an agent nothing was ever queued for has settled nothing, and a
    /// counter raised for it would mark every later admission of every such agent
    /// stale and cost it a second read of a row that was always fresh.
    #[test]
    fn a_settle_is_raised_only_for_a_write_that_was_counted() {
        let writes = PendingWrites::new();
        let idle = Uuid::from_u128(9171);
        let busy = Uuid::from_u128(9172);

        writes.finish(idle);
        assert_eq!(writes.settles(idle), 0, "nothing was queued for it");

        writes.begin(busy);
        writes.begin(busy);
        writes.finish(busy);
        assert_eq!(writes.settles(busy), 1, "one of the two has settled");
        assert_eq!(writes.queued(busy), 1, "the other is still queued");
        writes.finish(busy);
        assert_eq!(writes.settles(busy), 2, "both have settled");
        assert_eq!(writes.queued(busy), 0);
    }

    /// The bound the counter carries (`region.appearance-settles`): the map holds
    /// [`SETTLE_CAP`] agents and drops the oldest for one more, so crossing it costs
    /// one admission's freshness check and not an unbounded map. The counts and the
    /// eviction order hold the same agents, which is what makes the drop loop end.
    ///
    /// The drop is reported under its own id in the same test and not a second one,
    /// because the readout is process-wide and two tests filling the same map to the
    /// same bound would race on that counter and neither could read its own drop.
    #[test]
    fn the_counter_map_is_bounded_drops_oldest_first_and_reports_the_drop() {
        let writes = PendingWrites::new();
        let agent = |n: u128| Uuid::from_u128(917_0000 + n);
        let cap = u128::try_from(SETTLE_CAP).unwrap_or(u128::MAX);
        let before = hits(ferroan_diag::REGION_APPEARANCE_SETTLES);
        for n in 0..cap {
            writes.begin(agent(n));
            writes.finish(agent(n));
        }
        assert_eq!(writes.settles(agent(0)), 1, "the first is still held");
        assert_eq!(writes.settles(agent(cap - 1)), 1, "the last is held");

        writes.begin(agent(cap));
        writes.finish(agent(cap));
        assert_eq!(
            writes.settles(agent(0)),
            0,
            "the oldest left when the map was full"
        );
        assert_eq!(writes.settles(agent(1)), 1, "the next oldest is kept");
        assert_eq!(writes.settles(agent(cap)), 1, "the new agent is held");
        assert_eq!(
            hits(ferroan_diag::REGION_APPEARANCE_SETTLES),
            before + 1,
            "the one drop is reported once, under its own id"
        );

        let settles = writes.settles.lock().unwrap();
        assert_eq!(
            settles.counts.len(),
            SETTLE_CAP,
            "the map holds the bound and not the bound plus one"
        );
        assert_eq!(
            settles.order.len(),
            settles.counts.len(),
            "the eviction order and the counts hold the same agents"
        );
        let held: std::collections::HashSet<Uuid> = settles.counts.keys().copied().collect();
        assert!(
            settles.order.iter().all(|one| held.contains(one)),
            "the order holds no agent the counts have dropped"
        );
    }

    /// The figure the bound reports, which is the length that **tripped** it and not
    /// the length left after the drop.
    ///
    /// `docs/limits/region.appearance-settles.md` says what the line means:
    /// "`configured` and `observed` are both counts of agents: the map is at its
    /// bound and one more entry is being made". So `observed` is [`SETTLE_CAP`] plus
    /// one, above the `configured` figure the same line carries — which is what
    /// `viewer_bakes.rs` reports for the same shape of bounded cache. Read after the
    /// eviction loop it was one **less** than the bound, and the readout then
    /// reported a map that had not reached its bound as the one that had crossed it.
    ///
    /// Made on the map and not on the readout, because the readout is process-wide:
    /// a counter another test raises between two lines here is a figure this test did
    /// not cause, and `ferroan_diag::metrics` carries counts and not the `observed`
    /// behind them, while the ring that does carry it is bounded at 1000 lines and
    /// this crate's own tests fill it. `record` returns the figure so that the claim
    /// can be made where it is decided.
    #[test]
    fn the_settle_drop_reports_the_length_that_tripped_the_bound() {
        let mut settles = Settles::default();
        let agent = |n: usize| Uuid::from_u128(918_0000 + n as u128);
        let configured = u64::try_from(SETTLE_CAP).unwrap_or(u64::MAX);
        for n in 0..SETTLE_CAP {
            assert_eq!(
                settles.record(agent(n)),
                None,
                "agent {n} fits under the bound and drops nothing"
            );
        }
        let observed = settles
            .record(agent(SETTLE_CAP))
            .expect("the agent that cannot fit reports the drop");
        assert_eq!(
            observed,
            configured.saturating_add(1),
            "the map held its bound and one more entry was being made"
        );
        assert!(
            observed > configured,
            "the readout's observed is not above its own configured, so the line reads as a map that had not reached the bound it reports a drop against"
        );
    }
}
