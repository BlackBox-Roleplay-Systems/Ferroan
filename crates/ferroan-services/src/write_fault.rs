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
//! The counters are atomics rather than a mutex because the workspace denies
//! `unwrap` and `expect`, and a poisoned lock would have to be handled.

use std::sync::atomic::{AtomicUsize, Ordering};

/// Refuses one statement of one write, and counts the statements writes run.
#[derive(Default)]
pub(crate) struct WriteFault {
    /// The statement to refuse, counted from one; `0` refuses none.
    at: AtomicUsize,
    /// Statements counted since the last arming or read.
    seen: AtomicUsize,
}

impl WriteFault {
    /// Arm the refusal of the `at`-th statement of the next write; `0`
    /// disarms it. The count restarts here, so a store serves one write at a
    /// time while it is armed. The rollback tests serialise their writes.
    pub(crate) fn refuse(&self, at: usize) {
        self.seen.store(0, Ordering::SeqCst);
        self.at.store(at, Ordering::SeqCst);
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
}
