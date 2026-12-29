// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Logging hooks for `ferroan-region` and `ferroan-robust`.
//!
//! Stdout and stderr are always on, so a container's logging driver can take
//! them as they are. `LOGDIR` adds a UTC daily file. `LogFormat = json` writes
//! one JSON object per line. `[Monitoring] OtlpEndpoint` exports OTLP/HTTP JSON.
//! A host name in that URL is looked up for at most 2 seconds.
//! `[Network] ConsoleUser` turns on Tranquillity's remote console. Nothing is
//! exported, and the console is not served, unless those settings are present.
//! One resolver thread looks a host name up, and a log record past
//! `log.record-bytes` is omitted rather than copied. A JSON line that does
//! not fit stays one object whose message is `[omitted]`.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod console;
mod layer;
mod level;
mod otlp;
mod redact;
mod timefmt;

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ferroan_config::Config;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use uuid::Uuid;

pub use console::{Answer, ConsoleHandle};
pub use redact::{
    MAX_SECRETS, SessionSecrets, redact, register_circuit_code, register_secret, secret_count,
};

use layer::LogLayer;
use level::RuntimeLevel;
use otlp::{Exporter, ExporterTask, LogRecord, SpanRecord};

#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("LogFormat must be json, plain or text")]
    Format,
    #[error("OtlpEndpoint must be an http URL without credentials")]
    Endpoint,
    #[error("OtlpEndpoint host is longer than 253 bytes")]
    Host,
    #[error("OtlpEndpoint is longer than 2048 bytes")]
    Size,
    #[error("OtlpEndpoint host lookup timed out")]
    Lookup,
    #[error("OtlpEndpoint host lookup is already running")]
    Busy,
    #[error("ConsoleAllowedOrigin is not a valid header value")]
    Origin,
    #[error("log directory: {0}")]
    Directory(String),
    #[error("OTLP export: {0}")]
    Export(String),
    /// A global default stands that this crate did not install.
    ///
    /// The second and every later [`install`] in one process re-points the
    /// slot the first one won instead of answering this, so the error names
    /// only the case where something outside `ferroan-log` took the process's
    /// one subscriber slot first.
    #[error("a log subscriber is already installed")]
    AlreadyInstalled,
}

/// Resolved log settings. Not `Debug`: the console password is private.
#[derive(Clone)]
pub struct Settings {
    server: String,
    region_name: Option<String>,
    region_id: Option<String>,
    json: bool,
    otlp: Option<String>,
    categories: Vec<(String, u8)>,
    default_level: u8,
    console_user: Option<String>,
    console_pass: String,
    console_origin: Option<String>,
    console_prompt: String,
    log_dir: Option<PathBuf>,
}

impl Settings {
    pub fn from_config(
        server: &str,
        config: &Config,
        region_name: Option<&str>,
        region_id: Option<Uuid>,
    ) -> Result<Self, LogError> {
        let otlp = match config
            .get("Monitoring", "OtlpEndpoint")
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(endpoint) => {
                otlp::Endpoint::parse(endpoint)?;
                Some(endpoint.to_owned())
            }
            None => None,
        };
        let (categories, default_level) = categories(config);
        let console_user = config
            .get("Network", "ConsoleUser")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let console_origin = config
            .get("Network", "ConsoleAllowedOrigin")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        if let Some(origin) = &console_origin {
            axum::http::HeaderValue::from_str(origin).map_err(|_| LogError::Origin)?;
        }
        Ok(Self {
            server: server.to_owned(),
            region_name: region_name.map(str::to_owned),
            region_id: region_id.map(|id| id.to_string()),
            json: json_format(config)?,
            otlp,
            categories,
            default_level,
            console_pass: config
                .get("Network", "ConsolePass")
                .unwrap_or("")
                .to_owned(),
            console_origin,
            console_user,
            console_prompt: config
                .get("Startup", "ConsolePrompt")
                .map(str::to_owned)
                .unwrap_or_else(|| console::DEFAULT_CONSOLE_PROMPT.to_owned()),
            log_dir: None,
        })
    }

    /// A console with no files and no export, for `cargo xtask console-client`.
    pub fn remote_console(server: &str, user: &str, pass: &str) -> Self {
        Self {
            server: server.to_owned(),
            region_name: None,
            region_id: None,
            json: false,
            otlp: None,
            categories: Vec::new(),
            default_level: level::INFO,
            console_user: Some(user.to_owned()),
            console_pass: pass.to_owned(),
            console_origin: None,
            console_prompt: console::DEFAULT_CONSOLE_PROMPT.to_owned(),
            log_dir: None,
        }
    }

    pub fn server(&self) -> &str {
        &self.server
    }
}

/// Keeps the exporter alive until the server stops. Drop it on shutdown.
pub struct Guard {
    hub: Arc<Hub>,
    /// Held so drop flushes the exporter. Not read otherwise.
    exporter: Option<ExporterTask>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        // Release a question a console handler is still waiting on: the server is
        // going away, and `RemoteConsole.cs` 281 would leave it waiting on
        // `m_DataEvent` forever.
        if let Some(console) = &self.hub.console {
            console.stop();
        }
        self.exporter.take();
    }
}

impl Guard {
    /// Advertise a server command to authenticated remote-console sessions.
    /// Its blocking handler receives the arguments after the registered words.
    pub fn register_console_command(
        &self,
        words: &'static [&'static str],
        help_xml: &'static str,
        run: impl Fn(&[&str]) -> String + Send + Sync + 'static,
    ) {
        if let Some(state) = &self.hub.console {
            state
                .service_commands
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(console::ServiceCommand {
                    words,
                    help_xml,
                    run: console::CommandRun::Plain(Arc::new(run)),
                });
        }
    }

    /// Advertise a command whose handler answers **several** output records, each
    /// becoming its own scrollback entry with its own number, the way
    /// `RemoteConsole.cs` `Output` (223–250) does per call at the pin.
    ///
    /// This is the form a command whose pin handler calls `Output` more than once
    /// wants: [`Guard::register_console_command`] folds a handler's answer into
    /// the one entry the dispatcher writes, which loses the boundary between two
    /// records and lets a record's own trailing newline read as a separator
    /// (Q37a2b's finding 3 — `HypergridLinker.cs` 530 writes a three-line header
    /// and 535 one line per region, each with newlines inside it). A handler that
    /// answers one record stays on the plain form.
    ///
    /// The handler runs on the same blocking thread the plain form's does, and
    /// only the console serves it: with no `[Network] ConsoleUser` there is no
    /// console and the registration is dropped.
    pub fn register_console_records_command(
        &self,
        words: &'static [&'static str],
        help_xml: &'static str,
        run: impl Fn(&[&str]) -> Vec<String> + Send + Sync + 'static,
    ) {
        if let Some(state) = &self.hub.console {
            state
                .service_commands
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(console::ServiceCommand {
                    words,
                    help_xml,
                    run: console::CommandRun::Records(Arc::new(run)),
                });
        }
    }

    /// Advertise a command whose handler can put a question to the session that
    /// asked it and wait for the answer (Q804), the way the pin's `land clear`
    /// closes: `MainConsole.Instance.Prompt(p, def)` over
    /// `RemoteConsole.ReadLine`. The handler runs on the same blocking thread
    /// [`Guard::register_console_command`'s does, so `ConsoleHandle::ask` blocks
    /// there and nowhere else.
    ///
    /// Only the console serves this: with no `[Network] ConsoleUser` there is no
    /// console and the registration is dropped, as it is for the plain form.
    pub fn register_console_prompt_command(
        &self,
        words: &'static [&'static str],
        help_xml: &'static str,
        run: impl Fn(&[&str], &ConsoleHandle) -> String + Send + Sync + 'static,
    ) {
        if let Some(state) = &self.hub.console {
            state
                .service_commands
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(console::ServiceCommand {
                    words,
                    help_xml,
                    run: console::CommandRun::Asking(Arc::new(run)),
                });
        }
    }

    pub fn console_router(&self) -> Option<axum::Router> {
        self.hub.console.clone().map(console::router)
    }

    /// The words and help XML of every command registered on this process's
    /// console so far, in registration order — the only observable of the
    /// registration contract a test outside this crate can read (the pattern
    /// is `Physics::scene_exists`: a readout where the state is private).
    pub fn console_service_commands(&self) -> Vec<(&'static [&'static str], &'static str)> {
        match &self.hub.console {
            Some(state) => state
                .service_commands
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .map(|command| (command.words, command.help_xml))
                .collect(),
            None => Vec::new(),
        }
    }
}

