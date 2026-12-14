// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The library face of the grid-services process: the status forms and the
//! Prometheus listener ([`status`]), so the fixture replays in `tests/` drive
//! the same router the binary serves. The binary assembles the services and
//! the console around it (`main.rs`).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod status;
