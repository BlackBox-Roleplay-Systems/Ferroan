// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask iar-save crosscheck`: the cross-direction half of the IAR save
//! row's closing clause, "Pin9 loads the archive Ferroan wrote".
//!
//! `iar-save generate` and `verify` record the pin loading the archive the pin
//! itself wrote, which says nothing about Ferroan's bytes. This command runs the
//! three phases the clause needs in order. The first runs
//! `ferroan-scene`'s crosscheck test with `FERROAN_IAR_SAVE_ARCHIVES` set, so it
//! saves every case of the fixture that saved an archive and leaves the gzip
//! containers and a `manifest.json` in `.scratch/iar-save-crosscheck`. The second
//! rebuilds `tools/iar-save-oracle` and runs its `crosscheck` action, which loads
//! every archive in that directory through the pinned `load iar` into a second
//! user's tree and writes the tree it placed to `loaded.json`. The third runs the
//! same test with `FERROAN_IAR_SAVE_LOADED` set, so it compares that record with
//! the round trip the fixture recorded for the same case: the thrown exception,
//! the loaded event, every log line, and the placed tree with its minted ids
//! folded.
//!
//! The gzip container is the one part of an archive that is not byte-comparable
//! between the two implementations, and this command does not claim it is. What
//! it claims is that the pin's own `GZipStream`, `TarArchiveReader` and
//! `InventoryArchiverModule` read what Ferroan wrote and place the same tree the
//! pin places from its own archive.
//!
//! This command is not part of `cargo xtask check`. It builds the oracle and runs
//! a nested `cargo test`, so it needs the .NET SDK and a task-owned clone of the
//! pin; `.github/workflows/live.yml` runs it beside `cargo xtask iar-save verify`,
//! in the step that runs every other oracle verify.

use std::fs;
use std::path::Path;
use std::process::{ExitCode, Stdio};

const LABEL: &str = "iar-save crosscheck";
/// Where the port's archives and the pin's record both live.
const SCRATCH: &str = ".scratch/iar-save-crosscheck";
/// The file the oracle writes the placed trees into.
const LOADED: &str = "loaded.json";
/// The port's own test, which does the writing and the comparing.
const TEST: &str = "iar::save_crosscheck::the_pin_loads_the_archive_ferroan_wrote";
/// The two environment variables that pick which half of it runs.
const ARCHIVES_ENV: &str = "FERROAN_IAR_SAVE_ARCHIVES";
const LOADED_ENV: &str = "FERROAN_IAR_SAVE_LOADED";

pub fn crosscheck() -> ExitCode {
    let root = crate::repo_root();
    let dir = root.join(SCRATCH);
    if dir.exists()
        && let Err(error) = fs::remove_dir_all(&dir)
    {
        eprintln!("{LABEL}: could not clear {}: {error}", dir.display());
        return ExitCode::FAILURE;
    }
    if let Err(error) = fs::create_dir_all(&dir) {
        eprintln!("{LABEL}: could not create {}: {error}", dir.display());
        return ExitCode::FAILURE;
    }
    if !run_port(&root, &dir, None) {
        return ExitCode::FAILURE;
    }
    let loaded = dir.join(LOADED);
    let args = vec![
        "crosscheck".to_owned(),
        dir.display().to_string(),
        loaded.display().to_string(),
    ];
    if crate::access_oracle::run_action("iar-save", "IarSaveOracle", &args) != ExitCode::SUCCESS {
        eprintln!("{LABEL}: the pinned loader did not finish");
        return ExitCode::FAILURE;
    }
    if !run_port(&root, &dir, Some(&loaded)) {
        return ExitCode::FAILURE;
    }
    println!("{LABEL}: the pin places the same tree from the archive Ferroan wrote");
    ExitCode::SUCCESS
}

/// Run the port's crosscheck test for one half. `loaded` is `None` for the
/// writer half and the record's path for the compare half; the other variable is
/// removed either way, so a stale export in the environment cannot turn one half
/// into the other.
fn run_port(root: &Path, dir: &Path, loaded: Option<&Path>) -> bool {
    let mut command = crate::live::nested_cargo_build();
    command
        .current_dir(root)
        .env(ARCHIVES_ENV, dir)
        .env_remove(LOADED_ENV)
        .args([
            "test",
            "-p",
            "ferroan-scene",
            "--lib",
            "--",
            TEST,
            "--exact",
            "--nocapture",
        ]);
    if let Some(loaded) = loaded {
        command.env(LOADED_ENV, loaded);
    }
    println!(
        "$ {}cargo test -p ferroan-scene --lib -- {} --exact",
        loaded.map(|_| "(compare) ").unwrap_or("(write) "),
        TEST
    );
    match command
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
    {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("{LABEL}: the port exited with {status}");
            false
        }
        Err(error) => {
            eprintln!("{LABEL}: could not run cargo: {error}");
            false
        }
    }
}