pub struct ConsoleListen {
    pub addr: std::net::SocketAddr,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for ConsoleListen {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

pub async fn listen(router: axum::Router) -> Result<ConsoleListen, LogError> {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|error| LogError::Export(error.to_string()))?;
    let addr = listener
        .local_addr()
        .map_err(|error| LogError::Export(error.to_string()))?;
    let (shutdown, stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await;
    });
    Ok(ConsoleListen {
        addr,
        shutdown: Some(shutdown),
        task: Some(task),
    })
}

/// The slot the process's one tracing registry reads.
///
/// `tracing_core` keeps a single global default dispatcher and nothing can
/// release it: `try_init` and `set_global_default` are both one-shot, so a
/// process has one subscriber for its life. A region that starts again in the
/// same process — `ferroan-region`'s restart loop, Q819 — therefore does not
/// install a second one. It opens its own [`Hub`], as the first start did, and
/// re-points this slot at it; the events already in flight on the replaced hub
/// finish on it, and the replaced hub's own [`Guard`] stops its console and
/// flushes its exporter when that start ends.
///
/// The slot is a [`Mutex`] and not an `OnceLock` so the whole first-install
/// decision is one critical section: a second [`install`] that raced the first
/// re-points the slot the first one won, and never opens a second subscriber.
static SLOT: Mutex<Option<Arc<HubSlot>>> = Mutex::new(None);

/// One swappable [`Hub`] behind the registry's single default.
pub(crate) struct HubSlot {
    hub: std::sync::RwLock<Arc<Hub>>,
}

impl HubSlot {
    fn new(hub: Arc<Hub>) -> Self {
        Self {
            hub: std::sync::RwLock::new(hub),
        }
    }

    /// Point the registry at `hub` from now on.
    ///
    /// The replaced hub is taken out and dropped **after** the write guard is
    /// released, and that order is the point and not a style. The hub holds the
    /// console's command table, and a configured region's eleven registration
    /// sites put an `Arc<TerrainFrame>` clone into it (`docs/found/Q819.md`);
    /// `impl Drop for TerrainFrame` sends the stop and then joins its thread
    /// with no bound. Every event in the process reaches the registry through
    /// `current()`, which takes the read lock, so a blocking drop under the
    /// write lock would stop the frame thread emitting the event that lets it
    /// exit, and the join would then wait for a thread that waits for the lock.
    /// Released first, the same drop can only be slow: a frame thread that
    /// never exits hangs the start doing the swapping and not the process's
    /// logging. The slot's own mutex is still held across it, so the whole
    /// first-install decision stays one critical section.
    ///
    /// The lock is taken through `into_inner` as `SLOT` and the secret list
    /// already are. An `if let Ok` here would skip the swap silently on a
    /// poisoned lock while `install` went on to answer `Ok` with a `Guard`
    /// whose hub the registry never reads, and `current()` would answer `None`
    /// for the life of the process.
    fn replace(&self, hub: Arc<Hub>) {
        let replaced = {
            let mut current = self
                .hub
                .write()
                .unwrap_or_else(|poison| poison.into_inner());
            std::mem::replace(&mut *current, hub)
        };
        drop(replaced);
    }

    /// The hub events go to now, or `None` if the lock is poisoned. A swap
    /// holds the write lock only for the assignment, so this waits for it and
    /// does not answer `None` while it runs.
    fn current(&self) -> Option<Arc<Hub>> {
        self.hub.read().ok().as_deref().map(Arc::clone)
    }
}

/// Install this process's logging, or re-point it at a new run's settings.
///
/// The first call opens the hub, installs the one subscriber `tracing_core`
/// allows a process and returns the [`Guard`] that keeps it alive. A second
/// call in the same process — a region that started again, which
/// `ferroan_region::region_restart`'s loop drives, Q819 — opens its own hub
/// from the settings it was given and points the registry at that one instead:
/// the subscriber cannot be replaced and cannot be released, so the hub behind
/// it can. Events stop reaching the replaced hub at the swap, and the replaced
/// hub's own [`Guard`] stops its console and flushes its exporter when the
/// start that holds it ends; the hub itself — the daily file's descriptor with
/// it, and everything the replaced console's command table holds — goes a step
/// later, at the next swap that takes the slot's reference off it, because the
/// slot holds one until then. In a restart loop that is the next start's
/// [`install`], which is still before that start binds a listener. The drop
/// runs once the slot's write lock is released, so a command table holding a
/// frame whose drop joins its thread cannot stop the process's logging while it
/// runs, and an event emitted from inside that drop reaches the new hub.
///
/// Everything per run therefore travels with the hub: the daily file, the
/// format, the level and its categories, the remote console and its command
/// table, and the OTLP exporter. A command registered against the first run's
/// [`Guard`] is not in the second run's table, because the second run's console
/// state is a new one and [`Guard::register_console_command`] pushes into that.
///
/// The diagnostics side is not re-pointed here. `ferroan_diag::set_redactor`
/// and `ferroan_diag::install_panic_hook` are once-per-process and idempotent,
/// `ferroan_diag::set_context` is overwritten by this call and again by the
/// start that follows it, and the counters and rate-limit windows are the
/// caller's to clear: `ferroan_region::region_restart` calls
/// `ferroan_diag::reset_run` between the two starts.
pub fn install(settings: &Settings) -> Result<Guard, LogError> {
    ferroan_diag::set_redactor(redact::redact);
    ferroan_diag::set_context(
        &settings.server,
        settings.region_name.as_deref().unwrap_or(""),
    );
    ferroan_diag::install_panic_hook();
    let mut owned = settings.clone();
    if owned.log_dir.is_none()
        && let Some(dir) = std::env::var_os("LOGDIR").filter(|dir| !dir.is_empty())
    {
        owned.log_dir = Some(PathBuf::from(dir));
    }
    // The hub opens before the slot is consulted, so a failed first install
    // still tears down the daily file and the exporter it opened: both are
    // locals of this function and drop on the `?` below.
    let (hub, exporter) = Hub::open(&owned)?;
    let mut slot = SLOT.lock().unwrap_or_else(|poison| poison.into_inner());
    match slot.as_ref() {
        // A region that started before this one in the same process. The
        // registry's default already stands and is this crate's own, so the
        // new run re-points it and keeps its own settings.
        Some(installed) => installed.replace(Arc::clone(&hub)),
        None => {
            let fresh = Arc::new(HubSlot::new(Arc::clone(&hub)));
            tracing_subscriber::registry()
                .with(LogLayer {
                    hub: Arc::clone(&fresh),
                })
                .try_init()
                .map_err(|_| LogError::AlreadyInstalled)?;
            *slot = Some(fresh);
        }
    }
    drop(slot);
    Ok(Guard { hub, exporter })
}

