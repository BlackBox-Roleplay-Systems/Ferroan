// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask inventory service-replay mysql|postgres` (Q28g1, P1.5g1): the
//! recorded inventory fixture replayed through the service on one of the two SQL
//! engines.
//!
//! The command starts a throwaway container of the named engine, loads the
//! committed schema fixture into it — the `InventoryStore` version 8 (MySQL) or
//! version 11 (PostgreSQL) schema `cargo xtask schema servers` produced at the
//! pin — and runs `the_recorded_observations_hold_on_mysql_and_postgres`, which
//! posts every step of `fixtures/inventory/service.json` to the `POST
//! /xinventory` router `ferroan-robust` mounts and compares each answer and each
//! table snapshot with the recording, every difference it finds covered by a
//! rule `docs/found/Q28g1.md` states. The container is removed when the command
//! returns, including when a later step fails.
//!
//! The container is this command's own, named with the port base, and not the
//! shared `ferroan-q20-mysql` or `ferroan-q20-postgres`: the replay seeds and
//! wipes the two inventory tables and leaves the rows the recording's last step
//! wrote, so another lane's run on a shared server would collide with it. That
//! is the reason `inventory_pg.rs` gives for the cross-read's own PostgreSQL
//! container.

use std::fs::File;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const TEST: &str = "the_recorded_observations_hold_on_mysql_and_postgres";
const LABEL: &str = "inventory service replay";
/// The schema fixture each engine's container is loaded from.
const SCHEMA: (&str, &str) = (
    "fixtures/db/mysql/schema.sql",
    "fixtures/db/postgres/schema.sql",
);
/// The longest a cold container of either image takes to answer a query probe.
const READY: Duration = Duration::from_secs(120);

/// The engine the command replays on, with everything that differs by it.
#[derive(Clone, Copy)]
pub(crate) enum Engine {
    Mysql,
    Postgres,
}

