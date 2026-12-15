// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The cross-direction check the row's closing clause asks for: "Pin9 loads the
//! archive Ferroan wrote".
//!
//! The fixture's recorded round trip is the pin loading the pin's own archive, so
//! it proves the archive loads and nothing about Ferroan's bytes. This test runs
//! the two halves in the order the clause needs. The writer half takes every case
//! of `fixtures/iar-save/save.json` that saved an archive, runs the whole
//! `save iar` line through [`save_iar_command`] over the case's seeded tree, and
//! writes the gzip container the port produced under the file name the pin's own
//! parse gave that case, plus a `manifest.json` naming each case and its file.
//! `cargo xtask iar-save crosscheck` then hands that directory to
//! `tools/iar-save-oracle`, whose `crosscheck` action loads every archive through
//! the pinned `load iar` into a second user's tree and records the tree it places.
//! The compare half reads that record and checks it against the round trip the
//! fixture recorded for the same case: the thrown exception, the loaded event,
//! every log line, and the placed tree.
//!
//! The tree's placements are minted by the pin's `AddItem` and `AddFolder`, so
//! the oracle folds them on the way out: a seeded id stays literal and a minted
//! one reads `<uuid:N>` in first-appearance order, on both sides, which is what
//! makes the record reproducible run to run. The comparison is therefore literal
//! and the values a placed row carries — asset id, group id, creator id, the
//! permissions and the flags the archive wrote — compare as written, so a wrong
//! `AssetID` fails here rather than folding away.
//!
//! The container is the one part of the archive that is not byte-comparable: the
//! pin writes it with `GZipStream` and Ferroan with `flate2`, and the two differ
//! in their deflate choices. What is compared is that the pin's own `GZipStream`
//! and `TarArchiveReader` read what Ferroan wrote and place the same tree, which
//! is the clause's claim and not a claim about the wrapper's bytes.
//!
//! Two environment variables drive the test and `cargo xtask iar-save crosscheck`
//! sets both in turn, so an ordinary `cargo test` run does the writer half only.
//! `FERROAN_IAR_SAVE_ARCHIVES` names the directory to write into; with it unset
//! the writer runs into a temporary directory of its own process — keyed on the
//! process id and removed on drop, so two concurrent test runs on one host cannot
//! clear each other's archives — and stops, which still exercises the half every
//! mutation of it has to break. `FERROAN_IAR_SAVE_LOADED` names the
//! record the oracle wrote and turns the run into the compare half.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::{Value, json};

use super::save_console::{SaveIarParse, parse_save_iar};
use super::save_iar_command;
use super::save_replay::{argv, fixture, seed};

/// The writer half's environment variable: the directory to write into.
const ARCHIVES: &str = "FERROAN_IAR_SAVE_ARCHIVES";
/// The compare half's: the record the pinned loader wrote.
const LOADED: &str = "FERROAN_IAR_SAVE_LOADED";

/// The directory the writer half writes its archives into, and whether this test
/// owns it.
///
/// `cargo xtask iar-save crosscheck` names the directory with [`ARCHIVES`] and
/// runs the compare half against it afterwards, so that one outlives the test and
/// is never removed here. The fallback exists only for an ordinary `cargo test`
/// or `cargo xtask check` run, where nothing reads it, and it is keyed on the
/// process id: under one fixed name in the shared temp directory, two concurrent
/// `ferroan-scene` test runs on one host — the normal state of this repository's
/// build machines, several lanes building at once — clear and recreate each
/// other's directory between the `remove_dir_all` and the writes, and one of them
/// then fails for a reason unrelated to the code. `save.rs`'s test module already
/// keys its `Scratch` directory on the process id and removes it on drop; this is
/// the same rule for the one directory this test falls back to, armed only when
/// the test owns it, so a panic leaves nothing behind either.
struct WriterDir {
    path: PathBuf,
    owned: bool,
}

impl WriterDir {
    fn open() -> Self {
        // The task's directory when it set one and must keep it, and a
        // per-process temporary directory when it did not.
        let (path, owned) = match std::env::var_os(ARCHIVES) {
            Some(dir) => (PathBuf::from(dir), false),
            None => (
                std::env::temp_dir().join(format!(
                    "ferroan-iar-save-crosscheck-{}",
                    std::process::id()
                )),
                true,
            ),
        };
        // Cleared either way, as before: the writer half writes the whole set
        // from scratch, so an archive left by an earlier fixture would otherwise
        // sit beside the ones this run wrote in the task's directory.
        if path.exists() {
            std::fs::remove_dir_all(&path)
                .unwrap_or_else(|error| panic!("cannot clear {}: {error}", path.display()));
        }
        std::fs::create_dir_all(&path)
            .unwrap_or_else(|error| panic!("cannot create {}: {error}", path.display()));
        WriterDir { path, owned }
    }
}

