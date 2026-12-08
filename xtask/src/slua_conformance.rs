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
//! checkout at the pin, or the GitHub archive of the pin), configures an
//! out-of-source CMake build under `.scratch/slua-conformance` with
//! `LUAU_BUILD_TESTS=ON`, builds `Luau.Conformance` and runs the binary with
//! no arguments, as shipped. The reference checkout is only read; nothing is
//! ever built inside it.
//!
//! The build keeps the tree's own defaults for the doctest, the way the
//! tree's CI builds and runs this target. In particular it does not set
//! `LUAU_EXTERN_C`: that option belongs to the engine build the shim links
//! (D123, D151), and it switches the VM to the longjmp error mode, while the
//! doctest tests the exception-mode behaviour the tree ships with, such as
//! `CHECK_THROWS_AS(lua_pcall, lua_exception)` in `Conformance.test.cpp` and
//! the `catch (lua_exception&)` fault paths in `Executor/src/Script.cpp`.
//! The sources are the same pinned commit the scripting build links.
//!
//! The run passes only when the full doctest exits zero and each VM-only
//! case the row names (`lljson`, `lljson_replacer`, `LyieldableCheck` and
//! `Weak Table Clearing`) is a `TEST_CASE` in the shipped
//! `tests/SLConformance.test.cpp`, appears in the binary's own case list,
//! and passes on its own in a filtered run. The tree is never edited. This
//! command is not part of `cargo xtask check`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::asset_oracle::{git, reference_root};
use crate::oracle_reference::row_revision;

const LABEL: &str = "slua-conformance";
const SCRATCH: &str = ".scratch/slua-conformance";
const TEST_FILE: &str = "tests/SLConformance.test.cpp";
const TARGET: &str = "Luau.Conformance";
const SUITE: &str = "SLConformance";
const RUN_TIMEOUT: Duration = Duration::from_secs(3600);
const QUERY_TIMEOUT: Duration = Duration::from_secs(300);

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
    verify_sources(&src)?;
    let build = scratch.join("build");
    configure_and_build(&src, &build)?;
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

    println!("{LABEL}: the pinned tree's own conformance doctest passed");
    println!("  pin: {pin} (docs/REFERENCES.md)");
    println!("  sources: {origin}");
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
                "--output",
            ])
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

/// The named cases must be `TEST_CASE`s in the shipped doctest file, so the
/// run is checked against the cases the row names.
fn verify_sources(src: &Path) -> Result<(), String> {
    require_tree(src)?;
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

/// Unpack an archive into `dest`, flattening a single top-level directory.
fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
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
    if launches("ninja") {
        return Some("Ninja");
    }
    None
}

/// True when the program starts at all; its exit status does not matter.
fn launches(program: &str) -> bool {
    Command::new(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

fn configure_and_build(src: &Path, build: &Path) -> Result<(), String> {
    let jobs = std::thread::available_parallelism()
        .map(|n| n.get().to_string())
        .unwrap_or_else(|_| "1".to_string());
    let flags = [
        // The tree's own defaults for the doctest (see the module comment):
        // no LUAU_EXTERN_C and no LUA_USE_LONGJMP, as the tree's CI builds
        // this target.
        "-DCMAKE_BUILD_TYPE=Release",
        "-DCMAKE_POSITION_INDEPENDENT_CODE=ON",
        "-DLUAU_BUILD_CLI=OFF",
        "-DLUAU_BUILD_TESTS=ON",
        "-DLUAU_BUILD_WEB=OFF",
        "-DLUAU_WERROR=OFF",
        "-DTAILSLIDE_SKIP_GEN=ON",
        "-DTAILSLIDE_BUILD_CLI=OFF",
    ];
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

/// One run of the doctest binary, its output in files under `scratch`.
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
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(error) => return Err(format!("could not wait for {}: {error}", binary.display())),
        }
    };
    Ok(RunReport {
        status,
        stdout: read_file(&stdout_path)?,
    })
}

fn read_file(path: &Path) -> Result<String, String> {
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
