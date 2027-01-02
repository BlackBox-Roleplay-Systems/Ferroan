// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The remote-admin suite's verify leg: the fixture oracle re-runs its
//! recording against the pinned checkout, then the Rust replay runs with
//! `FERROAN_REMOTE_ADMIN_ORACLE` pointing at the oracle's artifacts — the
//! direction-A tests load the heightmap and XML documents Ferroan wrote with
//! the pin itself, and one of them reads a sparse heightmap file's taints off
//! the channel the pin installed. A standalone `cargo test` without the
//! variable skips those readings with a note; the verify leg fails when the
//! artifacts directory is missing.

use std::process::ExitCode;

/// Verify the recording, then replay it with the pin's own reading.
pub fn verify() -> ExitCode {
    let root = crate::repo_root();
    let code = crate::fixture_oracle::run(
        "remote-admin",
        "RemoteAdminOracle.csproj",
        &root.join("fixtures/remote-admin"),
        "verify",
    );
    if code != ExitCode::SUCCESS {
        return code;
    }
    let artifacts = root.join(".scratch/remote-admin-oracle/artifacts");
    if !artifacts.is_dir() {
        eprintln!("remote-admin: {} does not exist", artifacts.display());
        return ExitCode::FAILURE;
    }
    let mut command = crate::live::nested_cargo_build();
    command
        .current_dir(&root)
        .env("FERROAN_REMOTE_ADMIN_ORACLE", &artifacts);
    command.args([
        "test",
        "-p",
        "ferroan-region",
        "--test",
        "xml_heightmap",
        "--",
        "--nocapture",
    ]);
    println!("$ cargo test -p ferroan-region --test xml_heightmap");
    match command.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => {
            eprintln!("remote-admin: the replay exited with {status}");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("remote-admin: could not run cargo: {error}");
            ExitCode::FAILURE
        }
    }
}
