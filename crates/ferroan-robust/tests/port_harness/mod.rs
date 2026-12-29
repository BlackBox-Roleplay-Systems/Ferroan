// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The port handout the integration tests of this folder share (Q825).
//!
//! Every file under `crates/ferroan-robust/tests` is its own binary, and
//! libtest runs the tests of a binary in the threads of that one process, so
//! two tests of the same file run at the same time. [`free_port`] binds the
//! ephemeral port, reads the number and releases it, and the operating system
//! offers that number again once the probe is gone: two tests drawing at the
//! same moment can be handed the same one. The first to bind owns the port,
//! the other's child refuses its own startup and exits, and a readiness loop
//! that polls the port alone is satisfied by the first test's server — so the
//! second test asks its own route and is answered by a listener that has no
//! route for it, with the pin's unknown-path answer for a path it does not
//! serve. That is the shape of the failure that reddened
//! `the_account_plugins_open_the_stores_when_the_list_leaves_the_connectors_out`
//! on Windows, whose `POST /accounts` came back 404.
//!
//! One set per process closes that shape. A number handed out is kept, so no
//! two tests of a binary are ever given the same one, and the tests still run
//! in parallel: the set is held for the length of one bind and not for the
//! length of a test. Nothing here serialises them.
//!
//! The set is per process because the collision is. `cargo test` runs the test
//! binaries of a workspace one after another, so two of them are never up at
//! the same time; a port some third process holds is outside what a handout in
//! this process can see, and it answers a readiness loop the same way. What a
//! file does with the number it is handed is its own: `service_ports.rs` waits
//! for the process's own line saying it bound the port, so a start some process
//! outside this one has taken a port from is a refusal it retries on a fresh
//! draw, and the other files that start the process poll the port they drew.
//!
//! The module is included by `#[path]` in each test file that asks this folder
//! for a port, the way `crates/ferroan-scripting/tests/rot_harness/mod.rs` is
//! shared by the two rotation tests. Each binary that includes it gets its own
//! set, which is the scope the collision has.

use std::collections::HashSet;
use std::net::TcpListener;
use std::sync::{LazyLock, Mutex};

/// The ports this process has handed out.
///
/// A `LazyLock` because `HashSet::new` is not a constant function and a static
/// may only hold one; the set is built on the first handout and every later
/// call takes the same lock. What the lock covers is one bind and not one test,
/// so holding it hands a number out and nothing else is serialised behind it.
static HANDOUT: LazyLock<Mutex<HashSet<u16>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// A port nothing else holds and no other test of this binary has been handed.
///
/// A number the operating system offers that the set already carries is drawn
/// again rather than returned, because offering it again is exactly what a
/// released probe allows. The loop ends on the first number the set does not
/// carry, the set only grows by numbers this process gave out, and a binary
/// needs a handful of them against the tens of thousands the ephemeral range
/// holds, so a draw that keeps colliding is not reachable in practice.
pub fn free_port() -> u16 {
    let mut handed = HANDOUT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    loop {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("the port").port();
        drop(listener);
        if handed.insert(port) {
            return port;
        }
    }
}
