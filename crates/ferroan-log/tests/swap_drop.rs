// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q819: the order `HubSlot::replace` drops the hub it replaced in, and the only
//! probe that order has.
//!
//! `replace` takes the old `Arc<Hub>` out of the slot with `std::mem::replace`,
//! releases the write guard, and only then drops it. The order is the fix and not
//! a style: a configured region's eleven console registration sites put an
//! `Arc<TerrainFrame>` clone into the command table the hub holds, and
//! `impl Drop for TerrainFrame` sends the stop and then joins its thread with no
//! bound. `LogLayer::on_event` reads the registry **before** it reads a level, so
//! an event raised from inside that drop takes the read lock — and a `std` read
//! lock does not wait politely for a writer on the same thread, it waits for
//! ever. Releasing first makes the same drop only slow, and an event emitted from
//! inside it reaches the new hub.
//!
//! So the case installs, registers a console command whose closure holds a value
//! that emits when it drops, drops the first start's `Guard` — the order `serve`'s
//! local gives, and the one that leaves the registry holding the last reference,
//! without which the swap has nothing to drop — and installs again. The second
//! install runs on a thread of its own and is bounded, because the failure being
//! refused is a hang and a hanging test reports nothing. The bound costs a passing
//! run nothing: a swap that completes does no I/O.
//!
//! The flag the emitted value sets is the case's own vacuity guard. If the command
//! table did not go, or went without emitting, the swap would complete here too
//! and the case would pass against the cycle it exists to refuse.
//!
//! This file is a binary of its own and carries one test, for two reasons that are
//! both about the failure and not the success. `ferroan_log::install` takes the
//! process's tracing subscriber once, so the first install here must be this
//! crate's or the layer that reads the registry never exists — which is what
//! `reinstall.rs` deliberately gives up when it takes a foreign default first.
//! And a swap that deadlocks leaves its thread holding the write lock forever, so
//! any other test in this binary would hang behind it rather than report.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

const USER: &str = "swap-drop-test-user";
const PASS: &str = "swap-drop-test-pass";
const HELP: &str = r#"<Level Name="swap-drop"><Level Name="q819"/></Level>"#;

/// How long the second install gets before the case fails. The bound is on a lock
/// and not on work, so it is generous: nothing a correct swap does approaches it.
const SWAP_BUDGET: Duration = Duration::from_secs(20);

/// A value the replaced console's command table holds, whose drop emits.
///
/// It stands in for the `Arc<TerrainFrame>` clone the pin's registration sites put
/// into the same table. What the order has to survive is not that frame's join —
/// a slow join under a released lock is the fix working — but the event the drop
/// raises on the way past, which is what would meet a lock still held.
struct EmitsOnDrop(Arc<AtomicBool>);

impl Drop for EmitsOnDrop {
    fn drop(&mut self) {
        tracing::info!("ferroan-log: the replaced console's command table went");
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn the_swap_drops_what_it_replaced_outside_the_lock_every_event_takes() {
    let settings = ferroan_log::Settings::remote_console("ferroan-log", USER, PASS);
    let guard = ferroan_log::install(&settings).expect("the first install installs");

    let emitted = Arc::new(AtomicBool::new(false));
    let holder = EmitsOnDrop(Arc::clone(&emitted));
    guard.register_console_command(&["q819", "swap-drop"], HELP, move |_: &[&str]| {
        // Never run: no session connects in this case. Referencing the holder is
        // what makes the closure own it, the table owns the closure, and so the
        // drop that emits is the table's and not this function's.
        if holder.0.load(Ordering::SeqCst) {
            return "already emitted".to_owned();
        }
        String::new()
    });

    // The first start ends before the second one is installed, which is the order
    // `serve`'s local gives. Dropping the guard also stops the console, and the
    // registry is left holding the only reference to the hub the swap is about.
    drop(guard);

    let next = ferroan_log::Settings::remote_console("ferroan-log", USER, PASS);
    let (sender, receiver) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let second = ferroan_log::install(&next).expect("the second install installs");
        // The new hub is the registry's, so this guard does not free it; what the
        // case is about is the swap that already ran.
        drop(second);
        let _ = sender.send(());
    });

    if receiver.recv_timeout(SWAP_BUDGET).is_err() {
        panic!(
            "the second install did not answer inside {SWAP_BUDGET:?}, so the \
             replaced hub is dropped under the write lock every log event takes: \
             the event raised from inside that drop reads the same lock and waits \
             for the writer that is waiting for it, with no timeout on the cycle. \
             The worker is left holding the lock and this binary carries one test, \
             so nothing else in it reads the registry again."
        );
    }

    assert!(
        emitted.load(Ordering::SeqCst),
        "the command table's value never dropped, so no event was raised inside \
         the swap and this case would pass against the cycle it is here to refuse"
    );

    worker
        .join()
        .expect("the worker finished before it was joined");
}
