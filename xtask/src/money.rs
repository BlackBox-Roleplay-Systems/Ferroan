// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask money cross [--write]` (Q38a): the Rust money store and the
//! pin's own `MySQLMoneyManager` writing and reading one family of rows each,
//! over throwaway MySQL containers this command owns.
//!
//! Six legs run in this order and each one's verdict is taken from its exit
//! status, the counts the harness reported, and a scan of **both** child streams
//! for the phrases the gated tests print when they skip:
//!
//! 1. `build_plugin_oracle` on [`MONEY_STORE_CROSS`], which prepares the
//!    reference checkout `docs/REFERENCES.md` pins, checks it out, and builds
//!    `tools/money-store-oracle/MoneyStoreOracle.csproj` against it. No pin
//!    `.csproj` is built, so the checkout's depth does not matter and
//!    Nerdbank.GitVersioning never runs.
//! 2. [`crate::groups_mysql::start`], the same container the groups MySQL
//!    cross-read uses. **No schema is loaded into it.** `fixtures/db/mysql/
//!    schema.sql` carries sixty-two tables and none of the four money ones, so
//!    the Rust store creates its own and a fresh server is exactly the state
//!    `crates/ferroan-money/src/mysql_tests.rs` measures: `balances_rev` 0 and
//!    `userinfo_rev` 0, which is the divergence the pin's own constructor finds
//!    against the same database and records in `fixtures/money-store/`.
//! 3. `the_store_writes_the_family_the_oracle_reads`, which writes the Rust
//!    family and records it in `fixtures/money-store/ferroan-rows.txt`.
//! 4. the oracle itself, over the container's ADO string, reading that family
//!    through the pin's methods and writing `fixtures/money-store/oracle-rows.txt`.
//! 5. `the_store_reads_what_the_oracle_wrote`, which reads the pin's family back
//!    through the store and compares it with what leg 4 recorded.
//! 6. the gated tests legs 3 to 5 do not run, in one `cargo test` child over a
//!    **second, fresh** container: the revision fields they measure are read on
//!    a fresh install, and the cross-read's own container is migrated by then.
//!
//! Both containers are removed whether the chain passed or failed. The connection
//! string stays in the child environment on legs 3 and 4 and is never printed:
//! `MySQLMoneyManager.Initialise` 78 puts the whole string, password included,
//! into the exception it throws when the connection fails, so the oracle scrubs
//! it from its own output and this command does not echo the environment.
//!
//! `--write` regenerates both fixture files: leg 3 runs with
//! `FERROAN_MONEY_FIXTURE_WRITE=1` and leg 4 with the oracle's `generate`
//! action. Leg 5 never writes, in either mode, so a divergence between the store
//! and the pin is reported rather than baked into a committed recording; an
//! absent `oracle-rows.txt` fails the leg rather than being filled in from the
//! store's own reading of the family, which would compare the store against
//! itself and pass whatever the store did.

use std::path::Path;
use std::process::ExitCode;

use crate::asset_oracle::{MONEY_STORE_CROSS, build_plugin_oracle, reported_counts};

/// The two cross-read tests this chain runs, each by the filter that names
/// exactly one. `mysql_tests` is a crate-root module of `ferroan-money`, so
/// these are the whole paths `--exact` needs.
const WRITE_TEST: &str = "mysql_tests::the_store_writes_the_family_the_oracle_reads";
const READ_TEST: &str = "mysql_tests::the_store_reads_what_the_oracle_wrote";

/// The gated tests leg 6 runs, each by the whole path `--exact` needs: the
/// tests of `crates/ferroan-money/src/mysql_tests.rs` that gate on `gate`
/// alone and that the cross-read legs do not run. Only the two variables
/// `gate` reads are set for them; the oracle's acknowledgement and the fixture
/// folder mean nothing to these tests. They run over a second fresh container
/// because the revision fields they measure are read on a fresh install, and
/// legs 3 to 5 migrate the first container's tables on the way.
const GATED_TESTS: [&str; 9] = [
    "mysql_tests::initialise_makes_the_four_tables_the_pin_makes",
    "mysql_tests::the_overflowing_balance_conversion_is_refused_and_deletes_nothing",
    "mysql_tests::a_balance_round_trips_and_the_sentinels_are_the_pins",
    "mysql_tests::a_withdrawal_past_the_balance_is_refused_and_moves_nothing",
    "mysql_tests::two_concurrent_withdrawals_from_one_balance_cannot_make_money",
    "mysql_tests::a_transfer_moves_the_money_and_the_grid_loses_neither_part",
    "mysql_tests::the_user_table_round_trips_and_an_update_leaves_avatar_and_type_alone",
    "mysql_tests::the_sales_rebuild_aggregates_what_the_transfers_recorded",
    "mysql_tests::every_bound_refuses_and_leaves_a_readout",
];

