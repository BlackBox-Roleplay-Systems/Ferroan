// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! A statement-refusal seam for the rollback tests (Q827).
//!
//! A whole write has to be atomic, and proving that needs a refusal after
//! every statement it runs. No database can be talked into refusing a
//! statement the estate store sends: every value it binds is in bounds and of
//! the column's type, the estate id tables carry no unique key a duplicate
//! could trip, and a lock timeout or a delay is neither a refusal nor the same
//! on all three backends.
//!
//! So the seam stands in for the refused statement. It counts the statements
//! one write runs and refuses the one the test named, before the statement
//! reaches the pool. It exists only in test builds: no release build reads it,
//! and a store carries no trace of it outside `cargo test`.
//!
//! The seam also holds one write open, after the settings row and before the
//! rest of the save. That is how the two-saves-at-once test makes its
//! interleaving real instead of hoped for: the held write keeps the database's
//! write lock, so a second save started while it is held cannot run its own
//! settings row until the first commits, and which save the estate ends up as
//! is then a fact the test arranged rather than a fact the scheduler chose.
//! Without the hold the two saves of one estate serialise — the second one's
//! statements all land after the first has committed — and a test that accepts
//! either whole state passes whatever the save does.
//!
//! The counters are atomics rather than a mutex because the workspace denies
//! `unwrap` and `expect`, and a poisoned lock would have to be handled.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Refuses one statement of one write, counts the statements writes run, and
/// holds one write open.
#[derive(Default)]
pub(crate) struct WriteFault {
    /// The statement to refuse, counted from one; `0` refuses none.
    at: AtomicUsize,
    /// Statements counted since the last arming or read.
    seen: AtomicUsize,
    /// A write is armed to stop after its settings row.
    hold: AtomicBool,
    /// The armed write has reached its stop and is holding the write lock.
    held: AtomicBool,
    /// The test has let the held write run on.
    released: AtomicBool,
    /// Wakes the held write when the test releases it.
    resume: tokio::sync::Notify,
}

impl WriteFault {
    /// Arm the refusal of the `at`-th statement of the next write; `0`
    /// disarms it. The count restarts here, so a store serves one write at a
    /// time while a refusal is armed. The rollback tests serialise their
    /// writes; the two-saves test arms a hold instead, which is the one case
    /// where two writes are in flight together.
    pub(crate) fn refuse(&self, at: usize) {
        self.seen.store(0, Ordering::SeqCst);
        self.at.store(at, Ordering::SeqCst);
    }

    /// Arm the hold: the next write stops after its settings row, until
    /// [`hold_release`](Self::hold_release) lets it run on. The count restarts
    /// here, so a test can read [`statements_run`](Self::statements_run) and
    /// tell how far the *second* writer has got. Only the first write to
    /// reach the stop waits; the hold is spent there, so the second runs
    /// straight through once the first has committed.
    pub(crate) fn hold(&self) {
        self.seen.store(0, Ordering::SeqCst);
        self.held.store(false, Ordering::SeqCst);
        self.released.store(false, Ordering::SeqCst);
        self.hold.store(true, Ordering::SeqCst);
    }

    /// Whether the armed write has reached its stop, and so holds the
    /// database's write lock.
    pub(crate) fn is_held(&self) -> bool {
        self.held.load(Ordering::SeqCst)
    }

    /// Let the held write run on.
    pub(crate) fn hold_release(&self) {
        self.released.store(true, Ordering::SeqCst);
        self.resume.notify_one();
    }

    /// Count one statement and say whether it may run: `true` runs it, `false`
    /// refuses the one the test named.
    pub(crate) fn step(&self) -> bool {
        let counted = self.seen.fetch_add(1, Ordering::SeqCst);
        let at = self.at.load(Ordering::SeqCst);
        at == 0 || counted + 1 != at
    }

    /// How many statements the last write counted, so a test can refuse every
    /// position in the write without being told the count first.
    pub(crate) fn statements_run(&self) -> usize {
        self.seen.load(Ordering::SeqCst)
    }

    /// The hold itself, which the store calls after the statement that takes
    /// the database's write lock. A write that finds no hold runs straight
    /// through, so every write that is not the held one pays nothing.
    pub(crate) async fn pause(&self) {
        if !self.hold.load(Ordering::SeqCst) {
            return;
        }
        // Spent before the wait, so a second write that reaches here after the
        // first is released does not stop as well.
        self.hold.store(false, Ordering::SeqCst);
        self.held.store(true, Ordering::SeqCst);
        // The release sets `released` before it notifies, and the flag is read
        // again after every wake, so a release that lands before this wait is
        // armed is not missed and a stray permit is not taken for a release.
        while !self.released.load(Ordering::SeqCst) {
            self.resume.notified().await;
        }
    }
}
