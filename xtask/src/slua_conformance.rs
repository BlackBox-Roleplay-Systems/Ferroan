// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs `slua`'s own conformance doctest as the pinned tree ships it
//! (P4.28b).
//!
//! The `slua` tree at the pin in `docs/REFERENCES.md` ships its own C++
//! doctest, `tests/SLConformance.test.cpp`, and the CMake target
//! `Luau.Conformance` builds that file with the tree's other test files into
//! one binary. This task obtains the pinned sources the way the scripting
//! build does (D151: `FERROAN_SLUA_ARCHIVE`, a clean `$FERROAN_REF/slua`
//! checkout at the pin, or the GitHub archive of the pin), checks the
//! whole-tree fingerprint against the pin before it builds anything (D151's
//! source-integrity rule, quoted in `build.rs` of the scripting crate),
//! configures an out-of-source CMake build under `.scratch/slua-conformance`
//! with `LUAU_BUILD_TESTS=ON`, builds `Luau.Conformance` and runs the binary
//! with no arguments, as shipped. The reference checkout is only read;
//! nothing is ever built inside it.
//!
//! The primary build keeps the tree's own defaults for the doctest, the way
//! the tree's CI builds and runs this target. In particular it does not set
//! `LUAU_EXTERN_C`: that option belongs to the engine build the shim links
//! (D123, D151), and it switches the VM to the longjmp error mode, while the
//! doctest tests the exception-mode behaviour the tree ships with, such as
//! `CHECK_THROWS_AS(lua_pcall, lua_exception)` in `Conformance.test.cpp` and
//! the `catch (lua_exception&)` fault paths in `Executor/src/Script.cpp`.
//! The sources are the same pinned commit the scripting build links.
//!
//! The same unchanged sources are also built and run once under the linked
//! configuration, the error mode the engine build selects for the host
//! (`LUAU_EXTERN_C=ON` on every non-Windows host, which PUBLIC-defines
//! `LUA_USE_LONGJMP=1` on `Luau.VM`, `CMakeLists.txt` 254–257 of the pin;
//! the MSVC option set on Windows). The unchanged doctest does not pass
//! there; that result is reported separately and kept visible for the P4.28b
//! gate, and it does not change the tree-default verdict this task reports.
//!
//! The run passes only when the full doctest exits zero and each VM-only
//! case the row names (`lljson`, `lljson_replacer`, `LyieldableCheck` and
//! `Weak Table Clearing`) is a `TEST_CASE` in the shipped
//! `tests/SLConformance.test.cpp`, appears in the binary's own case list,
//! and passes on its own in a filtered run. The tree is never edited.
//!
//! Source acquisition, extraction and each run's captured output are
//! bounded before they consume disk or memory, through the `slua.*` limit
//! ids in `docs/LIMITS.md`. The build-program availability check is a
//! version query, never the program's default build in the caller's
//! directory. This command is not part of `cargo xtask check`.

use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::asset_oracle::{git, reference_root};
use crate::oracle_reference::row_revision;

const LABEL: &str = "slua-conformance";
const SCRATCH: &str = ".scratch/slua-conformance";
const TEST_FILE: &str = "tests/SLConformance.test.cpp";
const TARGET: &str = "Luau.Conformance";
const SUITE: &str = "SLConformance";
const RUN_TIMEOUT: Duration = Duration::from_secs(3600);
const QUERY_TIMEOUT: Duration = Duration::from_secs(300);

/// SHA-256 over the sorted relative paths and contents of every file of the
/// pinned tree, `.git` excluded: for each path, in order, the path's UTF-8
/// bytes, a zero byte, then the file's bytes — the scheme `build.rs` of the
/// scripting crate uses for the engine sources (D151). A git archive, a
/// GitHub archive and a clean checkout of the same pin hold the same bytes,
/// so one value covers every source route. Moving the slua pin changes this;
/// recompute it from a clean checkout at the new pin with the same walk.
const TREE_FINGERPRINT: &str = "ec04974146cae43c0316bc1d6c46674e547b0f0292a8a69e032dc825227069fe";