pub(crate) struct Hub {
    server: String,
    region_name: Option<String>,
    region_id: Option<String>,
    json: bool,
    categories: Vec<(String, u8)>,
    level: RuntimeLevel,
    lines: Mutex<LineOut>,
    file: Mutex<Option<DailyFile>>,
    console: Option<Arc<console::ConsoleState>>,
    otlp: Option<Exporter>,
}

enum LineOut {
    Std,
    #[cfg(test)]
    Buffer(Arc<Mutex<Vec<String>>>),
}

struct DailyFile {
    directory: PathBuf,
    server: String,
    day: String,
    file: BufWriter<File>,
}

impl Hub {
    fn open(settings: &Settings) -> Result<(Arc<Self>, Option<ExporterTask>), LogError> {
        let file = match &settings.log_dir {
            Some(dir) => Some(DailyFile::open(dir, &settings.server)?),
            None => None,
        };
        let level = RuntimeLevel::new(settings.default_level);
        let console = match &settings.console_user {
            Some(user) => Some(console::state(
                user.clone(),
                settings.console_pass.clone(),
                settings.console_origin.clone(),
                format!(
                    "Ferroan {} ({})",
                    env!("CARGO_PKG_VERSION"),
                    settings.server
                ),
                level.clone(),
                console::expand_console_prompt(
                    &settings.console_prompt,
                    settings.region_name.as_deref().unwrap_or("root"),
                ),
            )?),
            None => None,
        };
        let (otlp, task) = match &settings.otlp {
            Some(endpoint) => {
                let (exporter, task) = Exporter::start(endpoint, &settings.server)?;
                (Some(exporter), Some(task))
            }
            None => (None, None),
        };
        let hub = Arc::new(Self {
            server: settings.server.clone(),
            region_name: settings.region_name.clone(),
            region_id: settings.region_id.clone(),
            json: settings.json,
            categories: settings.categories.clone(),
            level,
            lines: Mutex::new(LineOut::Std),
            file: Mutex::new(file),
            console,
            otlp,
        });
        Ok((hub, task))
    }

    fn allows(&self, target: &str, event: &tracing::Level) -> bool {
        let rank = self
            .category_rank(target)
            .unwrap_or_else(|| self.level.get());
        match level::ceiling(rank) {
            None => false,
            Some(max) => *event <= max,
        }
    }

    fn category_rank(&self, target: &str) -> Option<u8> {
        let target = target.to_ascii_lowercase();
        self.categories
            .iter()
            .find(|(prefix, _)| target.starts_with(prefix))
            .map(|(_, rank)| *rank)
    }

    fn emit(&self, event: &tracing::Level, target: &str, parts: Emitted<'_>) {
        let total = record_len(parts.message, parts.fields);
        let omitted = total > redact::MAX_RECORD_BYTES;
        if omitted {
            redact::note_record_bytes(total);
        }
        let message_buf = if omitted {
            redact::OMISSION.to_owned()
        } else {
            one_line(parts.message)
        };
        let fields: &[(String, String)] = if omitted { &[] } else { parts.fields };
        let agent_for_line = if omitted { None } else { parts.agent_id };
        let text = append_fields(&message_buf, fields);
        if matches!(*event, tracing::Level::ERROR | tracing::Level::WARN)
            && target != "ferroan::limit"
            && target != "ferroan::error"
        {
            ferroan_diag::push_log(level::label(event), target, &redact::redact(&text));
        }
        let now = timefmt::stamp(std::time::SystemTime::now());
        let plain = format!(
            "{stamp} {level:<5} {text}",
            stamp = timefmt::stamp_str(&now.plain),
            level = level::label(event),
        );
        let plain = redact::redact(&plain);
        let sink = if self.json {
            json_record(
                self,
                &now,
                event,
                target,
                &message_buf,
                &Emitted {
                    message: &message_buf,
                    fields,
                    agent_id: agent_for_line,
                    trace_id: parts.trace_id,
                    span_id: parts.span_id,
                },
            )
        } else {
            plain.clone()
        };
        self.write_sink(event, &sink);
        self.write_file(timefmt::stamp_str(&now.day), &sink);
        if let Some(console) = &self.console {
            console.push_plain(level::label(event), &plain);
        }
        self.export_log(LogRecord {
            unix_nano: now.unix_nano,
            severity_number: level::severity(event),
            severity_text: level::label(event).to_owned(),
            body: redact::redact(&text),
            target: target.to_owned(),
            agent_id: agent_for_line.map(redact::redact),
            trace_id: parts.trace_id.map(str::to_owned),
            span_id: parts.span_id.map(str::to_owned),
        });
    }

    fn export_log(&self, record: LogRecord) {
        if let Some(otlp) = &self.otlp {
            otlp.log(record);
        }
    }

    fn export_span(&self, record: SpanRecord) {
        if let Some(otlp) = &self.otlp {
            otlp.span(record);
        }
    }

    fn write_sink(&self, event: &tracing::Level, line: &str) {
        let mut out = self
            .lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        match &mut *out {
            LineOut::Std => {
                let stream: &mut dyn Write =
                    if matches!(*event, tracing::Level::ERROR | tracing::Level::WARN) {
                        &mut std::io::stderr()
                    } else {
                        &mut std::io::stdout()
                    };
                let _ = writeln!(stream, "{line}");
                let _ = stream.flush();
            }
            #[cfg(test)]
            LineOut::Buffer(buffer) => {
                if let Ok(mut lines) = buffer.lock() {
                    lines.push(line.to_owned());
                }
            }
        }
    }

    fn write_file(&self, day: &str, line: &str) {
        let mut slot = self
            .file
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let Some(daily) = slot.as_mut() else {
            return;
        };
        if daily.day != day {
            match DailyFile::open(&daily.directory, &daily.server) {
                Ok(reopened) => *daily = reopened,
                Err(error) => {
                    eprintln!("ferroan-log: {error}");
                    return;
                }
            }
        }
        if writeln!(daily.file, "{line}").is_err() || daily.file.flush().is_err() {
            eprintln!("ferroan-log: could not write the log file");
        }
    }
}

