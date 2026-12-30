// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The foreign-write endpoint's case list, the reader that answers it, and the
//! fixture they write: `cargo xtask grid host-uri-generate` and
//! `cargo xtask grid host-uri-verify`.
//!
//! `fixtures/grid/host-uri.txt` is the recording the pinned `OSHHTPHost`
//! constructor made, and the two tests that read it — the row-by-row one in
//! `crates/ferroan-config/src/grid_info.rs` and the production-route one in
//! `crates/ferroan-region/src/profile_writes.rs` — compare the port against every
//! row of it. This module is the program that reproduces that file: [`cases`]
//! enumerates the case list, hex-encodes each arriving text and hands the list to
//! the reader in `tools/host-uri-oracle`, which runs `new OSHHTPHost(url)` at the
//! pin and writes the `RUNTIME`, `PIN`, `URI` and `ROWS` lines. `generate` writes
//! the fixture; `verify` regenerates and compares byte for byte, so the file's
//! runtime, its pin, its row count and every answer are checked by a command and
//! not by hand ([D202](../../docs/DECISIONS.md)).
//!
//! Unlike `host-names`, this reader needs the reference checkout: the answer is
//! the constructor's, not the BCL's alone, so [`crate::oracle_reference::prepare`]
//! checks the pin out under `.scratch/oracle-sources` and the build runs against
//! that clone and never against the read-only one. The texts are hex-encoded into
//! the case file for the reason `host_names.rs` names — every attempt to type a
//! non-ASCII literal into a shell or an editor arrived corrupted
//! ([found/Q29d.md](../../docs/found/Q29d.md)) — and the Rust source below keeps
//! the same rule and spells them as `\u{...}` escapes.

use std::{env, fs, path::PathBuf, process::ExitCode};

/// Record or verify `fixtures/grid/host-uri.txt`, the foreign endpoint's recording.
///
/// `generate` enumerates the case list, checks the pin out, builds the reader and
/// writes the file; `verify` does the same and compares it byte for byte.
pub fn run(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let reference = match reference_root().and_then(crate::oracle_reference::prepare) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("host-uri: {error}");
            return ExitCode::FAILURE;
        }
    };
    let revision = match pinned_revision(&root) {
        Ok(revision) => revision,
        Err(error) => {
            eprintln!("host-uri: {error}");
            return ExitCode::FAILURE;
        }
    };

    let scratch = root.join(".scratch").join("host-uri-oracle");
    let artifacts = scratch.join("artifacts");
    for dir in [&scratch, &artifacts] {
        if let Err(error) = fs::create_dir_all(dir) {
            eprintln!("host-uri: could not create {}: {error}", dir.display());
            return ExitCode::FAILURE;
        }
    }

    // The case list, one `<label> <hex>` line per case and no hex for the empty
    // text, the spelling the reader parses.
    let cases = cases();
    println!("host-uri: {} cases enumerated", cases.len());
    let mut case_text = String::new();
    for (label, text) in &cases {
        case_text.push_str(label);
        if !text.is_empty() {
            case_text.push(' ');
            let hex: String = text
                .as_bytes()
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect();
            case_text.push_str(&hex);
        }
        case_text.push('\n');
    }
    let cases_path = scratch.join("cases.txt");
    if let Err(error) = fs::write(&cases_path, case_text) {
        eprintln!(
            "host-uri: could not write {}: {error}",
            cases_path.display()
        );
        return ExitCode::FAILURE;
    }

    let project = root
        .join("tools")
        .join("host-uri-oracle")
        .join("HostUriOracle.csproj");
    if !dotnet(&root, &reference, &artifacts, &project, "build", false, &[]) {
        return ExitCode::FAILURE;
    }

    let action = if writing { "generate" } else { "verify" };
    let fixture = root.join("fixtures").join("grid").join("host-uri.txt");
    let program = vec![
        cases_path.display().to_string(),
        action.to_string(),
        fixture.display().to_string(),
        "--revision".to_string(),
        revision.clone(),
    ];
    if !dotnet(
        &root, &reference, &artifacts, &project, "run", true, &program,
    ) {
        return ExitCode::FAILURE;
    }
    println!("host-uri: {action} passed against {revision}");
    ExitCode::SUCCESS
}

