// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask useraccount service-replay mysql|postgres` (Q813b): the Q813a
//! account recording replayed through the account service on one of the two SQL
//! engines.
//!
//! The command starts a throwaway container of the named engine, loads the
//! committed server schema fixture into it — the one `cargo xtask schema servers`
//! produced at the pin — and runs
//! `the_recording_of_a_new_account_holds_on_mysql_and_postgres`, which opens the
//! account service over the pinned `InventoryData` and `AvatarStore` on that
//! engine and compares every answer, every table snapshot and every log line
//! with `fixtures/useraccount/service.json`. The container is removed when the
//! command returns, including when a later step fails.
//!
//! The account row stays on SQLite on both legs. `AccountStore::new` answers
//! `StoreError::NotSqlite` for a MySQL or PostgreSQL pool, so no engine moves
//! that table; what moves is the twenty-two folders, the twelve items and the six
//! links a fresh principal gets and the appearance rows, which `InventoryData`
//! and `AvatarStore` serve on all three. `docs/found/Q813.md` records that no
//! engine leg existed when the recording was made.
//!
//! The container is this command's own, named with the family and the port base,
//! and not the shared `ferroan-q20-mysql` or `ferroan-q20-postgres`: the replay
//! leaves the new account's rows behind, so another lane's run on a shared server
//! would collide with it. That is the reason `inventory_replay.rs` gives for its
//! own container, and the family in the name is what keeps the two commands'
//! containers apart.

use std::process::ExitCode;

use crate::inventory_replay::{Engine, Leg, replay_on};

const LABEL: &str = "useraccount service replay";
/// The one test this command runs. It is one of four in the binary, and the only
/// one that reads the engine; the other three run on SQLite whatever this
/// command sets.
const TEST: &str = "the_recording_of_a_new_account_holds_on_mysql_and_postgres";

/// `cargo xtask useraccount service-replay mysql|postgres`.
pub fn replay(backend: &str) -> ExitCode {
    let Some(engine) = Engine::parse(backend) else {
        eprintln!("{LABEL}: unknown backend {backend}; expected mysql or postgres");
        return ExitCode::FAILURE;
    };
    replay_on(&Leg {
        engine,
        family: "useraccount",
        prefix: "FERROAN_USERACCOUNT",
        label: LABEL,
        target: "useraccount_service",
        test: TEST,
    })
}
