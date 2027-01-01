// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Pull-request scope, the live-job gate, and the sqlite3 install step.
//!
//! `cargo xtask ci scope` writes `docs_only=true` or `docs_only=false`,
//! `folded=true` or `folded=false` and `script_oracle=true` or
//! `script_oracle=false` to `GITHUB_OUTPUT` (or stdout when that
//! variable is unset). A `pull_request` and a `merge_group` batch are
//! classified the same way, each against the base the event carries. A push,
//! a schedule, a manual run, a missing base, and a fetch or diff failure are
//! not documentation-only, so the full suite still runs.
//!
//! `script_oracle` says whether the script oracle's compile step runs (Q810).
//! It is true on a push, a schedule, a manual run and a missing base, where the
//! whole harness runs, and on a pull request or a batch only when the diff
//! touches `tools/script-oracle/`: the step compiles the tool and stops, on a
//! job that carries the pinned reference and the .NET SDK, and a diff that
//! touches nothing under that folder does not pay for it. `cargo xtask ci gate`
//! reads the step's result as `SCRIPT_ORACLE_COMPILE` and refuses a run that
//! failed, which is the one result meaning the tool does not compile.
//!
//! `folded` says whether the `fold-entries` staleness check runs (D-Q797).
//! It is true on a push, a schedule, a manual run and a missing base, where
//! every generated section is checked, and on a pull request or a batch only
//! when the diff touches one of the three documents `fold-entries` writes or
//! the fold task's own source `xtask/src/fold.rs`: the gate covers the
//! producer as well as the products, because a change to the joins, the
//! entry ordering, the link re-relativisation or the refusals can leave
//! every document unequal to what its entries fold to while the diff
//! touches none of them. A pull request that adds entry files only therefore
//! never fails on a section its own diff did not touch: the manager's daily
//! fold pull request, which touches the documents, and the nightly run carry
//! the check. The rest of `xtask/` cannot change what an entry folds to, so
//! it does not turn the check on.
//!
//! `cargo xtask ci gate` is the required check `live (ubuntu-latest)`. On a
//! `merge_group` batch, a push to `main`, a schedule and a manual run it
//! fails unless every parallel live job succeeded, and a documentation-only
//! run succeeds only when those jobs were skipped. On a `pull_request` the
//! twelve work jobs are skipped by design and the full harness runs in the
//! merge queue and after the landing, so the gate takes a quick path: it
//! succeeds when the scope job succeeded and every work job was skipped, and
//! prints the note the job summary carries.
//!
//! `cargo xtask ci checks-gate` is the required check `checks (ubuntu-latest)`
//! (Q831). Q831 split the old single `checks-linux` job into the workspace
//! check and the container-image build, which now run in parallel. The gate
//! needs both; it fails when either part failed, was cancelled or timed out,
//! and passes when a part was skipped because the change is
//! documentation-only. For a draft no job starts, as before.
//!
//! `cargo xtask ci ensure-sqlite` installs the `sqlite3` command when it is
//! missing and `apt-get` is on `PATH`. When `sqlite3` is already present it
//! does nothing, which is the Arch runner (no `apt-get`).

use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::process::{Command, ExitCode};

/// Markdown a program reads. A search of `xtask/src` and the crates' test code
/// on 15 December 2026 (D-Q790 moved the shared lists into entry folders)
/// found these and no others: the pin and the Tranquillity cache key, the root
/// readme, and the eight entry folders — the limit-id gate and the crates that
/// pin bounds to rows read `docs/limits/<id>.md`, `cargo xtask docs` prints
/// `docs/testing/oracles/` (its real-tree test parses the limits and decisions
/// tables), and `cargo xtask fold-entries` reads the last three, writing them
/// into the generated sections of the three documents it folds (D-Q797). The
/// `entries/` folders beside a crate or tool README are not here: no program
/// reads them, so a pull request that edits only one is documentation-only.
const PROGRAM_READ: &[&str] = &["README.md", "docs/REFERENCES.md"];
const PROGRAM_READ_FOLDERS: &[&str] = &[
    "docs/limits/",
    "docs/decisions/",
    "docs/tranquillity-bugs/",
    "docs/testing/oracles/",
    "notice/",
    "docs/architecture/entries/",
    "docs/testing/entries/",
    "tools/script-oracle/naming/",
];

/// True when every path is Markdown and none is a file a program reads.
/// An empty list is false.
pub(crate) fn paths_are_docs_only(paths: &str) -> bool {
    let mut found = false;
    for path in paths.lines() {
        let path = path.trim();
        if path.is_empty() {
            continue;
        }
        found = true;
        if !path.ends_with(".md")
            || PROGRAM_READ.contains(&path)
            || PROGRAM_READ_FOLDERS
                .iter()
                .any(|folder| path.starts_with(folder))
        {
            return false;
        }
    }
    found
}

/// A `pull_request` or a `merge_group` batch plus a base revision can be
/// documentation-only. Anything else, including a diff that could not be
/// read, is not.
pub(crate) fn documentation_only(event: &str, base_sha: &str, diff: Result<&str, ()>) -> bool {
    if !matches!(event, "pull_request" | "merge_group") || !is_full_sha(base_sha) {
        return false;
    }
    match diff {
        Ok(paths) => paths_are_docs_only(paths),
        Err(()) => false,
    }
}

