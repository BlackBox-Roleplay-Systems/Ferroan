// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask check --windows` (Q818): the Windows half of the CI job
//! `checks-windows`, type-checked from a host that is not Windows.
//!
//! Five pull requests failed that job on 23 December 2026 for code only a
//! non-Windows target compiles: a field or a constant dead on Windows, a name
//! of a type the target does not have, a path compared with a slash. The job
//! runs `cargo xtask check` on `windows-latest`, so each of those defects cost
//! a push and a round trip to find. This task runs the same clippy invocation
//! with `--target x86_64-pc-windows-msvc` added, on a host that has the
//! target's standard library and no Microsoft compiler.
//!
//! A cross *type* check never uses what a C compiler produces, but the build
//! scripts still run and still ask for one: `ring`, `libsqlite3-sys`,
//! `oxijolt-sys` and `ferroan-scripting` stop at `cc`, `cl` and `lib`. Three
//! stand-ins cover them, and every artifact they write lands in a target
//! folder of the check's own (`<CARGO_TARGET_DIR>/windows-check`), so nothing
//! they produce can reach a build that is not a check:
//!
//! * [`STANDIN_SOURCE`] is compiled with the host `rustc` into that folder and
//!   named through `CC_<target>`, `CXX_<target>` and `AR_<target>`. It creates
//!   the output files a compile or an archive asks for, answers a version
//!   probe, and refuses a command that would link. What it leaves behind is
//!   empty, so no object or library of it is usable.
//! * `DOCS_RS` is what `oxijolt-sys` reads to copy its vendored headers into
//!   `OUT_DIR` and select its committed bindings instead of building Jolt. No
//!   other build script in the lockfile reads it, and no Microsoft SDK or
//!   header is downloaded for it.
//! * [`TYPECHECK_MARKER`] is what `crates/ferroan-scripting/build.rs` reads to
//!   keep the bindings it generates and skip the native engine chain, whose
//!   compiler this repository does not have on a Linux host.
//!
//! The task does not pass while a workspace member went unchecked. It compares
//! the members `cargo metadata` lists with the ones the run reached and names
//! every member it did not reach, so a crate the stand-ins cannot cover is
//! reported by name instead of skipped in silence.
//!
//! The leg runs on a Linux host only, and names itself as not run on every
//! other one rather than passing a run it did not make. On Windows the plain
//! check already compiles for the target and a stand-in would only get in its
//! way; on a host that is neither, the stand-in this check compiles and runs is
//! the one verified here, and CI's Linux job carries the target either way.

use std::collections::BTreeSet;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::thread;
use std::time::Instant;

/// The target the CI Windows job compiles for.
const TARGET: &str = "x86_64-pc-windows-msvc";

/// The subfolder of the outer target directory this check owns. Build scripts
/// run under the stand-ins write here and nowhere else.
const CHECK_FOLDER: &str = "windows-check";

/// The marker `crates/ferroan-scripting/build.rs` reads (Q818).
const TYPECHECK_MARKER: &str = "FERROAN_TYPECHECK_ONLY";

/// The two names the stand-in is installed under. Its role follows the name,
/// because a compile and an archive spell the same request differently.
const CC_NAME: &str = "cc-standin";
const AR_NAME: &str = "ar-standin";

/// The clippy invocation CI's Windows job runs, with the target added.
fn clippy_args() -> Vec<&'static str> {
    vec![
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--features",
        "ferroan-scripting/conformance,ferroan-scripting/golden-fixtures",
        "--target",
        TARGET,
        "--",
        "-D",
        "warnings",
    ]
}

/// The line a host that does not run the leg is told, and `None` on the one
/// host that does. A skip that is not named is not a pass, so every host but a
/// Linux one gets its own reason instead of a silent success.
fn host_line(os: &str) -> Option<String> {
    match os {
        "linux" => None,
        "windows" => Some(format!(
            "windows: this host already compiles for {TARGET}; cargo xtask check is the \
             Windows check here, and this task does nothing."
        )),
        other => Some(format!(
            "windows: this leg runs the {TARGET} cross check from a Linux host, the host \
             the stand-in it compiles has been verified on; this host is {other}, so the \
             leg is not run here and CI's Linux job carries the target."
        )),
    }
}