impl DailyFile {
    fn open(directory: &Path, server: &str) -> Result<Self, LogError> {
        std::fs::create_dir_all(directory)
            .map_err(|error| LogError::Directory(error.to_string()))?;
        let now = timefmt::stamp(std::time::SystemTime::now());
        let day = timefmt::stamp_str(&now.day).to_owned();
        let path = directory.join(format!("{server}{day}.log"));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|error| LogError::Directory(error.to_string()))?;
        Ok(Self {
            directory: directory.to_path_buf(),
            server: server.to_owned(),
            day,
            file: BufWriter::new(file),
        })
    }
}

struct Emitted<'a> {
    message: &'a str,
    fields: &'a [(String, String)],
    agent_id: Option<&'a str>,
    trace_id: Option<&'a str>,
    span_id: Option<&'a str>,
}

fn json_record(
    hub: &Hub,
    now: &timefmt::Stamp,
    event: &tracing::Level,
    target: &str,
    message: &str,
    parts: &Emitted<'_>,
) -> String {
    let members = json_members(hub, now, event, target, message, parts);
    match redacted_object(&members) {
        Ok(line) => line,
        Err(observed) => {
            redact::note_record_bytes(observed);
            json_omission(hub, now, event, target, parts.agent_id)
        }
    }
}

/// Redact each member value on its own, then encode the object. The
/// serialized line is never redacted, so a scrub cannot reach a quote or the
/// next member. Each value is redacted within the bytes the object has left
/// and is charged at its escaped size, so no copy passes the budget. `Err`
/// carries the size that passed it.
fn redacted_object(members: &[(&str, &str)]) -> Result<String, usize> {
    let mut used = 2usize;
    let mut kept: Vec<(&str, String)> = Vec::with_capacity(members.len());
    for (index, &(key, value)) in members.iter().enumerate() {
        let room = redact::MAX_RECORD_BYTES.saturating_sub(used);
        let value =
            redact::redact_value(key, value, room).map_err(|size| used.saturating_add(size))?;
        used = used.saturating_add(member_bytes(index, key, &value));
        if used > redact::MAX_RECORD_BYTES {
            return Err(used);
        }
        kept.push((key, value));
    }
    encode_owned(&kept).ok_or(used)
}

fn encode_owned(members: &[(&str, String)]) -> Option<String> {
    let borrowed: Vec<(&str, &str)> = members
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    write_json_object(&borrowed)
}

/// Bytes one member adds to an object: the comma before it, both escaped
/// strings and the colon.
fn member_bytes(index: usize, key: &str, value: &str) -> usize {
    usize::from(index > 0)
        .saturating_add(json_string_bytes(key))
        .saturating_add(1)
        .saturating_add(json_string_bytes(value))
}

fn json_string_bytes(text: &str) -> usize {
    let mut counter = JsonBuf { buf: None, len: 0 };
    push_json_string(&mut counter, text);
    counter.len
}

fn json_members<'a>(
    hub: &'a Hub,
    now: &'a timefmt::Stamp,
    event: &tracing::Level,
    target: &'a str,
    message: &'a str,
    parts: &'a Emitted<'a>,
) -> Vec<(&'a str, &'a str)> {
    let mut members = Vec::new();
    let mut used = Vec::new();
    push_member(
        &mut members,
        &mut used,
        "time",
        timefmt::stamp_str(&now.rfc3339),
    );
    push_member(&mut members, &mut used, "level", level::label(event));
    push_member(&mut members, &mut used, "target", target);
    push_member(&mut members, &mut used, "server", &hub.server);
    if let Some(name) = &hub.region_name {
        push_member(&mut members, &mut used, "region_name", name);
    }
    if let Some(id) = &hub.region_id {
        push_member(&mut members, &mut used, "region_id", id);
    }
    push_member(&mut members, &mut used, "message", message);
    if let Some(agent) = parts.agent_id {
        push_member(&mut members, &mut used, "agent_id", agent);
    }
    for (key, value) in parts.fields {
        push_member(&mut members, &mut used, key, value);
    }
    members
}

fn push_member<'a>(
    members: &mut Vec<(&'a str, &'a str)>,
    used: &mut Vec<&'a str>,
    key: &'a str,
    value: &'a str,
) {
    if used.contains(&key) {
        return;
    }
    used.push(key);
    members.push((key, value));
}

/// The record as one object whose message is [`redact::OMISSION`]. Every
/// other value starts as the marker. In member order, a value is kept when its
/// redacted, escaped form still fits the budget, and is redacted before it is
/// encoded like [`redacted_object`] does.
fn json_omission(
    hub: &Hub,
    now: &timefmt::Stamp,
    event: &tracing::Level,
    target: &str,
    agent_id: Option<&str>,
) -> String {
    let wanted = omission_members(
        timefmt::stamp_str(&now.rfc3339),
        level::label(event),
        target,
        &hub.server,
        hub.region_name.as_deref(),
        hub.region_id.as_deref(),
        agent_id,
    );
    let floor: Vec<(&str, &str)> = wanted
        .iter()
        .map(|(key, _)| (*key, redact::OMISSION))
        .collect();
    let mut used = measure_json(&floor);
    let mut kept: Vec<(&str, String)> = Vec::with_capacity(wanted.len());
    for (index, &(key, value)) in wanted.iter().enumerate() {
        let marker = member_bytes(index, key, redact::OMISSION);
        let room = redact::MAX_RECORD_BYTES
            .saturating_sub(used)
            .saturating_add(marker);
        let chosen = match redact::redact_value(key, value, room) {
            Ok(redacted) if member_bytes(index, key, &redacted) <= room => {
                used = used
                    .saturating_sub(marker)
                    .saturating_add(member_bytes(index, key, &redacted));
                redacted
            }
            _ => redact::OMISSION.to_owned(),
        };
        kept.push((key, chosen));
    }
    encode_owned(&kept)
        .or_else(|| write_json_object(&floor))
        .unwrap_or_else(|| format!("{{\"message\":\"{}\"}}", redact::OMISSION))
}

fn omission_members<'a>(
    time: &'a str,
    level: &'a str,
    target: &'a str,
    server: &'a str,
    region_name: Option<&'a str>,
    region_id: Option<&'a str>,
    agent_id: Option<&'a str>,
) -> Vec<(&'a str, &'a str)> {
    let mut members = Vec::with_capacity(8);
    members.push(("time", time));
    members.push(("level", level));
    members.push(("target", target));
    members.push(("server", server));
    if let Some(name) = region_name {
        members.push(("region_name", name));
    }
    if let Some(id) = region_id {
        members.push(("region_id", id));
    }
    members.push(("message", redact::OMISSION));
    if let Some(agent) = agent_id {
        members.push(("agent_id", agent));
    }
    members
}

struct JsonBuf<'a> {
    buf: Option<&'a mut Vec<u8>>,
    len: usize,
}

