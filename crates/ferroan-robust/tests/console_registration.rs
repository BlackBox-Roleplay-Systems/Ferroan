// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Q29e: the grid console registration's both arms, driven through the
//! library function the binary's `if grid` branch delegates to. The pin's
//! `GridService` constructor registers the six commands when console commands
//! are not suppressed (`GridService.cs` 92–135); the key reaches the settings
//! the gate reads as `SuppressConsoleCommands` (`grid/open.rs` 202). The
//! mutants the review named are this test's proof: deleting the loop reddens
//! the off arm, inverting the gate reddens the on arm — and the bin's own
//! wiring, unreachable from any test, is now the only line the mutation
//! cannot touch.

use ferroan_config::Config;
use ferroan_services::grid::{COMMANDS, GridHttp};

fn null_config(suppress: bool) -> Config {
    let mut config = Config::default();
    config.set(
        "GridService",
        "LocalServiceModule",
        "OpenSim.Services.GridService.dll:GridService",
    );
    config.set("GridService", "StorageProvider", "OpenSim.Data.Null.dll");
    config.set("GridService", "ConnectionString", "!static");
    if suppress {
        config.set("GridService", "SuppressConsoleCommands", "true");
    }
    config
}

#[tokio::test]
async fn the_gate_registers_the_six_commands_only_when_the_key_is_off() {
    // install() takes the process's tracing subscriber once, so one Guard
    // drives both arms: the off open registers the table's six in order, the
    // on open registers none of its own.
    let settings =
        ferroan_log::Settings::remote_console("ferroan-robust", "test-console", "test-pass");
    let guard = ferroan_log::install(&settings).expect("the log installs");
    let handle = tokio::runtime::Handle::current();

    let open = GridHttp::open(&null_config(false)).await.unwrap();
    assert!(
        !open.service().settings().suppress_console_commands,
        "the default open leaves the gate off"
    );
    ferroan_robust::console_wiring::register_grid_console_commands(
        &guard,
        open.service().clone(),
        &handle,
    );
    let registered: Vec<(&[&str], &str)> = guard.console_service_commands();
    let expected: Vec<(&[&str], &str)> = COMMANDS.iter().map(|e| (e.words, e.help_xml)).collect();
    assert_eq!(
        registered, expected,
        "the off arm registers the table's six words and help fragments, in order"
    );

    let suppressed = GridHttp::open(&null_config(true)).await.unwrap();
    assert!(
        suppressed.service().settings().suppress_console_commands,
        "the key reaches the settings the gate reads"
    );
    ferroan_robust::console_wiring::register_grid_console_commands(
        &guard,
        suppressed.service().clone(),
        &handle,
    );
    assert_eq!(
        guard.console_service_commands().len(),
        COMMANDS.len(),
        "the on arm registers none of its own"
    );
}
