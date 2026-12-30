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

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::watch;
use uuid::Uuid;

/// One agent's queued writes and the bell that wakes a login waiting on them.
///
/// The count is the answer and the bell is only a wake: [`Self::wait`] reads the
/// count under this lock and never off the watch's value, so nothing here depends
/// on what `send` does while no receiver is subscribed.
type Entry = (u32, watch::Sender<()>);

/// How many of `agent`'s appearance row writes are queued or in flight.
///
/// Zero is the state a login's appearance read wants. An agent with no entry has
/// none, which is every agent that has never changed its look and every one whose
/// last write has been written.
#[derive(Clone, Debug, Default)]
pub struct PendingWrites {
    pending: Arc<Mutex<HashMap<Uuid, Entry>>>,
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
            return;
        }
        let _ = bell.send(());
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
}