/// The source archive (the download, `FERROAN_SLUA_ARCHIVE` or the git
/// archive of the checkout) is bounded before it is unpacked: `slua.archive-bytes`.
const ARCHIVE_MAX_BYTES: u64 = 128 * 1024 * 1024;
/// The unpacked tree is bounded before `tar` writes a member:
/// `slua.expanded-bytes`. The pinned tree is 22.8 MiB of files.
const EXPANDED_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// The archive entry count is bounded before `tar` writes a member:
/// `slua.archive-entries`. The pinned tree holds 2,956 files.
const ARCHIVE_MAX_ENTRIES: u64 = 32_768;
/// One run's captured stdout and stderr are each bounded while the child
/// writes and before the file is read: `slua.output-bytes`. The full doctest
/// run writes under 1 KiB.
const OUTPUT_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// One file of the given tree is bounded before the fingerprint walk reads
/// it into memory: `slua.source-file-bytes`. The largest file in the pinned
/// tree is 1,273,247 bytes.
const SOURCE_FILE_MAX_BYTES: u64 = 16 * 1024 * 1024;

/// The VM-only cases the row names. Each is a `TEST_CASE` in the
/// `SLConformance` suite of `tests/SLConformance.test.cpp` at the pin:
/// `lljson` (1014), `lljson_replacer` (1019), `Weak Table Clearing` (1232)
/// and `LyieldableCheck` (1774).
const NAMED_CASES: &[&str] = &[
    "lljson",
    "lljson_replacer",
    "LyieldableCheck",
    "Weak Table Clearing",
];

pub fn run(source: Option<&Path>) -> ExitCode {
    match execute(source) {
        Ok(()) => ExitCode::SUCCESS,
        Err(text) => {
            eprintln!("{LABEL}: {text}");
            ExitCode::FAILURE
        }
    }
}

fn execute(source: Option<&Path>) -> Result<(), String> {
    let root = crate::repo_root();
    let scratch = root.join(SCRATCH);
    fs::create_dir_all(&scratch)
        .map_err(|error| format!("could not create {}: {error}", scratch.display()))?;
    let pin = slua_pin()?;
    let (src, origin) = obtain(&scratch, &pin, source)?;
    verify_sources(&src, &pin)?;
    let build = scratch.join("build");
    configure_and_build(&src, &build, &default_flags())?;
    let binary = find_binary(&build)?;

    // The case list the binary reports for itself. The list carries bare
    // case names; the filtered run below is what proves the `SLConformance`
    // suite holds each named case.
    let listed = list_cases(&binary, &scratch)?;
    for name in NAMED_CASES {
        if !listed.iter().any(|case| case == name) {
            return Err(format!(
                "the binary does not list the named case {name:?}; the doctest does not cover it"
            ));
        }
    }

    // The doctest as shipped: no arguments, the tree's own defaults.
    let full = run_one(&binary, &[], &scratch, "run", RUN_TIMEOUT)?;
    if !full.status.success() {
        return Err(format!(
            "{} exited {}; the first failure is in {}",
            binary.display(),
            full.status,
            scratch.join("run.stdout.txt").display()
        ));
    }
    let full_count = summary_cases(&full)?;
    if full_count != listed.len() {
        return Err(format!(
            "the full run entered {full_count} cases but the binary lists {}",
            listed.len()
        ));
    }

    // Each named VM-only case, on its own, through the binary's own filter.
    for name in NAMED_CASES {
        let filter = format!("--run_test={SUITE}/{name}");
        let report = run_one(
            &binary,
            &[filter.as_str()],
            &scratch,
            &format!("case-{name}"),
            QUERY_TIMEOUT,
        )?;
        if !report.status.success() {
            return Err(format!(
                "the named case {SUITE}/{name} did not pass on its own; see {}",
                scratch.join(format!("case-{name}.stdout.txt")).display()
            ));
        }
        let cases = summary_cases(&report)?;
        if cases < 1 {
            return Err(format!(
                "the filter {filter} matched no test case; the named case did not run"
            ));
        }
    }

    // The same unchanged sources under the linked error mode the engine
    // build selects (Q293 review). The result is reported separately and
    // does not change the verdict above.
    let linked = linked_run(&src, &scratch)?;

    println!("{LABEL}: the pinned tree's own conformance doctest passed");
    println!("  pin: {pin} (docs/REFERENCES.md)");
    println!("  sources: {origin}");
    println!("  fingerprint: {TREE_FINGERPRINT}, verified before the build");
    println!(
        "  build: {} ({TARGET}, out of source, tree defaults)",
        build.display()
    );
    println!("  case list: {} cases", listed.len());
    println!("  full run: exit 0, {full_count} cases entered");
    println!(
        "  named cases: {} each listed and passing on its own",
        NAMED_CASES.join(", ")
    );
    println!("  linked configuration (reported separately, not the pass rule):");
    for line in &linked {
        println!("    {line}");
    }
    println!(
        "  output: {} and the case-* files under {}",
        scratch.join("run.stdout.txt").display(),
        scratch.display()
    );
    Ok(())
}

