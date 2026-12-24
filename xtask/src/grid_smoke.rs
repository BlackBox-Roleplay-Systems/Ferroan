// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Exercise the public persistent-grid commands, using their printed login
//! address and password file. A wire LogoutReply and settled Robust services
//! are both required before reusing the account.
//!
//! `--rust login` (Q815) checks the same commands with the seven services the
//! login subsumes on `ferroan-robust`, and adds the grid-info probe
//! [`probe_grid_info`] that records where the pin's `/get_grid_info` is
//! answered from.

#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const REPORT_LIMIT: usize = 64 * 1024;
const LOG_LIMIT: u64 = 16 * 1024 * 1024;
const REPORT_FIELDS: &[&str] = &[
    "login_uri",
    "robust_private_uri",
    "account",
    "password_file",
    "robust_pid",
    "home_pid",
    "neighbour_pid",
    "robust_public_http",
    "robust_private_http",
    "home_http",
    "home_udp",
    "neighbour_http",
    "neighbour_udp",
    "ferroan_commit",
    // Q815's three, the last two only on the `--rust login` form.
    "serves",
    "rust_http",
    "rust_services_pid",
];

pub(crate) fn run(rust_login: bool) -> ExitCode {
    #[cfg(target_os = "linux")]
    {
        crate::live::finish(run_linux(rust_login))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = rust_login;
        crate::live::finish(Err("cargo xtask live runs on Linux".into()))
    }
}

struct Report {
    login_uri: String,
    private_uri: String,
    password_file: PathBuf,
    pids: [u32; 3],
    /// Q815: the `ferroan-robust` listener and its process. `None` for the
    /// plain persistent grid, whose login is C# Robust's public port.
    rust: Option<(SocketAddr, u32)>,
    /// Which server answers which service, exactly as the report printed it.
    serves: String,
    tcp: [SocketAddr; 4],
    udp: [SocketAddr; 2],
}

