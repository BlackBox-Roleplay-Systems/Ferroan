// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The library face of the grid-services process: the status forms and the
//! Prometheus listener ([`status`]), the listener plan every connector's port
//! comes from ([`plan`]) and the grid console registration's wiring
//! ([`console_wiring`]), so the fixture replays in `tests/` drive the
//! same router the binary serves and a test drives both arms of the pin's
//! suppression gate. The binary assembles the services and the console
//! around it (`main.rs`).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod console_wiring;
pub mod plan;
pub mod status;