/// The `slua` revision in `docs/REFERENCES.md`.
fn slua_pin() -> Result<String, String> {
    let path = crate::repo_root().join("docs/REFERENCES.md");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    row_revision(&text, "slua")
}

/// Where the pinned sources come from: the argument, `FERROAN_SLUA_ARCHIVE`,
/// a clean `$FERROAN_REF/slua` checkout, or the GitHub archive of the pin.
/// None of these writes to the reference checkout; the extracted sources
/// always land under `.scratch/slua-conformance/src`.
fn obtain(scratch: &Path, pin: &str, source: Option<&Path>) -> Result<(PathBuf, String), String> {
    if let Some(dir) = source {
        if !dir.is_dir() {
            return Err(format!("{} is not a directory", dir.display()));
        }
        require_tree(dir)?;
        return Ok((dir.to_path_buf(), format!("given:{}", dir.display())));
    }
    if let Some(archive) = env::var_os("FERROAN_SLUA_ARCHIVE") {
        let archive = PathBuf::from(archive);
        if !archive.is_file() {
            return Err(format!(
                "FERROAN_SLUA_ARCHIVE is set but {} is not a file. It must name a local copy of the GitHub archive of {pin}.",
                archive.display()
            ));
        }
        let src = scratch.join("src");
        refresh(&src)?;
        extract(&archive, &src)?;
        return Ok((src, format!("archive:{}", archive.display())));
    }
    let reference = reference_root()?;
    let checkout = reference.join("slua");
    if checkout.join(".git").exists() {
        let head = git(&checkout, &["rev-parse", "HEAD"])?;
        if head != pin {
            return Err(format!(
                "{} is at {head}, docs/REFERENCES.md pins {pin}",
                checkout.display()
            ));
        }
        let status = git(&checkout, &["--no-optional-locks", "status", "--porcelain"])?;
        if !status.is_empty() {
            return Err(format!(
                "{} is not clean. It is a read-only reference:\n{status}",
                checkout.display()
            ));
        }
        let src = scratch.join("src");
        refresh(&src)?;
        let tar = scratch.join("slua.tar");
        remove_file(&tar)?;
        let status = Command::new("git")
            .arg("-C")
            .arg(&checkout)
            .arg("archive")
            .arg("--format=tar")
            .arg("-o")
            .arg(&tar)
            .arg(pin)
            .status()
            .map_err(|error| format!("could not run git: {error}"))?;
        if !status.success() {
            return Err(format!(
                "git archive of {pin} in {} exited {status}",
                checkout.display()
            ));
        }
        extract(&tar, &src)?;
        return Ok((src, format!("git-archive:{} at {pin}", checkout.display())));
    }
    let archive = scratch.join(format!("slua-{pin}.tar.gz"));
    if !archive.is_file() {
        let url = format!("https://github.com/secondlife/slua/archive/{pin}.tar.gz");
        // The declared size is checked before the download starts
        // (`slua.archive-bytes`); the file on disk is checked again before
        // it is unpacked.
        let max_filesize = ARCHIVE_MAX_BYTES.to_string();
        let status = Command::new("curl")
            .args([
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--retry",
                "3",
                "--max-time",
                "180",
            ])
            .arg("--max-filesize")
            .arg(&max_filesize)
            .args(["--output"])
            .arg(&archive)
            .arg(&url)
            .status()
            .map_err(|error| format!("could not run curl: {error}"))?;
        if !status.success() || !archive.is_file() {
            return Err(format!(
                "the GitHub archive download of {pin} exited {status}. Set FERROAN_SLUA_ARCHIVE to a local copy of that archive, or set FERROAN_REF to the parent of a clean slua checkout at that revision."
            ));
        }
    }
    let src = scratch.join("src");
    refresh(&src)?;
    extract(&archive, &src)?;
    Ok((src, format!("download:{pin}")))
}

/// The tree must be the SLua tree with the doctest in it.
fn require_tree(dir: &Path) -> Result<(), String> {
    if !dir.join("CMakeLists.txt").is_file() {
        return Err(format!("{} has no CMakeLists.txt", dir.display()));
    }
    if !dir.join(TEST_FILE).is_file() {
        return Err(format!("{} has no {TEST_FILE}", dir.display()));
    }
    if !dir.join("tests/conformance").is_dir() {
        return Err(format!(
            "{} has no tests/conformance directory",
            dir.display()
        ));
    }
    Ok(())
}

