// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The grid console registration's production wiring, out of `main.rs` so a
//! test can drive both arms of the pin's suppression gate.

use std::sync::Arc;

use ferroan_services::grid::{COMMANDS, GridService, SystemClock, run_console_command};
use ferroan_services::regions::RegionStore;

/// Registers the six grid console commands on this process's remote console,
/// behind the pin's suppression gate.
///
/// The pin's `GridService` constructor registers the six when console commands
/// are not suppressed (`GridService.cs` 92–135); the key reaches the settings
/// the gate reads as `SuppressConsoleCommands` (`grid/open.rs` 202), and the
/// commands' pre-throw row behaviour is D242. Each registration carries the
/// table's words and help fragment, and the closure runs on a blocking thread,
/// so it drives the service's future on the runtime handle captured here; the
/// handler's `Output` lines join into the one entry the console shows.
///
/// `tests/console_registration.rs` drives both arms through this function:
/// the off open registers the table's six in order, the on open registers
/// none. Deleting the loop or inverting the gate reddens that test — the two
/// mutants the review named — because the bin's own wiring is unreachable
/// from any test.
pub fn register_grid_console_commands(
    guard: &ferroan_log::Guard,
    service: Arc<GridService<dyn RegionStore, SystemClock>>,
    handle: &tokio::runtime::Handle,
) {
    if !service.settings().suppress_console_commands {
        for entry in COMMANDS {
            let command = entry.command;
            let service = service.clone();
            let handle = handle.clone();
            guard.register_console_command(entry.words, entry.help_xml, move |args| {
                handle
                    .block_on(run_console_command(command, &service, args))
                    .join("\n")
            });
        }
    }
}