pub(crate) fn run() -> ExitCode {
    if let Some(line) = host_line(env::consts::OS) {
        println!("{line}");
        return ExitCode::SUCCESS;
    }
    let root = crate::repo_root();
    let dir =
        outer_target_dir(&root, env::var_os("CARGO_TARGET_DIR").as_deref()).join(CHECK_FOLDER);
    println!(
        "$ cargo {}  (target folder {})",
        clippy_args().join(" "),
        dir.display()
    );
    match target_state(&root) {
        TargetState::Missing => {
            eprintln!(
                "the {TARGET} target is not installed. `rustup target add {TARGET}` installs \
                 its standard library only; this task downloads no Microsoft SDK or header."
            );
            return ExitCode::FAILURE;
        }
        TargetState::Unknown => println!(
            "rustup is not on the PATH: the check lets cargo itself answer for the \
             {TARGET} target."
        ),
        TargetState::Installed => {}
    }
    let standin = match ensure_standin(&dir) {
        Ok(standin) => standin,
        Err(problem) => {
            eprintln!("{problem}");
            return ExitCode::FAILURE;
        }
    };
    let members = match member_names(&root) {
        Ok(members) => members,
        Err(problem) => {
            eprintln!("{problem}");
            return ExitCode::FAILURE;
        }
    };
    let started = Instant::now();
    let outcome = match cross_clippy(&root, &dir, &standin) {
        Ok(outcome) => outcome,
        Err(problem) => {
            eprintln!("could not run the cross clippy: {problem}");
            return ExitCode::FAILURE;
        }
    };
    let elapsed = started.elapsed();
    let announced = reached_members(&outcome.output, &members);
    let (said, blamed) = coverage_lines(
        outcome.success,
        &announced,
        &members,
        &outcome.failures,
        elapsed.as_secs_f64(),
    );
    for line in said {
        println!("{line}");
    }
    for line in blamed {
        eprintln!("{line}");
    }
    if outcome.success {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// What the leg reports once a run is over, as (stdout, stderr) pairs.
///
/// Cargo announces only the units it rebuilds: one it found up to date prints
/// nothing at all, so the announced set is a floor and not the run's coverage.
/// A run that finished clean type-checked every member — that is what
/// `--workspace --all-targets` asks it for — and says so; a run that stopped
/// claims only what it announced, and names both the packages it blamed and the
/// members it never got to, because a skip that is not named is not a pass.
fn coverage_lines(
    success: bool,
    announced: &BTreeSet<String>,
    members: &BTreeSet<String>,
    failures: &[String],
    seconds: f64,
) -> (Vec<String>, Vec<String>) {
    if success {
        return (
            vec![format!(
                "windows: every one of the {} members type-checked for {TARGET} in {seconds:.1}s.",
                members.len()
            )],
            Vec::new(),
        );
    }
    // A member the run blamed was announced and then failed, so it is not
    // counted as covered even though cargo got as far as starting it.
    let covered: BTreeSet<&String> = announced
        .iter()
        .filter(|name| !failures.iter().any(|failed| failed == *name))
        .collect();
    let uncovered: Vec<String> = members
        .iter()
        .filter(|member| !covered.contains(member))
        .cloned()
        .collect();
    let mut said = vec![format!(
        "windows: the run reached {} of the {} members in {seconds:.1}s.",
        covered.len(),
        members.len()
    )];
    if !failures.is_empty() {
        said.push(format!("windows: the run reported {}", failures.join(", ")));
    }
    let mut blamed = vec!["windows: the run did not finish clean.".to_owned()];
    if !uncovered.is_empty() {
        blamed.push(format!(
            "windows: the run did not cover {} of the {} members:\n{}",
            uncovered.len(),
            members.len(),
            wrap(&uncovered.join(", "), 96)
        ));
    }
    (said, blamed)
}

/// The outer target directory: the one Cargo would use, made absolute.
fn outer_target_dir(root: &Path, configured: Option<&OsStr>) -> PathBuf {
    let configured = configured
        .map(PathBuf::from)
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or_else(|| root.join("target"));
    if configured.is_relative() {
        root.join(configured)
    } else {
        configured
    }
}

/// Whether the cross target's standard library is installed.
enum TargetState {
    Installed,
    Missing,
    /// No `rustup` to ask, or an answer that could not be read: cargo decides.
    Unknown,
}

fn target_state(root: &Path) -> TargetState {
    let rustup = env::var_os("RUSTUP").unwrap_or_else(|| OsString::from("rustup"));
    let output = Command::new(rustup)
        .args(["target", "list", "--installed"])
        .current_dir(root)
        .stderr(Stdio::null())
        .output();
    let Ok(output) = output else {
        return TargetState::Unknown;
    };
    if !output.status.success() {
        return TargetState::Unknown;
    }
    let listed = String::from_utf8_lossy(&output.stdout);
    if listed.lines().any(|line| line.trim() == TARGET) {
        TargetState::Installed
    } else {
        TargetState::Missing
    }
}

/// The stand-in's two installed names, compiled on demand.
struct Standin {
    cc: PathBuf,
    ar: PathBuf,
}

fn ensure_standin(dir: &Path) -> Result<Standin, String> {
    let folder = dir.join("standin");
    fs::create_dir_all(&folder)
        .map_err(|error| format!("could not create {}: {error}", folder.display()))?;
    let source = folder.join("standin.rs");
    // Rewrite only when the text differs, so the compile stays cached between
    // runs; a rewrite also drops the two binaries, which are then stale.
    let stale = fs::read_to_string(&source).map(|text| text != STANDIN_SOURCE);
    let stale = stale.unwrap_or(true);
    if stale {
        fs::write(&source, STANDIN_SOURCE)
            .map_err(|error| format!("could not write {}: {error}", source.display()))?;
    }
    let cc = folder.join(CC_NAME);
    let ar = folder.join(AR_NAME);
    if stale || !cc.exists() || !ar.exists() {
        compile_standin(&source, &cc, &ar)?;
    }
    Ok(Standin { cc, ar })
}

/// Compiles the stand-in once and installs it under both names.
///
/// Both names are cleared first: `rustc` can put its output in place by
/// renaming over an old one, and a name left standing would then keep the
/// binary this compile discarded. The archiver's name is a link to the
/// compiler's rather than a copy of it, because the stand-in takes its role
/// from the name it was invoked under and the two are the same program; a
/// second file, copied and then executed at once, came back `ETXTBSY` on a
/// loaded host, which would fail this check for a reason that has nothing to
/// do with the tree it is checking.
fn compile_standin(source: &Path, cc: &Path, ar: &Path) -> Result<(), String> {
    for path in [cc, ar] {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("could not remove {}: {error}", path.display())),
        }
    }
    let rustc = env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
    let status = Command::new(rustc)
        .args(["--edition", "2021", "-O", "-o"])
        .arg(cc)
        .arg(source)
        .status()
        .map_err(|error| format!("could not run rustc to build the stand-in: {error}"))?;
    if !status.success() {
        return Err(format!("rustc refused the stand-in source ({status})"));
    }
    fs::hard_link(cc, ar)
        .map_err(|error| format!("could not install {AR_NAME} as a link to {CC_NAME}: {error}",))?;
    Ok(())
}