/// The sources must be the pinned tree before anything is built or reported
/// (D151's source-integrity rule, Q293 review): the whole-tree fingerprint
/// must match the pin, and the shipped doctest file must hold the named
/// cases, so the run is checked against the cases the row names.
fn verify_sources(src: &Path, pin: &str) -> Result<(), String> {
    require_tree(src)?;
    let fingerprint = tree_fingerprint(src)?;
    if fingerprint != TREE_FINGERPRINT {
        return Err(format!(
            "slua sources fingerprint mismatch\nexpected: {TREE_FINGERPRINT}\nactual: {fingerprint}\nthe sources are not the pinned tree {pin}"
        ));
    }
    let text = fs::read_to_string(src.join(TEST_FILE))
        .map_err(|error| format!("could not read {}: {error}", TEST_FILE))?;
    for name in NAMED_CASES {
        let needle = format!("TEST_CASE(\"{name}\")");
        if !text.contains(&needle) {
            return Err(format!(
                "{TEST_FILE} at the sources has no {needle}; the pin does not match the row"
            ));
        }
    }
    Ok(())
}

/// SHA-256 over the sorted relative paths and contents of every file of the
/// tree, `.git` excluded, the scheme quoted in the scripting build's
/// `build.rs` (D151). A symlink or any other entry type is refused: the
/// pinned tree holds only files and directories, and one value must cover
/// every source route.
fn tree_fingerprint(root: &Path) -> Result<String, String> {
    let mut files = Vec::new();
    collect_files(root, "", &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    for relative in &files {
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        let path = root.join(relative);
        let len = fs::metadata(&path)
            .map_err(|error| format!("could not stat {}: {error}", path.display()))?
            .len();
        if len > SOURCE_FILE_MAX_BYTES {
            ferroan_diag::refuse(
                ferroan_diag::SLUA_SOURCE_FILE_BYTES,
                ferroan_diag::Kind::Hard,
                SOURCE_FILE_MAX_BYTES,
                len,
                "slua conformance source file",
            );
            return Err(format!(
                "{} is {len} bytes, past the {SOURCE_FILE_MAX_BYTES} byte per-file limit {}; the walk is refused before it reads further",
                path.display(),
                ferroan_diag::SLUA_SOURCE_FILE_BYTES
            ));
        }
        let bytes = fs::read(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        hasher.update(&bytes);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    Ok(hex)
}

fn collect_files(root: &Path, prefix: &str, files: &mut Vec<String>) -> Result<(), String> {
    let dir = root.join(prefix);
    for entry in
        fs::read_dir(&dir).map_err(|error| format!("could not read {}: {error}", dir.display()))?
    {
        let entry = entry
            .map_err(|error| format!("could not read an entry of {}: {error}", dir.display()))?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|name| format!("{} is not valid UTF-8", name.to_string_lossy()))?;
        if name == ".git" {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|error| format!("could not stat {}: {error}", entry.path().display()))?;
        if file_type.is_dir() {
            collect_files(root, &format!("{prefix}{name}/"), files)?;
        } else if file_type.is_file() {
            files.push(format!("{prefix}{name}"));
        } else {
            return Err(format!(
                "{} is not a file or a directory; the pinned tree holds neither links nor other entry types",
                entry.path().display()
            ));
        }
    }
    Ok(())
}

fn refresh(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        fs::remove_dir_all(dir)
            .map_err(|error| format!("could not remove {}: {error}", dir.display()))?;
    }
    fs::create_dir_all(dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    Ok(())
}

fn remove_file(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("could not remove {}: {error}", path.display())),
    }
}

