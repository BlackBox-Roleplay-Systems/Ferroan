// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Build and run `tools/offlineim-oracle` against the pinned Tranquillity
//! checkout. Build output goes under `.scratch/`, never into the checkout.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const ARTIFACTS: &str = ".scratch/offlineim-oracle/artifacts";
const PROJECT: &str = "tools/offlineim-oracle/OfflineIMOracle.csproj";
const DLL: &str = "bin/OfflineIMOracle/release/OfflineIMOracle.dll";

/// The env var `run_cross` points a Rust test at the built oracle.
pub const ORACLE_ENV: &str = "FERROAN_OFFLINEIM_ORACLE";
/// The env var that lets a Rust test run the cross-read.
pub const CROSS_GATE: &str = "FERROAN_OFFLINEIM_CROSS";

/// Each backend, its fixture file, and the ADO variable it needs. SQLite needs
/// none: the oracle makes its own temporary file.
const MODES: [(&str, &str, Option<&str>); 3] = [
    ("service", "service.json", None),
    (
        "service-mysql",
        "service-mysql.json",
        Some("FERROAN_OFFLINEIM_ADO_MYSQL"),
    ),
    (
        "service-postgres",
        "service-postgres.json",
        Some("FERROAN_OFFLINEIM_ADO_POSTGRES"),
    ),
];

/// Record or check the pinned `POST /offlineim` replies and `im_offline` rows.
pub fn service(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let (dll, revision) = match build(&root) {
        Ok(result) => result,
        Err(code) => return code,
    };
    let port = match crate::ports::alloc(crate::ports::Slot::RobustPrivate) {
        Ok(port) => port,
        Err(error) => {
            eprintln!("offlineim: {error}");
            return ExitCode::FAILURE;
        }
    };
    let action = if writing { "generate" } else { "verify" };
    let fixtures = root.join("fixtures").join("offlineim");
    for &(mode, file, variable) in &MODES {
        if let Some(variable) = variable
            && env::var_os(variable).is_none()
        {
            println!("offlineim: {mode} HTTP oracle skipped ({variable} unset)");
            continue;
        }
        let status = crate::dotnet_ci::command("dotnet")
            .arg(&dll)
            .args([mode, action, &revision, &port.to_string()])
            .arg(fixtures.join(file))
            .status();
        if !matches!(status, Ok(status) if status.success()) {
            eprintln!("offlineim: {mode} HTTP oracle failed: {status:?}");
            return ExitCode::FAILURE;
        }
    }
    println!("offlineim: {action} passed against {revision}");
    ExitCode::SUCCESS
}

/// Record or check the pinned parsers the offline IM path calls on text from
/// outside: OpenMetaverse's UUID and Vector3, System.Guid, byte.Parse,
/// UInt32.Parse, bool.Parse and Utils.HexStringToBytes. No database and no port.
pub fn parsers(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let (dll, revision) = match build(&root) {
        Ok(result) => result,
        Err(code) => return code,
    };
    let action = if writing { "generate" } else { "verify" };
    let fixture = root.join("fixtures").join("offlineim").join("parsers.json");
    let status = crate::dotnet_ci::command("dotnet")
        .arg(&dll)
        .args(["parsers", action, &revision])
        .arg(&fixture)
        .status();
    if !matches!(status, Ok(status) if status.success()) {
        eprintln!("offlineim: parser oracle failed: {status:?}");
        return ExitCode::FAILURE;
    }
    println!("offlineim: parsers {action} against {revision}");
    ExitCode::SUCCESS
}

/// Rust writes `im_offline` rows and the pinned offline IM plugins read them,
/// then the reverse, on SQLite, MySQL and PostgreSQL. No HTTP.
pub fn cross() -> ExitCode {
    let root = crate::repo_root();
    let (dll, _) = match build(&root) {
        Ok(result) => result,
        Err(code) => return code,
    };
    let mut command = Command::new("cargo");
    command
        .current_dir(&root)
        .env(CROSS_GATE, "1")
        .env(ORACLE_ENV, &dll);
    command
        .env(
            "FERROAN_MYSQL_URL",
            "mysql://ferroan:ferroan@127.0.0.1:13306/ferroan?ssl-mode=disabled",
        )
        .env(
            "FERROAN_POSTGRES_URL",
            "postgres://ferroan:ferroan@127.0.0.1:15432/ferroan?sslmode=disable",
        )
        .env(
            "FERROAN_OFFLINEIM_ADO_MYSQL",
            "Server=127.0.0.1;Port=13306;Database=ferroan;User ID=ferroan;Password=ferroan;SslMode=None;Pooling=false",
        )
        .env(
            "FERROAN_OFFLINEIM_ADO_POSTGRES",
            "Server=127.0.0.1;Port=15432;Database=ferroan;User Id=ferroan;Password=ferroan;SSL Mode=Disable;Pooling=false",
        );
    command.args([
        "test",
        "-p",
        "ferroan-services",
        "--lib",
        "offlineim_plugins_cross_read",
        "--",
        "--nocapture",
    ]);
    println!("$ cargo test -p ferroan-services --lib offlineim_plugins_cross_read");
    match command.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => {
            eprintln!("offlineim: cross-read exited with {status}");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("offlineim: could not run cargo: {error}");
            ExitCode::FAILURE
        }
    }
}

fn build(root: &Path) -> Result<(PathBuf, String), ExitCode> {
    let reference =
        match crate::asset_oracle::reference_root().and_then(crate::oracle_reference::prepare) {
            Ok(path) => path,
            Err(error) => {
                eprintln!("offlineim: {error}");
                return Err(ExitCode::FAILURE);
            }
        };
    let revision = match crate::asset_oracle::pinned_and_checked(root, &reference) {
        Ok(revision) => revision,
        Err(error) => {
            eprintln!("offlineim: {error}");
            return Err(ExitCode::FAILURE);
        }
    };
    let artifacts = root.join(ARTIFACTS);
    if let Err(error) = fs::create_dir_all(&artifacts) {
        eprintln!(
            "offlineim: could not create {}: {error}",
            artifacts.display()
        );
        return Err(ExitCode::FAILURE);
    }
    let project = root.join(PROJECT);
    if !crate::asset_oracle::dotnet(
        "offlineim",
        root,
        &reference,
        &artifacts,
        &project,
        "build",
        false,
        &[],
    ) {
        return Err(crate::asset_oracle::fail_if_dirty("offlineim", &reference));
    }
    if !crate::asset_oracle::checkout_is_clean("offlineim", &reference) {
        return Err(ExitCode::FAILURE);
    }
    let dll = artifacts.join(DLL);
    if !dll.is_file() {
        eprintln!("offlineim: missing {}", dll.display());
        return Err(ExitCode::FAILURE);
    }
    Ok((dll, revision))
}
