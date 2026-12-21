// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The host gate's case list, the reader that answers it, and the fixture they
//! write: `cargo xtask grid host-names-generate` and
//! `cargo xtask grid host-names-verify`.
//!
//! `fixtures/grid/host-names.txt` is the recording `Uri.CheckHostName` made on
//! .NET 10.0.15, and `crates/ferroan-services/src/grid/host_name.rs` compares
//! the port against every row of it. This module is the program that
//! reproduces that file: [`cases`] enumerates the case list from the families
//! and rules the recording's own labels carry — padding and punctuation
//! characters between two letters, the literal host forms, the label-cutoff
//! repeats and the five single-code-point sweeps — hex-encodes each name and
//! hands the list to the reader in `tools/host-name-oracle`, which calls the
//! runtime's `Uri.CheckHostName` and writes the `RUNTIME`, `ENUM`, `HOST` and
//! `ROWS` lines. `generate` writes the fixture; `verify` regenerates and
//! compares byte for byte, so the file's runtime, its row count and every
//! answer are checked by a command and not by hand
//! ([D202](../../docs/DECISIONS.md), [found/Q29d.md](../../docs/found/Q29d.md)).
//!
//! The case list lives here and not beside `tools/grid-oracle` because that
//! SDK project compiles every `.cs` file next to its own `Program.cs`, and a
//! second entry point there would not build. The reader needs no reference
//! checkout: `CheckHostName` is BCL, and the answers belong to the runtime
//! that gives them, which is what the `RUNTIME` line records. The names are
//! hex-encoded into the case file because every attempt to type a non-ASCII
//! literal into a shell or an editor arrived corrupted; the Rust source below
//! keeps the same rule and spells them as `\u{...}` escapes.

use std::{fs, process::ExitCode};