/// Count and size-check an archive before `tar` unpacks it (Q293 review):
/// the archive file itself, every member path, the entry count and the total
/// expanded bytes are bounded against `docs/LIMITS.md`, and a member past a
/// cap or naming a path outside the tree is refused before it is written.
fn scan_archive(archive: &Path) -> Result<(), String> {
    let file = fs::File::open(archive)
        .map_err(|error| format!("could not open {}: {error}", archive.display()))?;
    let len = file
        .metadata()
        .map_err(|error| format!("could not stat {}: {error}", archive.display()))?
        .len();
    if len > ARCHIVE_MAX_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::SLUA_ARCHIVE_BYTES,
            ferroan_diag::Kind::Hard,
            ARCHIVE_MAX_BYTES,
            len,
            "slua conformance source archive",
        );
        return Err(format!(
            "the source archive is {len} bytes, past the {ARCHIVE_MAX_BYTES} byte limit {}; it is refused before unpacking",
            ferroan_diag::SLUA_ARCHIVE_BYTES
        ));
    }
    let reader: Box<dyn std::io::Read> = if is_gzip(archive)? {
        Box::new(flate2::read::GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let mut packed = tar::Archive::new(reader);
    let entries = packed
        .entries()
        .map_err(|error| format!("could not read the archive listing: {error}"))?;
    let mut count = 0u64;
    let mut total = 0u64;
    for entry in entries {
        let entry = entry.map_err(|error| format!("could not read an archive entry: {error}"))?;
        count += 1;
        if count > ARCHIVE_MAX_ENTRIES {
            ferroan_diag::refuse(
                ferroan_diag::SLUA_ARCHIVE_ENTRIES,
                ferroan_diag::Kind::Hard,
                ARCHIVE_MAX_ENTRIES,
                count,
                "slua conformance source archive",
            );
            return Err(format!(
                "the source archive holds {count} entries, past the {ARCHIVE_MAX_ENTRIES} entry limit {}; it is refused before unpacking",
                ferroan_diag::SLUA_ARCHIVE_ENTRIES
            ));
        }
        let path = entry
            .path()
            .map_err(|error| format!("could not read an archive entry path: {error}"))?;
        if path.is_absolute()
            || path.components().any(|component| {
                matches!(
                    component,
                    Component::Prefix(_) | Component::RootDir | Component::ParentDir
                )
            })
        {
            return Err(format!(
                "the source archive holds the member {} outside the tree; it is refused",
                path.display()
            ));
        }
        total += entry.size();
        if total > EXPANDED_MAX_BYTES {
            ferroan_diag::refuse(
                ferroan_diag::SLUA_EXPANDED_BYTES,
                ferroan_diag::Kind::Hard,
                EXPANDED_MAX_BYTES,
                total,
                "slua conformance source archive",
            );
            return Err(format!(
                "the source archive would expand to {total} bytes, past the {EXPANDED_MAX_BYTES} byte limit {}; it is refused before unpacking",
                ferroan_diag::SLUA_EXPANDED_BYTES
            ));
        }
    }
    Ok(())
}

/// Unpack an archive into `dest`, flattening a single top-level directory.
fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
    scan_archive(archive)?;
    let stage = dest.with_file_name("stage");
    if stage.exists() {
        fs::remove_dir_all(&stage)
            .map_err(|error| format!("could not clear {}: {error}", stage.display()))?;
    }
    fs::create_dir_all(&stage)
        .map_err(|error| format!("could not create {}: {error}", stage.display()))?;
    let mut cmd = Command::new("tar");
    if is_gzip(archive)? {
        cmd.arg("-xzf");
    } else {
        cmd.arg("-xf");
    }
    cmd.arg(archive).arg("-C").arg(&stage);
    let status = cmd
        .status()
        .map_err(|error| format!("could not run tar: {error}"))?;
    if !status.success() {
        return Err(format!("tar exited {status}"));
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(&stage)
        .map_err(|error| format!("could not read {}: {error}", stage.display()))?
    {
        let entry = entry.map_err(|error| format!("could not read an archive entry: {error}"))?;
        entries.push(entry.path());
    }
    if entries.len() == 1 && entries[0].is_dir() {
        fs::rename(&entries[0], dest)
            .map_err(|error| format!("could not move the sources: {error}"))?;
        let _ = fs::remove_dir_all(&stage);
    } else {
        fs::rename(&stage, dest).map_err(|error| format!("could not move the sources: {error}"))?;
    }
    if !dest.join("CMakeLists.txt").is_file() {
        return Err(
            "the archive did not contain the SLua sources (CMakeLists.txt was missing)".to_string(),
        );
    }
    Ok(())
}

fn is_gzip(path: &Path) -> Result<bool, String> {
    use std::io::Read;
    let mut file = fs::File::open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let mut magic = [0u8; 2];
    match file.read(&mut magic) {
        Ok(2) => Ok(magic == [0x1f, 0x8b]),
        Ok(_) => Ok(false),
        Err(error) => Err(format!("could not read {}: {error}", path.display())),
    }
}

/// The CMake flags of the primary run: the tree's own defaults for the
/// doctest (see the module comment), as the tree's CI builds this target.
fn default_flags() -> Vec<String> {
    vec![
        "-DCMAKE_BUILD_TYPE=Release",
        "-DCMAKE_POSITION_INDEPENDENT_CODE=ON",
        "-DLUAU_BUILD_CLI=OFF",
        "-DLUAU_BUILD_TESTS=ON",
        "-DLUAU_BUILD_WEB=OFF",
        "-DLUAU_WERROR=OFF",
        "-DTAILSLIDE_SKIP_GEN=ON",
        "-DTAILSLIDE_BUILD_CLI=OFF",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// The flags the linked run adds to the primary set: the error-mode options
/// the scripting build passes for the engine (D151). On Windows the engine
/// build configures MSVC with `LUA_USE_LONGJMP=1` and `LUAU_EXTERN_C=OFF`;
/// every other host gets `LUAU_EXTERN_C=ON`, which PUBLIC-defines
/// `LUA_USE_LONGJMP=1` on `Luau.VM` (`CMakeLists.txt` 254–257 of the pin).
/// The engine build also distinguishes a Windows GNU host, which its target
/// environment reports and this host task does not; it gets the MSVC option
/// set here, the common Windows configuration.
fn linked_flags() -> Vec<String> {
    let mut flags = default_flags();
    if env::consts::OS == "windows" {
        flags.extend(
            [
                "-DCMAKE_C_COMPILER=cl",
                "-DCMAKE_CXX_COMPILER=cl",
                "-DLUAU_EXTERN_C=OFF",
                "-DCMAKE_CXX_FLAGS_INIT=/DLUA_USE_LONGJMP=1",
            ]
            .into_iter()
            .map(str::to_owned),
        );
    } else {
        flags.push("-DLUAU_EXTERN_C=ON".to_owned());
    }
    flags
}

/// The CMake generator: Ninja on Windows, as the engine build requires it;
/// Ninja elsewhere when it is installed and `CMAKE_GENERATOR` is unset;
/// otherwise CMake's default. A multi-config default is built in Release.
fn generator() -> Option<&'static str> {
    if env::consts::OS == "windows" {
        return Some("Ninja");
    }
    if env::var_os("CMAKE_GENERATOR").is_some() {
        return None;
    }
    if runs_with_version("ninja") {
        return Some("Ninja");
    }
    None
}

/// True when `program --version` starts and exits zero. The availability
/// check is a version query and never the program's default build in the
/// caller's directory (Q293 review); the engine build probes Ninja the same
/// way (`build.rs`).
fn runs_with_version(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn configure_and_build(src: &Path, build: &Path, flags: &[String]) -> Result<(), String> {
    let jobs = std::thread::available_parallelism()
        .map(|n| n.get().to_string())
        .unwrap_or_else(|_| "1".to_string());
    let marker = format!("{:?}\n{}\n{}", generator(), src.display(), flags.join("\n"));
    let marker_path = build.join(".ferroan-slua-conformance");
    let recorded = fs::read_to_string(&marker_path).ok();
    if recorded.as_deref() != Some(marker.as_str()) && build.exists() {
        // A different source tree, generator or flag set: start clean rather
        // than mix two configurations in one cache.
        fs::remove_dir_all(build)
            .map_err(|error| format!("could not remove {}: {error}", build.display()))?;
    }
    let mut configure = Command::new("cmake");
    configure.args(flags);
    if let Some(generator) = generator() {
        configure.arg("-G").arg(generator);
    }
    configure.arg("-S").arg(src).arg("-B").arg(build);
    println!("$ cmake configure {}", build.display());
    let status = configure
        .status()
        .map_err(|error| format!("could not run cmake: {error}"))?;
    if !status.success() {
        let _ = remove_file(&marker_path);
        return Err(format!("cmake configure exited {status}"));
    }
    fs::write(&marker_path, &marker)
        .map_err(|error| format!("could not write {}: {error}", marker_path.display()))?;
    println!(
        "$ cmake --build {} --target {TARGET} --parallel {jobs}",
        build.display()
    );
    let status = Command::new("cmake")
        .arg("--build")
        .arg(build)
        .arg("--target")
        .arg(TARGET)
        .arg("--config")
        .arg("Release")
        .arg("--parallel")
        .arg(&jobs)
        .status()
        .map_err(|error| format!("could not run cmake: {error}"))?;
    if !status.success() {
        return Err(format!("cmake build of {TARGET} exited {status}"));
    }
    Ok(())
}

/// The same unchanged sources, built and run once under the linked error
/// mode the engine build selects for this host (Q293 review). A build or a
/// run that cannot be produced is an error; a run that fails is the
/// reported result, not this task's failure, because the unchanged doctest
/// does not pass under the engine's error mode and the P4.28b gate must see
/// that.
fn linked_run(src: &Path, scratch: &Path) -> Result<Vec<String>, String> {
    let build = scratch.join("build-linked");
    configure_and_build(src, &build, &linked_flags())?;
    let binary = find_binary(&build)?;
    let report = run_one(&binary, &[], scratch, "linked", RUN_TIMEOUT)?;
    let mode = if env::consts::OS == "windows" {
        "LUAU_EXTERN_C=OFF with LUA_USE_LONGJMP=1, the engine build's MSVC options"
    } else {
        "LUAU_EXTERN_C=ON, as the engine build configures this host"
    };
    let mut lines = vec![
        format!("the engine's error mode ({mode})"),
        format!("build: {} ({TARGET}, out of source)", build.display()),
    ];
    if report.status.success() {
        lines.push("the unchanged doctest passed there: exit 0".to_string());
    } else {
        lines.push(format!(
            "the unchanged doctest did not pass there: {}",
            report.status
        ));
    }
    lines.extend(summary_lines(&report));
    if !report.status.success() {
        lines.extend(failure_excerpt(&report.stdout, &src.display().to_string()));
    }
    lines.push(format!(
        "full output: {}",
        scratch.join("linked.stdout.txt").display()
    ));
    Ok(lines)
}

/// The one `Luau.Conformance` binary under the build directory.
fn find_binary(build: &Path) -> Result<PathBuf, String> {
    let exe = format!("{TARGET}.exe");
    let mut found = Vec::new();
    walk(build, &mut found, &|path| {
        path.is_file()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name == TARGET || name == exe.as_str())
    })?;
    if found.len() == 1 {
        return Ok(found.remove(0));
    }
    Err(format!(
        "expected one {TARGET} binary under {}, found {}",
        build.display(),
        found.len()
    ))
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>, pred: &dyn Fn(&Path) -> bool) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in
        fs::read_dir(dir).map_err(|error| format!("could not read {}: {error}", dir.display()))?
    {
        let entry = entry.map_err(|error| format!("could not read a build file: {error}"))?;
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found, pred)?;
        } else if pred(&path) {
            found.push(path);
        }
    }
    Ok(())
}

