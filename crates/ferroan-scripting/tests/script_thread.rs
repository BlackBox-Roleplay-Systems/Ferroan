// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;

use ferroan_scripting::{ScriptThread, THREAD_NAME};

#[test]
fn script_thread_starts_and_joins() {
    let mut thread = ScriptThread::start().unwrap();
    assert_eq!(thread.name(), THREAD_NAME);
    assert!(!thread.finished());
    thread.stop().unwrap();
    assert!(thread.finished());
    thread.stop().unwrap();
}

#[test]
fn crate_is_a_member_and_does_not_vendor_the_engine() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(manifest.join("build.rs").is_file());
    let own = fs::read_to_string(manifest.join("Cargo.toml")).unwrap();
    let own_lower = own.to_ascii_lowercase();
    assert!(!own_lower.contains("slua"));
    assert!(!own_lower.contains("lua"));
    assert!(!own.contains("cc "));
    assert!(!own.contains("cc="));
    assert!(own.contains("unsafe_code = \"deny\""));

    let workspace = manifest.join("../../Cargo.toml");
    let workspace_text = fs::read_to_string(&workspace).unwrap();
    assert!(workspace_text.contains("unsafe_code = \"forbid\""));
    assert!(workspace_text.contains("\"crates/ferroan-scripting\""));

    // The engine is linked by the crates that need it at run time: the
    // region frame owns the script thread (P4.17), the region crate
    // implements the engine's URL host bridge (P4.F3.9, Q373 — the four URL
    // calls reach the region's URL module through the `UrlHost` trait, and
    // the region binary already links the engine through the frame, so the
    // dependency names the trait and adds no second native linkage), and
    // `tools/script-link` proves a downstream binary links. The client
    // library names it in production for the chat wiring
    // (`deliver_script_say` takes a chat type from it and hands the line to the
    // frame's say door; the frame, not the client, runs the region's one listen
    // store over that line, on the frame's own thread, P4.7 and Q836), and the
    // region's start-say delivery calls that function. Cargo resolves
    // target-specific, renamed, workspace and table-form declarations before it
    // reports the package name and kind.
    let metadata = std::process::Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--locked", "--format-version", "1"])
        .current_dir(manifest)
        .output()
        .unwrap();
    assert!(
        metadata.status.success(),
        "{}",
        String::from_utf8_lossy(&metadata.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&metadata.stdout).unwrap();
    let linkers = [
        "ferroan-scene",
        "ferroan-script-link",
        "ferroan-client",
        "ferroan-region",
    ];
    let mut link_tool = false;
    let mut client_tests = false;
    for package in metadata["packages"].as_array().unwrap() {
        let name = package["name"].as_str().unwrap();
        for dep in package["dependencies"].as_array().unwrap() {
            if dep["name"] != "ferroan-scripting" {
                continue;
            }
            let dev = dep["kind"] == "dev";
            if name == "ferroan-script-link" && !dev {
                link_tool = true;
            }
            if name == "ferroan-client" {
                client_tests = true;
            }
            assert!(
                dev || linkers.contains(&name),
                "{name} has a production dependency on ferroan-scripting"
            );
        }
    }
    assert!(
        link_tool,
        "tools/script-link must depend on ferroan-scripting"
    );
    assert!(
        client_tests,
        "ferroan-client's tests run the default script through ferroan-scripting"
    );
}