/// The `OpenSim-Tranquillity` row's revision in `docs/REFERENCES.md`, which is
/// the pin the reader builds and the `PIN` line the fixture carries.
fn pinned_revision(root: &std::path::Path) -> Result<String, String> {
    let text = fs::read_to_string(root.join("docs/REFERENCES.md"))
        .map_err(|error| format!("could not read docs/REFERENCES.md: {error}"))?;
    crate::oracle::pinned_named(&text, "OpenSim-Tranquillity")
}

fn reference_root() -> Result<PathBuf, String> {
    match env::var("FERROAN_REF") {
        Ok(value) if !value.is_empty() => Ok(PathBuf::from(value)),
        Ok(_) | Err(_) => env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(|home| PathBuf::from(home).join("Git/reference"))
            .filter(|path| path.is_dir())
            .ok_or_else(|| {
                "set FERROAN_REF, or HOME / USERPROFILE, to find ~/Git/reference".to_string()
            }),
    }
}

fn dotnet(
    root: &std::path::Path,
    reference: &std::path::Path,
    artifacts: &std::path::Path,
    project: &std::path::Path,
    action: &str,
    no_build: bool,
    program_args: &[String],
) -> bool {
    let mut command = crate::dotnet_ci::command("dotnet");
    command.current_dir(root).arg(action);
    if action == "run" {
        command.arg("--project").arg(project);
    } else {
        command.arg(project);
    }
    command
        .arg("-c")
        .arg("Release")
        .arg("--verbosity")
        .arg("minimal")
        .arg(format!("-p:FerroanRef={}", reference.display()))
        .arg("-p:UseArtifactsOutput=true")
        .arg(format!("-p:ArtifactsPath={}", artifacts.display()))
        .arg("-p:GeneratePackageOnBuild=false")
        .arg("-p:ContinuousIntegrationBuild=true")
        .arg("-p:UseSharedCompilation=false")
        .arg(crate::dotnet_ci::CLOUD_BUILD_VERSION_VARS_OFF);
    if no_build {
        command.arg("--no-build");
    }
    if !program_args.is_empty() {
        command.arg("--");
        command.args(program_args);
    }
    let shown = project.strip_prefix(root).unwrap_or(project).display();
    if program_args.is_empty() {
        println!("$ dotnet {action} -c Release {shown}");
    } else {
        println!(
            "$ dotnet {action} -c Release {shown} -- {}",
            program_args.join(" ")
        );
    }
    match command.status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("host-uri: dotnet {action} exited with {status}");
            false
        }
        Err(error) => {
            eprintln!(
                "host-uri: could not run dotnet (the .NET SDK is required for this fixture): {error}"
            );
            false
        }
    }
}