impl JsonBuf<'_> {
    fn push(&mut self, byte: u8) {
        self.len = self.len.saturating_add(1);
        if let Some(buf) = self.buf.as_mut() {
            buf.push(byte);
        }
    }

    fn push_slice(&mut self, bytes: &[u8]) {
        self.len = self.len.saturating_add(bytes.len());
        if let Some(buf) = self.buf.as_mut() {
            buf.extend_from_slice(bytes);
        }
    }
}

fn measure_json(members: &[(&str, &str)]) -> usize {
    let mut counter = JsonBuf { buf: None, len: 0 };
    fill_json(&mut counter, members);
    counter.len
}

fn write_json_object(members: &[(&str, &str)]) -> Option<String> {
    let len = measure_json(members);
    if len > redact::MAX_RECORD_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(len);
    let mut writer = JsonBuf {
        buf: Some(&mut bytes),
        len: 0,
    };
    fill_json(&mut writer, members);
    if writer.len != len || bytes.len() != len {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn fill_json(out: &mut JsonBuf<'_>, members: &[(&str, &str)]) {
    out.push(b'{');
    for (index, (key, value)) in members.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        push_json_string(out, key);
        out.push(b':');
        push_json_string(out, value);
    }
    out.push(b'}');
}

fn push_json_string(out: &mut JsonBuf<'_>, text: &str) {
    out.push(b'"');
    for &byte in text.as_bytes() {
        let byte = if byte == b'\n' || byte == b'\r' {
            b' '
        } else {
            byte
        };
        match byte {
            b'"' => out.push_slice(br#"\""#),
            b'\\' => out.push_slice(br#"\\"#),
            0x08 => out.push_slice(br#"\b"#),
            b'\t' => out.push_slice(br#"\t"#),
            0x0c => out.push_slice(br#"\f"#),
            0x00..=0x1f => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                out.push_slice(br#"\u00"#);
                out.push(HEX[(byte >> 4) as usize]);
                out.push(HEX[(byte & 0x0f) as usize]);
            }
            _ => out.push(byte),
        }
    }
    out.push(b'"');
}

fn append_fields(message: &str, fields: &[(String, String)]) -> String {
    let mut text = message.to_owned();
    for (key, value) in fields {
        text.push(' ');
        text.push_str(key);
        text.push('=');
        text.push_str(&one_line(value));
    }
    text
}

fn record_len(message: &str, fields: &[(String, String)]) -> usize {
    let mut total = message.len();
    for (key, value) in fields {
        total = total.saturating_add(1 + key.len() + 1 + value.len());
    }
    total
}

fn one_line(message: &str) -> String {
    if message.len() > redact::MAX_RECORD_BYTES {
        redact::note_record_bytes(message.len());
        return redact::OMISSION.to_owned();
    }
    if message.contains(['\n', '\r']) {
        message.replace(['\n', '\r'], " ")
    } else {
        message.to_owned()
    }
}

fn json_format(config: &Config) -> Result<bool, LogError> {
    let value = config
        .get("Monitoring", "LogFormat")
        .or_else(|| config.get("Startup", "LogFormat"))
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match value.map(|value| value.to_ascii_lowercase()) {
        None => Ok(false),
        Some(value) if value == "json" => Ok(true),
        Some(value) if value == "plain" || value == "text" => Ok(false),
        Some(_) => Err(LogError::Format),
    }
}

fn categories(config: &Config) -> (Vec<(String, u8)>, u8) {
    let mut pairs = Vec::new();
    let mut default_level = level::INFO;
    for (key, value) in config.keys("Logging") {
        let Some(rank) = level::parse(value) else {
            continue;
        };
        let name = key.trim();
        if name.eq_ignore_ascii_case("Default") {
            default_level = rank;
            continue;
        }
        let name = name.trim_end_matches('*');
        if name.is_empty() {
            continue;
        }
        pairs.retain(|(existing, _): &(String, u8)| !existing.eq_ignore_ascii_case(name));
        pairs.push((name.to_ascii_lowercase(), rank));
    }
    pairs.sort_by(|left, right| right.0.len().cmp(&left.0.len()).then(left.0.cmp(&right.0)));
    (pairs, default_level)
}

#[cfg(test)]
fn capture(settings: &Settings, body: impl FnOnce()) -> Vec<String> {
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let (mut hub, _task) = Hub::open(settings).expect("hub");
    Arc::get_mut(&mut hub).expect("hub").lines = Mutex::new(LineOut::Buffer(Arc::clone(&buffer)));
    let subscriber = tracing_subscriber::registry().with(LogLayer {
        hub: Arc::new(HubSlot::new(hub)),
    });
    ferroan_testkit::log_capture::with_default(subscriber, body);
    buffer.lock().expect("buffer").clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(json: bool) -> Settings {
        let mut config = Config::default();
        if json {
            config.set("Monitoring", "LogFormat", "json");
        }
        config.set("Logging", "Default", "debug");
        config.set("Logging", "ferroan_region", "error");
        config.set("Logging", "noisy*", "off");
        let mut settings = Settings::from_config(
            "ferroan-region",
            &config,
            Some("Test Region"),
            Some(Uuid::from_u128(7)),
        )
        .expect("settings");
        settings.log_dir = None;
        settings
    }

    #[test]
    fn a_json_line_has_the_required_fields_and_drops_a_newline() {
        let lines = capture(&sample(true), || {
            tracing::info!(
                agent_id = "00000000-0000-0000-0000-000000000007",
                "login accepted first_name=Test last_name=User\nmore"
            );
        });
        assert_eq!(lines.len(), 1);
        let value: serde_json::Value = serde_json::from_str(&lines[0]).expect("json");
        assert!(value["time"].as_str().unwrap().ends_with('Z'));
        assert_eq!(value["level"], "INFO");
        assert!(value["target"].as_str().unwrap().contains("ferroan_log"));
        assert_eq!(value["server"], "ferroan-region");
        assert_eq!(value["region_name"], "Test Region");
        assert_eq!(value["region_id"], Uuid::from_u128(7).to_string());
        assert_eq!(value["agent_id"], "00000000-0000-0000-0000-000000000007");
        let message = value["message"].as_str().unwrap();
        assert!(message.contains("login accepted"));
        assert!(message.contains("first_name=Test"));
        assert!(message.contains("last_name=User"));
        assert!(!message.contains('\n'));
    }

    #[test]
    fn structured_fields_are_kept_in_text_and_json_and_redacted() {
        let _hold = redact::test_secret_lock();
        register_secret("field-secret-value");
        let json_lines = capture(&sample(true), || {
            tracing::error!(error = "boom", user = "field-secret-value", "failed");
        });
        assert_eq!(json_lines.len(), 1);
        assert!(!json_lines[0].contains("field-secret-value"));
        assert!(json_lines[0].contains("[redacted]"));
        let value: serde_json::Value = serde_json::from_str(&json_lines[0]).expect("json");
        assert_eq!(value["message"], "failed");
        assert_eq!(value["error"], "boom");
        assert_eq!(value["user"], "[redacted]");
        let plain_lines = capture(&sample(false), || {
            tracing::error!(error = "boom", user = "field-secret-value", "failed");
        });
        assert!(plain_lines.iter().any(|line| line.contains("ERROR failed")));
        assert!(plain_lines.iter().any(|line| line.contains("error=boom")));
        assert!(
            plain_lines
                .iter()
                .any(|line| line.contains("user=[redacted]"))
        );
        assert!(
            plain_lines
                .iter()
                .all(|line| !line.contains("field-secret-value"))
        );
    }

    #[test]
    fn plain_lines_pad_the_level_and_a_category_can_drop_them() {
        let lines = capture(&sample(false), || {
            tracing::info!(target: "ferroan_region::simulation", "hidden");
            tracing::error!(target: "ferroan_region::simulation", "visible");
            tracing::debug!(target: "other", "debug-line");
            tracing::info!(target: "noisy::child", "dropped");
        });
        assert!(lines.iter().all(|line| !line.contains("hidden")));
        assert!(lines.iter().all(|line| !line.contains("dropped")));
        assert!(lines.iter().any(|line| line.contains("ERROR visible")));
        assert!(lines.iter().any(|line| line.contains("DEBUG debug-line")));
    }

    #[test]
    fn logdir_writes_a_dated_file_and_redacts_a_secret() {
        let _hold = redact::test_secret_lock();
        register_secret("session-secret-value");
        let dir = ferroan_testkit::TempDir::new("ferroan-log");
        let mut settings = sample(false);
        settings.log_dir = Some(dir.path().to_path_buf());
        let _ = capture(&settings, || {
            tracing::info!("saw session-secret-value");
        });
        let stamped = timefmt::stamp(std::time::SystemTime::now());
        let day = timefmt::stamp_str(&stamped.day);
        let path = dir.path().join(format!("ferroan-region{day}.log"));
        let text = std::fs::read_to_string(&path).expect("file");
        assert!(text.contains("[redacted]"));
        assert!(!text.contains("session-secret-value"));
    }

    #[test]
    fn startup_log_format_loses_to_monitoring_and_other_values_fail() {
        let mut config = Config::default();
        config.set("Startup", "LogFormat", "json");
        config.set("Monitoring", "LogFormat", "plain");
        let settings = Settings::from_config("ferroan-robust", &config, None, None).expect("plain");
        assert!(!settings.json);
        config.set("Monitoring", "LogFormat", "yaml");
        assert!(Settings::from_config("ferroan-robust", &config, None, None).is_err());
        config.set(
            "Monitoring",
            "OtlpEndpoint",
            "http://user:secret@127.0.0.1:4318",
        );
        config.set("Monitoring", "LogFormat", "json");
        assert!(matches!(
            Settings::from_config("ferroan-robust", &config, None, None),
            Err(LogError::Endpoint)
        ));
    }

    #[test]
    fn console_prompt_uses_the_startup_default_unless_set() {
        let config = Config::default();
        let settings = Settings::from_config("ferroan-region", &config, Some("Ferroan Test"), None)
            .expect("settings");
        assert_eq!(settings.console_prompt, console::DEFAULT_CONSOLE_PROMPT);
        let mut config = Config::default();
        config.set("Startup", "ConsolePrompt", r"Sim [\R]");
        let settings = Settings::from_config("ferroan-region", &config, Some("Ferroan Test"), None)
            .expect("settings");
        assert_eq!(settings.console_prompt, r"Sim [\R]");
        config.set("Startup", "ConsolePrompt", "");
        let settings = Settings::from_config("ferroan-region", &config, None, None).expect("empty");
        assert_eq!(settings.console_prompt, "");
    }

    #[test]
    fn an_ipv6_collector_without_a_port_is_accepted() {
        let mut config = Config::default();
        config.set("Monitoring", "OtlpEndpoint", "http://[::1]");
        let settings = Settings::from_config("ferroan-region", &config, None, None).expect("ipv6");
        assert_eq!(settings.otlp.as_deref(), Some("http://[::1]"));
    }

    #[test]
    fn a_scoped_ipv6_collector_is_accepted() {
        let mut config = Config::default();
        config.set("Monitoring", "OtlpEndpoint", "http://[fe80::1%1]:4318");
        let settings =
            Settings::from_config("ferroan-region", &config, None, None).expect("scoped");
        assert_eq!(settings.otlp.as_deref(), Some("http://[fe80::1%1]:4318"));
    }

    #[test]
    fn trailing_slashes_are_part_of_the_retained_endpoint() {
        let base = "http://127.0.0.1";
        let at_cap = format!(
            "{base}{}",
            "/".repeat(otlp::MAX_ENDPOINT_BYTES - base.len())
        );
        assert_eq!(at_cap.len(), otlp::MAX_ENDPOINT_BYTES);
        let mut config = Config::default();
        config.set("Monitoring", "OtlpEndpoint", &at_cap);
        let settings = Settings::from_config("ferroan-region", &config, None, None).expect("cap");
        assert_eq!(settings.otlp.as_deref(), Some(at_cap.as_str()));
        let over = format!("{at_cap}/");
        config.set("Monitoring", "OtlpEndpoint", &over);
        assert!(matches!(
            Settings::from_config("ferroan-region", &config, None, None),
            Err(LogError::Size)
        ));
    }

    #[test]
    fn a_bracketed_ipv4_collector_is_refused() {
        let mut config = Config::default();
        config.set("Monitoring", "OtlpEndpoint", "http://[127.0.0.1]");
        assert!(matches!(
            Settings::from_config("ferroan-region", &config, None, None),
            Err(LogError::Endpoint)
        ));
        config.set("Monitoring", "OtlpEndpoint", "http://[127.0.0.1]:4318");
        assert!(matches!(
            Settings::from_config("ferroan-region", &config, None, None),
            Err(LogError::Endpoint)
        ));
    }

    #[test]
    fn an_endpoint_past_the_byte_cap_is_not_kept() {
        let mut config = Config::default();
        let value = format!("http://{}", "a".repeat(3_000));
        config.set("Monitoring", "OtlpEndpoint", &value);
        let error = match Settings::from_config("ferroan-region", &config, None, None) {
            Err(error) => error,
            Ok(_) => panic!("endpoint was kept"),
        };
        assert!(matches!(error, LogError::Size));
    }

    #[test]
    fn an_oversized_field_is_omitted_and_its_secret_is_not_written() {
        let _hold = redact::test_secret_lock();
        register_secret("loader-secret-value");
        let huge = format!(
            "loader-secret-value{}",
            "n".repeat(redact::MAX_RECORD_BYTES)
        );
        let lines = capture(&sample(false), || {
            tracing::error!(file = huge.as_str(), "asset loader: set file is empty");
        });
        assert!(
            lines
                .iter()
                .any(|line| line.contains("asset loader: set file is empty"))
        );
        assert!(lines.iter().any(|line| line.contains("[omitted]")));
        assert!(
            lines
                .iter()
                .all(|line| !line.contains("loader-secret-value"))
        );
        let json_lines = capture(&sample(true), || {
            tracing::error!(file = huge.as_str(), "kept");
        });
        let event = json_lines
            .iter()
            .find(|line| line.contains("\"file\""))
            .expect("event");
        let value: serde_json::Value = serde_json::from_str(event).expect("json");
        assert_eq!(value["message"], "kept");
        assert_eq!(value["file"], "[omitted]");
        assert!(
            json_lines
                .iter()
                .all(|line| !line.contains("loader-secret-value"))
        );
    }

    #[test]
    fn an_oversized_formatted_message_is_omitted_whole() {
        let _hold = redact::test_secret_lock();
        register_secret("path-secret-value");
        let huge = format!("path-secret-value{}", "m".repeat(redact::MAX_RECORD_BYTES));
        let lines = capture(&sample(false), || {
            tracing::error!("asset loader: set file {huge} does not exist");
        });
        assert!(lines.iter().any(|line| line.contains("[omitted]")));
        assert!(lines.iter().all(|line| !line.contains("path-secret-value")));
        assert!(lines.iter().all(|line| !line.contains("does not exist")));
    }

    #[test]
    fn json_encoding_matches_serde_for_escaped_text() {
        let samples = [
            "plain",
            "quote\"here",
            "back\\slash",
            "line\nfeed\r",
            "tab\tand\u{0001}",
            "snow\u{2603}",
            "",
            "mix \"\\\n\u{0007}",
        ];
        for sample in samples {
            let mut map = serde_json::Map::new();
            map.insert(
                "message".to_owned(),
                serde_json::Value::String(one_line(sample)),
            );
            let expected = serde_json::Value::Object(map).to_string();
            let written = write_json_object(&[("message", sample)]).expect("fits");
            assert_eq!(written, expected, "{sample:?}");
        }
    }

    #[test]
    fn an_oversized_json_line_stays_one_object() {
        let message = "m".repeat(16_350);
        assert!(message.len() <= redact::MAX_RECORD_BYTES);
        let lines = capture(&sample(true), || {
            tracing::info!("{message}");
        });
        assert!(lines.iter().all(|line| !line.contains(&message)));
        assert!(
            lines
                .iter()
                .all(|line| line.len() <= redact::MAX_RECORD_BYTES)
        );
        let event = lines
            .iter()
            .find(|line| line.contains("\"message\":\"[omitted]\""))
            .expect("omission");
        let value: serde_json::Value = serde_json::from_str(event).expect("json");
        assert_eq!(value["message"], "[omitted]");
        assert_eq!(value["level"], "INFO");
        assert_eq!(value["server"], "ferroan-region");
        assert_eq!(value["region_name"], "Test Region");
        assert!(value["time"].as_str().unwrap().ends_with('Z'));
        assert!(value["target"].is_string());
        for line in &lines {
            serde_json::from_str::<serde_json::Value>(line).expect("every line is json");
        }
    }

    #[test]
    fn a_json_line_whose_redaction_would_grow_stays_one_object() {
        let _hold = redact::test_secret_lock();
        let _lease = SessionSecrets::login(
            "json-session-aaaaaaaa",
            "json-secure-bbbbbbbb",
            123_456,
            "/CAPS/json-secret-cccc/",
        );
        let message = "123456 ".repeat(2_000);
        assert!(message.len() + 512 <= redact::MAX_RECORD_BYTES);
        assert!(message.len() + 2_000 * 4 > redact::MAX_RECORD_BYTES);
        let lines = capture(&sample(true), || {
            tracing::info!("{message}");
        });
        assert!(lines.iter().all(|line| !line.contains("123456")));
        assert!(lines.iter().all(|line| line.starts_with('{')));
        let event = lines
            .iter()
            .find(|line| line.contains("\"message\":\"[omitted]\""))
            .expect("omission");
        let value: serde_json::Value = serde_json::from_str(event).expect("json");
        assert_eq!(value["message"], "[omitted]");
        assert_eq!(value["level"], "INFO");
        assert!(event.len() <= redact::MAX_RECORD_BYTES);
    }

    #[test]
    fn json_escaping_that_would_pass_the_budget_stays_one_object() {
        let message = "\"".repeat(10_000);
        assert!(message.len() <= redact::MAX_RECORD_BYTES);
        let lines = capture(&sample(true), || {
            tracing::info!("{message}");
        });
        let event = lines
            .iter()
            .find(|line| line.contains("\"message\":\"[omitted]\""))
            .expect("omission");
        assert!(event.len() <= redact::MAX_RECORD_BYTES);
        let value: serde_json::Value = serde_json::from_str(event).expect("json");
        assert_eq!(value["message"], "[omitted]");
        assert!(!event.contains("\\\"\\\"\\\""));
    }

    fn sample_in(region: &str) -> Settings {
        let mut config = Config::default();
        config.set("Monitoring", "LogFormat", "json");
        config.set("Logging", "Default", "debug");
        let mut settings = Settings::from_config(
            "ferroan-region",
            &config,
            Some(region),
            Some(Uuid::from_u128(7)),
        )
        .expect("settings");
        settings.log_dir = None;
        settings
    }

    fn every_line_is_json(lines: &[String]) -> Vec<serde_json::Value> {
        lines
            .iter()
            .map(|line| {
                assert!(
                    line.len() <= redact::MAX_RECORD_BYTES,
                    "{} bytes",
                    line.len()
                );
                serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"))
            })
            .collect()
    }

    #[test]
    fn an_omitted_json_line_with_a_region_password_stays_one_object() {
        let message = "m".repeat(16_350);
        let lines = capture(&sample_in("West password=example"), || {
            tracing::info!("{message}");
        });
        let values = every_line_is_json(&lines);
        let event = values
            .iter()
            .find(|value| value["message"] == "[omitted]")
            .expect("omission");
        assert_eq!(event["region_name"], "West password=[redacted]");
        assert_eq!(event["region_id"], Uuid::from_u128(7).to_string());
        assert_eq!(event["server"], "ferroan-region");
        assert!(lines.iter().all(|line| !line.contains("example")));
    }

    #[test]
    fn a_json_line_with_a_query_password_keeps_its_members() {
        let _hold = redact::test_secret_lock();
        let lines = capture(&sample_in("West password=example"), || {
            tracing::warn!(
                agent_id = "00000000-0000-0000-0000-000000000009",
                password = "field-pass",
                url = "http://127.0.0.1:9000/CAPS/seed-cap/\"x",
                "login password=hunter22\"quoted"
            );
        });
        let values = every_line_is_json(&lines);
        let event = values
            .iter()
            .find(|value| value["level"] == "WARN")
            .expect("event");
        assert_eq!(event["region_name"], "West password=[redacted]");
        assert_eq!(event["message"], "login password=[redacted]");
        assert_eq!(event["agent_id"], "00000000-0000-0000-0000-000000000009");
        assert_eq!(event["password"], "[redacted]");
        assert_eq!(event["url"], "[redacted-capability]\"x");
        for hidden in ["example", "hunter22", "field-pass", "seed-cap"] {
            assert!(lines.iter().all(|line| !line.contains(hidden)), "{hidden}");
        }
        let plain = capture(&sample(false), || {
            tracing::warn!(password = "field-pass", "login");
        });
        assert!(
            plain
                .iter()
                .any(|line| line.contains("password=[redacted]"))
        );
        assert!(plain.iter().all(|line| !line.contains("field-pass")));
    }

    #[test]
    fn a_json_line_keeps_ordinary_fields_beside_a_redacted_password() {
        let _hold = redact::test_secret_lock();
        let lines = capture(&sample_in("West"), || {
            tracing::warn!(
                compass = "north",
                bypass = "false",
                password = "two words",
                user_pass = "hidden-pass",
                HttpAuthPassword = "groups-secret",
                DefaultEstateOwnerPassword = "estate-secret",
                ParcelBuyPass = 3,
                ChatPass = 17,
                "moved"
            );
        });
        let values = every_line_is_json(&lines);
        let event = values
            .iter()
            .find(|value| value["level"] == "WARN")
            .expect("event");
        assert_eq!(event["compass"], "north");
        assert_eq!(event["bypass"], "false");
        assert_eq!(event["password"], "[redacted]");
        assert_eq!(event["user_pass"], "[redacted]");
        assert_eq!(event["HttpAuthPassword"], "[redacted]");
        assert_eq!(event["DefaultEstateOwnerPassword"], "[redacted]");
        assert_eq!(event["ParcelBuyPass"], "3");
        assert_eq!(event["ChatPass"], "17");
        for hidden in [
            "two",
            "words",
            "hidden-pass",
            "groups-secret",
            "estate-secret",
        ] {
            assert!(lines.iter().all(|line| !line.contains(hidden)), "{hidden}");
        }
    }

    #[test]
    fn an_oversized_diagnostics_line_is_omitted_without_stalling() {
        let _hold = redact::test_secret_lock();
        ferroan_diag::set_redactor(redact::redact);
        let before = log_record_hits();
        let huge = "d".repeat(redact::MAX_RECORD_BYTES + 1);
        ferroan_diag::set_configuration(&huge);
        ferroan_diag::log_boundary("log", &huge);
        assert!(log_record_hits() > before);
        let rendered = ferroan_diag::render();
        assert!(rendered.contains("[omitted]"));
        assert!(!rendered.contains(&huge[..32]));
        ferroan_diag::set_redactor(|text| text.to_owned());
    }

    fn log_record_hits() -> u64 {
        let needle = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"truncate\"}} ",
            ferroan_diag::LOG_RECORD_BYTES
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle))
            .and_then(|rest| rest.trim().parse().ok())
            .unwrap_or(0)
    }

    /// The slot the registry reads now, as a pointer, or `None` while nothing
    /// has been installed. A pointer and not the hub behind it: the point of the
    /// slot is that the thing the registry reads is the same for the whole
    /// process, and the thing behind it is not.
    fn installed_slot() -> Option<*const HubSlot> {
        SLOT.lock().expect("the slot").as_ref().map(Arc::as_ptr)
    }

    /// The hub the registry reads now, as a pointer.
    fn installed_hub() -> Option<*const Hub> {
        SLOT.lock()
            .expect("the slot")
            .as_ref()
            .and_then(|installed| installed.current())
            .map(|hub| Arc::as_ptr(&hub))
    }

    /// Q819: a region that starts again in this process re-points the registry
    /// instead of failing, and each start's events reach its own hub.
    ///
    /// Both halves are the loop's. The first is that [`install`] ended in
    /// `tracing_subscriber`'s `try_init`, which answers `AlreadyInstalled` once
    /// any global default stands, so a second `serve` failed in `stage_config`
    /// before any stage ran — `crates/ferroan-region/src/main.rs`'s `serve` test
    /// documented that as the reason it was the only test that could call
    /// `serve`. The second is why the fix is a slot and not a second
    /// subscriber: `tracing_core` keeps one default and nothing can release it,
    /// so what a restart can replace is the hub behind it, and an event of the
    /// second start reaching the first hub would write into a region that had
    /// already stopped.
    ///
    /// The foreign-default half of the error's meaning is witnessed in
    /// `crates/ferroan-log/tests/reinstall.rs`, in a binary of its own: taking
    /// the global default first is what this test cannot do and still let
    /// [`install`] succeed once.
    #[test]
    fn a_second_install_re_points_the_registry_and_keeps_the_starts_apart() {
        // The two always-interested dispatchers, so neither of the events below
        // is skipped for a callsite cached as uninterested before anything was
        // installed. `ferroan-testkit`'s own module doc carries the reason.
        ferroan_testkit::log_capture::keep_callsites_interested();

        let first_lines = Arc::new(Mutex::new(Vec::new()));
        let first = install(&sample(false)).expect("the first install");
        let first_hub = Arc::as_ptr(&first.hub);
        *first.hub.lines.lock().expect("the lines") = LineOut::Buffer(Arc::clone(&first_lines));
        let slot = installed_slot();
        assert!(slot.is_some(), "the first install left no slot");
        assert_eq!(
            installed_hub(),
            Some(first_hub),
            "the first install's hub is not the one the registry reads"
        );

        tracing::info!("q819 first start");

        // The old start ends before the new one begins, which is the order
        // `serve`'s local `Guard` gives. Dropping it stops that console and takes
        // its exporter; the hub itself is released a step later, by the re-point
        // below taking the slot's reference off it.
        drop(first);

        let second_lines = Arc::new(Mutex::new(Vec::new()));
        let second = install(&sample(false)).expect("a second install re-points");
        let second_hub = Arc::as_ptr(&second.hub);
        *second.hub.lines.lock().expect("the lines") = LineOut::Buffer(Arc::clone(&second_lines));

        assert_eq!(
            installed_slot(),
            slot,
            "the second install replaced the slot rather than re-pointing it, so a \
             second subscriber stands where tracing_core allows one"
        );
        assert_ne!(first_hub, second_hub, "the two starts share one hub");
        assert_eq!(
            installed_hub(),
            Some(second_hub),
            "the registry still reads the hub of the start that stopped"
        );

        tracing::info!("q819 second start");

        let first_lines = first_lines.lock().expect("the first lines");
        let second_lines = second_lines.lock().expect("the second lines");
        assert_eq!(
            first_lines
                .iter()
                .filter(|line| line.contains("q819"))
                .count(),
            1,
            "the first start's hub wrote more than its own line: {first_lines:?}"
        );
        assert!(
            first_lines
                .iter()
                .all(|line| !line.contains("q819 second start")),
            "the second start's event reached the hub of the start that stopped: \
             {first_lines:?}"
        );
        assert_eq!(
            second_lines
                .iter()
                .filter(|line| line.contains("q819"))
                .count(),
            1,
            "the second start's hub did not write its own line: {second_lines:?}"
        );
    }

    #[test]
    fn a_login_span_exports_when_an_endpoint_is_set() {
        // The collector is not required: the queue accepts the span and the
        // copy of it that Loki can store. Export failure is reported on stderr.
        let mut config = Config::default();
        config.set("Monitoring", "OtlpEndpoint", "http://127.0.0.1:1");
        let settings = Settings::from_config("ferroan-region", &config, None, None).expect("otlp");
        let lines = capture(&settings, || {
            let span =
                tracing::info_span!("login", agent_id = "00000000-0000-0000-0000-000000000009");
            let _entered = span.enter();
            tracing::info!("login accepted");
        });
        assert!(lines.iter().any(|line| line.contains("login accepted")));
    }
}