impl Engine {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "mysql" => Some(Self::Mysql),
            "postgres" => Some(Self::Postgres),
            _ => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Mysql => "mysql",
            Self::Postgres => "postgres",
        }
    }

    pub(crate) fn schema(self) -> &'static str {
        match self {
            Self::Mysql => SCHEMA.0,
            Self::Postgres => SCHEMA.1,
        }
    }

    pub(crate) fn image(self) -> &'static str {
        match self {
            Self::Mysql => "mysql:8.4",
            Self::Postgres => "postgres:16",
        }
    }

    /// The port the server listens on inside the container.
    pub(crate) fn inside(self) -> &'static str {
        match self {
            Self::Mysql => "3306",
            Self::Postgres => "5432",
        }
    }

    /// The three environment variables the image takes its user, password and
    /// database from.
    pub(crate) fn environment(self) -> [(&'static str, &'static str); 3] {
        match self {
            Self::Mysql => [
                ("MYSQL_USER", "ferroan"),
                ("MYSQL_PASSWORD", "ferroan"),
                ("MYSQL_DATABASE", "ferroan"),
            ],
            Self::Postgres => [
                ("POSTGRES_USER", "ferroan"),
                ("POSTGRES_PASSWORD", "ferroan"),
                ("POSTGRES_DB", "ferroan"),
            ],
        }
    }

    /// The Tranquillity connection string the open reads, on the container's
    /// published port. Both stores parse this spelling, and it is the one the
    /// pin's own plugins take.
    pub(crate) fn connection(self, port: u16) -> String {
        format!("Server=127.0.0.1;Port={port};Database=ferroan;User ID=ferroan;Password=ferroan")
    }

    /// The container's name, which carries the port base so two runs do not
    /// share one, as `inventory_pg.rs` does, and the family so two commands'
    /// containers never share one either.
    pub(crate) fn container(self, base: u16, family: &str) -> String {
        format!("ferroan-{family}-replay-{}-{base}", self.label())
    }

    /// Start the container, wait for it to answer queries over the published
    /// port and load the schema into it. The returned guard removes the
    /// container when it goes out of scope, whether the replay passed or not.
    pub(crate) fn serve(self, base: u16, family: &str) -> Result<Container, String> {
        let name = self.container(base, family);
        let _ = Command::new("docker")
            .args(["rm", "-f", "-v", &name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let mut command = Command::new("docker");
        command.args(["run", "-d", "--name", &name]);
        // MySQL's root password and PostgreSQL's superuser password are separate
        // variables with separate names, so the two are not one loop.
        command.args([
            "-e",
            match self {
                Self::Mysql => "MYSQL_ROOT_PASSWORD=ferroan",
                Self::Postgres => "POSTGRES_PASSWORD=ferroan",
            },
        ]);
        for (key, value) in self.environment() {
            command.args(["-e", &format!("{key}={value}")]);
        }
        command.args(["-p", &format!("127.0.0.1:{base}:{}", self.inside())]);
        // The image comes before its own arguments, and MySQL's two charset
        // flags are arguments to the server and not to `docker run`: they are
        // what makes the server default charset the utf8mb3 one the schema's
        // columns are compared in, the way `groups_mysql.rs` and `estate.rs`
        // start theirs.
        command.arg(self.image());
        if let Self::Mysql = self {
            command.args([
                "--character-set-server=utf8mb3",
                "--collation-server=utf8mb3_general_ci",
            ]);
        }
        println!(
            "$ docker run --name {name} -p 127.0.0.1:{base}:{} {}{}",
            self.inside(),
            self.image(),
            if let Self::Mysql = self {
                " --character-set-server=utf8mb3 --collation-server=utf8mb3_general_ci"
            } else {
                ""
            }
        );
        let status = command
            .stdout(Stdio::null())
            .status()
            .map_err(|error| format!("could not run docker: {error}"))?;
        if !status.success() {
            remove(&name);
            return Err(format!("docker run exited with {status}"));
        }
        let container = Container { name: name.clone() };
        if !self.wait_ready(base, family) {
            return Err(format!(
                "the {} container did not become ready",
                self.label()
            ));
        }
        self.load_schema(&name)?;
        Ok(container)
    }

    /// Wait for the server to answer a query probe over the published port. The
    /// probe goes over TCP because that is what the published port reaches: on
    /// PostgreSQL the container's own socket answers the `initdb` server a cold
    /// container starts, and a schema load inside that window fails with "the
    /// database system is shutting down" — the measurement `inventory_pg.rs`
    /// records.
    pub(crate) fn wait_ready(self, port: u16, family: &str) -> bool {
        let deadline = Instant::now() + READY;
        loop {
            let probe = match self {
                Self::Mysql => Command::new("docker")
                    .args([
                        "exec",
                        &self.container(port, family),
                        "mysqladmin",
                        "ping",
                        "--protocol=TCP",
                        "-h127.0.0.1",
                        "-uroot",
                        "-pferroan",
                        "--silent",
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status(),
                Self::Postgres => Command::new("docker")
                    .args([
                        "exec",
                        &self.container(port, family),
                        "pg_isready",
                        "-h",
                        "127.0.0.1",
                        "-p",
                        "5432",
                        "-U",
                        "ferroan",
                        "-d",
                        "ferroan",
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status(),
            };
            if matches!(probe, Ok(status) if status.success()) && listening(port) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_secs(2));
        }
    }

    /// Pipe the committed schema fixture into the container, stopping at the
    /// first statement the server refuses.
    pub(crate) fn load_schema(self, name: &str) -> Result<(), String> {
        let path = crate::repo_root().join(self.schema());
        let file = File::open(&path)
            .map_err(|error| format!("could not open {}: {error}", path.display()))?;
        // `docker exec`'s own options go before the container name; an option
        // after it is the first argument of the command inside.
        let mut command = Command::new("docker");
        command.arg("exec").arg("-i");
        let mut logged = String::from("-i ");
        if let Self::Mysql = self {
            command.args(["-e", "MYSQL_PWD=ferroan"]);
            logged.push_str("-e MYSQL_PWD=ferroan ");
        }
        command.arg(name);
        let shell = match self {
            Self::Mysql => {
                command.args(["mysql", "-uroot", "--batch", "ferroan"]);
                "mysql -uroot ferroan"
            }
            Self::Postgres => {
                command.args([
                    "psql",
                    "-v",
                    "ON_ERROR_STOP=1",
                    "-U",
                    "ferroan",
                    "-d",
                    "ferroan",
                    "-q",
                ]);
                "psql -v ON_ERROR_STOP=1 -U ferroan -d ferroan"
            }
        };
        println!("$ docker exec {logged}{name} {shell} < {}", self.schema());
        let output = command
            .stdin(Stdio::from(file))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| format!("could not run docker: {error}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "the schema did not load ({}): {}",
                output.status,
                stderr.chars().take(500).collect::<String>()
            ));
        }
        Ok(())
    }
}

/// Something is listening on the port, which is what the readiness probe waits
/// for and what a stale container from another run would also answer.
fn listening(port: u16) -> bool {
    let address = SocketAddr::from((IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), port));
    TcpStream::connect_timeout(&address, Duration::from_secs(1)).is_ok()
}

fn remove(name: &str) {
    let _ = Command::new("docker")
        .args(["rm", "-f", "-v", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The container, removed when it goes out of scope.
pub(crate) struct Container {
    name: String,
}

impl Drop for Container {
    fn drop(&mut self) {
        remove(&self.name);
    }
}

/// `cargo xtask inventory service-replay mysql|postgres`.
pub fn replay(backend: &str) -> ExitCode {
    let Some(engine) = Engine::parse(backend) else {
        eprintln!("{LABEL}: unknown backend {backend}; expected mysql or postgres");
        return ExitCode::FAILURE;
    };
    replay_on(&Leg {
        engine,
        family: "inventory",
        prefix: "FERROAN_INVENTORY",
        label: LABEL,
        target: "inventory_service",
        test: TEST,
    })
}

/// What one replay leg is: the engine it runs on and the names it carries.
///
/// `cargo xtask inventory service-replay` and `cargo xtask useraccount
/// service-replay` differ in nothing but these six, so both go through
/// [`replay_on`]: the throwaway container, the schema load, the child `cargo test`
/// and the verdict parser are one implementation. The family is part of the
/// container's name and the prefix part of the two variables the gated test reads,
/// so neither leg can reach the other's container or database.
pub(crate) struct Leg {
    pub engine: Engine,
    pub family: &'static str,
    pub prefix: &'static str,
    pub label: &'static str,
    pub target: &'static str,
    pub test: &'static str,
}

/// Start the engine's container, run the one gated test against it, and remove the
/// container whether the leg passed or not.
pub(crate) fn replay_on(leg: &Leg) -> ExitCode {
    let base = port_base();
    let container = match leg.engine.serve(base, leg.family) {
        Ok(container) => container,
        Err(error) => {
            eprintln!("{}: {error}", leg.label);
            return ExitCode::FAILURE;
        }
    };
    let mut command = crate::live::nested_cargo_build();
    command
        .current_dir(crate::repo_root())
        .env(format!("{}_SQL_REPLAY", leg.prefix), leg.engine.label())
        .env(
            format!("{}_SQL_CONNECTION", leg.prefix),
            leg.engine.connection(base),
        )
        .args([
            "test",
            "-p",
            "ferroan-services",
            "--test",
            leg.target,
            leg.test,
            "--",
            "--nocapture",
            "--test-threads=1",
        ]);
    println!(
        "$ cargo test -p ferroan-services --test {} {}",
        leg.target, leg.test
    );
    let output = command.output();
    // The container goes whether the replay passed or not.
    drop(container);
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            eprintln!("{}: could not run cargo: {error}", leg.label);
            return ExitCode::FAILURE;
        }
    };
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    eprint!("{stderr}");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    print!("{text}");
    if let Some(reason) = verdict_reason(output.status.success(), &text, &stderr) {
        eprintln!("{}: the {} {reason}", leg.label, leg.engine.label());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Why this leg is not a pass, or `None` when it is.
///
/// The child's exit status alone is not the verdict, and neither is the count
/// alone, and neither is a phrase scan of one stream. The test prints its reason
/// with `eprintln!` and passes when `FERROAN_INVENTORY_SQL_REPLAY` is unset, so a
/// skipped leg reports one passed test on **stdout** and its reason on
/// **stderr**; scanning stdout alone for the phrase never sees it, and
/// `reported_counts` answers `Some((1, 0))` for the same leg. Both streams are
/// therefore scanned for the phrase, which is the crate's gated tests' own, and
/// the count is read from stdout alone — where the harness prints its
/// `test result:` line — by the helper the cross-reads' verdicts use and covered
/// by its tests there, and it has to be exactly the one test this command means.
/// A filter that matches nothing exits 0 and reports no test, which the count
/// refuses.
pub(crate) fn verdict_reason(succeeded: bool, stdout: &str, stderr: &str) -> Option<String> {
    if !succeeded {
        return Some("replay child failed".to_string());
    }
    if stdout
        .lines()
        .chain(stderr.lines())
        .any(|line| line.contains("was not run"))
    {
        return Some("replay was skipped; the test printed that it was not run".to_string());
    }
    if crate::asset_oracle::reported_counts(stdout) != Some((1, 0)) {
        return Some("replay did not run; the harness did not report 1 passed test".to_string());
    }
    None
}

/// The port the container publishes, from `FERROAN_LIVE_PORT_BASE` when it is a
/// usable base and from the process id otherwise, so two runs on one machine do
/// not name the same container. The derived base can collide with another run's
/// and then `docker run` fails on the port; the name carries the base, so the
/// `rm -f` above only ever removes a container this base named.
pub(crate) fn port_base() -> u16 {
    std::env::var(crate::ports::ENV)
        .ok()
        .and_then(|text| text.parse::<u16>().ok())
        .filter(|base| *base >= 1024 && u32::from(*base) < u32::from(u16::MAX) - 2)
        .unwrap_or_else(|| 20_000 + (std::process::id() % 10_000) as u16)
}

#[cfg(test)]
mod tests {
    use super::verdict_reason;

    /// What a leg that ran the one test puts on stdout.
    const RAN: &str = "\
running 1 test
test the_recorded_observations_hold_on_mysql_and_postgres ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 18 filtered out; finished in 2.68s
";
    /// What a skipped leg puts on stdout, measured by running it with the
    /// variable unset: the test returns early and libtest still counts it as
    /// passed, so the count alone answers `Some((1, 0))` for a leg that ran
    /// nothing.
    const SKIPPED_STDOUT: &str = "\
running 1 test
test the_recorded_observations_hold_on_mysql_and_postgres ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 18 filtered out; finished in 0.00s
";
    /// and what that same leg puts on stderr, also measured: the reason the test
    /// prints with `eprintln!`, which is why the phrase is scanned on both
    /// streams and not on the one the count is read from.
    const SKIPPED_STDERR: &str = "\
FERROAN_INVENTORY_SQL_REPLAY is unset; the MySQL and PostgreSQL replay was not run
";
    /// What a filter that matched nothing puts on stdout.
    const NO_MATCH: &str = "\
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 19 filtered out; finished in 0.00s
";
    const FAILED: &str = "\
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 18 filtered out; finished in 2.13s
";

    /// A run that ran the one test passes, and the four ways a green exit status
    /// can hide a leg that did not run are refused. A verdict that read the
    /// status alone answers `None` for all four; one that counted the tests only
    /// answers `None` for `SKIPPED_STDOUT`, which the third assertion pins; and
    /// one that scanned the counted stream alone for the phrase answers `None`
    /// for it too, which is why the phrase is scanned on both.
    #[test]
    fn the_verdict_counts_the_test_and_not_only_the_status() {
        assert_eq!(verdict_reason(true, RAN, "").as_deref(), None);
        assert!(verdict_reason(true, SKIPPED_STDOUT, SKIPPED_STDERR).is_some());
        assert_eq!(verdict_reason(true, SKIPPED_STDOUT, "").as_deref(), None);
        assert!(verdict_reason(true, NO_MATCH, "").is_some());
        assert!(verdict_reason(true, FAILED, "").is_some());
        assert!(verdict_reason(true, "", "").is_some());
        assert!(verdict_reason(false, RAN, "").is_some());
    }
}