impl Report {
    fn parse(text: &str) -> Result<Self, String> {
        if text.len() > REPORT_LIMIT {
            return Err("persistent grid report exceeds 64 KiB".into());
        }
        let mut fields = BTreeMap::new();
        for line in text.lines() {
            if let Some((key, value)) = line.split_once(": ")
                // Build progress precedes the report and may repeat labels.
                && REPORT_FIELDS.contains(&key)
                && fields.insert(key, value).is_some()
            {
                return Err("persistent grid report contains duplicate fields".into());
            }
        }
        let field = |key| {
            fields
                .get(key)
                .copied()
                .ok_or_else(|| format!("persistent grid report lacks {key}"))
        };
        let address = |key| -> Result<SocketAddr, String> {
            let value = field(key)?
                .parse::<SocketAddr>()
                .map_err(|_| format!("persistent grid report has invalid {key}"))?;
            if !value.ip().is_loopback() || value.port() == 0 {
                return Err(format!("persistent grid check requires loopback {key}"));
            }
            Ok(value)
        };
        let maybe_address = |key| -> Result<Option<SocketAddr>, String> {
            match fields.get(key) {
                None => Ok(None),
                Some(_) => address(key).map(Some),
            }
        };
        let pid = |key| -> Result<u32, String> {
            field(key)?
                .parse::<u32>()
                .ok()
                .filter(|pid| *pid > 1)
                .ok_or_else(|| format!("persistent grid report has invalid {key}"))
        };
        let tcp = [
            address("robust_public_http")?,
            address("robust_private_http")?,
            address("home_http")?,
            address("neighbour_http")?,
        ];
        let udp = [address("home_udp")?, address("neighbour_udp")?];
        let login_uri = field("login_uri")?;
        let private_uri = field("robust_private_uri")?;
        let rust = match (maybe_address("rust_http")?, fields.get("rust_services_pid")) {
            (None, None) => None,
            // Both come from the one flag, so a report carrying half of them
            // was not written by this harness.
            (Some(http), Some(text)) => Some((
                http,
                text.parse::<u32>()
                    .ok()
                    .filter(|pid| *pid > 1)
                    .ok_or("persistent grid report has invalid rust_services_pid")?,
            )),
            _ => {
                return Err("persistent grid report names half a rust services listener".into());
            }
        };
        // The printed login URL is the URL a viewer or a bot logs in at, so it
        // names whichever server answers login in this form.
        let login_server = match &rust {
            Some((http, _)) => {
                if login_uri != format!("http://{http}/") {
                    return Err(
                        "persistent grid printed a login URL that is not its Rust listener".into(),
                    );
                }
                "ferroan-robust"
            }
            None => {
                if login_uri != format!("http://{}/", tcp[0]) {
                    return Err(
                        "persistent grid printed URLs do not match its listeners".to_string()
                    );
                }
                "csharp-robust"
            }
        };
        if private_uri.trim_end_matches('/') != format!("http://{}", tcp[1]) {
            return Err("persistent grid printed URLs do not match its listeners".into());
        }
        // Q815: the report says which server answers which service, and it has
        // to agree with the login URL it printed beside it. Q816 moved the
        // grid-info surface with the login in the Rust form: `services_ini`
        // templates `[GridInfoService]` for `ferroan-robust` with its `login`
        // value naming that process's own port, so the server that answers
        // login is the server that answers the surface fetched from it. The
        // plain form keeps it with C# Robust, which templates the connector
        // unconditionally (`grid.rs`'s `robust_ini`).
        let serves = field("serves")?;
        let table = serves_table(serves)?;
        if serves_owner(&table, "login")? != login_server {
            return Err(format!(
                "persistent grid report says {login_server} answers login but prints {login_uri} as its login URL"
            ));
        }
        if serves_owner(&table, "gridinfo")? != login_server {
            return Err(format!(
                "persistent grid report says {login_server} answers login but keeps the grid-info surface elsewhere"
            ));
        }
        // The settle reads Presence and GridUser, and `--rust login` subsumes
        // both, so a report naming a Rust listener has to put those two there
        // as well: [`Report::probe_uri`] retargets on the listener alone, and a
        // report contradicting it would send the settle at a port that no
        // longer serves either (Q815).
        if rust.is_some() {
            for service in ["presence", "griduser"] {
                if serves_owner(&table, service)? != "ferroan-robust" {
                    return Err(format!(
                        "persistent grid report names a rust services listener but says {service} stays with csharp-robust"
                    ));
                }
            }
        }
        if field("account")? != "Test User" {
            return Err("persistent grid did not print its test account".into());
        }
        let commit = field("ferroan_commit")?;
        if commit.len() != 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("persistent grid did not print a full Ferroan commit".into());
        }
        let pids = [pid("robust_pid")?, pid("home_pid")?, pid("neighbour_pid")?];
        if pids[0] == pids[1] || pids[0] == pids[2] || pids[1] == pids[2] {
            return Err("persistent grid did not print three distinct processes".into());
        }
        // The Rust services listener is a fourth process, so a report that
        // names it under one of the three C# pids was not written by this
        // harness (Q815).
        if let Some((_, rust_pid)) = rust
            && pids.contains(&rust_pid)
        {
            return Err(
                "persistent grid printed the rust services pid as robust_pid, home_pid or neighbour_pid"
                    .into(),
            );
        }
        Ok(Self {
            login_uri: login_uri.to_owned(),
            private_uri: private_uri.trim_end_matches('/').to_owned(),
            password_file: PathBuf::from(field("password_file")?),
            pids,
            rust,
            serves: serves.to_owned(),
            tcp,
            udp,
        })
    }

    /// Where this check's service probes read Presence and GridUser from: the
    /// Rust listener under `--rust login`, which subsumes both, and C# Robust's
    /// private port otherwise, which serves both.
    ///
    /// This is the persistent form of the retarget `xtask/src/grid.rs` makes
    /// for the run form, where one name (`presence_upstream`) carries it to
    /// the settle, the online observation and the bot's own probes. Without
    /// it the settle here posts to a port that no longer serves the two
    /// services and waits for a state that service never writes, so the bot's
    /// login gate never opens; `docs/found/Q36g2.md` names the same failure
    /// from the other side, a probe "answered by something that is not a
    /// presence service".
    fn probe_uri(&self) -> String {
        match self.rust {
            Some((http, _)) => format!("http://{http}"),
            None => self.private_uri.clone(),
        }
    }
}

/// Q815: the report's service table, read as pairs. `contains` on the whole
/// line cannot see a service named twice: a table carrying both
/// `presence=ferroan-robust` and `presence=csharp-robust` satisfies every
/// assertion in [`Report::parse`] and still contradicts itself, and that is the
/// shape the first `rust_report()` fixture had, because it swapped a prefix of a
/// hand-written line and left the tail behind. A repeated name and a pair
/// carrying no server are each refused here, so a fixture cannot carry one by
/// accident and a report cannot reach the assertions with a contradiction in it.
/// An empty value lands in the second of those two arms, since splitting an
/// empty string yields one empty pair.
///
/// A name the assertions do not read is not refused: the producer's thirteen
/// names are pinned by `grid_up.rs`'s own test, and an extra name cannot move a
/// service. Ungated, because [`Report::parse`] is its only caller and is itself
/// ungated; the module-level `cfg_attr(not(target_os = "linux"),
/// allow(dead_code, unused_imports))` at the top of this file is what keeps the
/// Linux-only half of it from warning on another host.
fn serves_table(value: &str) -> Result<Vec<(&str, &str)>, String> {
    let mut table = Vec::new();
    for pair in value.split(", ") {
        let (name, server) = pair.split_once('=').ok_or_else(|| {
            format!("persistent grid report has a service pair with no server: {pair}")
        })?;
        if name.is_empty() || server.is_empty() {
            return Err(format!(
                "persistent grid report has an empty service pair: {pair}"
            ));
        }
        if table.iter().any(|(seen, _)| *seen == name) {
            return Err(format!("persistent grid report names {name} twice"));
        }
        table.push((name, server));
    }
    Ok(table)
}