impl Drop for WriterDir {
    fn drop(&mut self) {
        if self.owned {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

#[test]
fn the_pin_loads_the_archive_ferroan_wrote() {
    let Some(loaded) = std::env::var_os(LOADED) else {
        // The writer half. `cargo xtask iar-save crosscheck` sets both variables
        // in that order; an ordinary test run stops here, into a temporary
        // directory of this process, which still exercises the half every
        // mutation of it has to break.
        let dir = WriterDir::open();
        write_archives(&dir.path);
        return;
    };
    // The compare half: the archives and the manifest are already on disk from
    // the writer half, and the directory holds the record the oracle wrote. It is
    // not cleared here — that would delete the record being compared.
    let dir = std::env::var_os(ARCHIVES)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{LOADED} is set and {ARCHIVES} is not"));
    compare(Path::new(&loaded), &dir.join("manifest.json"));
}

/// Write every case that saved an archive, and its manifest.
fn write_archives(dir: &Path) {
    let document = fixture();
    let cases = document["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture lists no cases"));
    let mut manifest = Vec::new();
    for case in cases {
        let name = case["name"]
            .as_str()
            .unwrap_or_else(|| panic!("a case has no name"));
        // A case the pin recorded no round trip for wrote no archive to load:
        // the usage line, an unknown user, a wrong password, a path that resolved
        // to nothing and a null root folder.
        if case.get("round_trip").is_none_or(Value::is_null) {
            continue;
        }
        let command = argv(case, name);
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        let SaveIarParse::Ready(command) = parse_save_iar(&args) else {
            panic!("{name}: the fixture's command does not parse");
        };
        let (mut inventory, mut accounts) = seed(case, name);
        let mut out = Vec::new();
        let report = save_iar_command(&args, &mut out, &mut inventory, &mut accounts)
            .unwrap_or_else(|error| panic!("{name}: the save failed with {error}"));
        assert!(
            report.outcome.is_some_and(|outcome| outcome.succeeded),
            "{name}: the save did not succeed, so there is no archive to cross-check"
        );
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(&out)
            .unwrap_or_else(|error| panic!("{name}: cannot compress: {error}"));
        let container = encoder
            .finish()
            .unwrap_or_else(|error| panic!("{name}: cannot finish the container: {error}"));
        let file = dir.join(&command.save_path);
        std::fs::write(&file, &container)
            .unwrap_or_else(|error| panic!("cannot write {}: {error}", file.display()));
        manifest.push(json!({"case": name, "file": command.save_path}));
    }
    assert!(
        !manifest.is_empty(),
        "the fixture lists no case that saved an archive"
    );
    let manifest_path = dir.join("manifest.json");
    std::fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&Value::Array(manifest.clone()))
            .unwrap_or_else(|error| panic!("cannot encode the manifest: {error}")),
    )
    .unwrap_or_else(|error| panic!("cannot write {}: {error}", manifest_path.display()));
}

/// Compare the pin's record of loading Ferroan's archives with the round trip the
/// fixture recorded for the pin's own.
fn compare(loaded: &Path, manifest: &Path) {
    let document = fixture();
    let cases = document["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture lists no cases"));
    let text = std::fs::read_to_string(loaded)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", loaded.display()));
    let rows: Vec<Value> = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{} is not valid JSON: {error}", loaded.display()));
    let manifest: Vec<Value> = serde_json::from_str(
        &std::fs::read_to_string(manifest)
            .unwrap_or_else(|error| panic!("cannot read the manifest: {error}")),
    )
    .unwrap_or_else(|error| panic!("the manifest is not valid JSON: {error}"));
    assert_eq!(
        rows.len(),
        manifest.len(),
        "the oracle loaded {} archives and the port wrote {}",
        rows.len(),
        manifest.len()
    );
    for row in &rows {
        let name = row["name"]
            .as_str()
            .unwrap_or_else(|| panic!("a loaded row has no name"));
        let case = cases
            .iter()
            .find(|case| case["name"].as_str() == Some(name))
            .unwrap_or_else(|| {
                panic!("the oracle loaded {name}, which the fixture has no case for")
            });
        let expected = &case["round_trip"];
        let context = format!("{name}: crosscheck");
        match (row["thrown"].as_str(), expected["thrown"].as_str()) {
            (None, None) => {}
            (got, want) => {
                panic!("{context}: the load threw {got:?} and the fixture recorded {want:?}")
            }
        }
        let event = row["event"]
            .as_object()
            .unwrap_or_else(|| panic!("{context}: the load fired no event"));
        let want = expected["event"]
            .as_object()
            .unwrap_or_else(|| panic!("{context}: the fixture recorded no event"));
        assert_eq!(
            event["succeeded"].as_bool(),
            want["succeeded"].as_bool(),
            "{context}: the succeeded flag differs"
        );
        assert_eq!(
            event["load_count"].as_u64(),
            want["load_count"].as_u64(),
            "{context}: the load count differs"
        );
        // The event's two exception fields are recorded on both sides and compared
        // here as whole values, the way the logs and the tree are: the fixture from
        // the pin loading its own archive, the oracle's `LoadedNode` from the pin
        // loading the archive Ferroan wrote. Without them "the loaded event" in this
        // module's documentation, in `xtask/src/iar_save_crosscheck.rs` and in
        // docs/TESTING.md would claim four fields and deliver two, and an archive
        // that loads into a *different* failure than the pin's own would still
        // pass. A whole-value compare rather than an `as_str()` one so a field that
        // arrives as something other than a string or a null fails here too.
        assert_eq!(
            event["exception"], want["exception"],
            "{context}: the loaded event's exception differs"
        );
        assert_eq!(
            event["exception_type"], want["exception_type"],
            "{context}: the loaded event's exception type differs"
        );
        compare_rows(
            expected["logs"]
                .as_array()
                .unwrap_or_else(|| panic!("{context}: no logs")),
            row["logs"]
                .as_array()
                .unwrap_or_else(|| panic!("{context}: no logs")),
            &format!("{context}: logs"),
        );
        let want_tree = expected["tree"]
            .as_array()
            .unwrap_or_else(|| panic!("{context}: the fixture recorded no tree"));
        let got_tree = row["tree"]
            .as_array()
            .unwrap_or_else(|| panic!("{context}: the pin placed no tree"));
        compare_rows(want_tree, got_tree, &format!("{context}: tree"));
    }
}

fn compare_rows(want: &[Value], got: &[Value], context: &str) {
    assert_eq!(want.len(), got.len(), "{context}: the row count differs");
    for (index, (want, got)) in want.iter().zip(got).enumerate() {
        assert_eq!(want, got, "{context}: row {index} differs");
    }
}