/// The workspace members, by name, in sorted order.
fn member_names(root: &Path) -> Result<BTreeSet<String>, String> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    // Cargo's stderr is captured rather than nulled: it is where a failed
    // `cargo metadata` says why, and formatting the failure out of a nullled
    // pipe reported `cargo metadata failed:` with nothing after it. On success
    // the bytes go unread, so none of them reach the check's own output.
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--locked", "--format-version", "1"])
        .current_dir(root)
        .output()
        .map_err(|error| format!("could not run cargo metadata: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        let reason = reason.trim();
        return Err(if reason.is_empty() {
            format!(
                "cargo metadata failed with {status} and said nothing on stderr",
                status = output.status
            )
        } else {
            format!("cargo metadata failed: {reason}")
        });
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cargo metadata gave no JSON: {error}"))?;
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("cargo metadata listed no packages")?;
    let members = workspace_members(packages);
    if members.is_empty() {
        return Err("cargo metadata listed no workspace member".to_owned());
    }
    Ok(members)
}

/// The workspace's own members, by name: the packages `cargo metadata` lists
/// with no source of their own. A member's `source` is JSON `null`, which
/// `serde_json` hands back as `Value::Null` and not as an absent key, so both
/// spellings count and a registry package's does not — a filter that read only
/// the absent key collected nothing, and the coverage line would have counted
/// every member as unreached.
fn workspace_members(packages: &[serde_json::Value]) -> BTreeSet<String> {
    packages
        .iter()
        .filter(|package| match package.get("source") {
            None | Some(serde_json::Value::Null) => true,
            Some(_) => false,
        })
        .filter_map(|package| package.get("name").and_then(|n| n.as_str()))
        .map(str::to_owned)
        .collect()
}

/// One cross clippy run: its exit status and everything it printed.
struct Outcome {
    success: bool,
    output: String,
    failures: Vec<String>,
}

/// Kills and reaps the cargo `cross_clippy` spawned and hands back the message
/// one of its error paths fails with, so that no path out of this function can
/// leave a process running or a child unreaped. Dropping a `Child` does
/// neither, and the stand-ins write into a folder of this check's own: a cargo
/// left behind would keep writing there after the task reported failure.
fn reap_and_fail(child: &mut Child, message: &str) -> String {
    let _ = child.kill();
    let _ = child.wait();
    message.to_owned()
}

fn cross_clippy(root: &Path, dir: &Path, standin: &Standin) -> Result<Outcome, String> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let mut command = Command::new(&cargo);
    command
        .args(clippy_args())
        .current_dir(root)
        .env("CARGO_TARGET_DIR", dir)
        .env("DOCS_RS", "1")
        .env(TYPECHECK_MARKER, "1")
        .env(tool_var("CC"), &standin.cc)
        .env(tool_var("CXX"), &standin.cc)
        .env(tool_var("AR"), &standin.ar)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    // Cargo prints its progress and every diagnostic on stderr, so that pipe
    // is drained on a thread while this one reads stdout: both echo live, and
    // both are kept for the report.
    //
    // Both pipes are taken before that thread exists, so an error on either
    // path returns with no reader thread spawned. Dropping a `Child` neither
    // kills the process nor reaps it, so a path that failed after the spawn
    // and left the child dropped would let the cross compile outlive the task
    // that was told to fail; `reap_and_fail` is what keeps that from happening,
    // on the two pipe paths and on the wait below.
    //
    // The echo inside `drain` was that path. `print!` and `eprint!` panic on a
    // write error, so a stdout the reader had closed — `cargo xtask check
    // --windows | head`, with Rust ignoring `SIGPIPE` — unwound through here
    // with the child dropped and the cargo left running. It does not panic
    // now: a sink that refuses a write stops the echo and the read goes on.
    let stderr = match child.stderr.take() {
        Some(pipe) => pipe,
        None => return Err(reap_and_fail(&mut child, "cargo gave no stderr pipe")),
    };
    let stdout = match child.stdout.take() {
        Some(pipe) => pipe,
        None => return Err(reap_and_fail(&mut child, "cargo gave no stdout pipe")),
    };
    let worker = thread::spawn(move || {
        let mut sink = io::stderr();
        drain(stderr, &mut sink)
    });
    let mut sink = io::stdout();
    let printed = drain(stdout, &mut sink);
    let status = match child.wait() {
        Ok(status) => status,
        Err(error) => {
            // The kill closes the pipe, so the reader reaches its end; join it
            // before returning. Dropping the handle instead leaves the task
            // exiting with a thread still holding a copy of the log, which is
            // the same shape of leak `reap_and_fail` exists to close on the
            // process side.
            let problem = reap_and_fail(&mut child, &format!("could not wait for cargo: {error}"));
            let _ = worker.join();
            return Err(problem);
        }
    };
    let checked = worker
        .join()
        .map_err(|_| "the stderr reader stopped".to_owned())?;
    let mut output = printed;
    output.push_str(&checked);
    Ok(Outcome {
        success: status.success(),
        failures: failing_packages(&output),
        output,
    })
}

/// The environment variable `cc-rs` reads for one tool of this target: its
/// prefix, an underscore, then the target with every `-` and `.` an `_`, in
/// the target's own case. `cc-rs` tries four names in order — the target as
/// written, that with `-` and `.` replaced, `TARGET_` and the prefix, and the
/// bare prefix — and on a host that is not Windows it compares each exactly,
/// so an upper-cased spelling is passed over and `cc-rs` goes on to look for
/// `cl.exe`, which no stand-in can answer for.
fn tool_var(prefix: &str) -> String {
    format!(
        "{prefix}_{}",
        TARGET
            .chars()
            .map(|c| if c == '-' || c == '.' { '_' } else { c })
            .collect::<String>()
    )
}

/// Copies one pipe to `sink` and returns every byte the pipe held.
///
/// A sink that refuses a write stops the echo and nothing else. `print!` and
/// `eprint!` panic on one, and a panic in here unwinds out of `cross_clippy`
/// with the cargo `Child` still alive: dropping a `Child` neither kills nor
/// reaps it, so the cross compile would outlive the task that was told to
/// fail and would go on writing into this check's own target folder, which is
/// the leak `reap_and_fail` exists to close. The path is reachable from a
/// command line rather than only in theory — `cargo xtask check --windows |
/// head` closes stdout for real, and Rust ignores `SIGPIPE`, so the write
/// comes back `EPIPE` instead of killing the process.
///
/// A sink the caller closed is the caller's choice, so the echo stops in
/// silence and no note goes into what is returned: the bytes are accumulated
/// whatever the sink does, and the report keeps the whole of the run.
fn drain<R: Read, W: Write>(pipe: R, sink: &mut W) -> String {
    let mut text = String::new();
    let mut reader = io::BufReader::new(pipe);
    let mut echo = true;
    loop {
        let mut line = Vec::new();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) => {
                text.push_str(&format!("\n[the reader stopped: {error}]\n"));
                break;
            }
        }
        let line = String::from_utf8_lossy(&line);
        if echo && sink.write_all(line.as_bytes()).is_err() {
            // A sink that has refused one write has no reason to take the
            // next, so the echo stops and the read does not.
            echo = false;
        }
        text.push_str(&line);
    }
    text
}

/// The packages the run blamed, by name, in the order it met them. Cargo names
/// a crate twice over: `could not compile` for a diagnostic and `failed to run
/// custom build command for` for a build script.
fn failing_packages(text: &str) -> Vec<String> {
    const MARKERS: [&str; 2] = [
        "could not compile `",
        "failed to run custom build command for `",
    ];
    let mut names: Vec<String> = Vec::new();
    for line in text.lines() {
        for marker in MARKERS {
            let Some((_, rest)) = line.split_once(marker) else {
                continue;
            };
            let Some((quoted, _)) = rest.split_once('`') else {
                continue;
            };
            // A build-script line carries a version and a path after the name:
            // "ring v0.17.14". Both go with it, so that the name this reports
            // is the name the coverage line counts and the two can be read
            // against each other. Splitting on the space and the parenthesis
            // takes the name; a name with no space in it is the same either
            // way, and one with a space is not.
            let name = quoted.split([' ', '(']).next().unwrap_or(quoted);
            if !names.iter().any(|seen| seen == name) {
                names.push((*name).to_owned());
            }
        }
    }
    names
}