struct RunReport {
    status: ExitStatus,
    stdout: String,
}

/// The case list the binary reports for itself (`--list_content`). The
/// reporter writes a header line, one case name per line between the
/// separators, and a trailing count line; the names and the count must
/// agree.
fn list_cases(binary: &Path, scratch: &Path) -> Result<Vec<String>, String> {
    let report = run_one(binary, &["--list_content"], scratch, "list", QUERY_TIMEOUT)?;
    if !report.status.success() {
        return Err(format!(
            "{} --list_content exited {}; see {}",
            binary.display(),
            report.status,
            scratch.join("list.stderr.txt").display()
        ));
    }
    let mut listed = Vec::new();
    let mut count = None;
    let mut in_list = false;
    for line in report.stdout.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("====") {
            in_list = true;
            continue;
        }
        if let Some(rest) =
            trimmed.strip_prefix("[doctest] unskipped test cases passing the current filters:")
        {
            count = rest.trim().parse::<usize>().ok();
            in_list = false;
            continue;
        }
        if in_list && !trimmed.is_empty() {
            listed.push(trimmed.to_string());
        }
    }
    let count = count.ok_or_else(|| "the case list has no trailing count line".to_string())?;
    if count != listed.len() {
        return Err(format!(
            "the case list counts {count} cases but names {}",
            listed.len()
        ));
    }
    if listed.is_empty() {
        return Err("the case list is empty".to_string());
    }
    Ok(listed)
}

