// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The one gate this binary's tests hold over `ferroan-diag`'s process-global
//! counter store (Q958).
//!
//! `ferroan_diag` keeps a single `State` for the whole process, and its
//! `counters` map is the readout behind `# limits` and behind every
//! `ferroan_limit_hits_total` line. libtest runs every `#[cfg(test)]` module of
//! this binary in **one** process on several threads at once, so a test that
//! snapshots a counter, runs the call it measures and reads the counter again is
//! reading a figure another test moved in between.
//!
//! Two things move a counter, and only one of them a module-private lock can
//! answer.
//!
//! A test of its own module can add a hit, and a module-private mutex answers
//! that: a lock guards what its own module does to the store, and nothing it
//! guards answers to a reader in another module. The library keeps one per
//! module that needs it and each stays where it is.
//!
//! The other thing is `ferroan_diag::reset_run` (`crates/ferroan-diag/src/lib.rs`
//! 204-211), which **clears** the map rather than adding to it. In this process
//! two callers reach it. `group_notices`' four bound tests call it directly,
//! because their assertions are on the readout's text and a cut left by the test
//! before would answer for them. And `region_restart::prepare`
//! (`crates/ferroan-region/src/region_restart.rs` 308-310) calls it, which
//! `startup::start_config` (59) reaches, which
//! `the_start_clears_the_readout_before_it_loads` in `main.rs`'s test module
//! drives.
//!
//! A reader whose snapshot was taken before a clear reads `0` afterwards: the
//! metric line is simply gone and the readers' `unwrap_or(0)` turns that into
//! zero, so `after - before` subtracts with overflow. That is the
//! failure Q958 repairs. It arrived in
//! `avatar_picker::tests::the_account_leg_bounds_at_intake_without_moving_a_row`
//! from a change that does not touch it, and no lock inside that module could
//! have closed it, because the reset is in another module. `main.rs`'s test
//! module already owned exactly the right mutex and already named this hazard in
//! its doc, but the mutex was private to that module and the three readers
//! outside it — `avatar_picker`'s two and `circuit_dispatch`'s one — could not
//! reach it. Only a gate both sides hold can close the window, so the mutex
//! moved here and `lock_diag_serial` in `main.rs` now delegates to it.
//!
//! `std`'s mutex and not `tokio`'s, as it was in `main.rs`: four of its twelve
//! holders are synchronous `#[test]` bodies that cannot await, and the only thing
//! `std` gives up is `Send`. That costs nothing here. No holder of the twelve
//! takes its guard across an await, and the readers are `#[tokio::test]` bodies on
//! a current-thread runtime, whose future is polled to completion on one thread
//! and never moved: a `std` guard held across an await suspends the future and not
//! the thread, and it is released when the body ends.
//!
//! `clippy::await_holding_lock` denies a guard held across an await point, and it
//! arrives with clippy's default groups, so this workspace's `-D warnings` makes
//! it an error even though `Cargo.toml` 41-44 names only `unwrap_used`,
//! `expect_used` and `panic`. The two `avatar_picker` readers measure an async
//! call and so have to hold through their awaits; each carries an `#[allow]` and
//! says so at its declaration. `circuit_dispatch`'s reader is an `async fn` with
//! no await in its body and needs none. A run against this tree is the witness —
//! the lint fired on both `avatar_picker` holds before those `#[allow]`s went on —
//! so the note at `crates/ferroan-scene/src/bot_persistence.rs` 2563-2565 that the
//! lint is not in this workspace's set does not hold here. That file is in another
//! crate and is left alone.
//!
//! **The gate is not reentrant.** A test holds it and no helper that test calls
//! takes it again, or the test deadlocks on its own body. Holders take it in
//! sequence, never nested: `main.rs`'s two double-readers release the first
//! scope before entering the second.
//!
//! The module is `#[cfg(test)]` at its declaration in `src/main.rs`: it is test
//! scaffolding and no production build carries it. The library's tests run in a
//! different binary, which has no caller of `reset_run` at all, and so need
//! nothing from this.

/// The gate over the diagnostics' counter store, held by every test of this
/// binary that reads a count across the call it measures and by every test that
/// clears the store.
static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The gate for one body. The guard is dropped when the caller's scope ends, so
/// a reader holds it for the whole of its own body and a resetter for the whole
/// of its own body, and the two then never interleave.
pub(crate) fn hold() -> std::sync::MutexGuard<'static, ()> {
    GATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
