// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The console registrations' production wiring, out of `main.rs` so a test
//! can drive what the binary's branches delegate to: the grid's six behind
//! the pin's suppression gate, the hypergrid linker's four and the login's
//! three without one.

use std::sync::Arc;

use ferroan_services::grid::{
    COMMANDS, GridService, HYPERGRID_COMMANDS, HypergridConsole, SystemClock, run_console_command,
};
use ferroan_services::login::{COMMANDS as LOGIN_COMMANDS, LLLoginService};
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

/// Registers the hypergrid linker's four console commands on this process's
/// remote console, with no suppression gate.
///
/// The pin registers them from the `HypergridLinker` constructor
/// (`HypergridLinker.cs` 116–131), which `GridService.cs` 140 constructs
/// **outside** the `!suppressConsoleCommands` block the six sit in (92–135) and
/// inside its `m_RootInstance == null` block, so the gate reads nothing here and
/// the linker's own two gates decide: `gridConfig == null` or
/// `HypergridLinker = false` returns before the registrations (67–72), and a
/// grid with no HyperGrid configuration throws (93–95). [`GridService::linker`]
/// is `None` for exactly the first of those, which is the condition this reads.
///
/// One console is built and shared by all four, because the pin's three auto
/// mapping statics (50–52) are per class and `link-mapping` writes them for the
/// `link-region` that follows; a console per command would give each its own.
/// Each registration carries the table's words and help fragment, and the
/// closure runs on a blocking thread, so it drives the command's future on the
/// runtime handle captured here.
///
/// The four register on the **records** form, so each answer the pin's handler
/// writes with one `Output` call becomes one scrollback entry with its own number
/// (`RemoteConsole.cs` 223–250) and a record's own newlines stay inside it:
/// `HandleShow` (516–545) writes a three-line header and one line per region, and
/// joining those into one entry would lose the boundary the pin's line numbers
/// carry (Q37a2b's finding 3).
///
/// The four live in the pin's one command table and are reached the pin reaches
/// them: an authenticated remote console session, and nowhere else. The manager's
/// ruling of 29 December 2026 withdrew this file's earlier sentence that they were
/// "the server's console only" — `RemoteConsole.cs` 317 resolves every registered
/// command for a session that logged in with `ConsoleUser` and `ConsolePass`
/// (399–409), and `HypergridLinker.cs` 118–129 registers these four like any
/// other, so the authenticated remote session is the pin's own surface and not a
/// departure. What still holds is the other half: no HTTP route of this server's
/// and no remote-admin route reaches a console command. `tests/console_hypergrid_registration.rs`
/// witnesses the registration and `tests/console_hypergrid_login.rs` the login: a
/// session that has not logged in is refused before the console worker, writes no
/// scrollback line, and cannot dispatch one of these four.
pub fn register_hypergrid_console_commands(
    guard: &ferroan_log::Guard,
    service: Arc<GridService<dyn RegionStore, SystemClock>>,
    handle: &tokio::runtime::Handle,
) {
    let Some(linker) = service.linker() else {
        return;
    };
    let console = Arc::new(HypergridConsole::new(
        Arc::clone(linker),
        Arc::clone(service.store()),
    ));
    for entry in HYPERGRID_COMMANDS {
        let command = entry.command;
        let console = Arc::clone(&console);
        let handle = handle.clone();
        guard.register_console_records_command(entry.words, entry.help_xml, move |args| {
            handle.block_on(console.run(command, args))
        });
    }
}

/// Registers the three login console commands on this process's remote
/// console, with no suppression gate: the pin's `RegisterCommands`
/// (`LLLoginService.cs` 1174–1190) adds them unconditionally from the
/// constructor (289–293), unlike the grid's six behind
/// `SuppressConsoleCommands` (92–135). Each registration carries the
/// table's words and help fragment, and the closure splices the words
/// ferroan-log hands it after the registered ones into the argv
/// `LLLoginService::command` indexes (1194–1197) and joins the outcome's
/// lines into the one entry the console shows. The command is synchronous,
/// so unlike the grid's there is no future for a runtime handle to drive.
///
/// `tests/console_login_registration.rs` drives the registration and two
/// commands through the console's own router: the table's three words and
/// help fragments in the pin's order, the session's help tree, and `login
/// level 500` and `login reset` moving the stored level the admission's
/// 450 rule reads, each with the pin's own line in the scroll.
pub fn register_login_console_commands(guard: &ferroan_log::Guard, service: Arc<LLLoginService>) {
    for entry in LOGIN_COMMANDS {
        let service = service.clone();
        guard.register_console_command(entry.words, entry.help_xml, move |args| {
            let outcome = service.command(&entry.argv(args));
            match outcome.error {
                // Unreachable through the table — every registered word
                // leads to a subcommand `command` knows — but the closure
                // owes the console a string either way.
                Some(error) => error,
                None => outcome.lines.join("\n"),
            }
        });
    }
}