/// One run of the doctest binary, its output in files under `scratch`. Both
/// captured streams are bounded while the child writes (`slua.output-bytes`):
/// a run past the cap is stopped by handle, and the stdout file is checked
/// again before it is read into memory.
fn run_one(
    binary: &Path,
    args: &[&str],
    scratch: &Path,
    tag: &str,
    cap: Duration,
) -> Result<RunReport, String> {
    let stdout_path = scratch.join(format!("{tag}.stdout.txt"));
    let stderr_path = scratch.join(format!("{tag}.stderr.txt"));
    let out_file = fs::File::create(&stdout_path)
        .map_err(|error| format!("could not create {}: {error}", stdout_path.display()))?;
    let err_file = fs::File::create(&stderr_path)
        .map_err(|error| format!("could not create {}: {error}", stderr_path.display()))?;
    let mut child = Command::new(binary)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out_file))
        .stderr(Stdio::from(err_file))
        .spawn()
        .map_err(|error| format!("could not start {}: {error}", binary.display()))?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() > cap {
                    // The child is this process's own; stop it by handle.
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "{} ran past {} seconds; it was stopped. See {}",
                        binary.display(),
                        cap.as_secs(),
                        stdout_path.display()
                    ));
                }
                if past_output_limit(&stdout_path)? || past_output_limit(&stderr_path)? {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "{} wrote past the {OUTPUT_MAX_BYTES} byte output limit {}; it was stopped. See {}",
                        binary.display(),
                        ferroan_diag::SLUA_OUTPUT_BYTES,
                        stdout_path.display()
                    ));
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(error) => return Err(format!("could not wait for {}: {error}", binary.display())),
        }
    };
    Ok(RunReport {
        status,
        stdout: read_capped(&stdout_path)?,
    })
}