/// The label of leg 6's fresh container. The name [`crate::groups_mysql::start`]
/// builds from it carries its own port, which the first container's published
/// port already holds by the time leg 6 starts, so the two never collide.
const GATED_LABEL: &str = "money-gated";

/// The committed fixtures the chain reads and writes, relative to the repository
/// root.
const FIXTURES: &str = "fixtures/money-store";

/// The line the oracle prints when all four of its legs finished. The exit
/// status alone would not tell a run that stopped after writing a partial
/// recording from one that recorded everything.
const DONE: &str = "oracle done";

/// The acknowledgement the store's own gated tests need, and the one the
/// cross-read legs add. `FERROAN_REF` is deliberately **not** set on any leg:
/// those tests read `FERROAN_MYSQL_URL`, `FERROAN_MONEY_MYSQL_CROSS`,
/// `FERROAN_MONEY_ORACLE_CROSS` and `FERROAN_MONEY_FIXTURE_DIR` and nothing
/// else.
const CROSS_ENV: &str = "FERROAN_MONEY_MYSQL_CROSS";
const ORACLE_CROSS_ENV: &str = "FERROAN_MONEY_ORACLE_CROSS";
const URL_ENV: &str = "FERROAN_MYSQL_URL";
const FIXTURE_ENV: &str = "FERROAN_MONEY_FIXTURE_DIR";
const FIXTURE_WRITE_ENV: &str = "FERROAN_MONEY_FIXTURE_WRITE";

/// `cargo xtask money cross [--write]`.
pub fn cross(write: bool) -> ExitCode {
    let (dll, revision) = match build_plugin_oracle(&MONEY_STORE_CROSS) {
        Ok(result) => result,
        Err(code) => return code,
    };
    let container = match crate::groups_mysql::start(MONEY_STORE_CROSS.label()) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{}: {error}", MONEY_STORE_CROSS.label());
            return ExitCode::FAILURE;
        }
    };
    println!(
        "{}: MySQL cross-read on 127.0.0.1:{} in {}",
        MONEY_STORE_CROSS.label(),
        container.port(),
        container.name()
    );
    let code = legs(&dll, &revision, write, &container);
    // The container goes whether the chain passed or failed, and whether a leg
    // stopped it early or not. `Container`'s `Drop` runs `docker rm -f -v` on
    // the name this command chose, which carries the port base, so it can only
    // ever remove a container this base named.
    drop(container);
    code
}

