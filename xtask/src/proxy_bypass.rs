// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The proxy route's .NET probe and the recording it writes:
//! `cargo xtask proxy-bypass-oracle generate` and
//! `cargo xtask proxy-bypass-oracle verify`.
//!
//! `fixtures/proxy-bypass/bypass.txt` is what .NET 10.0.15 answered for the
//! operator's `[Startup] HttpProxy` route and its `[Startup] HttpProxyExceptions`
//! bypass list, in 81 `System.Net.WebProxy` rows
//! `crates/ferroan-outbound/src/proxy.rs` compares its own route against, and
//! what `SocketsHttpHandler` reports when the pin's connect callback throws, in
//! three `CONNECT` rows `crates/ferroan-region/tests/script_outbound_door.rs`
//! compares its connect sentence against. The case list lives in the reader
//! beside it (`tools/proxy-bypass-oracle/Program.cs`) and not here, because
//! every case is an ASCII literal the probe states next to the answer it
//! measures; this module is the build and the run, and nothing else. `generate`
//! writes the fixture, `verify` regenerates it in memory and compares byte for
//! byte, so the file's runtime, its row count and every answer are checked by a
//! command and not by hand.
//!
//! The reader needs no reference checkout and no database: `WebProxy`, `Uri`,
//! `Regex` and `SocketsHttpHandler` are BCL, and the answers belong to the
//! runtime that gives them, which is what the `RUNTIME` line records and what
//! the crates' tests read. The probe opens no socket and resolves no name, the
//! `CONNECT` rows included: their callback throws before the handler connects,
//! the handler sets `UseProxy = false` as the pin does when no proxy is
//! configured (`HttpRequestModule.cs` 158-159), and the endpoint .NET appends
//! comes out of the request's own URI, so the run is the same on a machine with
//! no network and on one exporting `http_proxy`. Build output goes under
//! `.scratch/proxy-bypass-oracle/artifacts`, never into the checkout.

use std::{fs, process::ExitCode};

/// Record or verify `fixtures/proxy-bypass/bypass.txt`, the proxy route's
/// recording.
///
/// `generate` builds the reader and writes the file; `verify` does the same and
/// compares it byte for byte. Neither command needs a reference checkout or a
/// database.
pub fn run(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let scratch = root.join(".scratch").join("proxy-bypass-oracle");
    let artifacts = scratch.join("artifacts");
    for dir in [&scratch, &artifacts] {
        if let Err(error) = fs::create_dir_all(dir) {
            eprintln!("proxy-bypass: could not create {}: {error}", dir.display());
            return ExitCode::FAILURE;
        }
    }

    // Build the reader. It carries no `FerroanRef`: nothing of the reference
    // tree is in it, and the runtime it answers on is the one the fixture names.
    let project = root
        .join("tools")
        .join("proxy-bypass-oracle")
        .join("ProxyBypassOracle.csproj");
    let shown = project.strip_prefix(&root).unwrap_or(&project).display();
    println!("$ dotnet build -c Release {shown}");
    let mut build = crate::dotnet_ci::command("dotnet");
    build
        .current_dir(&root)
        .arg("build")
        .arg(&project)
        .arg("-c")
        .arg("Release")
        .arg("--verbosity")
        .arg("minimal")
        .arg("-p:UseArtifactsOutput=true")
        .arg(format!("-p:ArtifactsPath={}", artifacts.display()))
        .arg("-p:GeneratePackageOnBuild=false")
        .arg("-p:ContinuousIntegrationBuild=true")
        .arg("-p:UseSharedCompilation=false")
        .arg(crate::dotnet_ci::CLOUD_BUILD_VERSION_VARS_OFF);
    match build.status() {
        Ok(status) if status.success() => {}
        Ok(status) => {
            eprintln!("proxy-bypass: the reader build exited with {status}");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("proxy-bypass: could not run dotnet: {error}");
            return ExitCode::FAILURE;
        }
    }

    let dll = artifacts
        .join("bin")
        .join("ProxyBypassOracle")
        .join("release")
        .join("ProxyBypassOracle.dll");
    if !dll.is_file() {
        eprintln!("proxy-bypass: missing {}", dll.display());
        return ExitCode::FAILURE;
    }

    let action = if writing { "generate" } else { "verify" };
    let fixture = root
        .join("fixtures")
        .join("proxy-bypass")
        .join("bypass.txt");
    println!("$ dotnet {} {action}", dll.display());
    match crate::dotnet_ci::command("dotnet")
        .current_dir(&root)
        .arg(&dll)
        .arg(action)
        .arg(&fixture)
        .status()
    {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => {
            eprintln!("proxy-bypass: {action} exited with {status}");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("proxy-bypass: could not run the reader: {error}");
            ExitCode::FAILURE
        }
    }
}