/// Record or verify `fixtures/grid/host-names.txt`, the host gate's recording.
///
/// `generate` enumerates the case list, builds the reader and writes the file;
/// `verify` does the same and compares it byte for byte. Neither command needs
/// a reference checkout or a database: the reader is pure BCL over a case file
/// this module wrote in the same run.
pub fn run(writing: bool) -> ExitCode {
    let root = crate::repo_root();
    let scratch = root.join(".scratch").join("host-name-oracle");
    let artifacts = scratch.join("artifacts");
    for dir in [&scratch, &artifacts] {
        if let Err(error) = fs::create_dir_all(dir) {
            eprintln!("host-names: could not create {}: {error}", dir.display());
            return ExitCode::FAILURE;
        }
    }

    // The case list, one `<label> <hex>` line per case and no hex for the
    // empty name, the spelling the reader parses.
    let cases = cases();
    println!("host-names: {} cases enumerated", cases.len());
    let mut case_text = String::new();
    for (label, name) in &cases {
        case_text.push_str(label);
        if !name.is_empty() {
            let hex: String = name
                .as_bytes()
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect();
            case_text.push(' ');
            case_text.push_str(&hex);
        }
        case_text.push('\n');
    }
    let cases_path = scratch.join("cases.txt");
    if let Err(error) = fs::write(&cases_path, case_text) {
        eprintln!(
            "host-names: could not write {}: {error}",
            cases_path.display()
        );
        return ExitCode::FAILURE;
    }

    // Build the reader. It carries no `FerroanRef`: nothing of the reference
    // tree is in it, and the runtime it answers on is the one the fixture
    // names.
    let project = root
        .join("tools")
        .join("host-name-oracle")
        .join("HostNameOracle.csproj");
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
            eprintln!("host-names: the reader build exited with {status}");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("host-names: could not run dotnet: {error}");
            return ExitCode::FAILURE;
        }
    }

    let dll = artifacts
        .join("bin")
        .join("HostNameOracle")
        .join("release")
        .join("HostNameOracle.dll");
    if !dll.is_file() {
        eprintln!("host-names: missing {}", dll.display());
        return ExitCode::FAILURE;
    }

    let action = if writing { "generate" } else { "verify" };
    let fixture = root.join("fixtures").join("grid").join("host-names.txt");
    println!("$ dotnet {} {}", dll.display(), action);
    let status = crate::dotnet_ci::command("dotnet")
        .current_dir(&root)
        .arg(&dll)
        .arg(&cases_path)
        .arg(action)
        .arg(&fixture)
        .status();
    match status {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => {
            eprintln!("host-names: {action} exited with {status}");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("host-names: could not run the reader: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Every case the probe answers, in the order the recording carries them:
/// (label, name). The families are the recording's own — its labels name them
/// — and the literal host forms are the list the probe ran, read back off the
/// committed rows; the sweeps, the cutoffs, the padding and the punctuation
/// are built from code points and counts, not stored.
fn cases() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |label: &str, name: String| out.push((label.to_owned(), name));

    add("empty", String::new());

    // pad-*: one padding or control character between two letters.
    for (word, c) in [
        ("space", ' '),
        ("tab", '\t'),
        ("nl", '\n'),
        ("nul", '\0'),
        ("soh", '\u{1}'),
        ("del", '\u{7f}'),
    ] {
        add(&format!("pad-{word}"), format!("a{c}b"));
    }

    // char-*: one punctuation character between two letters, in the
    // probe's order; the last two are the space forms from both sides.
    for (word, c) in [
        ("plus", '+'),
        ("eq", '='),
        ("pct", '%'),
        ("dollar", '$'),
        ("bang", '!'),
        ("quote", '\''),
        ("lparen", '('),
        ("lbracket", '['),
        ("bslash", '\\'),
        ("rbrace", '}'),
        ("pipe", '|'),
        ("tilde", '~'),
        ("caret", '^'),
        ("backtick", '`'),
        ("semi", ';'),
        ("colon", ':'),
        ("comma", ','),
        ("lt", '<'),
        ("gt", '>'),
        ("quest", '?'),
        ("at", '@'),
        ("hash", '#'),
        ("amp", '&'),
        ("star", '*'),
        ("dquote", '"'),
        ("sp-a", ' '),
        ("a-sp", ' '),
    ] {
        add(&format!("char-{word}"), format!("a{c}b"));
    }

    add("lead-space", " a".to_owned());
    add("trail-space", "a ".to_owned());
    add("space-word", "a b".to_owned());

    // The leading-character rules: what may start a name.
    for (label, name) in [
        ("first-dash", "-"),
        ("first-dash2", "--"),
        ("first-dash-a", "-a"),
        ("first-us-a", "_a"),
        ("first-dash2-a", "--a"),
        ("first-us2-a", "__a"),
        ("first-dash-a-dot", "-a.b"),
        ("first-a-dot-us", "a._b"),
        ("first-a-dot-dash", "a.-b"),
        ("first-a-us-dot", "a_.b"),
        ("first-a-dash-dot", "a-.b"),
        ("first-a-dash2-b", "a--b"),
        ("first-a-us2-b", "a__b"),
        ("first-a-dot-b-dash-c", "a.b-c_d"),
        ("first-a1", "a1"),
        ("first-1a", "1a"),
        ("first-a-dash", "a-"),
        ("first-a-us", "a_"),
        ("first-a", "a"),
        ("first-A", "A"),
    ] {
        add(label, name.to_owned());
    }

    // The dot and label shapes.
    for (label, name) in [
        ("label-dot", "."),
        ("label-dot2", ".."),
        ("label-dot-ab", ".ab"),
        ("label-dot-1-2-3", ".1.2.3"),
        ("label-a-dot2-b", "a..b"),
        ("label-1-dot2-2-3", "1..2.3"),
        ("label-a-dot", "a."),
        ("label-ab-dot", "ab."),
        ("label-a-dot-b", "a.b"),
        ("label-a-b-c-d-e", "a.b.c.d.e"),
    ] {
        add(label, name.to_owned());
    }

    // The IPv4 forms; the DNS branch answers the non-canonical ones.
    for (label, name) in [
        ("ipv4-loopback", "127.0.0.1"),
        ("ipv4-max", "255.255.255.255"),
        ("ipv4-zero", "0.0.0.0"),
        ("ipv4-lead-zero", "01.2.3.4"),
        ("ipv4-lead-zero-2", "0.01.0.0"),
        ("ipv4-double-zero", "00.0.0.0"),
        ("ipv4-three", "1.2.3"),
        ("ipv4-two", "1.2"),
        ("ipv4-one", "1"),
        ("ipv4-zero-one", "0"),
        ("ipv4-last-wide", "1.2.300"),
        ("ipv4-mid-lead-zero", "1.02.3"),
        ("ipv4-trailing-dot", "1.2.3."),
        ("ipv4-hex-full", "0x7f000001"),
        ("ipv4-hex-full-upper", "0X7F000001"),
        ("ipv4-hex-each", "0x1.0x2.0x3.0x4"),
        ("ipv4-octal", "0177.0.0.1"),
        ("ipv4-octal-10", "010.0.0.1"),
        ("ipv4-hex-max", "0xFFFFFFFF"),
        ("ipv4-hex-three", "0x1.2.3"),
        ("ipv4-hex-two", "0x1.2"),
        ("ipv4-hex-one", "0x1"),
        ("ipv4-hex-only", "0x"),
        ("ipv4-hex-over", "0x100.0.0.1"),
        ("ipv4-over-255", "256.0.0.1"),
        ("ipv4-last-over", "1.2.3.256"),
        ("ipv4-five-parts", "1.2.3.4.5"),
        ("ipv4-five-ones", "1.1.1.1.1"),
    ] {
        add(label, name.to_owned());
    }

    // The well-formed DNS names.
    for (label, name) in [
        ("name-host-name", "host-name.example.com"),
        ("name-ace", "xn--80ak6aa92e"),
        ("name-ace-domain", "xn--bcher-kva.example"),
        ("name-ex-dash", "ex--ample.com"),
        ("name-localhost", "localhost"),
        ("name-localhost-upper", "LOCALHOST"),
        ("name-osgrid", "osgrid.org"),
        ("name-osgrid-dot", "osgrid.org."),
        ("name-osgrid-mixed", "OsGrid.ORG"),
        ("name-abc", "A.B.C"),
    ] {
        add(label, name.to_owned());
    }

    // The IPv6 forms, bracketed and not.
    for (label, name) in [
        ("ipv6-open", "[::1"),
        ("ipv6-close", "::1]"),
        ("ipv6-empty-brackets", "[]"),
        ("ipv6-letter", "[a]"),
        ("ipv6-bracketed", "[::1]"),
        ("ipv6-bracketed-zero", "[::]"),
        ("ipv6-compressed", "::1"),
        ("ipv6-zero", "::"),
        ("ipv6-scope-empty", "::1%"),
        ("ipv6-scope", "fe80::1%eth0"),
        ("ipv6-scope-bracketed", "[fe80::1%eth0]"),
        ("ipv6-eight", "1:2:3:4:5:6:7:8"),
        ("ipv6-eight-bracketed", "[1:2:3:4:5:6:7:8]"),
        ("ipv6-seven", "1:2:3:4:5:6:7"),
        ("ipv6-nine", "1:2:3:4:5:6:7:8:9"),
        ("ipv6-eight-trailing", "1:2:3:4:5:6:7:8 "),
        ("ipv6-bracketed-extra", "[1:2:3:4:5:6:7:8]extra"),
        ("ipv6-ipv4-tail", "::ffff:1.2.3.4"),
        ("ipv6-ipv4-tail-bracketed", "[::ffff:1.2.3.4]"),
        // The tail's two refusal branches, reached only through an IPv6
        // tail: an octet past 0xFF and a part with a leading zero. The two
        // canonical rows above record no refusal, so these record the
        // runtime's answers for the non-canonical tails.
        ("ipv6-ipv4-tail-octet-past-ff", "::ffff:256.1.1.1"),
        ("ipv6-ipv4-tail-leading-zero", "::ffff:01.2.3.4"),
        ("ipv6-ipv4-tail-bracketed-leading-zero", "[::ffff:01.2.3.4]"),
        // The last part carries no following dot, so the leading zero there
        // is refused by the part's own test and by nothing else: a mutation
        // that drops it would answer a host the runtime refuses, and only a
        // recorded row reaches that branch alone.
        ("ipv6-ipv4-tail-trailing-double-zero", "::ffff:1.2.3.00"),
    ] {
        add(label, name.to_owned());
    }

    // The international forms, each a code point the gate weighs.
    for (label, name) in [
        ("iri-e9-domain", "\u{e9}.example"),
        ("iri-c9-domain", "\u{c9}.example"),
        ("iri-a-e9", "a.\u{e9}"),
        ("iri-fc-nicode", "\u{fc}nicode"),
        ("iri-e1", "\u{e1}"),
        ("iri-a-combining", "a\u{301}b"),
        ("iri-combining-first", "\u{301}b"),
        ("iri-e9-dot-c9", "\u{e9}.\u{c9}"),
        ("iri-fullwidth-dots", "\u{ff11}.\u{ff12}.\u{ff13}"),
        ("iri-fullwidth-letters", "\u{ff41}\u{ff42}"),
        ("iri-ideographic-dot", "a\u{3002}b"),
        ("iri-halfwidth-dot", "a\u{ff61}b"),
        ("iri-fullwidth-stop", "a\u{ff0e}b"),
    ] {
        add(label, name.to_owned());
    }

    // The label cutoffs docs/found/Q29d.md's table names, one family
    // each at the last accepted and the first refused length, then the
    // mixed forms and the two-label and two-length rows.
    let e9 = "\u{e9}".to_string();
    let cyr = "\u{430}".to_string();
    let cjk = "\u{4e2d}".to_string();
    let mus = "\u{1d11e}".to_string();
    add("label-63", "a".repeat(63));
    add("label-64", "a".repeat(64));
    add("label-e9-59", e9.repeat(59));
    add("label-e9-60", e9.repeat(60));
    add("label-cyr-29", cyr.repeat(29));
    add("label-cyr-30", cyr.repeat(30));
    add("label-cjk-29", cjk.repeat(29));
    add("label-cjk-30", cjk.repeat(30));
    add("label-musical-14", mus.repeat(14));
    add("label-musical-15", mus.repeat(15));
    add(
        "label-mixed-e9-32-a-31",
        format!("{}{}", e9.repeat(32), "a".repeat(31)),
    );
    add(
        "label-mixed-a-31-e9-32",
        format!("{}{}", "a".repeat(31), e9.repeat(32)),
    );
    add("label-two-61", format!("ab.{}", "a".repeat(61)));
    add("label-two-62", format!("ab.{}", "a".repeat(62)));
    add(
        "label-63-dot-63",
        format!("{}.{}", "a".repeat(63), "b".repeat(63)),
    );
    add(
        "label-63-dot-64",
        format!("{}.{}", "a".repeat(63), "b".repeat(64)),
    );

    // The sweeps: one code point repeated past the first refusal, the
    // five families the cutoff table in docs/found/Q29d.md names.
    for n in 1..=70 {
        add(&format!("sweep-ascii-{n}"), "a".repeat(n));
    }
    for n in 1..=70 {
        add(&format!("sweep-latin-e9-{n}"), e9.repeat(n));
    }
    for n in 1..=70 {
        add(&format!("sweep-cyr-430-{n}"), cyr.repeat(n));
    }
    for n in 1..=70 {
        add(&format!("sweep-cjk-4e2d-{n}"), cjk.repeat(n));
    }
    for n in 1..=20 {
        add(&format!("sweep-musical-1d11e-{n}"), mus.repeat(n));
    }

    out
}