/// The six legs, in order, each one's failure naming itself and stopping the
/// chain. The cross-read container is dropped by the caller on every path out
/// of here; leg 6 starts and drops its own fresh container inside.
fn legs(
    dll: &Path,
    revision: &str,
    write: bool,
    container: &crate::groups_mysql::Container,
) -> ExitCode {
    let label = MONEY_STORE_CROSS.label();
    println!("{label}: the pin is OpenSim-Tranquillity {revision}");
    let root = crate::repo_root();
    let fixtures = root.join(FIXTURES);
    if let Err(error) = std::fs::create_dir_all(&fixtures) {
        eprintln!("{label}: could not create {FIXTURES}: {error}");
        return ExitCode::FAILURE;
    }
    // Leg 3: the store writes its family and records it.
    let code = store_leg(&root, &fixtures, container, WRITE_TEST, write);
    if code != ExitCode::SUCCESS {
        eprintln!("{label}: leg 3, the store's write leg, stopped the chain");
        return code;
    }
    // Leg 4: the oracle reads that family and writes its own.
    let code = oracle_leg(dll, &root, &fixtures, container, write);
    if code != ExitCode::SUCCESS {
        eprintln!("{label}: leg 4, the oracle, stopped the chain");
        return code;
    }
    // Leg 5: the store reads the pin's family back.
    let code = store_leg(&root, &fixtures, container, READ_TEST, false);
    if code != ExitCode::SUCCESS {
        eprintln!("{label}: leg 5, the store's read leg, stopped the chain");
        return code;
    }
    // Leg 6: the gated tests the cross-read does not run, over a second fresh
    // container. It starts here, after leg 5, so a chain that stops earlier
    // never pays for the second server.
    let gated = match crate::groups_mysql::start(GATED_LABEL) {
        Ok(gated) => gated,
        Err(error) => {
            eprintln!("{label}: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "{label}: the gated tests run on a fresh MySQL on 127.0.0.1:{} in {}",
        gated.port(),
        gated.name()
    );
    let code = gated_leg(&root, &gated);
    // The second container goes whether its leg passed or failed, like the
    // first: `Container`'s `Drop` runs `docker rm -f -v` on the name this
    // command chose.
    drop(gated);
    if code != ExitCode::SUCCESS {
        eprintln!("{label}: leg 6, the gated tests, stopped the chain");
    }
    code
}

/// One of the two cross-read `cargo test` legs: one test, `--exact`, over the
/// container.
///
/// `write` is honoured on leg 3 alone. Leg 5 passes `false` because the store's
/// reading of the pin's family is never allowed to replace the recording the pin
/// wrote, nor to author one where there is none: either would turn a divergence
/// into a committed file that agrees with itself, and leg 5 would then answer the
/// store's methods with the cells of its own reading rather than with the pin's.
fn store_leg(
    root: &Path,
    fixtures: &Path,
    container: &crate::groups_mysql::Container,
    test: &str,
    write: bool,
) -> ExitCode {
    let label = MONEY_STORE_CROSS.label();
    let mut command = crate::live::nested_cargo_build();
    command
        .current_dir(root)
        .env(URL_ENV, container.url())
        .env(CROSS_ENV, "1")
        .env(ORACLE_CROSS_ENV, "1")
        .env(FIXTURE_ENV, fixtures)
        .env(FIXTURE_WRITE_ENV, if write { "1" } else { "0" })
        .args([
            "test",
            "-p",
            "ferroan-money",
            "--lib",
            test,
            "--",
            "--exact",
            "--nocapture",
        ]);
    println!("$ cargo test -p ferroan-money --lib {test} -- --exact");
    let output = match command.output() {
        Ok(output) => output,
        Err(error) => {
            eprintln!("{label}: could not run cargo: {error}");
            return ExitCode::FAILURE;
        }
    };
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    eprint!("{stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    print!("{stdout}");
    match verdict_reason(output.status.success(), (1, 0), &stdout, &stderr) {
        None => ExitCode::SUCCESS,
        Some(reason) => {
            eprintln!("{label}: {reason} (status {})", output.status);
            ExitCode::FAILURE
        }
    }
}

/// Leg 4: the oracle as a child process, over the dll `build_plugin_oracle`
/// built.
///
/// The connection string is handed to the child in its environment and is never
/// printed, so the command line below carries the dll and the action and nothing
/// else. The oracle scrubs the string from its own failure text, because
/// `Initialise` 78 puts it into the exception it throws.
fn oracle_leg(
    dll: &Path,
    root: &Path,
    fixtures: &Path,
    container: &crate::groups_mysql::Container,
    write: bool,
) -> ExitCode {
    let label = MONEY_STORE_CROSS.label();
    let action = if write { "generate" } else { "verify" };
    let shown = dll.strip_prefix(root).unwrap_or(dll).display();
    println!("$ dotnet {shown} {action}");
    let mut command = crate::dotnet_ci::command("dotnet");
    command
        .current_dir(root)
        .arg(dll)
        .arg(action)
        // The container's ADO string exactly as it arrived, so the pin's own
        // reads go through whatever MySqlConnector does by default; the oracle
        // adds `TreatTinyAsBoolean=false` to a connection of its own for the raw
        // reads and measures the difference in leg 3.
        .env(MONEY_STORE_CROSS.ado_env(), container.ado())
        .env(FIXTURE_ENV, fixtures);
    let output = match command.output() {
        Ok(output) => output,
        Err(error) => {
            eprintln!(
                "{label}: could not run dotnet (the .NET SDK is required for this oracle): {error}"
            );
            return ExitCode::FAILURE;
        }
    };
    // Stdout before stderr here, and not in the order the two `cargo test` legs
    // print theirs: the oracle writes its whole narrative to stdout and reserves
    // stderr for the exception it rethrows a scrubbed `Initialise` 78 message
    // through, so a failed run's stderr is one line that belongs *after* the
    // legs it stopped. Printing it first puts the failure above the observation
    // that caused it.
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    print!("{stdout}");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    eprint!("{stderr}");
    if !output.status.success() {
        eprintln!("{label}: the oracle exited with {}", output.status);
        return ExitCode::FAILURE;
    }
    if !stdout
        .lines()
        .chain(stderr.lines())
        .any(|line| line.contains(DONE))
    {
        eprintln!("{label}: the oracle exited 0 without printing {DONE:?}; it did not finish");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Leg 6: the gated tests the cross-read legs do not run, over a second
/// container this leg starts fresh and removes.
///
/// One `cargo test` invocation carries every filter, the way
/// `grid_postgres_cross` runs its further tests. Only the two variables `gate`
/// reads are set: the fixture folder and the oracle's acknowledgement mean
/// nothing to these tests, and setting them here would read as if the oracle
/// had run.
fn gated_leg(root: &Path, container: &crate::groups_mysql::Container) -> ExitCode {
    let label = MONEY_STORE_CROSS.label();
    let mut command = crate::live::nested_cargo_build();
    command
        .current_dir(root)
        .env(URL_ENV, container.url())
        .env(CROSS_ENV, "1")
        // The filters go after `--`: `cargo test` takes one test name of its
        // own, while libtest takes any number and runs the tests matching any
        // of them.
        .args(["test", "-p", "ferroan-money", "--lib", "--"])
        .args(["--exact", "--nocapture"])
        .args(GATED_TESTS);
    println!(
        "$ cargo test -p ferroan-money --lib -- --exact --nocapture {}",
        GATED_TESTS.join(" ")
    );
    let output = match command.output() {
        Ok(output) => output,
        Err(error) => {
            eprintln!("{label}: could not run cargo: {error}");
            return ExitCode::FAILURE;
        }
    };
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    eprint!("{stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    print!("{stdout}");
    let expected = (GATED_TESTS.len() as u64, 0);
    match verdict_reason(output.status.success(), expected, &stdout, &stderr) {
        None => ExitCode::SUCCESS,
        Some(reason) => {
            eprintln!("{label}: {reason} (status {})", output.status);
            ExitCode::FAILURE
        }
    }
}

/// Why a `cargo test` leg is not a pass, or `None` when it is.
///
/// The child's exit status alone is not the verdict, and neither is the count
/// alone, and neither is a phrase scan of one stream. Every gated test in
/// `crates/ferroan-money/src/mysql_tests.rs` prints its reason with `eprintln!`
/// and returns `Ok(())` when a gate variable is missing, so a skipped leg
/// reports its tests as passed on **stdout** and its reasons on **stderr**;
/// scanning stdout alone for the phrase never sees it, and [`reported_counts`]
/// answers the same count the leg reports when its tests all ran. Both streams
/// are therefore scanned, which is what `inventory_replay.rs` does for the same
/// reason, and the count is read from stdout alone — where the harness prints
/// its `test result:` line — by the helper the other cross-reads' verdicts use.
///
/// Both skip phrases are scanned, because the module has two gates and they
/// word their skips differently: `oracle_gate` ends every reason with
/// `was not run`, and the older `gate` with `were not run`, which does not
/// contain it. Legs 3 and 5 dispatch tests that gate on `oracle_gate` and leg 6
/// the tests that gate on `gate`, so every leg's scan covers both voices; a leg
/// whose tests all ran prints neither phrase.
fn verdict_reason(
    succeeded: bool,
    expected: (u64, u64),
    stdout: &str,
    stderr: &str,
) -> Option<String> {
    if !succeeded {
        return Some("the child failed".to_string());
    }
    if stdout
        .lines()
        .chain(stderr.lines())
        .any(|line| line.contains("was not run") || line.contains("were not run"))
    {
        return Some("a test was skipped; it printed that it was not run".to_string());
    }
    if reported_counts(stdout) != Some(expected) {
        return Some(format!(
            "the tests did not all run; the harness did not report {} passed, {} failed",
            expected.0, expected.1
        ));
    }
    None
}