fn is_full_sha(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn scope() -> ExitCode {
    let event = env::var("EVENT_NAME").unwrap_or_default();
    let base = env::var("BASE_SHA").unwrap_or_default();
    let scoped = matches!(event.as_str(), "pull_request" | "merge_group") && is_full_sha(&base);
    let changed = if scoped {
        match changed_paths(&base) {
            Ok(paths) => Some(paths),
            Err(error) => {
                eprintln!("ci scope: {error}");
                None
            }
        }
    } else {
        None
    };
    let docs_only = documentation_only(&event, &base, changed.as_deref().ok_or(()));
    let folded = !scoped || needs_fold_check(changed.as_deref());
    let script_oracle = !scoped || needs_script_oracle_check(changed.as_deref());
    if let Err(error) = write_outputs(&[
        ("docs_only", docs_only),
        ("folded", folded),
        ("script_oracle", script_oracle),
    ]) {
        eprintln!("ci scope: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// The fold task's own source: the producer of every generated section.
/// The joins, the entry ordering, the link re-relativisation, the refusals
/// and the document table all live there, so a diff touching it can leave
/// the three documents no longer equal to what their entries fold to while
/// touching none of them. The staleness check must run on such a diff, or
/// the change lands with CI green and the documents only show stale on the
/// post-merge run or the next daily fold, by which time they have been
/// silently rewritten.
const FOLD_PRODUCER: &str = "xtask/src/fold.rs";

/// True when any changed path is one of the documents
/// `cargo xtask fold-entries` writes. The documents are read from the fold
/// task's own table, so a document added there is covered here too.
pub(crate) fn paths_touch_a_folded_document(paths: &str) -> bool {
    paths
        .lines()
        .any(|line| crate::fold::DOCS.iter().any(|doc| doc.path == line.trim()))
}

/// True when any changed path is the fold task's own source. The rest of
/// `xtask/` is not here: no other source file changes what an entry folds
/// to, and turning the check on for them would fail an item pull request
/// that registers its own task and adds its entry file on a section its own
/// diff did not touch.
pub(crate) fn paths_touch_the_fold_producer(paths: &str) -> bool {
    paths.lines().any(|line| line.trim() == FOLD_PRODUCER)
}

/// Whether the staleness check runs for a pull request or a batch whose diff
/// is known: when the diff touches one of the three documents or the
/// producer itself. A missing diff cannot say whether a generated section
/// is touched, so the check runs rather than being skipped on a guess.
pub(crate) fn needs_fold_check(changed: Option<&str>) -> bool {
    changed.is_none_or(|paths| {
        paths_touch_a_folded_document(paths) || paths_touch_the_fold_producer(paths)
    })
}

/// The script oracle's own folder. Q810: every recording set it holds is a piece
/// of one `partial class Program`, so two sets that declare one member name stop
/// the tool compiling without any merge conflict saying so, and the compile step
/// the live workflow runs for it costs the reference checkout and the .NET SDK
/// of a whole job. A diff that touches nothing under the folder does not pay it.
const SCRIPT_ORACLE_ROOT: &str = "tools/script-oracle/";

/// True when any changed path is inside the script oracle's folder. The task
/// source that builds it (`xtask/src/access_oracle.rs`) is not here: a change
/// to the builder is not a change to what gets compiled, and the build's own
/// step reports a failure of the builder like any other.
pub(crate) fn paths_touch_the_script_oracle(paths: &str) -> bool {
    paths
        .lines()
        .any(|line| line.trim().starts_with(SCRIPT_ORACLE_ROOT))
}

/// Whether the script oracle's compile step runs for a pull request or a batch
/// whose diff is known. A diff that could not be read runs it rather than
/// skipping the one check that compiles the tool on a guess.
pub(crate) fn needs_script_oracle_check(changed: Option<&str>) -> bool {
    changed.is_none_or(paths_touch_the_script_oracle)
}

/// `--no-renames` lists a renamed source file under its old name, so a rename
/// from code to Markdown does not look like a documentation-only change. On a
/// `merge_group` run the checkout is the batch merge commit, so `HEAD` is the
/// batch head (`github.event.merge_group.head_sha`) and `base HEAD` is the
/// batch diff.
fn changed_paths(base: &str) -> Result<String, String> {
    let fetch = Command::new("git")
        .args(["fetch", "--no-tags", "--depth=1", "origin", base])
        .output()
        .map_err(|error| format!("could not run git fetch: {error}"))?;
    if !fetch.status.success() {
        return Err("git fetch of the base revision failed".to_string());
    }
    let diff = Command::new("git")
        .args(["diff", "--name-only", "--no-renames", base, "HEAD"])
        .output()
        .map_err(|error| format!("could not run git diff: {error}"))?;
    if !diff.status.success() {
        return Err("git diff against the base revision failed".to_string());
    }
    String::from_utf8(diff.stdout).map_err(|_| "git diff output is not UTF-8".to_string())
}

fn write_outputs(values: &[(&str, bool)]) -> Result<(), String> {
    let mut lines = String::new();
    for (name, value) in values {
        lines.push_str(&format!(
            "{name}={}\n",
            if *value { "true" } else { "false" }
        ));
    }
    match env::var_os("GITHUB_OUTPUT") {
        Some(path) => {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .map_err(|error| format!("could not append GITHUB_OUTPUT: {error}"))?;
            file.write_all(lines.as_bytes())
                .map_err(|error| format!("could not write GITHUB_OUTPUT: {error}"))?;
        }
        None => print!("{lines}"),
    }
    Ok(())
}

/// The direct dependencies of the required live gate, one entry per parallel
/// work job. Q591c split the old `scenarios` job into `scenarios_region`,
/// `scenarios_services` and `scenarios_harness`, Q591d split
/// `scenarios_region` into `scenarios_archives`, `scenarios_terrain` and
/// `scenarios_parcel`, and Q901 split `scenarios_parcel` again into itself
/// and `scenarios_scene`; the gate env names are the job ids upper-cased,
/// which is the pairing
/// `the_required_gate_reads_each_result_and_the_services_blocks_are_disjoint`
/// checks against the workflow.
const LIVE_JOBS: [&str; 12] = [
    "SCENARIOS_ARCHIVES",
    "SCENARIOS_TERRAIN",
    "SCENARIOS_PARCEL",
    "SCENARIOS_SCENE",
    "SCENARIOS_SERVICES",
    "SCENARIOS_HARNESS",
    "FERROBOT",
    "MEMORY",
    "SERVICES_REGION",
    "SERVICES_GRID",
    "SERVICES_ASSETS",
    "IMAGES",
];

/// The script oracle's compile step (Q810), read as the gate's own variable.
///
/// It is not one of the twelve live jobs and [`LIVE_JOBS`] does not name it,
/// because it does not run the harness: it compiles `tools/script-oracle` and
/// stops, so a pull request that touches nothing under that folder skips it and
/// the strict path's "every one succeeded" rule does not describe it. What the
/// gate refuses is a run that failed, which is the one result that means the
/// tool does not compile.
const COMPILE_JOB: &str = "SCRIPT_ORACLE_COMPILE";

/// The results the gate accepts for the compile step: it ran and compiled, or
/// its own condition skipped it. A failure, a cancellation and anything the
/// workflow did not set are refused, so a step that cannot report fails the
/// required check rather than passing quietly.
fn compile_result_ok(result: &str) -> bool {
    matches!(result, "success" | "skipped")
}

/// Check each direct dependency of the required live gate.
fn evaluate(scope: &str, docs_only: &str, jobs: &[(&str, String)]) -> Result<(), String> {
    if scope != "success" {
        return Err(format!("live scope result: {scope}"));
    }
    let expected = if docs_only == "true" {
        "skipped"
    } else {
        "success"
    };
    for (name, actual) in jobs {
        if actual != expected {
            return Err(format!("{name} result: {actual} (expected {expected})"));
        }
    }
    Ok(())
}

/// The note the pull-request quick path prints and puts in the job summary.
const QUICK_PATH_NOTE: &str = "Pull request: the full live harness runs on the merge queue, on every push to main, on the nightly schedule and on a manual run; the twelve live jobs were skipped here.";

/// The quick path on a `pull_request`: the scope job must have succeeded and
/// every work job must have been skipped, because a pull request never runs
/// the full harness. Any other result means a work job ran where it should
/// not have, or the gate misread its inputs.
fn evaluate_pull_request(scope: &str, jobs: &[(&str, String)]) -> Result<(), String> {
    if scope != "success" {
        return Err(format!("live scope result: {scope}"));
    }
    for (name, actual) in jobs {
        if actual != "skipped" {
            return Err(format!(
                "{name} result: {actual} (expected skipped on a pull request)"
            ));
        }
    }
    Ok(())
}

/// The gate's dispatch on the workflow event name: the quick path on a
/// `pull_request`, the strict path on any other event. A missing `EVENT_NAME`
/// arrives here as the empty string and takes the strict path, so a hand run
/// fails closed instead of guessing the quick path.
fn evaluate_for_event(
    event: &str,
    scope: &str,
    docs_only: &str,
    jobs: &[(&str, String)],
) -> Result<(), String> {
    if event == "pull_request" {
        evaluate_pull_request(scope, jobs)
    } else {
        evaluate(scope, docs_only, jobs)
    }
}

pub(crate) fn gate() -> ExitCode {
    let read = |name: &str| env::var(name).map_err(|_| format!("{name} is not set"));
    // A missing EVENT_NAME takes the strict path, so a hand run fails closed
    // instead of guessing the quick path.
    let event = env::var("EVENT_NAME").unwrap_or_default();
    let result = (|| {
        // Q810: read before the twelve, so a workflow that lost the variable
        // fails here with its name rather than as a missing job result.
        let compile = read(COMPILE_JOB)?;
        if !compile_result_ok(&compile) {
            return Err(format!(
                "{COMPILE_JOB} result: {compile} (the script oracle must compile)"
            ));
        }
        let mut jobs = Vec::with_capacity(LIVE_JOBS.len());
        for name in LIVE_JOBS {
            jobs.push((name, read(name)?));
        }
        evaluate_for_event(&event, &read("SCOPE")?, &read("DOCS_ONLY")?, &jobs)
    })();
    match result {
        Ok(()) => {
            if event == "pull_request" {
                println!("{QUICK_PATH_NOTE}");
                // Best effort: a summary that cannot be written never fails
                // the required check.
                if let Err(error) = crate::memory::publish_summary(
                    "Live gate (pull request)",
                    &[QUICK_PATH_NOTE.to_string()],
                ) {
                    eprintln!("ci gate: {error}");
                }
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Evaluate the CI gate: the workspace job always must succeed (it runs the
/// full or docs-only check); the images job must succeed when the change is
/// not documentation-only and must be skipped when it is.
fn evaluate_checks_gate(
    scope: &str,
    docs_only: &str,
    workspace: &str,
    images: &str,
) -> Result<(), String> {
    if scope != "success" {
        return Err(format!("checks scope result: {scope}"));
    }
    if workspace != "success" {
        return Err(format!("WORKSPACE result: {workspace} (expected success)"));
    }
    let expected_images = if docs_only == "true" {
        "skipped"
    } else {
        "success"
    };
    if images != expected_images {
        return Err(format!(
            "IMAGES result: {images} (expected {expected_images})"
        ));
    }
    Ok(())
}

pub(crate) fn checks_gate() -> ExitCode {
    let read = |name: &str| env::var(name).map_err(|_| format!("{name} is not set"));
    let result = (|| {
        let scope = read("SCOPE")?;
        let docs_only = read("DOCS_ONLY")?;
        let workspace = read("WORKSPACE")?;
        let images = read("IMAGES")?;
        evaluate_checks_gate(&scope, &docs_only, &workspace, &images)
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// What `ensure-sqlite` does. Tests call this; they do not run `apt-get`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SqliteInstall {
    /// `sqlite3` is already on `PATH`.
    Present,
    /// Install it with `apt-get`.
    Apt,
}

/// `Present` when `sqlite3` is on `PATH`. `Apt` when it is missing and
/// `apt-get` exists. An error when neither exists, which is an Arch machine
/// that has not installed the `sqlite3` command.
pub(crate) fn sqlite_install(
    has_sqlite: bool,
    has_apt: bool,
) -> Result<SqliteInstall, &'static str> {
    if has_sqlite {
        Ok(SqliteInstall::Present)
    } else if has_apt {
        Ok(SqliteInstall::Apt)
    } else {
        Err("sqlite3 is not installed and apt-get is not available")
    }
}

pub(crate) fn ensure_sqlite() -> ExitCode {
    let choice = match sqlite_install(command_on_path("sqlite3"), command_on_path("apt-get")) {
        Ok(choice) => choice,
        Err(error) => {
            eprintln!("ci ensure-sqlite: {error}");
            return ExitCode::FAILURE;
        }
    };
    match choice {
        SqliteInstall::Present => ExitCode::SUCCESS,
        SqliteInstall::Apt => match apt_install_sqlite() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("ci ensure-sqlite: {error}");
                ExitCode::FAILURE
            }
        },
    }
}

fn command_on_path(name: &str) -> bool {
    let Some(path) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path).any(|dir| dir.join(name).is_file())
}

fn apt_install_sqlite() -> Result<(), String> {
    run_apt(&["update"], "apt-get failed to install sqlite3")?;
    run_apt(
        &["install", "-y", "sqlite3"],
        "apt-get failed to install sqlite3",
    )
}

/// `Present` when `mysql` and `psql` are both on `PATH`. `Apt` when either is
/// missing and `apt-get` exists.
pub(crate) fn db_client_install(
    has_mysql: bool,
    has_psql: bool,
    has_apt: bool,
) -> Result<SqliteInstall, &'static str> {
    if has_mysql && has_psql {
        Ok(SqliteInstall::Present)
    } else if has_apt {
        Ok(SqliteInstall::Apt)
    } else {
        Err("mysql and psql are not both installed and apt-get is not available")
    }
}

pub(crate) fn ensure_db_clients() -> ExitCode {
    let choice = match db_client_install(
        command_on_path("mysql"),
        command_on_path("psql"),
        command_on_path("apt-get"),
    ) {
        Ok(choice) => choice,
        Err(error) => {
            eprintln!("ci ensure-db-clients: {error}");
            return ExitCode::FAILURE;
        }
    };
    match choice {
        SqliteInstall::Present => ExitCode::SUCCESS,
        SqliteInstall::Apt => match apt_install_db_clients() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("ci ensure-db-clients: {error}");
                ExitCode::FAILURE
            }
        },
    }
}

fn apt_install_db_clients() -> Result<(), String> {
    run_apt(&["update"], "apt-get failed to install mysql and psql")?;
    run_apt(
        &["install", "-y", "mysql-client", "postgresql-client"],
        "apt-get failed to install mysql and psql",
    )
}

fn run_apt(args: &[&str], failure: &str) -> Result<(), String> {
    let status = Command::new("sudo")
        .args(["-n", "apt-get"])
        .args(args)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .status()
        .map_err(|error| format!("could not run apt-get: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(failure.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        COMPILE_JOB, LIVE_JOBS, PROGRAM_READ_FOLDERS, SCRIPT_ORACLE_ROOT, SqliteInstall,
        compile_result_ok, db_client_install, documentation_only, evaluate, evaluate_checks_gate,
        evaluate_for_event, evaluate_pull_request, needs_fold_check, needs_script_oracle_check,
        paths_are_docs_only, paths_touch_a_folded_document, paths_touch_the_fold_producer,
        paths_touch_the_script_oracle, sqlite_install,
    };

    #[test]
    fn the_script_oracle_compile_step_runs_for_a_diff_that_touches_the_tool() {
        // Q810: the sets are one `partial class Program`, so a diff that adds a
        // member name another set already holds stops the tool compiling. The
        // compile step is what notices, and this is what decides whether it runs.
        assert!(paths_touch_the_script_oracle(
            "tools/script-oracle/Sets/New.cs\n"
        ));
        assert!(paths_touch_the_script_oracle(
            "docs/TESTING.md\ntools/script-oracle/Program.cs\n"
        ));
        assert!(paths_touch_the_script_oracle(
            "  tools/script-oracle/README.md\n"
        ));
        // A diff that touches nothing under the folder does not pay for the job.
        assert!(!paths_touch_the_script_oracle(
            "crates/ferroan-scene/src/frame.rs\n"
        ));
        assert!(!paths_touch_the_script_oracle(""));
        // A sibling folder is not the tool: `tools/script-oracle-x` does not
        // exist, and a prefix match that accepted it would be a guess.
        assert!(!paths_touch_the_script_oracle(
            "tools/script-oracle-tools/x.cs\n"
        ));
        assert!(!paths_touch_the_script_oracle("xtask/src/oracle_sets.rs\n"));
        assert_eq!(SCRIPT_ORACLE_ROOT, "tools/script-oracle/");
        // A pull request or a batch whose diff is known is scoped; anything else
        // runs the step, because the harness's other jobs run there anyway.
        assert!(needs_script_oracle_check(Some(
            "tools/script-oracle/Sets/A.cs\n"
        )));
        assert!(!needs_script_oracle_check(Some("README.md\n")));
        // A diff that could not be read runs it rather than skipping the one
        // check that compiles the tool on a guess.
        assert!(needs_script_oracle_check(None));
    }

    #[test]
    fn the_gate_refuses_a_script_oracle_compile_that_failed() {
        // The step ran and compiled, or its own condition skipped it. Anything
        // else — a failure, a cancellation, an empty value a workflow that lost
        // the step would report — fails the required gate.
        assert!(compile_result_ok("success"));
        assert!(compile_result_ok("skipped"));
        assert!(!compile_result_ok("failure"));
        assert!(!compile_result_ok("cancelled"));
        assert!(!compile_result_ok(""));
        assert_eq!(COMPILE_JOB, "SCRIPT_ORACLE_COMPILE");
        // The compile step is not one of the twelve live jobs, so the strict
        // path's rule does not describe it: a documentation-only batch skips it
        // and `evaluate` would demand a success that never comes.
        assert!(!LIVE_JOBS.contains(&COMPILE_JOB));
        assert_eq!(LIVE_JOBS.len(), 12);
    }

    #[test]
    fn the_workflow_carries_the_compile_step_and_the_gate_reads_it() {
        let workflow = include_str!("../../.github/workflows/live.yml");
        assert!(
            workflow.contains("\n  script_oracle_compile:\n"),
            "live.yml has no script oracle compile job"
        );
        assert!(
            workflow.contains("cargo xtask script-oracle build"),
            "the compile job does not build the tool"
        );
        assert!(
            workflow.contains("SCRIPT_ORACLE_COMPILE: ${{ needs.script_oracle_compile.result }}"),
            "the live gate does not read the compile job's result"
        );
        let (_, gate) = workflow.split_once("\n  live:\n").unwrap();
        let needs = gate
            .lines()
            .find_map(|line| line.trim().strip_prefix("needs: [")?.strip_suffix(']'))
            .unwrap();
        assert!(
            needs
                .split(", ")
                .any(|needed| needed == "script_oracle_compile"),
            "the live gate does not wait for the compile job: {needs}"
        );
        // The scope job must publish the output the compile job's own condition
        // reads. GitHub hands a job's step outputs to its dependents only under
        // a name the job declares in its own `outputs:` map, so an unmapped name
        // reads the empty string: the condition is false on every event, the job
        // never runs, and the gate reads `skipped` and passes. The compile step
        // would then guard nothing while reporting green, and asserting only
        // that the file runs `cargo xtask ci scope` cannot see it.
        let (_, rest) = workflow
            .split_once("\n  scope:\n")
            .expect("live.yml has no scope job");
        let scope = rest
            .split_once("\n\n")
            .expect("the scope job runs to a blank line")
            .0;
        let published: Vec<String> = scope
            .lines()
            .skip_while(|line| line.trim_end() != "    outputs:")
            .skip(1)
            .take_while(|line| line.starts_with("      ") && !line.trim().is_empty())
            .filter(|line| !line.trim_start().starts_with('#'))
            .filter_map(|line| line.trim().split_once(':').map(|(name, _)| name.to_owned()))
            .collect();
        assert!(
            published.iter().any(|name| name == "script_oracle"),
            "the scope job does not publish `script_oracle`: {published:?}"
        );
        // Every name the file reads through `needs.scope.outputs.` is one the
        // scope job publishes, so the next job that reads a scope output cannot
        // repeat the shape.
        let mut read: Vec<String> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for line in workflow.lines() {
            let mut tail = line;
            while let Some(at) = tail.find("needs.scope.outputs.") {
                let after = &tail[at + "needs.scope.outputs.".len()..];
                let name: String = after
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !published.contains(&name) {
                    missing.push(name.clone());
                }
                read.push(name);
                tail = after;
            }
        }
        // Non-vacuity: the twelve live jobs and the gate read `docs_only` and
        // the compile job reads `script_oracle`, so a `read` that does not carry
        // both means the parse found nothing rather than that everything matched.
        // The floor is the exact count, one per work job plus the gate, so a job
        // that lost its guard drops it as well as a parse that found nothing.
        assert!(
            read.iter().filter(|name| *name == "docs_only").count() >= 13,
            "the parse found {} scope-output reads, not the dozen-odd the file carries",
            read.len()
        );
        assert!(
            read.iter().any(|name| name == "script_oracle"),
            "no job reads `script_oracle` from the scope job, so its mapping is untested"
        );
        assert!(
            missing.is_empty(),
            "live.yml reads scope outputs it never publishes: {missing:?}"
        );
    }

    #[test]
    fn documentation_only_paths_skip_the_live_run() {
        assert!(paths_are_docs_only("docs/TESTING.md\ndocs/LIVE.md\n"));
        assert!(paths_are_docs_only("crates/ferroan-region/README.md\n"));
        assert!(!paths_are_docs_only(""));
        assert!(!paths_are_docs_only("README.md\n"));
        assert!(!paths_are_docs_only("docs/REFERENCES.md\n"));
        assert!(paths_are_docs_only("docs/LIMITS.md\n"));
        assert!(!paths_are_docs_only("docs/limits/avatar.rows.md\n"));
        assert!(!paths_are_docs_only("notice/q256-tools-script-oracle.md\n"));
        assert!(!paths_are_docs_only(
            "docs/decisions/D-Q790-docs-one-file-per-entry.md\n"
        ));
        assert!(!paths_are_docs_only("docs/TESTING.md\nxtask/src/main.rs\n"));
        assert!(!paths_are_docs_only(
            "docs/TESTING.md\n.github/workflows/live.yml\n"
        ));
        // The three entry folders Q797 added are read by `fold-entries`.
        assert!(!paths_are_docs_only(
            "docs/architecture/entries/implemented/001-ferroan-types.md\n"
        ));
        assert!(!paths_are_docs_only(
            "docs/testing/entries/honest-status/001-x.md\n"
        ));
        assert!(!paths_are_docs_only(
            "tools/script-oracle/naming/001-bot.md\n"
        ));
    }

    #[test]
    fn the_fold_staleness_check_runs_when_a_document_or_the_producer_changes() {
        // Every document the fold writes, read from its own table.
        for doc in crate::fold::DOCS {
            assert!(paths_touch_a_folded_document(doc.path));
            assert!(paths_touch_a_folded_document(&format!(
                "x\ntext\n{}",
                doc.path
            )));
        }
        assert!(!paths_touch_a_folded_document(""));
        assert!(!paths_touch_a_folded_document("docs/LIMITS.md\n"));
        // An item pull request adds entry files and never touches a
        // generated section, so the check stays off for it (D-Q797).
        assert!(!needs_fold_check(Some(
            "docs/testing/entries/honest-status/069-x.md\n\
             tools/script-oracle/naming/084-y.md\n"
        )));
        assert!(needs_fold_check(Some("ARCHITECTURE.md\n")));
        assert!(needs_fold_check(Some("docs/TESTING.md\ndocs/LIMITS.md\n")));
        // The producer as well as the products (first-pass review of
        // dbd74b916a, check 4): a diff that changes the joins, the entry
        // ordering, the link re-relativisation or the refusals leaves every
        // document stale while touching none of them, so the check must run
        // on it. A rename's deletion side carries the old path, so moving
        // the file does not slip the gate either.
        assert!(needs_fold_check(Some("xtask/src/fold.rs\n")));
        assert!(needs_fold_check(Some(
            "docs/LIMITS.md\nxtask/src/fold.rs\n"
        )));
        assert!(paths_touch_the_fold_producer("xtask/src/fold.rs"));
        // The rest of the task folder cannot change what an entry folds to,
        // so it does not turn the check on: an item pull request that
        // registers its own task and adds its own entry file stays exempt.
        assert!(!needs_fold_check(Some("xtask/src/memory.rs\n")));
        assert!(!needs_fold_check(Some("xtask/src/main.rs\n")));
        assert!(!paths_touch_the_fold_producer("xtask/src/fold.rs.bak\n"));
        // A diff that could not be read runs the check rather than skipping
        // it on a guess.
        assert!(needs_fold_check(None));
    }

    #[test]
    fn the_fold_entry_folders_are_the_ones_the_scope_rule_names() {
        // The scope rule and the fold must agree on the folders, or a pull
        // request adding an entry file would be classified one way and
        // folded another.
        for doc in crate::fold::DOCS {
            assert!(
                PROGRAM_READ_FOLDERS.iter().any(|folder| {
                    let folder = folder.trim_end_matches('/');
                    doc.root == folder || doc.root.starts_with(&format!("{folder}/"))
                }),
                "{} is not a program-read folder",
                doc.root
            );
        }
    }

    #[test]
    fn a_push_or_a_schedule_is_not_documentation_only() {
        let paths = "docs/TESTING.md\n";
        let sha = "a".repeat(40);
        assert!(!documentation_only("push", &sha, Ok(paths)));
        assert!(!documentation_only("schedule", &sha, Ok(paths)));
        assert!(!documentation_only("workflow_dispatch", &sha, Ok(paths)));
        assert!(!documentation_only("pull_request", "", Ok(paths)));
        assert!(!documentation_only("pull_request", &sha, Err(())));
        assert!(documentation_only("pull_request", &sha, Ok(paths)));
    }

    #[test]
    fn a_merge_group_batch_is_classified_like_a_pull_request() {
        let paths = "docs/TESTING.md\n";
        let sha = "a".repeat(40);
        assert!(documentation_only("merge_group", &sha, Ok(paths)));
        assert!(!documentation_only("merge_group", "", Ok(paths)));
        assert!(!documentation_only("merge_group", &sha, Err(())));
        assert!(!documentation_only(
            "merge_group",
            &sha,
            Ok("docs/TESTING.md\nxtask/src/ci.rs\n")
        ));
    }

    #[test]
    fn the_live_gate_fails_when_any_parallel_job_fails() {
        let mut jobs = LIVE_JOBS.map(|name| (name, String::from("success")));
        assert!(evaluate("success", "false", &jobs).is_ok());
        for i in 0..jobs.len() {
            for bad in ["failure", "cancelled", "skipped"] {
                jobs[i].1 = bad.into();
                assert!(
                    evaluate("success", "false", &jobs).is_err(),
                    "{} {bad}",
                    jobs[i].0
                );
            }
            jobs[i].1 = "success".into();
        }
        let mut skipped = LIVE_JOBS.map(|name| (name, String::from("skipped")));
        assert!(evaluate("failure", "true", &skipped).is_err());
        assert!(evaluate("success", "true", &skipped).is_ok());
        skipped[0].1 = "success".into();
        assert!(evaluate("success", "true", &skipped).is_err());
    }

    #[test]
    fn the_pull_request_gate_passes_only_when_every_live_job_was_skipped() {
        let mut jobs = LIVE_JOBS.map(|name| (name, String::from("skipped")));
        assert!(evaluate_pull_request("success", &jobs).is_ok());
        // A scope job that did not succeed fails the quick path closed.
        assert!(evaluate_pull_request("failure", &jobs).is_err());
        assert!(evaluate_pull_request("skipped", &jobs).is_err());
        for i in 0..jobs.len() {
            for bad in ["success", "failure", "cancelled"] {
                jobs[i].1 = bad.into();
                assert!(
                    evaluate_pull_request("success", &jobs).is_err(),
                    "{} {bad}",
                    jobs[i].0
                );
            }
            jobs[i].1 = "skipped".into();
        }
    }

    #[test]
    fn the_gate_takes_the_quick_path_only_on_a_pull_request() {
        let skipped = LIVE_JOBS.map(|name| (name, String::from("skipped")));
        // The quick path: the scope job succeeded and every work job was
        // skipped. The strict path with a non-docs-only change would have
        // failed on the skipped jobs, so passing here proves the dispatch.
        assert!(evaluate_for_event("pull_request", "success", "false", &skipped).is_ok());
        // A scope that did not succeed fails the quick path closed.
        assert!(evaluate_for_event("pull_request", "failure", "false", &skipped).is_err());
        assert!(evaluate_for_event("pull_request", "skipped", "false", &skipped).is_err());
        // A work job that ran where it should have been skipped fails it: the
        // quick path accepts nothing but all skipped.
        let mut ran = skipped;
        for i in 0..ran.len() {
            ran[i].1 = String::from("success");
            assert!(
                evaluate_for_event("pull_request", "success", "false", &ran).is_err(),
                "{} ran",
                ran[i].0
            );
            ran[i].1 = String::from("skipped");
        }
    }

    #[test]
    fn the_gate_takes_the_strict_path_on_every_other_event() {
        let mut jobs = LIVE_JOBS.map(|name| (name, String::from("success")));
        // The empty string is what a missing EVENT_NAME arrives as: the
        // strict path, so a hand run fails closed instead of guessing the
        // quick path. The quick path would have failed on the running jobs.
        for event in ["merge_group", "push", "schedule", "workflow_dispatch", ""] {
            assert!(
                evaluate_for_event(event, "success", "false", &jobs).is_ok(),
                "{event}"
            );
            // A skipped work job fails the strict path when the change is not
            // documentation-only...
            jobs[0].1 = String::from("skipped");
            assert!(
                evaluate_for_event(event, "success", "false", &jobs).is_err(),
                "{event}"
            );
            // ...and on a documentation-only change the strict path expects
            // every work job skipped, so all skipped passes.
            let all_skipped = LIVE_JOBS.map(|name| (name, String::from("skipped")));
            assert!(
                evaluate_for_event(event, "success", "true", &all_skipped).is_ok(),
                "{event}"
            );
            jobs[0].1 = String::from("success");
            // A scope that did not succeed fails the strict path closed.
            assert!(
                evaluate_for_event(event, "failure", "false", &jobs).is_err(),
                "{event}"
            );
        }
    }

    #[test]
    fn the_required_gate_reads_each_result_and_the_services_blocks_are_disjoint() {
        let workflow = include_str!("../../.github/workflows/live.yml");
        let (_, gate) = workflow.split_once("\n  live:\n").unwrap();
        let needs = gate
            .lines()
            .find_map(|line| line.trim().strip_prefix("needs: [")?.strip_suffix(']'))
            .unwrap();
        let mut bases = std::collections::BTreeSet::new();
        for var in LIVE_JOBS {
            let job = var.to_ascii_lowercase();
            assert!(needs.split(", ").any(|needed| needed == job));
            assert!(gate.contains(&format!("{var}: ${{{{ needs.{job}.result }}}}")));
            if job.starts_with("services_") {
                let (_, rest) = workflow.split_once(&format!("\n  {job}:\n")).unwrap();
                let body = rest.split_once("\n\n").unwrap().0;
                assert!(body.contains("needs: scope"));
                let base: u16 = body
                    .lines()
                    .find_map(|line| {
                        line.trim()
                            .strip_prefix("FERROAN_LIVE_PORT_BASE: ")?
                            .trim_matches('"')
                            .parse()
                            .ok()
                    })
                    .unwrap();
                assert!((1024..=32736).contains(&base) && base.is_multiple_of(crate::ports::SPAN));
                assert!(bases.insert(base), "reused port base {base}");
            }
        }
    }

    /// The verify commands the region work must carry: the 34 Q591c gave to
    /// `scenarios_region`, the 18 Q591c gave to `scenarios_services`, and the
    /// 19 carries the region job took on after Q591c, so the region list is
    /// the 53 commands Q591d redistributed over `scenarios_archives`,
    /// `scenarios_terrain` and `scenarios_parcel`, in the old job's order.
    /// Q901 split `scenarios_parcel` into itself and `scenarios_scene`, so the
    /// union the list covers is now four jobs'; the list is the old region
    /// job's own 53 and moves with neither split.
    /// Each area must still carry every one of them — the assertion is
    /// coverage, not equality — so a new row adds its verify command to its
    /// area job and edits neither list, and only retiring a command edits
    /// them. That keeps this test from becoming the shared list every oracle
    /// pull request would conflict on (the script_oracle_digests.rs lesson)
    /// while still failing when a merge resolution or an edit drops a
    /// command. Q591d grew the region list from 34 to 53 because its brief
    /// names every command the old job ran: with the carries included, a
    /// dropped line fails here too instead of riding a merge. Q923 grew it
    /// from 53 to 54 with the older-materials cap's own oracle.
    const REGION_VERIFY_BASELINE: [&str; 54] = [
        "cargo xtask sound verify",
        "cargo xtask jolt substeps-verify",
        "cargo xtask jolt config-verify",
        "cargo xtask jolt file-verify",
        "cargo xtask jolt record-verify",
        "cargo xtask access verify",
        "cargo xtask permissions verify",
        "cargo xtask oar verify",
        "cargo xtask oar-owners verify",
        "cargo xtask creator-name verify",
        "cargo xtask skywater verify",
        "cargo xtask vector-render verify",
        "cargo xtask linkset-data verify",
        "cargo xtask oar-parcels verify",
        "cargo xtask parcel-props verify",
        "cargo xtask parcel-props-cap verify",
        "cargo xtask dwell verify",
        "cargo xtask parcel-divide verify",
        "cargo xtask parcel-join verify",
        "cargo xtask prim-count verify",
        "cargo xtask return verify",
        "cargo xtask autoreturn verify",
        "cargo xtask parcel-info verify",
        "cargo xtask parcel-select verify",
        "cargo xtask god-land verify",
        "cargo xtask land-buy verify",
        "cargo xtask access-list verify",
        "cargo xtask oar-assets verify",
        "cargo xtask oar-settings verify",
        "cargo xtask raw32 verify",
        "cargo xtask load-oar-options verify",
        "cargo xtask oar-save verify",
        "cargo xtask iar verify",
        "cargo xtask iar-save verify",
        "cargo xtask iar-save crosscheck",
        "cargo xtask terrain-member verify",
        "cargo xtask terrain-brush verify",
        "cargo xtask maptile verify",
        "cargo xtask terrain-image verify",
        "cargo xtask terrain-terragen verify",
        "cargo xtask llraw verify",
        "cargo xtask terrain-formats verify",
        "cargo xtask object-media verify",
        "cargo xtask wind verify",
        "cargo xtask region-write verify",
        "cargo xtask estate-access verify",
        "cargo xtask materials-cap verify",
        "cargo xtask map-refresh verify",
        "cargo xtask estate-delta verify",
        "cargo xtask sit-oracle verify",
        "cargo xtask sit-height verify",
        "cargo xtask sit-pose verify",
        "cargo xtask remote-admin verify",
        "cargo xtask dynamic-texture verify",
    ];
    const SERVICES_VERIFY_BASELINE: [&str; 18] = [
        "cargo xtask oracle verify",
        "cargo xtask schema verify",
        "cargo xtask config verify",
        "cargo xtask http verify",
        "cargo xtask http status-verify",
        "cargo xtask http auth-verify",
        "cargo xtask avatar appearance-verify",
        "cargo xtask avatar bakes-verify",
        "cargo xtask asset verify",
        "cargo xtask pin3 verify",
        "cargo xtask throttle verify",
        "cargo xtask viewer-bakes verify",
        "cargo xtask presence verify",
        "cargo xtask friends service-verify",
        "cargo xtask mutelist service-verify",
        "cargo xtask friends parse-verify",
        "cargo xtask xmlrpc verify",
        "cargo xtask offlineim parsers-verify",
    ];
    /// The 39 verify commands `scenarios_parcel` ran before Q901 cut it in
    /// two, in that job's own order, read off the workflow at `328e2cf0fc^`.
    /// The region baseline above is the *old region job's* 53 and names only
    /// 27 of these 39: the other 12 — `object-owners`, `temp-objects`,
    /// `set-home`, `parcel-ownership`, `parcel-freeze-eject`, `landmark`,
    /// `physics-sit`, `stand-pose`, `local-teleport`, `land-restriction`,
    /// `lure-acceptance` and `console-prompt` — were named by no list, so a
    /// merge resolution or an edit that dropped one of them from the parcel or
    /// the scene half passed both the presence check below and the gate that
    /// reads the jobs. Deleting any one of the 39 now fails this test. Coverage
    /// and not equality, as the region baseline is: a new command adds its own
    /// line to its own job and edits neither list, and only retiring one edits
    /// them. The haystack is the region family's four jobs and not the split's
    /// two, so a command a later item deliberately moves to another region job
    /// stays green here — what this names is the check still running exactly
    /// once somewhere, which is what a dropped line loses.
    const PARCEL_PRE_SPLIT_BASELINE: [&str; 39] = [
        "cargo xtask sound verify",
        "cargo xtask jolt substeps-verify",
        "cargo xtask jolt config-verify",
        "cargo xtask jolt file-verify",
        "cargo xtask jolt record-verify",
        "cargo xtask access verify",
        "cargo xtask permissions verify",
        "cargo xtask creator-name verify",
        "cargo xtask skywater verify",
        "cargo xtask linkset-data verify",
        "cargo xtask parcel-props verify",
        "cargo xtask object-owners verify",
        "cargo xtask parcel-props-cap verify",
        "cargo xtask dwell verify",
        "cargo xtask parcel-divide verify",
        "cargo xtask parcel-join verify",
        "cargo xtask prim-count verify",
        "cargo xtask return verify",
        "cargo xtask autoreturn verify",
        "cargo xtask temp-objects verify",
        "cargo xtask set-home verify",
        "cargo xtask parcel-info verify",
        "cargo xtask parcel-select verify",
        "cargo xtask parcel-ownership verify",
        "cargo xtask parcel-freeze-eject verify",
        "cargo xtask object-media verify",
        "cargo xtask wind verify",
        "cargo xtask landmark verify",
        "cargo xtask sit-oracle verify",
        "cargo xtask sit-height verify",
        "cargo xtask sit-pose verify",
        "cargo xtask physics-sit verify",
        "cargo xtask stand-pose verify",
        "cargo xtask local-teleport verify",
        "cargo xtask land-restriction verify",
        "cargo xtask lure-acceptance verify",
        "cargo xtask remote-admin verify",
        "cargo xtask console-prompt verify",
        "cargo xtask dynamic-texture verify",
    ];

    /// Q591c split the old single `scenarios` job into `scenarios_region`,
    /// `scenarios_services` and `scenarios_harness`, Q591d split
    /// `scenarios_region` into `scenarios_archives`, `scenarios_terrain` and
    /// `scenarios_parcel`, and Q901 split `scenarios_parcel` into itself and
    /// `scenarios_scene`. The splits must keep every check of the old job:
    /// each area job still covers the verify commands delivered to it (the
    /// three baselines above — the region baseline is the 53 commands the old
    /// region job ran, so no command can be dropped by the three-way split,
    /// and the pre-split parcel baseline is the 39 Q901's cut divided between
    /// its two halves, so no command can be dropped by that cut either),
    /// no `cargo xtask` command runs twice across the family, the two
    /// live-run steps and the CAPS polls stay together in the harness job in
    /// their original order, and each job keeps the scope dependency, the
    /// documentation-only guard and the pull-request guard Q793 added to it.
    /// The two pairs that share a build directory stay in one job and in order:
    /// the region baseline coverage fails if a member is dropped, the family-wide
    /// uniqueness fails if a command runs twice, and the per-job assertions below
    /// fail if a member moves to another region job or the pair runs out of
    /// order. Q901's split is why each half's block is cut at the job after it
    /// rather than at the end of the region: a block that ran to the end of the
    /// family would still hold the pair with a member sitting in the job beside
    /// it. The two halves are also asserted adjacent in the family's own order,
    /// which is what a resolution wedging another region job between them, or
    /// leaving a half's block running past its own job, would break. Adjacency
    /// is not order: a command carried across Q901's cut stays green here, and
    /// no assertion in this test reads the pre-split order that would have to be
    /// read to catch it.
    #[test]
    fn the_scenarios_split_keeps_every_check_exactly_once() {
        let workflow = include_str!("../../.github/workflows/live.yml");
        for job in [
            "scenarios_archives",
            "scenarios_terrain",
            "scenarios_parcel",
            "scenarios_scene",
            "scenarios_services",
            "scenarios_harness",
        ] {
            let (_, rest) = workflow
                .split_once(&format!("\n  {job}:\n"))
                .unwrap_or_else(|| panic!("job {job} is gone from live.yml"));
            let head = rest.split_once("\n\n").unwrap().0;
            assert!(head.contains("needs: scope"), "{job} lost its scope");
            // The guard is checked by the clauses it carries, not by the whole
            // `if:` line as it stood before the split. Q793 prefixed the
            // documentation-only clause with `github.event_name != 'pull_request'`
            // to keep a pull request from starting the full live harness, and
            // both clauses are things each area job must keep carrying: drop
            // the first and a pull request runs a live harness, drop the second
            // and a documentation-only batch does. Pinning the old spelling
            // would fail on every change to either clause, which is the shared
            // list this test exists to avoid becoming.
            assert!(
                head.contains("needs.scope.outputs.docs_only != 'true'"),
                "{job} lost its documentation-only guard"
            );
            assert!(
                head.contains("github.event_name != 'pull_request'"),
                "{job} lost Q793's pull-request guard, so a pull request would run it"
            );
            assert!(head.contains("timeout-minutes:"), "{job} has no limit");
        }
        let (_, rest) = workflow
            .split_once("\n  scenarios_archives:\n")
            .expect("the archives job is gone from live.yml");
        let (family, _) = rest.split_once("\n  ferrobot:\n").unwrap();
        let commands: Vec<&str> = family
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("cargo xtask "))
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        for command in &commands {
            assert!(
                seen.insert(*command),
                "the split runs {command} in more than one job"
            );
        }
        // The two pairs that share a build directory stay in one job and in
        // order. Membership in the region union and the family-wide uniqueness
        // above would both stay green if a member moved to another region job,
        // so each pair is pinned to its own job's command block and to its
        // relative order here: dropping a member fails the baseline below, a
        // command in two jobs fails the uniqueness above, and a member moved to
        // another job or the pair run out of order fails these two.
        let archives_block = family
            .split_once("\n  scenarios_terrain:\n")
            .expect("the terrain job is gone from the family")
            .0;
        let region_before_services = family
            .split_once("\n  scenarios_services:\n")
            .expect("the services job is gone from the family")
            .0;
        // Q901 cut `scenarios_parcel` in two, so each half ends where the next
        // job begins: this one at `scenarios_scene` and the scene half at
        // `scenarios_services`. A block that ran to the end of the region would
        // still hold the jolt pair with a member moved into the job beside it.
        let parcel_block = region_before_services
            .split_once("\n  scenarios_parcel:\n")
            .expect("the parcel job is gone from the family")
            .1
            .split_once("\n  scenarios_scene:\n")
            .expect("the scene job is gone from the family")
            .0;
        let scene_block = region_before_services
            .split_once("\n  scenarios_scene:\n")
            .expect("the scene job is gone from the family")
            .1;
        let archives_cmds: Vec<&str> = archives_block
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("cargo xtask "))
            .collect();
        let parcel_cmds: Vec<&str> = parcel_block
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("cargo xtask "))
            .collect();
        let scene_cmds: Vec<&str> = scene_block
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("cargo xtask "))
            .collect();
        let pair_first_then_second = |cmds: &[&str], first: &str, second: &str| -> bool {
            match (
                cmds.iter().position(|c| *c == first),
                cmds.iter().position(|c| *c == second),
            ) {
                (Some(i), Some(j)) => i < j,
                _ => false,
            }
        };
        assert!(
            pair_first_then_second(
                &archives_cmds,
                "cargo xtask iar-save verify",
                "cargo xtask iar-save crosscheck"
            ),
            "scenarios_archives must hold `iar-save verify` and `iar-save crosscheck`, the pair that shares one build directory, in this job and verify before crosscheck"
        );
        assert!(
            pair_first_then_second(
                &parcel_cmds,
                "cargo xtask jolt config-verify",
                "cargo xtask jolt file-verify"
            ),
            "scenarios_parcel must hold `jolt config-verify` and `jolt file-verify`, the pair that shares one build directory, in this job and config before file"
        );
        // The region area still carries every verify command the old region
        // job ran — now the union of the three Q591d jobs — and the services
        // job its own: a dropped line, a merge resolution that lost a side or
        // an edit that meant to move rather than delete, fails here.
        let (region_block, after_region) = family
            .split_once("\n  scenarios_services:\n")
            .unwrap_or_else(|| panic!("the services job is gone from the family"));
        let services_block = after_region
            .split_once("\n  scenarios_harness:\n")
            .unwrap_or_else(|| panic!("the harness job is gone from the family"))
            .0;
        let region_cmds: Vec<&str> = region_block
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("cargo xtask "))
            .collect();
        // The two halves are adjacent in the region's own order: no command of
        // another region job sits between the parcel job's last and the scene
        // job's first. Both blocks are contiguous slices of the file, so that
        // holds unless a resolution wedges a job between them or leaves a block
        // running past its own; a command moved across the cut is not caught
        // here, and nothing below reads the pre-split order.
        let last_parcel = region_cmds
            .iter()
            .rposition(|command| parcel_cmds.contains(command))
            .expect("the parcel job carries no command the region union names");
        let first_scene = region_cmds
            .iter()
            .position(|command| scene_cmds.contains(command))
            .expect("the scene job carries no command the region union names");
        assert_eq!(
            last_parcel + 1,
            first_scene,
            "Q901's split is not contiguous in the region order: the parcel job's last of them sits at {last_parcel} and the scene job's first at {first_scene}"
        );
        let services_cmds: Vec<&str> = services_block
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("cargo xtask "))
            .collect();
        for want in REGION_VERIFY_BASELINE {
            assert!(
                region_cmds.contains(&want),
                "the region jobs lost their baseline verify {want}"
            );
        }
        // The region baseline names 27 of the 39 commands the pre-split parcel
        // job ran, so the other 12 — `land-restriction` among them — were
        // covered by no list at all: a resolution that dropped one left its
        // check unrun with this test and the gate both green. Each is checked
        // against the same region union here.
        for want in PARCEL_PRE_SPLIT_BASELINE {
            assert!(
                region_cmds.contains(&want),
                "the split lost one of the 39 verify commands the pre-split parcel job ran: {want}"
            );
        }
        for want in SERVICES_VERIFY_BASELINE {
            assert!(
                services_cmds.contains(&want),
                "the services job lost its baseline verify {want}"
            );
        }
        // The harness job keeps the old job's two run steps whole, in order.
        let harness = {
            let (_, rest) = workflow.split_once("\n  scenarios_harness:\n").unwrap();
            rest.split_once("\n  ferrobot:\n").unwrap().0
        };
        let runs: Vec<&str> = harness
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("cargo xtask "))
            .collect();
        let expected = [
            "cargo xtask live build",
            "cargo xtask live record-twice",
            "cargo xtask live run all",
            "cargo xtask live run all grid",
            "cargo xtask live run neighbour grid",
            "cargo xtask live run uploads",
            "cargo xtask live run caps grid",
            "cargo xtask live run caps grid --region ferroan",
        ];
        let mut at = 0;
        for want in expected {
            let found = runs[at..]
                .iter()
                .position(|line| *line == want)
                .unwrap_or_else(|| panic!("the harness job lost {want}"));
            at += found + 1;
        }
    }

    #[test]
    fn sqlite_is_installed_only_when_it_is_missing() {
        assert_eq!(sqlite_install(true, true), Ok(SqliteInstall::Present));
        assert_eq!(sqlite_install(true, false), Ok(SqliteInstall::Present));
        assert_eq!(sqlite_install(false, true), Ok(SqliteInstall::Apt));
        assert_eq!(
            sqlite_install(false, false),
            Err("sqlite3 is not installed and apt-get is not available")
        );
    }

    #[test]
    fn db_clients_are_installed_only_when_one_is_missing() {
        assert_eq!(
            db_client_install(true, true, true),
            Ok(SqliteInstall::Present)
        );
        assert_eq!(
            db_client_install(true, true, false),
            Ok(SqliteInstall::Present)
        );
        assert_eq!(db_client_install(false, true, true), Ok(SqliteInstall::Apt));
        assert_eq!(db_client_install(true, false, true), Ok(SqliteInstall::Apt));
        assert_eq!(
            db_client_install(false, false, false),
            Err("mysql and psql are not both installed and apt-get is not available")
        );
    }

    #[test]
    fn the_checks_gate_passes_when_both_jobs_succeed() {
        assert!(evaluate_checks_gate("success", "false", "success", "success").is_ok());
    }

    #[test]
    fn the_checks_gate_fails_when_workspace_fails() {
        assert!(evaluate_checks_gate("success", "false", "failure", "success").is_err());
        assert!(evaluate_checks_gate("success", "false", "cancelled", "success").is_err());
    }

    #[test]
    fn the_checks_gate_fails_when_images_fails() {
        assert!(evaluate_checks_gate("success", "false", "success", "failure").is_err());
        assert!(evaluate_checks_gate("success", "false", "success", "cancelled").is_err());
    }

    #[test]
    fn the_checks_gate_passes_when_docs_only_and_images_skipped() {
        assert!(evaluate_checks_gate("success", "true", "success", "skipped").is_ok());
    }

    #[test]
    fn the_checks_gate_fails_when_docs_only_but_images_ran() {
        assert!(evaluate_checks_gate("success", "true", "success", "success").is_err());
    }

    #[test]
    fn the_checks_gate_fails_when_scope_fails() {
        assert!(evaluate_checks_gate("failure", "false", "success", "success").is_err());
        assert!(evaluate_checks_gate("cancelled", "false", "success", "success").is_err());
    }

    /// One job's body: its own lines, from its key up to the next key at the
    /// same indent. A comment line is not a key, so the comment a job carries
    /// stays inside it, and the last job's body runs to the end of the file.
    fn job_body(workflow: &str, job: &str) -> String {
        let marker = format!("\n  {job}:\n");
        let start = workflow
            .find(&marker)
            .unwrap_or_else(|| panic!("ci.yml has no {job} job"))
            + marker.len();
        let mut body = String::new();
        for line in workflow[start..].lines() {
            let is_key = match line.strip_prefix("  ") {
                Some(tail) => {
                    !tail.starts_with(' ') && !tail.starts_with('#') && tail.ends_with(':')
                }
                None => !line.is_empty(),
            };
            if is_key {
                break;
            }
            body.push_str(line);
            body.push('\n');
        }
        body
    }

    #[test]
    fn the_ci_workflow_gate_needs_both_jobs_and_no_other_job_carries_the_required_name() {
        let workflow = include_str!("../../.github/workflows/ci.yml");
        // Exactly one job carries the required name, and it is the gate.
        let named: Vec<&str> = workflow
            .lines()
            .filter(|line| line.trim() == "name: checks (ubuntu-latest)")
            .collect();
        assert_eq!(
            named.len(),
            1,
            "the required name must be carried by one job and no other: {named:?}"
        );
        let gate = job_body(workflow, "checks-gate");
        assert!(
            gate.contains("name: checks (ubuntu-latest)"),
            "the job carrying the required name is not the gate"
        );
        // The gate needs the scope job and both working jobs.
        let needs = gate
            .lines()
            .find_map(|line| line.trim().strip_prefix("needs: [")?.strip_suffix(']'))
            .expect("the gate job has no needs line");
        for job in ["scope", "checks-linux", "docker-build"] {
            assert!(
                needs.split(", ").any(|n| n == job),
                "the gate does not need {job}: {needs}"
            );
        }
        // It runs also when a part failed or was cancelled, and not for a
        // draft, which is the shape the live gate uses.
        assert!(
            gate.contains(
                "if: always() && (github.event_name != 'pull_request' || !github.event.pull_request.draft)"
            ),
            "the gate does not run when a part failed, or it runs for a draft"
        );
        // The images job needs no database service and builds the images.
        let images = job_body(workflow, "docker-build");
        assert!(
            !images.contains("services:"),
            "the images job declares a service"
        );
        assert!(
            images.contains("cargo xtask docker build"),
            "the images job does not build images"
        );
        // The workspace job no longer builds images, and keeps the two steps
        // that check the folded sections where the workspace check is.
        let workspace = job_body(workflow, "checks-linux");
        assert!(
            !workspace.contains("cargo xtask docker build"),
            "checks-linux still builds container images"
        );
        assert!(
            workspace.contains("cargo xtask fold-entries --check"),
            "the workspace job lost the fold staleness step"
        );
        assert!(
            workspace.contains("FERROAN_FOLD_REAL_TREE: ${{ steps.scope.outputs.folded }}"),
            "the workspace job lost the real-tree fold condition"
        );
    }
}