/// Q815: who answers one service, by name. A name the table does not carry is
/// refused here rather than read as absent, so a report missing `griduser` and a
/// report saying `griduser=csharp-robust` under `--rust login` are told apart
/// instead of failing one substring test with one message.
fn serves_owner<'a>(table: &[(&'a str, &'a str)], name: &str) -> Result<&'a str, String> {
    table
        .iter()
        .find(|(service, _)| *service == name)
        .map(|(_, server)| *server)
        .ok_or_else(|| format!("persistent grid report does not name who answers {name}"))
}

#[cfg(target_os = "linux")]
fn run_linux(rust_login: bool) -> Result<String, String> {
    if crate::live::standalone_is_up()?.is_some() || crate::grid_state::survivor()?.is_some() {
        return Err(
            "a live harness is already running; stop it before the persistent grid check".into(),
        );
    }
    // One directory per form, so the two runs' bounded logs do not overwrite
    // each other when both are run in one sitting.
    let name = if rust_login {
        "persistent-grid-check-rust"
    } else {
        "persistent-grid-check"
    };
    let directory = if crate::ports::isolated() {
        crate::ports::run_root().join(name)
    } else {
        crate::live::live_root().join(name)
    };
    fs::create_dir_all(&directory).map_err(|_| "could not create persistent grid check logs")?;
    let mut observed = None;
    let outcome = (|| {
        let up: Vec<&str> = if rust_login {
            vec![
                "live", "up", "grid", "--region", "ferroan", "--rust", "login",
            ]
        } else {
            vec!["live", "up", "grid", "--region", "ferroan"]
        };
        let stdout = command(&up, &directory, "up", Duration::from_secs(600))?;
        let report = Report::parse(&read_text(&stdout, REPORT_LIMIT)?)?;
        // The form asked for and the report parsed must be one form. The flag
        // reaches the argv and the log directory and nothing past this line, so
        // the tie is what stops a plain report from passing the Rust check (Q815).
        report_matches_form(rust_login, &report)?;
        // The Rust services process is a fourth one to freeze and a fourth one
        // `live down` has to stop, so it joins the three below (Q815).
        let mut pids: Vec<u32> = report.pids.to_vec();
        if let Some((_, rust_pid)) = report.rust {
            pids.push(rust_pid);
        }
        let identities = pids
            .iter()
            .map(|pid| {
                crate::live::process_start_time(*pid)
                    .map(|start| (*pid, start))
                    .ok_or_else(|| format!("persistent grid process {pid} exited before login"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        observed = Some((report, identities));
        let report = &observed
            .as_ref()
            .ok_or("missing persistent grid observation")?
            .0;
        // The up report's service table, repeated in this check's own log so a
        // red run says which server answered which service without a reader
        // having to open the run directory (Q815).
        println!("persistent grid: {}", report.serves);
        probe_grid_info(report)?;
        let secret = fs::canonicalize(&report.password_file)
            .map_err(|_| "could not resolve the printed password file")?;
        let live_root = fs::canonicalize(crate::live::live_root())
            .map_err(|_| "could not resolve the live harness directory")?;
        if !secret.starts_with(live_root) {
            return Err("the printed password file is outside the live harness directory".into());
        }
        let password = read_text(&secret, 1024)?;
        let region_log = secret
            .parent()
            .unwrap_or(secret.as_path())
            .join("home/region.log");
        // The settle that gates every login, and the offline observation that
        // follows one, read Presence and GridUser. `--rust login` moves both to
        // the Rust listener, so they follow it there and stay on C# Robust's
        // private port in the plain form (Q815).
        let probe = report.probe_uri();
        let mut harness = crate::live::harness(
            &report.login_uri,
            &probe,
            &probe,
            password.trim(),
            "",
            &region_log,
        )?;
        harness.require_logout_reply = true;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|_| "could not start the persistent grid check runtime")?;
        runtime.block_on(async {
            for attempt in 1..=2 {
                tokio::time::timeout(
                    Duration::from_secs(120),
                    ferroan_bot::scenario::run("login", &harness),
                )
                .await
                .map_err(|_| format!("persistent grid login {attempt} timed out"))?
                .map_err(|error| {
                    let path = directory.join(format!("login-{attempt}.error"));
                    match crate::live::write_secret(&path, &error) {
                        Ok(()) => format!("persistent grid login {attempt} failed; private diagnostics: {}", path.display()),
                        Err(_) => format!("persistent grid login {attempt} failed; could not save private diagnostics"),
                    }
                })?;
                crate::grid::login_probe::offline(&probe).await?;
                println!("persistent grid: login {attempt} over {}, wire LogoutReply and offline service state passed", report.login_uri);
            }
            Ok::<(), String>(())
        })
    })();
    // Even a timed-out or interrupted startup can leave recorded children.
    let cleanup = command(
        &["live", "down"],
        &directory,
        "down",
        Duration::from_secs(150),
    );
    let stopped = if cleanup.is_ok() {
        verify_stopped(observed.as_ref())
    } else {
        Ok(())
    };
    let errors: Vec<_> = [outcome.err(), cleanup.err(), stopped.err()]
        .into_iter()
        .flatten()
        .collect();
    if errors.is_empty() {
        Ok("persistent grid: up, two logins, down passed; no owned process or TCP/UDP listener remains".into())
    } else {
        Err(errors.join("; "))
    }
}

/// Whether one fetch of `/get_grid_info` answered with the pin's grid-info
/// body. The pin writes `<gridinfo>`, one `<key>value</key>` per entry of its
/// `_info` map, and `</gridinfo>` (`GridInfoHandlers.cs` 218-229 at Pin10
/// `7dbaf74dd6`), and `_info["platform"] = "OpenSim"` (121) is one of those
/// entries, so both elements have to be present: a body carrying only the root
/// element is another server's.
///
/// Pure and beside the probe that reads it, because the live check witnesses
/// the two arms end to end but cannot tell a correct predicate from a weak
/// one. A predicate testing only the root element would pass the Rust arm,
/// whose login port answers 404 either way, and the plain arm, whose real body
/// carries both elements either way, so nothing but a test reddens on it.
#[cfg(any(target_os = "linux", test))]
fn grid_info_is_served(status: u16, body: &str) -> bool {
    status == 200 && body.contains("<gridinfo>") && body.contains("<platform>OpenSim</platform>")
}

/// Q816: whether a grid-info body advertises the login URL at the address this
/// fetch went to. Both surfaces serve the pin's `<gridinfo>` root and
/// `<platform>` element, so the `<login>` entry is the only part of the reply
/// that tells them apart, and it can: with `[GridInfoService]` present
/// `GridInfoHandlers.cs` 124-127 at Pin10 `7dbaf74dd6` copies **every key of the
/// section** into the reply, so `login` is the section's own templated value and
/// `assets::services_ini` templates it with ferroan-robust's own port.
///
/// Pure and beside the probe that reads it, for the reason `grid_info_is_served`
/// is, and one level sharper: the live check witnesses the arm end to end but
/// cannot tell a guard that names the fetched port from one that names any port,
/// because a forward to C# Robust answers with the public port's own entry and
/// from outside a correctly configured run both guards accept it. The `</login>`
/// terminator is what stops an address the right one extends from passing.
#[cfg(any(target_os = "linux", test))]
fn advertises_login_at(body: &str, http: &str) -> bool {
    body.contains(&format!("<login>http://{http}/</login>"))
}

/// Q815: the report this check parsed must be the report the form it asked for
/// produces. `run_linux` hands `rust_login` to the argv and the log directory and
/// to nothing else, so without a tie here a `live up grid --region ferroan --rust
/// login` that stopped honouring its flag would answer a plain report: the
/// grid-info probe would take its `None` arm, which C# Robust's public port
/// satisfies, the bot would log in over C# Robust, and the run would report the
/// Rust form as proved while proving the plain one.
///
/// Pure and beside the probe that reads it, for the reason `grid_info_is_served`
/// is: only the run witnesses either direction, and a run cannot tell a tie from
/// no tie, because from outside a plain report is what a broken one looks like.
#[cfg(any(target_os = "linux", test))]
fn report_matches_form(rust_login: bool, report: &Report) -> Result<(), String> {
    match (rust_login, report.rust.is_some()) {
        (true, true) | (false, false) => Ok(()),
        (true, false) => Err("the --rust login form's report carries no Rust listener".into()),
        (false, true) => Err("the plain form's report carries a Rust listener".into()),
    }
}

/// Q815: where the pin's grid-info surface is answered from, and what a viewer
/// is told to log in at.
///
/// `GridInfoServerInConnector.cs` 47-55 at Pin10 `7dbaf74dd6` registers
/// `/get_grid_info`, `/json_grid_info` and `/get_grid_stats` on the server its
/// connector is built with, which in this harness is C# Robust's public port:
/// `grid.rs`'s `robust_ini` templates that connector and its `[GridInfoService]`
/// section unconditionally. `ferroan-robust` serves the same three routes
/// (`crates/ferroan-robust/src/status.rs`) but only from an ini carrying
/// `[GridInfoService]`, and until Q816 refused that section beside
/// `[LoginService]`, so the login port did not answer it.
///
/// Q816 closed that: the merged root dispatch
/// (`docs/decisions/D-Q34f-the-profiles-and-grid-info-root-pair-is-refused.md`'s
/// named successor) owns `/` and answers `get_grid_info` over XML-RPC on it,
/// `services_ini` templates `[GridInfoService]` for `ferroan-robust` with its
/// `login` value naming that process's own port, and the two refusals in
/// `crates/ferroan-robust/src/main.rs` are gone. So the second arm below is
/// turned round: the Rust form's login port has to answer, and the body's
/// `<login>` entry has to name the port that was fetched — the one part of the
/// reply that tells this process's surface from a forward to C# Robust, since
/// both carry the pin's `<gridinfo>` root and `<platform>` element.
#[cfg(target_os = "linux")]
fn probe_grid_info(report: &Report) -> Result<(), String> {
    let (status, body) =
        crate::grid::http_get_url(&report.login_uri, "/get_grid_info").map_err(|error| {
            format!(
                "could not fetch /get_grid_info from {}: {error}",
                report.login_uri
            )
        })?;
    match &report.rust {
        // The plain form's login URL is C# Robust's public port, which is
        // where the pin serves it, so one fetch witnesses both.
        None => {
            if !grid_info_is_served(status, &body) {
                return Err(format!(
                    "C# Robust did not serve the pin's grid info on {}: status {status}",
                    report.tcp[0]
                ));
            }
            println!(
                "persistent grid: /get_grid_info answered by csharp-robust on {} with the pin's body",
                report.tcp[0]
            );
        }
        Some((http, _)) => {
            if !grid_info_is_served(status, &body) {
                return Err(format!(
                    "ferroan-robust did not serve the pin's grid info on its login port {http}: status {status}, body {body:?}"
                ));
            }
            // The advertised login URL is the one thing that tells this
            // process's surface from C# Robust's, so it names the port the
            // fetch went to and not the public one. The two messages spell the
            // entry out rather than sharing a variable with the predicate, so
            // what the run printed stays the text this row's witness recorded.
            if !advertises_login_at(&body, &http.to_string()) {
                return Err(format!(
                    "the grid info fetched from {http} does not advertise <login>http://{http}/</login>, so it is not this process's surface: {body:?}"
                ));
            }
            println!(
                "persistent grid: /get_grid_info answered by ferroan-robust on {http} with the pin's body, advertising <login>http://{http}/</login>"
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn leftover_grid_state() -> Option<PathBuf> {
    let legacy = crate::live::live_root().join("grid-state");
    if legacy.is_file() {
        return Some(legacy);
    }
    let runs = crate::live::live_root().join("runs");
    let entries = fs::read_dir(&runs).ok()?;
    for entry in entries.flatten() {
        let path = entry.path().join("grid-state");
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn verify_stopped(observed: Option<&(Report, Vec<(u32, u64)>)>) -> Result<(), String> {
    if let Some(path) = leftover_grid_state() {
        return Err(format!(
            "live down left grid process state behind ({})",
            path.display()
        ));
    }
    if let Some((report, identities)) = observed {
        // Every process the report named, the Rust services process included
        // (Q815): `live down` has to stop all of them.
        for (pid, start) in identities {
            if crate::live::process_start_time(*pid) == Some(*start) {
                return Err(format!(
                    "live down left persistent grid process {pid} alive"
                ));
            }
        }
        for addr in report
            .tcp
            .iter()
            .chain(report.rust.iter().map(|(addr, _)| addr))
        {
            match TcpStream::connect_timeout(addr, Duration::from_secs(1)) {
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {}
                _ => return Err(format!("live down did not close TCP listener {addr}")),
            }
        }
        for addr in report.udp {
            UdpSocket::bind(addr)
                .map_err(|_| format!("live down left UDP port {addr} occupied"))?;
        }
    }
    Ok(())
}

fn read_text(path: &Path, limit: usize) -> Result<String, String> {
    let mut text = String::new();
    File::open(path)
        .and_then(|file| file.take(limit as u64 + 1).read_to_string(&mut text))
        .map_err(|_| "could not read bounded persistent grid check file")?;
    if text.len() > limit {
        return Err("persistent grid check file exceeds its size limit".into());
    }
    Ok(text)
}

/// Keep raw command diagnostics private and bound both output and wall time.
fn command(
    args: &[&str],
    directory: &Path,
    name: &str,
    timeout: Duration,
) -> Result<PathBuf, String> {
    let stdout = directory.join(format!("{name}.stdout"));
    let stderr = directory.join(format!("{name}.stderr"));
    let out = File::create(&stdout).map_err(|_| "could not create command stdout log")?;
    let err = File::create(&stderr).map_err(|_| "could not create command stderr log")?;
    let mut child = Command::new(std::env::current_exe().map_err(|_| "could not find xtask")?)
        .args(args)
        .current_dir(crate::repo_root())
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|_| "could not start persistent grid command")?;
    let deadline = Instant::now() + timeout;
    loop {
        let poll = child.try_wait();
        let oversized = [&stdout, &stderr]
            .iter()
            .any(|path| fs::metadata(path).map_or(true, |meta| meta.len() > LOG_LIMIT));
        if let Ok(Some(status)) = poll {
            return if status.success() && !oversized {
                Ok(stdout)
            } else {
                Err(format!(
                    "persistent grid {name} failed; private diagnostics: {}",
                    stderr.display()
                ))
            };
        }
        if poll.is_err() || oversized || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "persistent grid {name} exceeded command bounds or could not be observed"
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> String {
        "login_uri: http://127.0.0.1:8002/\nrobust_private_uri: http://127.0.0.1:8003\naccount: Test User\npassword_file: /scratch/live/password\nserves: login=csharp-robust, accounts=csharp-robust, auth=csharp-robust, griduser=csharp-robust, grid=csharp-robust, avatar=csharp-robust, inventory=csharp-robust, presence=csharp-robust, gridinfo=csharp-robust, assets=csharp-robust, agentprefs=csharp-robust, profiles=csharp-robust, groups=csharp-robust\nrobust_pid: 42\nhome_pid: 43\nneighbour_pid: 44\nrobust_public_http: 127.0.0.1:8002\nrobust_private_http: 127.0.0.1:8003\nhome_http: 127.0.0.1:9000\nhome_udp: 127.0.0.1:9000\nneighbour_http: 127.0.0.1:9001\nneighbour_udp: 127.0.0.1:9001\nferroan_commit: 5591af8b46ffe5f66b16ba0dd8eb8dcc87ff6acc\n".into()
    }

    /// The Rust form's thirteen pairs: the nine the login subsumes on
    /// `ferroan-robust` — the grid-info surface among them, which Q816 moved
    /// with the login — and the four the persistent form never moves on C#
    /// Robust. The order is the producer's, `serves` in `grid_up.rs` pushing
    /// the eight flag-following names, then `gridinfo`, then the four.
    const RUST_SERVES: &str = "login=ferroan-robust, accounts=ferroan-robust, auth=ferroan-robust, griduser=ferroan-robust, grid=ferroan-robust, avatar=ferroan-robust, inventory=ferroan-robust, presence=ferroan-robust, gridinfo=ferroan-robust, assets=csharp-robust, agentprefs=csharp-robust, profiles=csharp-robust, groups=csharp-robust";

    /// Q815's form: the login is on `ferroan-robust`, so `login_uri` names the
    /// Rust listener and the report carries its address and its process.
    fn rust_report() -> String {
        // The plain table is read out of the fixture rather than written beside
        // it, and the whole line is swapped for the Rust form's, so no
        // replacement can leave a tail of the plain table behind. The first
        // version of this function swapped a *prefix* of the line and left the
        // rest, which named seven services twice — once per form — and passed
        // every assertion in `Report::parse`, because a substring test cannot
        // see a duplicate (Q815).
        let plain_text = report();
        let plain = plain_text
            .lines()
            .find_map(|line| line.strip_prefix("serves: "))
            .expect("the plain fixture carries a service table");
        plain_text
            .replacen("login_uri: http://127.0.0.1:8002/\n", "", 1)
            .replacen(&format!("serves: {plain}"), &format!("serves: {RUST_SERVES}"), 1)
            .replacen(
                "account: Test User\n",
                "login_uri: http://127.0.0.1:9005/\nrust_http: 127.0.0.1:9005\nrust_services_pid: 45\naccount: Test User\n",
                1,
            )
    }

    #[test]
    fn printed_login_uri_must_name_the_reported_public_listener() {
        let valid = Report::parse(&report()).unwrap();
        assert_eq!(valid.login_uri, "http://127.0.0.1:8002/");
        assert!(valid.rust.is_none());
        // The plain form's probes stay on C# Robust's private port, which
        // serves Presence and GridUser (Q815).
        assert_eq!(valid.probe_uri(), "http://127.0.0.1:8003");
        assert!(Report::parse(&report().replacen("8002/", "8003/", 1)).is_err());
        assert!(Report::parse(&report().replace("127.0.0.1", "192.0.2.1")).is_err());
    }

    /// Q815: the `--rust login` report's login URL is the Rust listener, and a
    /// report that disagrees with its own `serves:` line is refused.
    #[test]
    fn the_rust_form_names_its_listener_and_process() {
        let valid = Report::parse(&rust_report()).unwrap();
        assert_eq!(valid.login_uri, "http://127.0.0.1:9005/");
        assert_eq!(valid.rust, Some(("127.0.0.1:9005".parse().unwrap(), 45)));
        let table = serves_table(&valid.serves).unwrap();
        assert_eq!(serves_owner(&table, "login").unwrap(), "ferroan-robust");
        // Q816: the grid-info surface moved with the login in this form, and the
        // plain fixture still keeps it with C# Robust, so both directions are
        // witnessed by one fixture pair and not by a constant.
        assert_eq!(
            serves_owner(&table, "gridinfo").unwrap(),
            "ferroan-robust"
        );
        let plain = Report::parse(&report()).unwrap();
        let plain_table = serves_table(&plain.serves).unwrap();
        assert_eq!(
            serves_owner(&plain_table, "gridinfo").unwrap(),
            "csharp-robust"
        );
        // The settle reads the listener both services moved to, not C# Robust's
        // private port, and a report that says one stayed behind is refused
        // rather than retargeted wrongly (Q815).
        assert_eq!(valid.probe_uri(), "http://127.0.0.1:9005");
        for service in ["presence", "griduser"] {
            assert!(
                Report::parse(&rust_report().replacen(
                    &format!("{service}=ferroan-robust"),
                    &format!("{service}=csharp-robust"),
                    1
                ))
                .is_err(),
                "a rust report saying {service} stayed with csharp-robust was accepted"
            );
        }
        // The public listener is still reported, so the grid-info probe can
        // name the server that answers it.
        assert_eq!(valid.tcp[0], "127.0.0.1:8002".parse().unwrap());
        // A login URL that is not the Rust listener, a serves line that puts
        // login elsewhere, and half a listener are each refused.
        assert!(Report::parse(&rust_report().replacen("9005/", "8002/", 1)).is_err());
        assert!(
            Report::parse(&rust_report().replacen(
                "login=ferroan-robust",
                "login=csharp-robust",
                1
            ))
            .is_err()
        );
        assert!(Report::parse(&rust_report().replace("rust_services_pid: 45\n", "")).is_err());
        assert!(Report::parse(&rust_report().replace("rust_http: 127.0.0.1:9005\n", "")).is_err());
        assert!(
            Report::parse(&rust_report().replace("rust_services_pid: 45", "rust_services_pid: 43"))
                .is_err()
        );
        // The plain form refuses a serves line that moved login to Rust.
        assert!(
            Report::parse(&report().replace("login=csharp-robust", "login=ferroan-robust"))
                .is_err()
        );
    }

    #[test]
    fn persistent_report_requires_all_distinct_processes_and_unique_fields() {
        assert!(Report::parse(&report().replace("neighbour_pid: 44\n", "")).is_err());
        assert!(
            Report::parse(&report().replace("neighbour_pid: 44", "neighbour_pid: 43")).is_err()
        );
        assert!(Report::parse(&format!("{}account: Other User\n", report())).is_err());
        assert!(Report::parse(&"x".repeat(REPORT_LIMIT + 1)).is_err());
        // A report that omits the service table is not this harness's.
        let no_serves: String = report()
            .lines()
            .filter(|line| !line.starts_with("serves: "))
            .map(|line| format!("{line}\n"))
            .collect();
        assert!(Report::parse(&no_serves).is_err());
    }

    #[test]
    fn persistent_report_ignores_repeated_build_progress_labels() {
        let output = format!(
            "ferrobot: building pinned client 9cc7ab284c78b7f17ae209039e8a3405a12620b6\nferrobot: build passed (.scratch/live/ferrobot)\nmode: grid\n{}",
            report()
        );
        let parsed = Report::parse(&output).unwrap();
        assert_eq!(parsed.pids, [42, 43, 44]);
        assert_eq!(parsed.login_uri, "http://127.0.0.1:8002/");
        assert!(Report::parse(&format!("{output}home_pid: 45\n")).is_err());
    }

    /// Q815: the grid-info probe's predicate, which the live check's two arms
    /// cannot separate from a weak one. The body is the shape the pin writes:
    /// `<gridinfo>`, the `_info` entries as `<key>value</key>`, and
    /// `</gridinfo>` (`GridInfoHandlers.cs` 218-229 at Pin10 `7dbaf74dd6`),
    /// with `platform` (121) and the login fallback (139) among them.
    #[test]
    fn the_grid_info_predicate_needs_both_the_root_and_the_platform_element() {
        let pin = "<gridinfo><platform>OpenSim</platform><login>http://127.0.0.1:9000/</login></gridinfo>";
        assert!(grid_info_is_served(200, pin));
        // What the Rust form's login port answers, and what a listener that is
        // not Robust answers: no body and no success.
        assert!(!grid_info_is_served(404, ""));
        // The pin's body behind a failure is not a served reply.
        assert!(!grid_info_is_served(500, pin));
        // The two weakenings neither live arm can see: the root element without
        // the platform element, which is another server's body, and the platform
        // element without the root.
        assert!(!grid_info_is_served(
            200,
            "<gridinfo><login>http://127.0.0.1:9000/</login></gridinfo>"
        ));
        assert!(!grid_info_is_served(200, "<platform>OpenSim</platform>"));
        // A fallback handler's plain-text body at a success status.
        assert!(!grid_info_is_served(200, "Not Found"));
    }

    /// Q816: the `<login>`-port tie the turned-round arm needs, and the reason
    /// the guard is a function and not the inline `if` it was. The bodies are the
    /// shape the pin writes with `[GridInfoService]` present, where
    /// `GridInfoHandlers.cs` 124-127 at Pin10 `7dbaf74dd6` copies the section's
    /// own `login` key into the reply, so the entry names what was templated.
    #[test]
    fn the_login_entry_must_name_the_port_the_fetch_went_to() {
        let served = "<gridinfo><platform>OpenSim</platform><login>http://127.0.0.1:41083/</login></gridinfo>";
        // The arm's own case: the entry names the address this fetch went to.
        assert!(advertises_login_at(served, "127.0.0.1:41083"));
        // No `<login>` entry at all, which is what a section-less pin answers
        // and what a body carrying only the two elements `grid_info_is_served`
        // already accepts looks like.
        assert!(!advertises_login_at(
            "<gridinfo><platform>OpenSim</platform></gridinfo>",
            "127.0.0.1:41083"
        ));
        // C# Robust's public port serving the same document: the right shape at
        // the wrong address, and the case neither live arm can see.
        assert!(!advertises_login_at(
            "<gridinfo><platform>OpenSim</platform><login>http://127.0.0.1:9000/</login></gridinfo>",
            "127.0.0.1:41083"
        ));
        // An address the right one extends. Only the `</login>` terminator
        // stops it, so a predicate narrowed to the bare port would pass it.
        assert!(!advertises_login_at(
            "<gridinfo><login>http://127.0.0.1:410830/</login></gridinfo>",
            "127.0.0.1:41083"
        ));
    }

    /// Q815: the tie between the form `run_linux` was asked for and the report it
    /// parsed. Neither refusal is reachable from a live run — that is the hole the
    /// tree-shape self-review draw found, and the reason the tie is a function and not
    /// an inline `if`.
    #[test]
    fn the_check_refuses_a_report_that_is_not_the_form_it_asked_for() {
        let rust = Report::parse(&rust_report()).unwrap();
        let plain = Report::parse(&report()).unwrap();
        assert!(report_matches_form(true, &rust).is_ok());
        assert!(report_matches_form(false, &plain).is_ok());
        // The two refusals are worded apart, so each assertion below reads only
        // its own arm: a tie that answered one message for both would pass one of
        // them and fail the other, and a tie that accepted both would fail both.
        let refused_rust = report_matches_form(true, &plain).unwrap_err();
        assert!(refused_rust.contains("no Rust listener"), "{refused_rust}");
        assert!(
            !refused_rust.contains("carries a Rust listener"),
            "{refused_rust}"
        );
        let refused_plain = report_matches_form(false, &rust).unwrap_err();
        assert!(
            refused_plain.contains("carries a Rust listener"),
            "{refused_plain}"
        );
        assert!(
            !refused_plain.contains("no Rust listener"),
            "{refused_plain}"
        );
    }

    /// Q815: the refusal a report earns, read without asking `Report` to be
    /// `Debug`. `unwrap_err` requires the `Ok` type to implement it; `Report`
    /// carries sockets, three pids and a password file path, and deriving
    /// `Debug` on it would make all three printable in a panic message for a
    /// test that only ever compares refusal text. The error arm is read
    /// directly instead, so a report that is accepted panics here.
    fn refuses(text: &str) -> String {
        match Report::parse(text) {
            Ok(parsed) => panic!("the report was accepted, login {}", parsed.login_uri),
            Err(reason) => reason,
        }
    }

    /// Q815: the service table is read as pairs, so a service named twice is
    /// refused instead of answered by whichever copy a substring test finds
    /// first. Both fixtures carry the producer's thirteen pairs and no name
    /// twice, which is the clause the draw put on the fixture this replaced;
    /// then the three refusals a `contains` reader cannot make, each on a report
    /// whose every other assertion still holds, so only the pair reader can be
    /// what turns it red.
    #[test]
    fn the_service_table_is_read_as_pairs_not_as_substrings() {
        for (label, text, moved) in [
            ("plain", report(), "csharp-robust"),
            ("rust", rust_report(), "ferroan-robust"),
        ] {
            let parsed = Report::parse(&text).unwrap();
            let table = serves_table(&parsed.serves).unwrap();
            let names: Vec<&str> = table.iter().map(|(name, _)| *name).collect();
            assert_eq!(
                names.len(),
                13,
                "{label} report carries {} pairs",
                names.len()
            );
            let mut unique = names.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(
                unique.len(),
                13,
                "{label} report names a service twice: {names:?}"
            );
            // The nine the login subsumes follow the form — the grid-info
            // surface among them since Q816 moved it with the login — and the
            // four the persistent form never moves do not, so a swap that
            // matched nothing leaves `login` on the wrong server here rather
            // than passing quietly into the parser.
            assert_eq!(
                serves_owner(&table, "login").unwrap(),
                moved,
                "{label} report"
            );
            assert_eq!(
                serves_owner(&table, "gridinfo").unwrap(),
                moved,
                "{label} report puts gridinfo on the other listener"
            );
            for name in ["assets", "agentprefs", "profiles", "groups"] {
                assert_eq!(
                    serves_owner(&table, name).unwrap(),
                    "csharp-robust",
                    "{label} report puts {name} on the Rust listener"
                );
            }
        }
        // A service named twice: the shape the first `rust_report()` had, and
        // which the plain form's assertions all passed before this reader.
        let twice = report().replace(
            "presence=csharp-robust",
            "presence=ferroan-robust, presence=csharp-robust",
        );
        let refused = refuses(&twice);
        assert!(refused.contains("names presence twice"), "{refused}");
        // A pair carrying no server, on a name no assertion reads.
        let malformed = report().replace(" groups=csharp-robust", " groups");
        let refused = refuses(&malformed);
        assert!(
            refused.contains("a service pair with no server"),
            "{refused}"
        );
        // A service the assertions read, missing outright: refused by name
        // rather than by the message a wrong owner would have produced.
        let missing = rust_report().replace(" griduser=ferroan-robust,", "");
        let refused = refuses(&missing);
        assert!(
            refused.contains("does not name who answers griduser"),
            "{refused}"
        );
    }
}
