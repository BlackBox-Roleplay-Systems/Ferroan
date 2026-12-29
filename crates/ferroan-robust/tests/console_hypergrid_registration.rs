// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Q37a2b: the hypergrid linker's four console registrations, driven through the
//! library function the binary's `if grid` branch delegates to.
//!
//! The pin registers them from the `HypergridLinker` constructor
//! (`HypergridLinker.cs` 116–130), and that constructor sits **outside** the
//! `!suppressConsoleCommands` block the grid's six sit in (`GridService.cs` 140
//! against 92–135) and inside its `m_RootInstance == null` block. The gate this
//! test drives is therefore the linker's own: `GridService.cs` 140 constructs it
//! only when `[GridService] HypergridLinker` is on (`open.rs` 179–184), and
//! `HypergridLinker.cs` 67–72 returns before the registrations when the key is
//! off or the `[GridService]` section is missing.
//!
//! What this does **not** carry is the text of each answer, or the login the
//! remote console puts in front of them. Every command's lines are compared
//! against the pin's console in
//! `crates/ferroan-services/src/grid/hypergrid_console/tests.rs` and replayed
//! from `fixtures/grid/linker.json` in `tests/grid_linker_console.rs`, and
//! `tests/console_hypergrid_login.rs` drives the router for the session side: a
//! session that has not logged in with `ConsoleUser` and `ConsolePass`
//! (`RemoteConsole.cs` 399–409) cannot dispatch one of these four. What is
//! proved here is the arm the binary's wiring cannot be reached from otherwise:
//! deleting the loop, or gating these four behind the suppression key, reddens
//! it.

use ferroan_config::Config;
use ferroan_services::grid::{GridHttp, HYPERGRID_COMMANDS};

fn null_config(linker: bool, suppress: bool) -> Config {
    let mut config = Config::default();
    config.set(
        "GridService",
        "LocalServiceModule",
        "OpenSim.Services.GridService.dll:GridService",
    );
    config.set("GridService", "StorageProvider", "OpenSim.Data.Null.dll");
    config.set("GridService", "ConnectionString", "!static");
    if linker {
        config.set("GridService", "HypergridLinker", "true");
        config.set("Hypergrid", "GatekeeperURI", "http://127.0.0.1:9/");
    }
    if suppress {
        config.set("GridService", "SuppressConsoleCommands", "true");
    }
    config
}

#[tokio::test]
async fn the_linkers_gate_registers_the_four_and_the_suppression_key_does_not() {
    // install() takes the process's tracing subscriber once, so one Guard drives
    // all three arms: the closed linker registers none of its own, the open one
    // registers the table's four in the constructor's order, and the suppressed
    // one registers them too, because the pin's gate is the linker's and not the
    // suppression key's.
    let settings =
        ferroan_log::Settings::remote_console("ferroan-robust", "test-console", "test-pass");
    let guard = ferroan_log::install(&settings).expect("the log installs");
    let handle = tokio::runtime::Handle::current();

    let closed = GridHttp::open(&null_config(false, false)).await.unwrap();
    assert!(
        closed.service().linker().is_none(),
        "the closed key leaves the service with no linker"
    );
    ferroan_robust::console_wiring::register_hypergrid_console_commands(
        &guard,
        closed.service().clone(),
        &handle,
    );
    assert!(
        guard.console_service_commands().is_empty(),
        "the closed arm registers nothing"
    );

    let open = GridHttp::open(&null_config(true, false)).await.unwrap();
    assert!(
        open.service().linker().is_some(),
        "the open key builds the linker"
    );
    ferroan_robust::console_wiring::register_hypergrid_console_commands(
        &guard,
        open.service().clone(),
        &handle,
    );
    let registered: Vec<(&[&str], &str)> = guard.console_service_commands();
    let expected: Vec<(&[&str], &str)> = HYPERGRID_COMMANDS
        .iter()
        .map(|e| (e.words, e.help_xml))
        .collect();
    assert_eq!(
        registered, expected,
        "the open arm registers the table's four words and help fragments, in the \
         constructor's order"
    );
    assert_eq!(
        registered[3].0,
        ["show", "hyperlinks"],
        "the fourth registration is two words, as `show hyperlinks` is one command \
         name at the pin (129–130)"
    );

    let suppressed = GridHttp::open(&null_config(true, true)).await.unwrap();
    assert!(
        suppressed.service().settings().suppress_console_commands,
        "the key reaches the settings the grid's six read"
    );
    assert!(
        suppressed.service().linker().is_some(),
        "and it does not stop the linker being built (GridService.cs 140)"
    );
    ferroan_robust::console_wiring::register_hypergrid_console_commands(
        &guard,
        suppressed.service().clone(),
        &handle,
    );
    assert_eq!(
        guard.console_service_commands().len(),
        expected.len() * 2,
        "the suppressed open registers the four as well"
    );
}