/// The members the run announced: the ones Cargo reported as `Checking` or
/// `Compiling`. Cargo prints nothing for a unit it found up to date, so this is
/// a floor and not the run's coverage — [`coverage_lines`] is what turns it
/// into a claim, and only a run that did not finish clean needs one.
fn reached_members(text: &str, members: &BTreeSet<String>) -> BTreeSet<String> {
    let mut reached = BTreeSet::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(kind) = words.next() else { continue };
        if kind != "Checking" && kind != "Compiling" {
            continue;
        }
        let Some(name) = words.next() else { continue };
        if members.contains(name) {
            reached.insert((*name).to_owned());
        }
    }
    reached
}

/// Joins `text` at `width` columns, for a list of names too long for one line.
fn wrap(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut column = 0;
    for word in text.split(' ') {
        if column > 0 && column + 1 + word.len() > width {
            out.push('\n');
            column = 0;
        } else if column > 0 {
            out.push(' ');
            column += 1;
        }
        out.push_str(word);
        column += word.len();
    }
    out
}

/// The C and C++ tool stand-in, compiled with the host `rustc` when the check
/// runs. It is a program of its own: a build script starts it as a process, so
/// it cannot share code with this crate.
const STANDIN_SOURCE: &str = r#"// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//! The C and C++ tool stand-in of `cargo xtask check --windows` (Q818).
//!
//! A cross type check never uses what a C compiler produces, but the build
//! scripts still run and still ask for one. This program stands in for the
//! compiler and the archiver of an MSVC target: named through `CC_<target>`,
//! `CXX_<target>` and `AR_<target>`, it creates the output files a compile or
//! an archive asks for and exits, so a build script that only needs the files
//! to exist gets past them.
//!
//! Everything it writes is empty. An empty object or library holds no symbols,
//! so a link of a real build fails, and a command that would link is refused
//! here by name before anything is written. The check that compiles this
//! program gives it a target folder of its own, so no stand-in artifact can
//! reach a build that is not a check.
//!
//! Its role follows the name it was installed under, because a compile and an
//! archive spell the same request differently: `cc-standin` and `ar-standin`.
//! Set `FERROAN_STANDIN_LOG` to a file path to append every command line it is
//! called with; the check does not set it.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// What the build script asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Compile,
    Archive,
}

impl Role {
    fn of(invoked: &str) -> Role {
        let stem = Path::new(invoked)
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if stem.starts_with("ar") {
            Role::Archive
        } else {
            Role::Compile
        }
    }

    fn label(self) -> &'static str {
        match self {
            Role::Compile => "cc",
            Role::Archive => "ar",
        }
    }
}

/// What to do with the command line.
enum Plan {
    /// Write each path, creating its parent folders. A path ending in a
    /// separator is a folder, and `/Fo` names one when it does.
    Create(Vec<PathBuf>),
    /// Nothing to do: a version probe, a help request, a flag test.
    Quiet,
    /// Refuse, with the reason.
    Refuse(String),
}

fn main() -> ExitCode {
    let invoked = env::args().next().unwrap_or_default();
    let role = Role::of(&invoked);
    let given: Vec<String> = env::args().skip(1).collect();
    let argv = match expand(&given) {
        Ok(argv) => argv,
        Err(problem) => return refuse(role, &problem, &given),
    };
    if let Some(path) = env::var_os("FERROAN_STANDIN_LOG") {
        log(&PathBuf::from(path), role, &argv);
    }
    let plan = match role {
        Role::Compile => plan_compile(&argv),
        Role::Archive => plan_archive(&argv),
    };
    match plan {
        Plan::Create(outputs) => match create(&outputs) {
            Ok(()) => ExitCode::SUCCESS,
            Err(problem) => refuse(role, &problem, &argv),
        },
        Plan::Quiet => ExitCode::SUCCESS,
        Plan::Refuse(problem) => refuse(role, &problem, &argv),
    }
}

fn refuse(role: Role, problem: &str, argv: &[String]) -> ExitCode {
    eprintln!("windows-check stand-in ({}): refusing: {problem}", role.label());
    eprintln!("windows-check stand-in ({}): command line: {}", role.label(), argv.join(" "));
    ExitCode::FAILURE
}

/// Replaces every `@file` argument with the words that file holds, so a
/// response file costs nothing. A response file holding another is refused:
/// one level is what a compiler driver writes.
fn expand(argv: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for arg in argv {
        let Some(file) = arg.strip_prefix('@') else {
            out.push(arg.clone());
            continue;
        };
        let text = fs::read_to_string(file)
            .map_err(|error| format!("could not read the response file {file}: {error}"))?;
        for word in split_words(&text) {
            if word.starts_with('@') {
                return Err(format!("the response file {file} holds another: {word}"));
            }
            out.push(word);
        }
    }
    Ok(out)
}