/// Every case the reader answers, in the order the recording carries them:
/// (label, arriving text). The families are the ones the FIX and the divergence
/// measurement name — the reviewer's own text, the sigma contexts the final-sigma
/// rule is probed with, the code points .NET's invariant table carries no mapping for,
/// and the shapes the existing grammar tests already seat — and every text is
/// built from code points and escapes, never typed.
fn cases() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |label: &str, text: String| out.push((label.to_owned(), text));

    add("empty", String::new());

    // The reviewer's text: a foreign home grid whose label ends in a Greek
    // capital sigma before the hyphen. `ToLowerInvariant` answers U+03C3 there and
    // Rust's `str::to_lowercase` answered U+03C2, which moved the outbound name.
    add(
        "reviewer-final-sigma",
        "https://\u{0392}\u{039F}\u{039B}\u{039F}\u{03A3}-grid.example:8443/".to_owned(),
    );
    add(
        "reviewer-final-sigma-no-port",
        "https://\u{0392}\u{039F}\u{039B}\u{039F}\u{03A3}-grid.example/".to_owned(),
    );

    // The sigma family: the contexts the final-sigma rule is probed with, each in
    // the arriving text's own shape. The pin answers U+03C3 in all of them but
    // `final-sigma-literal`, whose arriving text is already U+03C2 and which it
    // leaves. `str::to_lowercase` answers the pin on all nine, so these rows are
    // the agreements `the_two_casings_differ_on_these_rows` in
    // `crates/ferroan-config/src/grid_info.rs` measures the differing twenty-three
    // against, and one of them — `sigma-hyphen-alpha` — is a capital sigma in
    // front of the same hyphen the reviewer's label has.
    for (label, text) in [
        ("sigma-word-final", "https://\u{0391}\u{03A3}.example/"),
        ("sigma-alone", "https://\u{03A3}.example/"),
        ("sigma-sigma", "https://\u{03A3}\u{03A3}.example/"),
        ("alpha-sigma", "https://\u{03B1}\u{03A3}.example/"),
        ("sigma-hyphen-alpha", "https://\u{03A3}-\u{03B1}.example/"),
        ("sigma-dot-alpha", "https://\u{03A3}.\u{03B1}.example/"),
        ("sigma-space-alpha", "https://\u{03A3} \u{03B1}.example/"),
        ("final-sigma-literal", "https://\u{03C2}.example/"),
        (
            "odysseus",
            "https://\u{039f}\u{0394}\u{03a5}\u{03A3}\u{03A3}\u{0395}\u{03A5}\u{03A3}.example/",
        ),
    ] {
        add(label, text.to_owned());
    }

    // The twenty-one code points .NET 10.0.15's invariant table carries no
    // lowercase mapping for: `ToLowerInvariant` returns each unchanged where Rust
    // lowercases it. The sweep the oracle's README names measured all of them and
    // no others; each is a row here so the port's table is checked against the
    // runtime and not against the sweep's report.
    for (label, c) in [
        ("gap-0130", '\u{0130}'),
        ("gap-a7dd", '\u{a7dd}'),
        ("gap-a7e2", '\u{a7e2}'),
        ("gap-ab6c", '\u{ab6c}'),
        ("gap-ab6d", '\u{ab6d}'),
        ("gap-1df40", '\u{1df40}'),
        ("gap-1df48", '\u{1df48}'),
        ("gap-1df4a", '\u{1df4a}'),
        ("gap-1df4d", '\u{1df4d}'),
        ("gap-1df51", '\u{1df51}'),
        ("gap-1df68", '\u{1df68}'),
        ("gap-1df6a", '\u{1df6a}'),
        ("gap-1df6c", '\u{1df6c}'),
        ("gap-1df6e", '\u{1df6e}'),
        ("gap-1df72", '\u{1df72}'),
        ("gap-1df74", '\u{1df74}'),
        ("gap-1df76", '\u{1df76}'),
        ("gap-1df78", '\u{1df78}'),
        ("gap-1df7a", '\u{1df7a}'),
        ("gap-1df7c", '\u{1df7c}'),
        ("gap-1df7e", '\u{1df7e}'),
    ] {
        add(label, format!("https://{c}.example:8443/"));
    }

    // The shapes the grammar already answers, so the recording carries a refusal
    // and an acceptance beside each other and the casing change cannot be read as
    // having moved either.
    for (label, text) in [
        ("ascii-upper", "HTTP://LOCALHOST:8080/"),
        ("mixed-case", "https://Home.Invalid:8081/"),
        ("no-scheme", "Home.Invalid:8081/"),
        ("default-port", "http://home.invalid/"),
        ("osgrid-dot", "https://osgrid.org.:8443/"),
        ("e-acute-label", "https://b\u{fc}cher.example:8443/"),
        ("ace-label", "https://xn--bcher-kva.example/"),
        ("with-path", "http://home.invalid:8001/grid/rpc"),
        ("space-in-host", "http://ho st:8001/"),
        ("port-over-range", "http://home.invalid:99999/"),
        ("port-not-a-number", "http://home.invalid:abc/"),
        ("scheme-only", "http"),
        ("four-letter-http", "https://"),
    ] {
        add(label, text.to_owned());
    }

    out
}
