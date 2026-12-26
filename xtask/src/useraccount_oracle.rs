// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Build and run `tools/useraccount-oracle` against the pinned Tranquillity
//! checkout. Build output goes under `.scratch/`, never into the checkout, and
//! the checkout itself is only read.
//!
//! The suite records the pinned `UserAccountService` creating one account over
//! the pinned `XInventoryService` and `AvatarService` on SQLite — the account
//! row, the folders, the items, the links, the appearance rows and the log lines
//! each case writes — into `fixtures/useraccount/service.json`. There is no port
//! argument and no listener: the account service is the subject and Robust
//! reaches it in process, so the suite calls `CreateUser` directly.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::asset_oracle::{
    checkout_is_clean, dotnet, fail_if_dirty, pinned_and_checked, reference_root,
};

const PROJECT: &str = "tools/useraccount-oracle/UserAccountOracle.csproj";
const ARTIFACTS: &str = ".scratch/useraccount-oracle/artifacts";
const DLL: &str = "bin/UserAccountOracle/release/UserAccountOracle.dll";

pub fn useraccount_service(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let reference = match reference_root().and_then(crate::oracle_reference::prepare) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("useraccount: {error}");
            return ExitCode::FAILURE;
        }
    };
    let revision = match pinned_and_checked(&root, &reference) {
        Ok(revision) => revision,
        Err(error) => {
            eprintln!("useraccount: {error}");
            return ExitCode::FAILURE;
        }
    };
    let artifacts = root.join(ARTIFACTS);
    if let Err(error) = fs::create_dir_all(&artifacts) {
        eprintln!(
            "useraccount: could not create {}: {error}",
            artifacts.display()
        );
        return ExitCode::FAILURE;
    }
    let project = root.join(PROJECT);
    if !dotnet(
        "useraccount",
        &root,
        &reference,
        &artifacts,
        &project,
        "build",
        false,
        &[],
    ) {
        return fail_if_dirty("useraccount", &reference);
    }
    if !checkout_is_clean("useraccount", &reference) {
        return ExitCode::FAILURE;
    }
    let dll = artifacts.join(DLL);
    if !dll.is_file() {
        eprintln!("useraccount: missing {}", dll.display());
        return ExitCode::FAILURE;
    }
    let action = if writing { "generate" } else { "verify" };
    let fixture: PathBuf = root
        .join("fixtures")
        .join("useraccount")
        .join("service.json");
    // The three stores start from the committed schema fixtures, so the pin's
    // stores read the tables the Rust side and the other oracles read. The
    // account, avatar, folder and item stores each keep one static connection
    // per closed generic instantiation (`SQLiteGenericTableHandler.cs` 50-51),
    // so each gets its own file here.
    let sqlite = root.join("fixtures").join("db").join("sqlite");
    let status = crate::dotnet_ci::command("dotnet")
        .arg(&dll)
        .env("FERROAN_USERACCOUNT_SQLITE_DIR", &sqlite)
        .args([action, &revision])
        .arg(&fixture)
        .status();
    if matches!(status, Ok(status) if status.success()) {
        ExitCode::SUCCESS
    } else {
        eprintln!("useraccount: service oracle failed: {status:?}");
        ExitCode::FAILURE
    }
}