/// Splits response-file text on whitespace, honouring double quotes.
fn split_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in text.chars() {
        if character == '"' {
            quoted = !quoted;
        } else if character.is_whitespace() && !quoted {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// The flags that name an output file, in the spellings a compiler driver comes
/// in. `cc-rs` 1.11.2 writes the object of an MSVC-family compile as `-Fo` with
/// the path attached (`command_helpers.rs` 686–688) and of every other family
/// as `-o` with the path as the next argument (690), so both spellings of both
/// are here; `/Fo` is the slash form a hand-written build script and the unit
/// tests below use. Each takes its value attached (`-Foobj`, `/Foobj`) or as the
/// next argument.
///
/// `-Tp` and `/Tc` are not in this list and must not be added to it. `-Tp<src>`
/// names the C++ *source* a compile reads (`cc-rs` 1.11.2 `lib.rs` 2689–2691),
/// and `/Tc` names no file at all, so a list that took them as outputs wrote an
/// empty file over an input: measured against a stand-in built from the source
/// before this correction, `-c /Tpsrc/a.c` left `src/a.c` at 0 bytes. The unit
/// test `the_standin_leaves_a_source_intact` holds that, and the coverage the
/// README claims — the stand-in creates the files a compile names — needs `-Fo`
/// above, because without it a real MSVC compile of this workspace named an
/// object and got none.
const OUTPUT_FLAGS: [&str; 3] = ["-o", "-Fo", "/Fo"];

/// A compile asks for objects. Anything else that names an output, or a link
/// flag, is refused: this stand-in has nothing to give a linker.
fn plan_compile(argv: &[String]) -> Plan {
    let mut outputs: Vec<PathBuf> = Vec::new();
    let mut compiles = false;
    let mut index = 0;
    while index < argv.len() {
        let arg = argv[index].as_str();
        if arg == "-c" || arg == "/c" {
            compiles = true;
            index += 1;
            continue;
        }
        if let Some(flag) = OUTPUT_FLAGS.iter().find(|flag| arg.starts_with(**flag)) {
            let attached = &arg[flag.len()..];
            let value = if attached.is_empty() {
                match argv.get(index + 1) {
                    Some(next) => {
                        index += 1;
                        next.as_str()
                    }
                    None => return Plan::Refuse(format!("{flag} with no file after it")),
                }
            } else {
                attached
            };
            outputs.push(PathBuf::from(value));
            index += 1;
            continue;
        }
        if arg.starts_with("/Fe") || arg.starts_with("-Wl,") || is_link_flag(arg) {
            return Plan::Refuse(format!("{arg} links a program or a shared library"));
        }
        index += 1;
    }
    if compiles {
        return Plan::Create(outputs);
    }
    // A compiler driver probes its own family by preprocessing a file and
    // reading the compiler's macros out of the answer, and then asks whether
    // the driver takes cl-style flags. `cc-rs` 1.11.2 reads the two together
    // (`tool.rs` 264–285): the stand-in defines no macro, so the `-E` probe at
    // 320 finds none, and `-?` exits 0, so the driver takes cl-style flags;
    // that pair selects the MSVC family at 285, which is the family CI's
    // Windows job compiles for and the reason the command lines carry `-nologo`
    // and `-MD`. The empty answer alone would not do it: were `-?` to fail, the
    // same empty answer leaves the driver with nothing to go on and it falls
    // back to the GNU family taken from the program's name (`tool.rs` 406), and
    // the compile stops spelling its object `-Fo`.
    if argv.iter().any(|arg| arg == "-E") {
        return Plan::Quiet;
    }
    if !outputs.is_empty() {
        return Plan::Refuse(format!(
            "a command with no compile flag that names {} outputs",
            outputs.len()
        ));
    }
    if argv.iter().any(|arg| is_source(arg)) {
        return Plan::Refuse("a source file with no compile flag".to_owned());
    }
    Plan::Quiet
}

/// An archive names the library it writes. It never links, so the only command
/// refused here is one that asks for a shared object.
fn plan_archive(argv: &[String]) -> Plan {
    let mut outputs: Vec<PathBuf> = Vec::new();
    for arg in argv {
        let arg = arg.as_str();
        if let Some(rest) = arg.strip_prefix("-out:").or_else(|| arg.strip_prefix("/OUT:")) {
            outputs.push(PathBuf::from(rest));
        } else if is_link_flag(arg) {
            return Plan::Refuse(format!("{arg} links a program or a shared library"));
        } else {
            let lower = arg.to_lowercase();
            if lower.ends_with(".a") || lower.ends_with(".lib") {
                outputs.push(PathBuf::from(arg));
            }
        }
    }
    if outputs.is_empty() {
        return Plan::Refuse("an archive command that names no archive".to_owned());
    }
    Plan::Create(outputs)
}

fn is_link_flag(arg: &str) -> bool {
    matches!(
        arg,
        "-shared" | "/LD" | "/LDd" | "--shared" | "-dynamiclib" | "-fuse-ld=lld"
    )
}

fn is_source(arg: &str) -> bool {
    let lower = arg.to_lowercase();
    [".c", ".cc", ".cpp", ".cxx", ".m", ".mm", ".s", ".asm"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

/// Writes every path, creating the parents. A path that ends in a separator is
/// a folder, which is what `/Fo` names when one compile writes several objects;
/// a host that is not Windows separates a path with `/`.
fn create(outputs: &[PathBuf]) -> Result<(), String> {
    for output in outputs {
        if output.to_string_lossy().ends_with('/') {
            fs::create_dir_all(output)
                .map_err(|error| format!("could not create {}: {error}", output.display()))?;
            continue;
        }
        if let Some(parent) = output.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
            }
        }
        fs::write(output, b"")
            .map_err(|error| format!("could not write {}: {error}", output.display()))?;
    }
    Ok(())
}

fn log(path: &Path, role: Role, argv: &[String]) {
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{}: {}", role.label(), argv.join(" "));
    }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// Compiles [`STANDIN_SOURCE`] once and installs it under both names.
    struct Fixture {
        dir: ferroan_testkit::TempDir,
    }

    impl Fixture {
        fn new() -> Fixture {
            let dir = ferroan_testkit::TempDir::new("ferroan-windows-standin");
            let source = dir.path().join("standin.rs");
            fs::write(&source, STANDIN_SOURCE).expect("write the stand-in source");
            let cc = dir.path().join(CC_NAME);
            compile_standin(&source, &cc, &dir.path().join(AR_NAME)).expect("compile the stand-in");
            Fixture { dir }
        }

        fn invoke(&self, name: &str, args: &[&str]) -> std::process::Output {
            Command::new(self.dir.path().join(name))
                .args(args)
                .current_dir(self.dir.path())
                .output()
                .expect("run the stand-in")
        }

        fn exists(&self, path: &str) -> bool {
            self.dir.path().join(path).exists()
        }

        /// Every file under the fixture, as a slash-separated path from its
        /// root, sorted. A stand-in that wrote a file no command line named
        /// would show up here and nowhere else, so the test that drives six
        /// command lines can say what the run left behind and not only that
        /// the six objects are there.
        fn files(&self) -> Vec<String> {
            fn walk(dir: &Path, root: &Path, found: &mut Vec<String>) {
                for entry in fs::read_dir(dir).expect("read the fixture folder") {
                    let path = entry.expect("read a fixture entry").path();
                    if path.is_dir() {
                        walk(&path, root, found);
                    } else {
                        let relative = path.strip_prefix(root).expect("under the fixture");
                        found.push(relative.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
            let mut found = Vec::new();
            walk(self.dir.path(), self.dir.path(), &mut found);
            found.sort();
            found
        }
    }

    #[test]
    fn the_standin_creates_what_a_compile_asks_for() {
        let fixture = Fixture::new();
        // What the fixture holds before a single stand-in run: the source it
        // was compiled from and the two names the stand-in is installed under.
        let before = fixture.files();
        for args in [
            vec!["-c", "src/a.c", "-o", "obj/a.o"],
            vec!["/c", "/Foobj/b.obj", "src/b.cpp"],
            vec!["-I", "inc", "-o", "obj/c.o", "-c", "src/c.c"],
            vec![
                "/nologo",
                "/std:c++17",
                "/c",
                "/Fo",
                "obj/d.obj",
                "src/d.cpp",
            ],
            // The two spellings `cc-rs` 1.11.2 emits for this target: the
            // object of an MSVC-family compile as `-Fo` with the path attached
            // (`command_helpers.rs` 686–688), after `-nologo` and the CRT flag
            // (`lib.rs` 2990–3006), and the same flag with the path as the next
            // argument. A command of the first shape returned `Create` with no
            // paths while this list held `/Fo` and not `-Fo`, so the run passed
            // and named no object.
            vec![
                "-nologo",
                "-MD",
                "-O2",
                "-Iinc",
                "-Foobj/e.obj",
                "-c",
                "src/e.c",
            ],
            vec!["-nologo", "-MD", "-Fo", "obj/f.obj", "-c", "src/f.c"],
        ] {
            let output = fixture.invoke(CC_NAME, &args);
            assert!(
                output.status.success(),
                "{} refused: {}",
                CC_NAME,
                String::from_utf8_lossy(&output.stderr)
            );
        }
        assert!(fixture.exists("obj/a.o"));
        assert!(fixture.exists("obj/b.obj"));
        assert!(fixture.exists("obj/c.o"));
        assert!(fixture.exists("obj/d.obj"));
        assert!(fixture.exists("obj/e.obj"));
        assert!(fixture.exists("obj/f.obj"));
        // And nothing beyond those six objects, which the assertions above
        // already name one by one.
        // `-nologo`, `-MD`, `-O2`, `-Iinc` and `/std:c++17` name no file, and a
        // stand-in that read one of them as an output would write a stray into
        // the folder the build script runs in — for a C build script the
        // package's own source tree and not this check's target folder, where
        // the module doc says every artifact lands. Measured against the list
        // above no stray appears: `-nologo` does not start with `-o`, its
        // second character being `n`, and the same holds for every other flag
        // on these six lines.
        let mut expected = before;
        for name in [
            "obj/a.o",
            "obj/b.obj",
            "obj/c.o",
            "obj/d.obj",
            "obj/e.obj",
            "obj/f.obj",
        ] {
            expected.push(name.to_owned());
        }
        expected.sort();
        assert_eq!(fixture.files(), expected);
    }

    #[test]
    fn the_standin_creates_the_folder_a_compile_names() {
        let fixture = Fixture::new();
        let output = fixture.invoke(CC_NAME, &["/c", "/Fo", "objs/", "src/a.cpp"]);
        assert!(output.status.success());
        assert!(fixture.dir.path().join("objs").is_dir());
    }

    /// `-Tp<src>` names the C++ *source* a compile reads and `/Tc` names no file
    /// at all, so neither may be read as an output: a stand-in that took them as
    /// one wrote an empty file over the input. Measured against a stand-in built
    /// from the source before the correction, `-c /Tpsrc/a.c` left `src/a.c` at
    /// 0 bytes and `-c /Tc src/a.c` did the same by taking the source as the
    /// value of a flag it read as empty. The four shapes below are the ones
    /// `cc-rs` 1.11.2 produces for a `.cc` source under the MSVC family
    /// (`lib.rs` 2689–2691) and the slash spellings a build script may write by
    /// hand.
    #[test]
    fn the_standin_leaves_a_source_intact() {
        let fixture = Fixture::new();
        let body = b"int f(void){return 1;}\n";
        for (name, object, args) in [
            (
                "g.cc",
                "obj/g.obj",
                vec!["-nologo", "-MD", "-Foobj/g.obj", "-c", "-Tpsrc/g.cc"],
            ),
            (
                "h.cpp",
                "obj/h.obj",
                vec!["-nologo", "-MD", "-Foobj/h.obj", "-c", "/Tpsrc/h.cpp"],
            ),
            (
                "i.c",
                "obj/i.obj",
                vec!["-nologo", "-MD", "-Foobj/i.obj", "-c", "/Tc", "src/i.c"],
            ),
            (
                "j.cpp",
                "obj/j.obj",
                vec![
                    "-nologo",
                    "-MD",
                    "-Fo",
                    "obj/j.obj",
                    "-c",
                    "/Tp",
                    "src/j.cpp",
                ],
            ),
        ] {
            let source = fixture.dir.path().join("src").join(name);
            fs::create_dir_all(source.parent().expect("the source has a folder"))
                .expect("create the source folder");
            fs::write(&source, body).expect("write the source");
            let output = fixture.invoke(CC_NAME, &args);
            assert!(
                output.status.success(),
                "{} refused: {}",
                CC_NAME,
                String::from_utf8_lossy(&output.stderr)
            );
            let held = fs::read(&source).expect("read the source back");
            assert_eq!(
                held,
                body,
                "{} wrote over the source it was given: {}",
                CC_NAME,
                args.join(" ")
            );
            assert!(
                fixture.exists(object),
                "{} named no object for: {}",
                CC_NAME,
                args.join(" ")
            );
        }
    }

    #[test]
    fn the_standin_refuses_a_command_that_would_link() {
        let fixture = Fixture::new();
        for args in [
            vec!["obj/a.o", "-o", "prog"],
            vec!["/c", "/Fe:prog.exe", "obj/a.obj"],
            vec!["-shared", "-o", "libx.so", "obj/a.o"],
            vec!["/LD", "/Fe:x.dll", "obj/a.obj"],
        ] {
            let output = fixture.invoke(CC_NAME, &args);
            assert!(
                !output.status.success(),
                "{} took a link command: {}",
                CC_NAME,
                args.join(" ")
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.contains("refusing"), "no reason given: {stderr}");
        }
        assert!(!fixture.exists("prog"));
        assert!(!fixture.exists("libx.so"));
    }

    /// Every flag the stand-in's `is_link_flag` names, each one alone in a
    /// command that is otherwise a compile, so the refusal can only come from
    /// that flag. The list is written out here rather than read from
    /// `STANDIN_SOURCE`: read from there it would agree with whatever the
    /// stand-in says, and a flag dropped from the list would leave this green.
    #[test]
    fn the_standin_refuses_every_flag_that_names_a_linker() {
        let fixture = Fixture::new();
        for flag in [
            "-shared",
            "/LD",
            "/LDd",
            "--shared",
            "-dynamiclib",
            "-fuse-ld=lld",
        ] {
            let output = fixture.invoke(CC_NAME, &["-c", flag, "src/a.c"]);
            assert!(
                !output.status.success(),
                "{CC_NAME} took a compile carrying {flag}"
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains(flag),
                "the reason for refusing {flag} does not name it: {stderr}"
            );
            assert!(!fixture.exists("a.c.o"));
        }
    }

    /// The two probes `cc-rs` 1.11.2 reads together to settle the compiler
    /// family (`tool.rs` 264–285): `-E` over its probe source, which must exit 0
    /// with nothing on stdout, and `-?`, which must exit 0. The pair is what
    /// selects the MSVC family; an empty `-E` answer on its own would leave the
    /// driver to fall back to GNU from the program's name (`tool.rs` 406).
    #[test]
    fn the_standin_answers_a_probe_without_writing() {
        let fixture = Fixture::new();
        // The folder as the compile of the fixture left it, read here and not
        // assumed from a list of names: a bare `rustc` carries debug info by
        // default, and on Windows that debug info is a `cc-standin.pdb` file
        // beside the binary, which a list naming only the source and the two
        // installed names would not know. A probe is asked to add nothing to
        // whatever the compile left, so the compile's own folder is the base.
        let before = fixture.files();
        for args in [
            vec!["--version"],
            vec!["-dumpversion"],
            vec!["-?"],
            vec!["-E", "src/probe.c"],
            vec![],
        ] {
            let output = fixture.invoke(CC_NAME, &args);
            assert!(output.status.success(), "{} refused a probe", CC_NAME);
            assert!(output.stdout.is_empty(), "a probe wrote to stdout");
        }
        assert_eq!(fixture.files(), before, "a probe left a file behind");
    }

    #[test]
    fn the_standin_creates_what_an_archive_asks_for() {
        let fixture = Fixture::new();
        // The MSVC archiver call of cc-rs, which names the archive twice.
        let output = fixture.invoke(
            AR_NAME,
            &["-out:x.lib", "-nologo", "x.lib", "a.obj", "b.obj"],
        );
        assert!(
            output.status.success(),
            "{} refused an archive: {}",
            AR_NAME,
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(fixture.exists("x.lib"));
        // The GNU form, for a target whose archiver is called that way.
        let output = fixture.invoke(AR_NAME, &["crs", "liby.a", "a.o", "b.o"]);
        assert!(output.status.success());
        assert!(fixture.exists("liby.a"));
        let output = fixture.invoke(AR_NAME, &["-shared", "-o", "libz.so", "a.o"]);
        assert!(!output.status.success(), "{} linked", AR_NAME);
    }

    #[test]
    fn the_standin_reads_a_response_file() {
        let fixture = Fixture::new();
        fs::write(
            fixture.dir.path().join("args.rsp"),
            "-c \"src/a b.c\" /Fo\"obj/c d.obj\"\n",
        )
        .expect("write the response file");
        let output = fixture.invoke(CC_NAME, &["@args.rsp"]);
        assert!(
            output.status.success(),
            "{} refused a response file: {}",
            CC_NAME,
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(fixture.exists("obj/c d.obj"));
        fs::write(fixture.dir.path().join("inner.rsp"), "@args.rsp\n")
            .expect("write the nested response file");
        let output = fixture.invoke(CC_NAME, &["@inner.rsp"]);
        assert!(!output.status.success(), "a nested response file was taken");
    }

    #[test]
    fn the_standin_logs_when_asked() {
        let fixture = Fixture::new();
        let log = fixture.dir.path().join("standin.log");
        let output = Command::new(fixture.dir.path().join(CC_NAME))
            .args(["-c", "src/a.c", "-o", "obj/a.o"])
            .current_dir(fixture.dir.path())
            .env("FERROAN_STANDIN_LOG", &log)
            .output()
            .expect("run the stand-in");
        assert!(output.status.success());
        let text = fs::read_to_string(&log).expect("read the log");
        assert!(text.contains("cc: -c src/a.c -o obj/a.o"), "{text}");
    }

    /// A sink that refuses every write: the shape a closed pipe gives back.
    struct BrokenSink;

    impl Write for BrokenSink {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the sink is closed",
            ))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the sink is closed",
            ))
        }
    }

    /// A sink that takes every write and keeps what it was given.
    struct RecordingSink(Vec<u8>);

    impl Write for RecordingSink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_reader_survives_a_sink_that_refuses_every_write() {
        // `print!` and `eprint!` panic when the write fails, and a panic
        // between `spawn()` and `wait()` drops the cargo `Child` un-killed
        // and un-reaped, so the cross compile outlives the task that was told
        // to fail and keeps writing into this check's own target folder. The
        // path is a command line away, not a hypothetical: `cargo xtask check
        // --windows | head` closes stdout, and Rust ignores `SIGPIPE`, so the
        // write comes back `EPIPE`. The reader must stop echoing and go on.
        let held = drain(&b"one\ntwo\n"[..], &mut BrokenSink);
        assert_eq!(held, "one\ntwo\n");
    }

    #[test]
    fn the_reader_echoes_what_the_pipe_held() {
        // The other half of the same function: a sink that takes the write
        // still gets every byte, so stopping the echo on an error did not
        // cost the live copy the comment above the pipes promises.
        let mut sink = RecordingSink(Vec::new());
        let held = drain(&b"first\nsecond\n"[..], &mut sink);
        assert_eq!(held, "first\nsecond\n");
        assert_eq!(String::from_utf8_lossy(&sink.0), "first\nsecond\n");
    }

    #[test]
    fn the_report_names_what_the_run_blamed() {
        let text = "   Compiling ring v0.17.14\n\
                    error: failed to run custom build command for `ring v0.17.14`\n\
                    error: could not compile `ferroan-scene` (lib) due to 2 previous errors\n\
                    error: could not compile `ferroan-scene` (lib test) due to previous error\n";
        assert_eq!(failing_packages(text), vec!["ring", "ferroan-scene"]);
        assert!(failing_packages("Finished dev profile").is_empty());
    }

    #[test]
    fn the_report_counts_the_members_the_run_reached() {
        let members: BTreeSet<String> = ["alpha", "beta", "gamma", "delta"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        // `delta` is announced with `Compiling`, the word Cargo uses for a
        // member whose build script ran and the one a build-script failure is
        // reported under, so a member of that family missing from the count is
        // the hole this test exists to close. `a dependency` is not a member,
        // so its line is counted under neither word.
        let text = "   Checking alpha v0.1.0 (/repo/crates/alpha)\n\
                    warning: unused\n\
                    Checking gamma v0.1.0 (/repo/crates/gamma)\n\
                    Compiling delta v0.1.0 (/repo/crates/delta)\n\
                    Compiling a dependency v1.0.0\n";
        let expected: BTreeSet<String> = ["alpha", "gamma", "delta"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(
            reached_members(text, &members),
            expected,
            "beta was never announced, and a dependency is not a member"
        );
    }

    #[test]
    fn only_a_linux_host_runs_the_leg_and_every_other_one_is_told() {
        assert_eq!(
            host_line("linux"),
            None,
            "Linux is the host the stand-in is verified on"
        );
        let windows = host_line("windows").expect("Windows is told why");
        assert!(windows.contains(TARGET), "{windows}");
        assert!(windows.contains("does nothing"), "{windows}");
        let macos = host_line("macos").expect("macOS is told why");
        assert!(macos.contains(TARGET), "{macos}");
        assert!(macos.contains("macos"), "{macos}");
        assert!(macos.contains("not run here"), "{macos}");
    }

    #[test]
    fn a_clean_run_covers_every_member_cargo_did_not_announce() {
        let members: BTreeSet<String> = ["alpha", "beta", "gamma"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        // Cargo announces only what it rebuilds, so a warm run announces two
        // of three and still type-checked all three.
        let announced = BTreeSet::from(["alpha".to_owned(), "gamma".to_owned()]);
        let (said, blamed) = coverage_lines(true, &announced, &members, &[], 67.5);
        assert_eq!(
            said,
            vec![format!(
                "windows: every one of the 3 members type-checked for {TARGET} in 67.5s."
            )]
        );
        assert!(blamed.is_empty(), "a clean run blames nothing: {blamed:?}");
    }

    #[test]
    fn a_failing_run_counts_the_member_it_blamed_as_uncovered() {
        let members: BTreeSet<String> = ["alpha", "beta", "gamma"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let announced = BTreeSet::from(["alpha".to_owned(), "gamma".to_owned()]);
        let failures = ["gamma".to_owned()];
        let (said, blamed) = coverage_lines(false, &announced, &members, &failures, 12.0);
        assert_eq!(
            said,
            vec![
                "windows: the run reached 1 of the 3 members in 12.0s.",
                "windows: the run reported gamma"
            ]
        );
        let blamed = blamed.join("\n");
        assert!(blamed.contains("the run did not finish clean"), "{blamed}");
        assert!(
            blamed.contains("the run did not cover 2 of the 3 members"),
            "{blamed}"
        );
        assert!(
            blamed.contains("beta, gamma"),
            "gamma was announced and then blamed, so it is not covered: {blamed}"
        );
    }

    #[test]
    fn a_member_is_the_package_cargo_gives_no_source() {
        let packages: Vec<serde_json::Value> = serde_json::from_str(
            r#"[{"name": "xtask", "source": null},
                {"name": "ferroan-scene"},
                {"name": "ring", "source": "registry+https://github.com/rust-lang/crates.io-index"},
                {"version": "1.0.0"}]"#,
        )
        .expect("the fixture parses");
        assert_eq!(
            workspace_members(&packages),
            BTreeSet::from(["xtask".to_owned(), "ferroan-scene".to_owned()]),
            "a null source and an absent one are both a member, and a registry source is not"
        );
    }

    #[test]
    fn the_target_folder_is_the_one_cargo_would_use() {
        let root = Path::new("/repo");
        assert_eq!(
            outer_target_dir(root, Some(OsStr::new("/srv/build"))),
            PathBuf::from("/srv/build")
        );
        assert_eq!(
            outer_target_dir(root, Some(OsStr::new("target"))),
            PathBuf::from("/repo/target")
        );
        assert_eq!(outer_target_dir(root, None), PathBuf::from("/repo/target"));
        assert_eq!(
            outer_target_dir(root, Some(OsStr::new(""))),
            PathBuf::from("/repo/target")
        );
    }

    #[test]
    fn the_tool_variables_carry_the_target() {
        // The spelling is `cc-rs`'s own second form, in the target's case: it
        // tries the target as written, this one, `TARGET_` plus the prefix and
        // the bare prefix, and on a host that is not Windows it compares each
        // exactly. An upper-cased name is passed over and the run goes looking
        // for `cl.exe`.
        assert_eq!(tool_var("CC"), "CC_x86_64_pc_windows_msvc");
        assert_eq!(tool_var("CXX"), "CXX_x86_64_pc_windows_msvc");
        assert_eq!(tool_var("AR"), "AR_x86_64_pc_windows_msvc");
    }

    #[test]
    fn the_scripting_build_script_reads_the_same_marker() {
        let root = crate::repo_root();
        let script = fs::read_to_string(root.join("crates/ferroan-scripting/build.rs"))
            .expect("read the build script");
        assert!(
            script.contains(TYPECHECK_MARKER),
            "the build script does not read {TYPECHECK_MARKER}"
        );
        // The skip has to come after the generated bindings: they are the only
        // artifacts this crate's Rust code includes.
        let bindings = script
            .find("generate_bindings(&manifest, &out)?")
            .expect("the build script generates its bindings");
        let marker = script
            .find(&format!("env::var_os(\"{TYPECHECK_MARKER}\")"))
            .expect("the build script reads the marker");
        assert!(
            bindings < marker,
            "the marker is read before the bindings are generated"
        );
    }

    #[test]
    fn the_wrap_keeps_every_word() {
        let text = "alpha, beta, gamma, delta, epsilon, zeta";
        let wrapped = wrap(text, 20);
        assert_eq!(
            wrapped.replace('\n', " ").split(' ').count(),
            text.split(' ').count()
        );
        for line in wrapped.lines() {
            assert!(line.len() <= 24, "line too long: {line}");
        }
    }
}