/// True when a captured stream file is past the output limit; the limit is
/// reported through ferroan-diag when it is. The check runs while the child
/// writes, so the file stops growing near the cap.
fn past_output_limit(path: &Path) -> Result<bool, String> {
    match fs::metadata(path) {
        Ok(meta) if meta.len() > OUTPUT_MAX_BYTES => {
            ferroan_diag::refuse(
                ferroan_diag::SLUA_OUTPUT_BYTES,
                ferroan_diag::Kind::Hard,
                OUTPUT_MAX_BYTES,
                meta.len(),
                "slua conformance run output",
            );
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("could not stat {}: {error}", path.display())),
    }
}

/// Read a captured file into memory, checking its length first
/// (`slua.output-bytes`): a file past the limit is refused before its bytes
/// are copied.
fn read_capped(path: &Path) -> Result<String, String> {
    let len = fs::metadata(path)
        .map_err(|error| format!("could not stat {}: {error}", path.display()))?
        .len();
    if len > OUTPUT_MAX_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::SLUA_OUTPUT_BYTES,
            ferroan_diag::Kind::Hard,
            OUTPUT_MAX_BYTES,
            len,
            "slua conformance run output",
        );
        return Err(format!(
            "{} is {len} bytes, past the {OUTPUT_MAX_BYTES} byte output limit {}",
            path.display(),
            ferroan_diag::SLUA_OUTPUT_BYTES
        ));
    }
    fs::read_to_string(path).map_err(|error| format!("could not read {}: {error}", path.display()))
}

/// The doctest summary line of a run, e.g. `[doctest] test cases:   1 |   1
/// passed | 0 failed | 0 skipped`. The count after `test cases:` is the
/// number of top-level cases the run entered.
fn summary_cases(report: &RunReport) -> Result<usize, String> {
    for line in report.stdout.lines() {
        if let Some(rest) = line.split("[doctest] test cases:").nth(1) {
            let number = rest
                .split('|')
                .next()
                .and_then(|count| count.split_whitespace().next())
                .and_then(|count| count.parse::<usize>().ok());
            return match number {
                Some(number) => Ok(number),
                None => Err(format!("the doctest summary has no case count: {line}")),
            };
        }
    }
    Err("the run output has no doctest summary line".to_string())
}

/// The run's own `[doctest]` summary lines, kept as written, so the separate
/// linked result carries the case and assertion counts.
fn summary_lines(report: &RunReport) -> Vec<String> {
    let mut lines = Vec::new();
    for line in report.stdout.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("[doctest] test cases:")
            || trimmed.starts_with("[doctest] assertions:")
            || trimmed.starts_with("[doctest] Status:")
        {
            lines.push(trimmed.to_string());
        }
    }
    if lines.is_empty() {
        lines.push("the run output has no doctest summary line".to_string());
    }
    lines
}

/// Up to eight lines of a failed run that name a failure, so the separate
/// result stays visible without reading the whole file. doctest writes a
/// failed assertion as an `ERROR:` line and a fatal one as `FATAL ERROR:`;
/// `FAILED` and `failed:` cover the other spellings. A run that stopped
/// without printing one (an abort before any failure line, for example)
/// shows its last lines instead. The source root `prefix` is dropped from
/// each line, and each line is cut at 160 characters.
fn failure_excerpt(stdout: &str, prefix: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("[doctest]") {
            continue;
        }
        if trimmed.contains("ERROR:") || trimmed.contains("FAILED") || trimmed.contains("failed:") {
            let shown = trimmed.strip_prefix(prefix).unwrap_or(trimmed);
            let shown = shown.strip_prefix('/').unwrap_or(shown);
            lines.push(cut_line(shown));
            if lines.len() == 8 {
                return lines;
            }
        }
    }
    if lines.is_empty() {
        let tail: Vec<&str> = stdout
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        for line in tail.iter().rev().take(4) {
            lines.insert(0, cut_line(line));
        }
    }
    lines
}

fn cut_line(line: &str) -> String {
    let mut cut: String = line.chars().take(160).collect();
    if line.chars().count() > 160 {
        cut.push_str("...");
    }
    cut
}
