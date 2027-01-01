// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Also cited, under its own notice (MPL-2.0):
//   Source/OpenSim.Server.RegionServer/RegionConsoleRunnerService.cs.
// Also cited, and carrying no notice of its own:
//   Source/OpenSim.Framework.Console/ConsoleBase.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework.Console/RemoteConsole.cs
//   Source/OpenSim.Server.RegionServer/OpenSim.cs
//   Source/OpenSim.Services.GridService/HypergridLinker.cs
//   Source/OpenSim.Server.RegionServer/RegionConsoleRunnerService.cs
//   Source/OpenSim.Framework.Console/ConsoleBase.cs
//   Source/OpenSim.Framework.Console/CommandConsole.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementCommands.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Tranquillity's remote console forms.
//!
//! `RemoteConsole.cs` at the pin: `POST /StartSession/` with `USER` and `PASS`,
//! `POST /SessionCommand/` with `ID` and `COMMAND`, `POST /ReadResponses/{id}/`,
//! and `POST /CloseSession/` with `ID`. The console is not registered unless
//! `[Network] ConsoleUser` is set.
//!
//! `RemoteConsole.cs` `DoExpire` drops a connection idle for more than 500
//! seconds. `last` moves when the session starts and when a poll checks or
//! reads responses, not when a command arrives. The C# timer fires every 5
//! seconds. A session past `console.sessions` is refused.
//!
//! A command's handler can also put a question to the session and wait for its
//! answer (Q804): `ConsoleBase.Prompt` over `RemoteConsole.ReadLine`, the shape
//! the pin's `land clear` closes on. The wait runs on the dispatching blocking
//! thread, never on a runtime worker or on the region frame thread.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_diag::{
    CONSOLE_ANSWER_BYTES, CONSOLE_PROMPT_OPEN, CONSOLE_PROMPT_WAIT, CONSOLE_SESSIONS, Kind,
};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use axum::routing::post;
use uuid::Uuid;

use crate::level::{self, RuntimeLevel};

const SCROLL_LIMIT: usize = 1000;
/// `Environment.TickCount - last > 500000` in `DoExpire`.
const IDLE_LIMIT_MS: u64 = 500_000;
const MAX_SESSIONS: usize = 32;
/// `OpenSim.cs` `GetString("ConsolePrompt", ...)` at the pin (`c70fee205f`, line 131).
pub(crate) const DEFAULT_CONSOLE_PROMPT: &str = "Region (\\R) ";
/// The bytes one answer may hold. The pin bounds nothing: `m_InputData`
/// (`RemoteConsole.cs` 116) keeps whatever `/SessionCommand` posts, up to the
/// web server's own body limit, and `ReadLine` 297 hands the whole of it to the
/// question. Ferroan bounds the text before it copies it (AGENTS.md section 6).
const MAX_ANSWER_BYTES: usize = 4096;
/// How long one question waits for an answer. `RemoteConsole.cs` 281 waits on
/// `m_DataEvent` with no deadline and no cancellation, so a session that never
/// answers takes the pin's console thread with it. Ferroan's 300 s sits under the
/// 500 s idle expiry at `console.sessions`: `last` moves when the session starts
/// and when a poll reads responses, not when a command arrives, so a session that
/// was polling when it asked is never swept and the bound is the only arm its
/// question has — the handler is told which end released it rather than waiting
/// out a sweep that would not name it. A session that had been quiet for more
/// than 200 s when it asked is swept first and meets `SessionGone`, and a
/// `/CloseSession/` releases at once either way.
const PROMPT_WAIT_MS: u64 = 300_000;

type CommandHandler = Arc<dyn Fn(&[&str]) -> String + Send + Sync>;
/// A handler that also asks the session a question, so it is handed the
/// [`ConsoleHandle`] to ask with.
type AskingCommandHandler = Arc<dyn Fn(&[&str], &ConsoleHandle) -> String + Send + Sync>;
/// A handler that answers several output records, each becoming its own
/// scrollback entry.
type RecordsCommandHandler = Arc<dyn Fn(&[&str]) -> Vec<String> + Send + Sync>;

/// What a handler answered, and how the dispatcher writes it.
///
/// `RemoteConsole.cs` `Output` (223–250) pre-increments `m_lineNumber` and pushes
/// one `ScrollbackEntry` per call, so a handler that calls `Output` four times
/// writes four entries and the numbers run 1, 2, 3, 4 across them. The two arms
/// below are that rule kept: `One` is one call, `Many` is one call per record, and
/// neither arm folds a record's own newlines into the next one, because a record's
/// internal newlines are part of that record and not a separator between records
/// (`HypergridLinker.cs` 530 and 535 write a three-line header and one line per
/// region, each with newlines inside it).
pub(crate) enum CommandAnswer {
    /// One record, the shape every handler written before Q37a2b's four uses.
    One(String),
    /// One record per element, in order.
    Many(Vec<String>),
}

/// A registered command's handler, in the three forms `Guard` accepts. `Plain` is
/// the form most commands use; `Asking` is the one a command that puts a question
/// to the session uses (Q804); `Records` is the one a command whose pin handler
/// calls `Output` more than once uses (Q37a2b).
#[derive(Clone)]
pub(crate) enum CommandRun {
    Plain(CommandHandler),
    Asking(AskingCommandHandler),
    Records(RecordsCommandHandler),
}

impl CommandRun {
    /// Dispatches the handler. `Plain` and `Records` ignore the console handle:
    /// every command registered without asking a question is one of those two.
    fn run(&self, args: &[&str], handle: &ConsoleHandle) -> CommandAnswer {
        match self {
            CommandRun::Plain(run) => CommandAnswer::One(run(args)),
            CommandRun::Asking(run) => CommandAnswer::One(run(args, handle)),
            CommandRun::Records(run) => CommandAnswer::Many(run(args)),
        }
    }
}

pub(crate) struct ServiceCommand {
    pub words: &'static [&'static str],
    pub help_xml: &'static str,
    pub run: CommandRun,
}

/// The console a command's handler is given, for the one thing a handler can do
/// with it that the argument list cannot: ask the session a question and wait
/// for the answer.
///
/// This is `MainConsole.Instance` as far as a handler is concerned. The pin runs
/// a handler on its console thread — `RegionConsoleRunnerService.cs` 74–88 puts
/// the `while (true) MainConsole.Instance.Prompt()` loop on a thread-pool
/// thread, and `RemoteConsole.cs` 263–265 says `ReadLine` "is called on a
/// dedicated console thread and needs to be synchronous" — so a blocking wait is
/// the pin's own shape. Ferroan's handler runs on the `spawn_blocking` thread
/// `run_command` dispatches it on, which is not a runtime worker and not the
/// region frame thread, so `ask` blocks there and nowhere else.
pub struct ConsoleHandle {
    state: Arc<ConsoleState>,
    /// The session the command came from. The pin's `ReadLine` has no notion of
    /// it — `m_InputData` and `m_DataEvent` are fields of the console, not of a
    /// `ConsoleConnection` — but Ferroan needs it to release a wait when that
    /// session closes or expires, which the pin leaves waiting forever.
    session: Uuid,
}

/// What a question's wait ended with.
///
/// `Text` is the pin's answer: `ConsoleBase.Prompt(p, def)` (`ConsoleBase.cs`
/// 142–151) returns the typed line, or `def` when the line was empty. The other
/// four are Ferroan's, because `RemoteConsole.cs` 281 waits with no deadline and
/// no cancellation and a handler that never returns takes its thread with it.
#[derive(Debug)]
pub enum Answer {
    /// The typed answer, or the default when the answer was empty.
    Text(String),
    /// The session that asked closed or expired while the question was open.
    SessionGone,
    /// The wait crossed `console.prompt-wait`.
    TimedOut,
    /// The console stopped, so the server is shutting down.
    Stopped,
    /// Another question was already open (`console.prompt-open`).
    AlreadyOpen,
}

/// What the waiting handler is sent, over the channel `ask` parks.
enum Reply {
    /// `RemoteConsole.cs` 297–298: `m_InputData[0]`, removed from the front.
    Answer(String),
    /// The asking session is gone; `ConsoleHandle::ask` releases the wait.
    SessionGone,
    /// The console stopped.
    Stopped,
}

/// The one open question, if any: `RemoteConsole.cs` `m_expectingInput` (line
/// 105) and the slot behind it. The pin admits one question at a time for free,
/// because its console thread runs one handler at a time.
struct Prompts {
    /// The session that asked and the channel its answer arrives on.
    open: Option<(Uuid, Sender<Reply>)>,
    /// Set by [`ConsoleState::stop`] so a wait that starts after the shutdown
    /// does not outlive the server.
    stopped: bool,
}

pub(crate) struct ConsoleState {
    pub service_commands: Mutex<Vec<ServiceCommand>>,
    user: String,
    pass: String,
    origin: Option<HeaderValue>,
    version: String,
    /// `DefaultPrompt + "# "` after `RefreshPrompt`.
    prompt: String,
    level: RuntimeLevel,
    sessions: Mutex<HashMap<Uuid, ConsoleSession>>,
    scroll: Mutex<Scroll>,
    prompts: Mutex<Prompts>,
    started: Instant,
    /// When set, [`ConsoleState::now_ms`] ignores the monotonic clock.
    manual: AtomicBool,
    manual_ms: std::sync::atomic::AtomicU64,
    sweeper: AtomicBool,
    /// [`PROMPT_WAIT_MS`], held in a field so a test can shorten the wait.
    prompt_wait_ms: std::sync::atomic::AtomicU64,
}

struct ConsoleSession {
    seen: u64,
    last_ms: u64,
}

struct Scroll {
    lines: VecDeque<Line>,
}

struct Line {
    number: u64,
    level: String,
    prompt: bool,
    command: bool,
    input: bool,
    text: String,
}

/// `OpenSim.cs` `RefreshPrompt` at the pin (lines 826–845) plus the command
/// loop's `DefaultPrompt + "# "` (`CommandConsole.cs` line 763).
///
/// The pattern is `([^\\])\\(\w)`. A match whose word character is `R` becomes
/// the preceding character plus `region_name`. Any other word character is
/// left unchanged. A leading backslash has no preceding character, so it is
/// not replaced, and `\\` is not folded to `\`. `region_name` is `root` when
/// the selected scene is absent.
pub(crate) fn expand_console_prompt(template: &str, region_name: &str) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut expanded = String::with_capacity(template.len() + region_name.len());
    let mut index = 0;
    while index < chars.len() {
        if index + 2 < chars.len()
            && chars[index] != '\\'
            && chars[index + 1] == '\\'
            && is_prompt_word(chars[index + 2])
        {
            if chars[index + 2] == 'R' {
                expanded.push(chars[index]);
                expanded.push_str(region_name);
            } else {
                expanded.push(chars[index]);
                expanded.push('\\');
                expanded.push(chars[index + 2]);
            }
            index += 3;
        } else {
            expanded.push(chars[index]);
            index += 1;
        }
    }
    expanded.push_str("# ");
    expanded
}

fn is_prompt_word(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

pub(crate) fn state(
    user: String,
    pass: String,
    origin: Option<String>,
    version: String,
    level: RuntimeLevel,
    prompt: String,
) -> Result<Arc<ConsoleState>, crate::LogError> {
    let origin = match origin {
        Some(value) => Some(HeaderValue::from_str(&value).map_err(|_| crate::LogError::Origin)?),
        None => None,
    };
    Ok(Arc::new(ConsoleState {
        service_commands: Mutex::new(Vec::new()),
        user,
        pass,
        origin,
        version,
        prompt,
        level,
        sessions: Mutex::new(HashMap::new()),
        scroll: Mutex::new(Scroll {
            lines: VecDeque::new(),
        }),
        prompts: Mutex::new(Prompts {
            open: None,
            stopped: false,
        }),
        started: Instant::now(),
        manual: AtomicBool::new(false),
        manual_ms: std::sync::atomic::AtomicU64::new(0),
        sweeper: AtomicBool::new(false),
        prompt_wait_ms: std::sync::atomic::AtomicU64::new(PROMPT_WAIT_MS),
    }))
}

pub(crate) fn router(state: Arc<ConsoleState>) -> Router {
    Router::new()
        .route("/StartSession/", post(start_session))
        .route("/StartSession", post(start_session))
        .route("/SessionCommand/", post(session_command))
        .route("/SessionCommand", post(session_command))
        .route("/ReadResponses/{id}/", post(read_responses))
        .route("/ReadResponses/{id}", post(read_responses))
        .route("/ReadResponses/", post(unknown_session))
        .route("/ReadResponses", post(unknown_session))
        .route("/CloseSession/", post(close_session))
        .route("/CloseSession", post(close_session))
        .with_state(state)
}

impl ConsoleState {
    fn command_help(&self) -> String {
        let mut xml = help_tree().to_owned();
        for command in self
            .service_commands
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
        {
            xml.push_str(command.help_xml);
        }
        xml
    }

    pub(crate) fn push_plain(&self, level_name: &str, text: &str) {
        self.push_line(level_name, text, false, false, false);
    }

    fn push_line(&self, level_name: &str, text: &str, prompt: bool, command: bool, input: bool) {
        let mut scroll = self
            .scroll
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let number = scroll.lines.back().map(|line| line.number + 1).unwrap_or(1);
        scroll.lines.push_back(Line {
            number,
            level: level_name.to_owned(),
            prompt,
            command,
            input,
            text: text.to_owned(),
        });
        while scroll.lines.len() > SCROLL_LIMIT {
            scroll.lines.pop_front();
        }
    }
}

async fn start_session(State(state): State<Arc<ConsoleState>>, body: String) -> Response {
    let form = form_pairs(&body);
    let user = form_get(&form, "USER");
    let pass = form_get(&form, "PASS");
    if user != Some(state.user.as_str()) || pass != Some(state.pass.as_str()) {
        return empty(StatusCode::UNAUTHORIZED, "text/plain", &state);
    }
    let id = Uuid::new_v4();
    if !state.try_open(id) {
        return empty(StatusCode::SERVICE_UNAVAILABLE, "text/plain", &state);
    }
    ensure_sweeper(&state);
    state.push_prompt();
    let xml = format!(
        "<?xml version=\"1.0\"?><ConsoleSession><SessionID>{id}</SessionID><Prompt>{prompt}</Prompt><HelpTree>{help}</HelpTree></ConsoleSession>",
        prompt = xml_escape(&state.prompt),
        help = state.command_help(),
    );
    xml_response(StatusCode::OK, "text/xml", xml, false, &state)
}

async fn session_command(State(state): State<Arc<ConsoleState>>, body: String) -> Response {
    let form = form_pairs(&body);
    let Some(id) = form_get(&form, "ID").and_then(|text| Uuid::parse_str(text).ok()) else {
        return empty(StatusCode::NOT_FOUND, "text/plain", &state);
    };
    state.expire_idle();
    let known = state
        .sessions
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .contains_key(&id);
    if !known {
        return empty(StatusCode::NOT_FOUND, "text/plain", &state);
    }
    let Some(command) = form_get(&form, "COMMAND") else {
        return empty(StatusCode::NOT_FOUND, "text/plain", &state);
    };
    // `RemoteConsole.cs` 552–557: with a question open this post is the answer
    // to it and not a command. The pin queues the text whatever is open and the
    // blocked `ReadLine` decides which; Ferroan resolves a command inline when no
    // question is open, so the decision is made here instead.
    if state.question_open() {
        match state.answer(command) {
            Fed::Answered => return console_ok(&state),
            Fed::TooLong(observed) => {
                ferroan_diag::refuse(
                    CONSOLE_ANSWER_BYTES,
                    Kind::Hard,
                    MAX_ANSWER_BYTES as u64,
                    observed,
                    "console",
                );
                return empty(StatusCode::PAYLOAD_TOO_LARGE, "text/plain", &state);
            }
            // The question ended between the check and the lock. The pin would
            // have queued the text for the next prompt (`RemoteConsole.cs`
            // 109–115); Ferroan has no queue, so the text is the command it
            // spells.
            Fed::Closed => {}
        }
    }
    run_command(&state, command, id).await;
    console_ok(&state)
}

/// The OK document `/SessionCommand` and `/CloseSession` answer with
/// (`RemoteConsole.cs` 559–580 and 488–508).
fn console_ok(state: &ConsoleState) -> Response {
    xml_response(
        StatusCode::OK,
        "text/xml",
        "<?xml version=\"1.0\"?><ConsoleSession><Result>OK</Result></ConsoleSession>",
        false,
        state,
    )
}

async fn read_responses(
    State(state): State<Arc<ConsoleState>>,
    Path(id): Path<String>,
) -> Response {
    // A poll URL is registered only for a live session, and closing or
    // expiring the session removes it. Any other id reaches the
    // `/ReadResponses` handler, `HandleHttpUnknownSession`: 404 `text/plain`
    // with no body (TB31, fixed by Tranquillity #528). An id that does not
    // parse ends there too.
    let Some(id) = Uuid::parse_str(&id).ok() else {
        return unknown_session(State(state)).await;
    };
    state.expire_idle();
    let now = state.now_ms();
    let mut sessions = state
        .sessions
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let Some(session) = sessions.get_mut(&id) else {
        return empty(StatusCode::NOT_FOUND, "text/plain", &state);
    };
    session.last_ms = now;
    let seen = &mut session.seen;
    let scroll = state
        .scroll
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let pending: Vec<&Line> = scroll
        .lines
        .iter()
        .filter(|line| line.number > *seen)
        .collect();
    if pending.is_empty() {
        return xml_response(
            StatusCode::OK,
            "text/xml",
            "<?xml version=\"1.0\"?><ConsoleSession/>",
            true,
            &state,
        );
    }
    let mut body = String::from("<?xml version=\"1.0\"?><ConsoleSession>");
    for line in &pending {
        let prompt = if line.prompt { "true" } else { "false" };
        let command = if line.command { "true" } else { "false" };
        let input = if line.input { "true" } else { "false" };
        body.push_str(&format!(
            "<Line Number=\"{number}\" Level=\"{level}\" Prompt=\"{prompt}\" Command=\"{command}\" Input=\"{input}\">{text}</Line>",
            number = line.number,
            level = xml_escape(&line.level),
            text = xml_escape(&line.text),
        ));
        *seen = line.number;
    }
    body.push_str("</ConsoleSession>");
    xml_response(StatusCode::OK, "application/xml", body, true, &state)
}

/// `/ReadResponses` with no session id: `HandleHttpUnknownSession`.
async fn unknown_session(State(state): State<Arc<ConsoleState>>) -> Response {
    empty(StatusCode::NOT_FOUND, "text/plain", &state)
}

async fn close_session(State(state): State<Arc<ConsoleState>>, body: String) -> Response {
    state.expire_idle();
    let form = form_pairs(&body);
    let Some(id) = form_get(&form, "ID").and_then(|text| Uuid::parse_str(text).ok()) else {
        return empty(StatusCode::NOT_FOUND, "text/plain", &state);
    };
    // `HandleHttpCloseSession` refuses an id that names no session, as
    // `SessionCommand` does (TB31, fixed by Tranquillity #528).
    let removed = state
        .sessions
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(&id);
    if removed.is_none() {
        return empty(StatusCode::NOT_FOUND, "text/plain", &state);
    }
    // A question this session asked is released with it. `HandleHttpCloseSession`
    // (464–509) removes the connection and nothing else, so the pin's `ReadLine`
    // 281 keeps waiting on a session that no longer exists.
    state.release_session(id);
    console_ok(&state)
}

impl ConsoleState {
    fn now_ms(&self) -> u64 {
        if self.manual.load(Ordering::Relaxed) {
            return self.manual_ms.load(Ordering::Relaxed);
        }
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    #[cfg(test)]
    fn set_now_ms(&self, ms: u64) {
        self.manual_ms.store(ms, Ordering::Relaxed);
        self.manual.store(true, Ordering::Relaxed);
    }

    fn expire_idle(&self) {
        let now = self.now_ms();
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dropped = sweep(&mut sessions, now);
        drop(sessions);
        release_all(self, dropped);
    }

    /// Opens `id` unless the live set is already at [`MAX_SESSIONS`].
    /// Expired sessions are dropped first, matching a `DoExpire` sweep before
    /// `HandleHttpStartSession` adds a row.
    fn try_open(&self, id: Uuid) -> bool {
        let now = self.now_ms();
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dropped = sweep(&mut sessions, now);
        let observed = (sessions.len() as u64).saturating_add(1);
        let room = sessions.len() < MAX_SESSIONS;
        if room {
            sessions.insert(
                id,
                ConsoleSession {
                    seen: 0,
                    last_ms: now,
                },
            );
        }
        drop(sessions);
        release_all(self, dropped);
        if !room {
            ferroan_diag::refuse(
                CONSOLE_SESSIONS,
                Kind::Hard,
                MAX_SESSIONS as u64,
                observed,
                "console",
            );
            return false;
        }
        true
    }

    fn push_prompt(&self) {
        let prompt = self.prompt.clone();
        self.push_line("", &prompt, true, true, false);
    }

    /// Whether a question is open: `RemoteConsole.cs` `m_expectingInput` (line
    /// 105), true from `ReadLine` 275 until the answer is taken at 297 or the
    /// wait finds the queue empty at 288–295.
    fn question_open(&self) -> bool {
        self.prompts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .open
            .is_some()
    }

    /// `/SessionCommand` while a question is open: `RemoteConsole.cs` 552–557,
    /// `m_DataEvent.Set()` and then `m_InputData.Add(post["COMMAND"])`.
    ///
    /// The text is bounded before it is copied (`console.answer-bytes`). The pin
    /// bounds nothing here: `m_InputData` (116) holds whatever the post carries
    /// and `ReadLine` 297 hands all of it to the question.
    ///
    /// The slot goes out under the lock and the send happens under that same
    /// lock. Leaving it in place would keep [`ConsoleState::question_open`] true
    /// until `ask` woke and cleared it, and a post arriving in that window would
    /// come back here, its `send` succeeding into a channel nobody reads again:
    /// the text dropped and the post answered `200`. The pin does not drop it —
    /// a post between 552 and the console thread's pop at 297 is appended to
    /// `m_InputData` and the next `ReadLine` resolves it as a command, because
    /// `m_expectingInput` only clears at 304, once the input is out. Taking the
    /// slot here is that reading, and it puts the flag down before the handler
    /// runs rather than after.
    ///
    /// The send is under the lock because the unbounded channel makes that safe
    /// — `send` never blocks and runs no other code — and it makes the take and
    /// the send one step against [`ConsoleState::end_wait`]: a reply whose send
    /// landed with the `console.prompt-wait` bound is in the channel before the
    /// ending's re-check of it, or the slot is already out and the post is
    /// resolved as a command. A send made outside this lock could land between
    /// that re-check and the receiver's drop, and the text dropped with the post
    /// answered `200` into a channel nobody reads again — the bound's own window,
    /// which is why [`ConsoleState::stop`] and [`ConsoleState::release_session`]
    /// send under the lock the same way.
    fn answer(&self, text: &str) -> Fed {
        let observed = u64::try_from(text.len()).unwrap_or(u64::MAX);
        if observed > MAX_ANSWER_BYTES as u64 {
            return Fed::TooLong(observed);
        }
        let mut prompts = self
            .prompts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        // `m_DataEvent` is one event for the whole console and `m_InputData` one
        // list, so the answer reaches whichever question is open, whatever
        // session posted it; 109–115 names the race and leaves it.
        let Some((_, sender)) = prompts.open.take() else {
            return Fed::Closed;
        };
        // A sender whose receiver is gone means the wait had already ended and
        // the text is not consumed. The slot is out either way, so there is
        // nothing left to clear and the post is resolved as a command.
        match sender.send(Reply::Answer(text.to_owned())) {
            Ok(()) => Fed::Answered,
            Err(_) => Fed::Closed,
        }
    }

    /// Releases the open question whose asking session is `id`, because the
    /// session closed (`HandleHttpCloseSession` 464–509) or expired (`DoExpire`
    /// 362–385). Neither releases anything at the pin, so `ReadLine` 281 keeps
    /// waiting on a session that no longer exists; Ferroan releases it and the
    /// handler is told which (`Answer::SessionGone`).
    ///
    /// The slot goes out under the lock and the send happens under that same
    /// lock, the way [`ConsoleState::answer`] does it, for the reason its comment
    /// carries. Leaving the slot in place would keep [`ConsoleState::question_open`]
    /// true until the waiting handler woke, and a post from another session in
    /// that window would be fed to [`ConsoleState::answer`], whose `send`
    /// succeeds into a channel nobody reads again: the text is dropped and the
    /// post answered `200`. The window cannot hide a second question either,
    /// because a released session is already out of the session map —
    /// `close_session` removes it before it releases and `sweep` retains it out —
    /// so the session that asked is the one session that cannot ask again.
    fn release_session(&self, id: Uuid) {
        let mut prompts = self
            .prompts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let taken = if matches!(prompts.open, Some((asked_by, _)) if asked_by == id) {
            prompts.open.take()
        } else {
            None
        };
        // The send is under the lock the same way: `prompts` is held to the end
        // of this function and the unbounded channel's `send` never blocks.
        if let Some((_, sender)) = taken {
            let _ = sender.send(Reply::SessionGone);
        }
    }

    /// Releases every open question and refuses any later one: the server is
    /// shutting down. [`ferroan_log::Guard`]'s `Drop` calls this, so a handler
    /// still waiting does not outlive the server. The send is under the lock,
    /// the way [`ConsoleState::answer`] does it, so a stop that lands with the
    /// `console.prompt-wait` bound is recovered by the ending's re-check rather
    /// than dropped into a channel nobody reads again.
    pub(crate) fn stop(&self) {
        let mut prompts = self
            .prompts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        prompts.stopped = true;
        if let Some((_, sender)) = prompts.open.take() {
            let _ = sender.send(Reply::Stopped);
        }
    }

    /// Ends a wait that has already returned, and takes the question's slot in
    /// the same step under the lock. When the wait crossed `console.prompt-wait`
    /// the channel is re-checked after the take: every path that takes a slot
    /// sends under that same lock, so the two steps cannot interleave, and a
    /// reply whose send landed with the bound is recovered here rather than
    /// dropped into a channel nobody reads again — the post was answered `200`
    /// and the text reaches the handler. A reply that lands after the take finds
    /// no slot and is resolved as a command, the pin's reading of a post after
    /// `m_expectingInput` clears at 304, once the input is out at 297–298.
    /// Nothing in the channel means the wait ended in the bound and nothing
    /// landed with it.
    fn end_wait(&self, waited: Waited, receiver: &Receiver<Reply>, session: Uuid) -> Waited {
        {
            let mut prompts = self
                .prompts
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if matches!(prompts.open, Some((asked_by, _)) if asked_by == session) {
                prompts.open = None;
            }
        }
        if !matches!(waited, Waited::TimedOut) {
            return waited;
        }
        match receiver.try_recv() {
            Ok(Reply::Answer(text)) => Waited::Answered(text),
            Ok(Reply::SessionGone) => Waited::SessionGone,
            Ok(Reply::Stopped) => Waited::Stopped,
            Err(_) => waited,
        }
    }

    /// How long one question may wait. A test shortens it; production never
    /// writes it.
    #[cfg(test)]
    fn set_prompt_wait_ms(&self, ms: u64) {
        self.prompt_wait_ms.store(ms, Ordering::Relaxed);
    }
}

/// What `/SessionCommand` did with the text while a question was open.
enum Fed {
    /// The answer reached the open question.
    Answered,
    /// No question was open by the time the lock was taken, or the wait had
    /// already ended. The text is not consumed and is dispatched as a command.
    Closed,
    /// The text is past `console.answer-bytes`; nothing was copied.
    TooLong(u64),
}

/// What the wait ended with, before the question line and the echo are written.
#[derive(Debug)]
enum Waited {
    Answered(String),
    SessionGone,
    Stopped,
    TimedOut,
}

/// Drops the sessions `DoExpire` drops — `Environment.TickCount - last >
/// 500000` (`RemoteConsole.cs` 374) — and names them, so a question whose asking
/// session is one of them is released with it.
fn sweep(sessions: &mut HashMap<Uuid, ConsoleSession>, now: u64) -> Vec<Uuid> {
    let mut dropped = Vec::new();
    sessions.retain(|id, session| {
        let idle = now.saturating_sub(session.last_ms) <= IDLE_LIMIT_MS;
        if !idle {
            dropped.push(*id);
        }
        idle
    });
    dropped
}

/// Releases every session a sweep named, after its lock is dropped: the prompts
/// lock is never taken while a session lock is held by anything else, so the two
/// never nest in the other direction either.
fn release_all(state: &ConsoleState, dropped: Vec<Uuid>) {
    for id in dropped {
        state.release_session(id);
    }
}

/// `RemoteConsole.cs` 281, `m_DataEvent.WaitOne()`, with Ferroan's deadline.
fn wait_for_answer(receiver: &Receiver<Reply>, wait_ms: &std::sync::atomic::AtomicU64) -> Waited {
    let budget = Duration::from_millis(wait_ms.load(Ordering::Relaxed));
    match receiver.recv_timeout(budget) {
        Ok(Reply::Answer(text)) => Waited::Answered(text),
        Ok(Reply::SessionGone) => Waited::SessionGone,
        Ok(Reply::Stopped) => Waited::Stopped,
        Err(RecvTimeoutError::Timeout) => Waited::TimedOut,
        // Unreachable while the slot and the sender live together: every path
        // that takes a slot sends under the same lock, before this wait can end
        // or the receiver can be dropped. Reported as the console going away
        // rather than as an answer nobody gave.
        Err(RecvTimeoutError::Disconnected) => Waited::Stopped,
    }
}

impl ConsoleHandle {
    /// `ConsoleBase.Prompt(p, def)` (`ConsoleBase.cs` 142–151) over
    /// `RemoteConsole.ReadLine(p, false, true)` (`RemoteConsole.cs` 260–334).
    ///
    /// The pin's `Prompt` reads `CanPrompt` first, which `RemoteConsole.cs`
    /// 141–142 overrides to `true` — "Questions are answered over the console's
    /// HTTP connection, whatever the process's own input is" — so the
    /// `Unanswered` arm at `ConsoleBase.cs` 123–133 has no path on a remote
    /// console. Ferroan serves no other console, so there is no arm here either.
    ///
    /// Blocks the calling thread until the answer arrives, `console.prompt-wait`
    /// crosses, the asking session closes or expires, or the console stops. A
    /// handler runs on the `spawn_blocking` thread `run_command` dispatches it
    /// on, which is the pin's own shape — `RegionConsoleRunnerService.cs` 74–88
    /// puts the `while (true) MainConsole.Instance.Prompt()` loop on a
    /// thread-pool thread and `RemoteConsole.cs` 263–265 says `ReadLine` "is
    /// called on a dedicated console thread and needs to be synchronous" — so
    /// this blocks neither a runtime worker nor the region frame thread. Do not
    /// call it from a runtime task.
    pub fn ask(&self, question: &str, default: &str) -> Answer {
        // `ConsoleBase.cs` 146: `String.Format("{0} [{1}]: ", p, def)`.
        let prompt = format!("{question} [{default}]: ");
        let (sender, receiver) = channel();
        {
            let mut prompts = self
                .state
                .prompts
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if prompts.stopped {
                return Answer::Stopped;
            }
            if prompts.open.is_some() {
                // The pin admits one question at a time for free, because its
                // console thread runs one handler at a time. Ferroan dispatches
                // every request on its own blocking thread, so the admission is
                // a bound of its own (`console.prompt-open`).
                ferroan_diag::refuse(CONSOLE_PROMPT_OPEN, Kind::Hard, 1, 2, "console");
                return Answer::AlreadyOpen;
            }
            // `RemoteConsole.cs` 275–276: `m_expectingInput = true`, then the
            // question line with Prompt set and Command and Input clear. The
            // slot goes in before the line, so an answer already on its way
            // cannot arrive at a console that is not listening for it.
            prompts.open = Some((self.session, sender));
        }
        self.state.push_line("", &prompt, true, false, false);

        let waited = wait_for_answer(&receiver, &self.state.prompt_wait_ms);
        if matches!(waited, Waited::TimedOut) {
            // The bound was crossed, and the readout reports it whether or not
            // the ending below recovers a reply that landed with it: the wait
            // consumed the bound either way, and the bound is the rule and not
            // a capacity (`docs/limits/console.prompt-wait.md`).
            let bound = self.state.prompt_wait_ms.load(Ordering::Relaxed);
            ferroan_diag::refuse(CONSOLE_PROMPT_WAIT, Kind::Hard, bound, bound, "console");
        }
        let waited = self.state.end_wait(waited, &receiver, self.session);
        match waited {
            // `RemoteConsole.cs` 304–309: the flag clears and the answer is
            // echoed as input, `Output(cmdinput, String.Empty, false, false,
            // true)`. An empty answer echoes an empty line — the line the pin
            // writes — and `ConsoleBase.cs` 147–148 then replaces it with the
            // default.
            Waited::Answered(text) => {
                self.state.push_line("", &text, false, false, true);
                if text.is_empty() {
                    Answer::Text(default.to_owned())
                } else {
                    Answer::Text(text)
                }
            }
            Waited::SessionGone => Answer::SessionGone,
            Waited::Stopped => Answer::Stopped,
            Waited::TimedOut => Answer::TimedOut,
        }
    }
}

fn ensure_sweeper(state: &Arc<ConsoleState>) {
    if state
        .sweeper
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        // Tests move the clock themselves and call the handlers, which sweep.
        // Spawning here would race those tests, and `router` is built before a
        // runtime exists for `cargo xtask console-client`.
        #[cfg(not(test))]
        {
            let state = Arc::clone(state);
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(5));
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    tick.tick().await;
                    state.expire_idle();
                }
            });
        }
    }
}

async fn run_command(state: &Arc<ConsoleState>, command: &str, session: Uuid) {
    let parts = split_command(command);
    let words: Vec<&str> = parts.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["show", "version"] => {
            // `ReadLine` echoes the raw command with Input set, `Notice`
            // writes the version with an empty level, then the next prompt
            // is Prompt and Command.
            state.push_line("", command, false, false, true);
            state.push_line("", &state.version, false, false, false);
            let prompt = state.prompt.clone();
            state.push_line("", &prompt, true, true, false);
        }
        ["diag", "dump"] => match ferroan_diag::write_dump() {
            Ok(path) => state.push_plain("Info", &format!("diag dump {}", path.display())),
            Err(error) => state.push_plain("Info", &format!("diag dump failed: {error}")),
        },
        ["get", "log", "level"] => {
            let name = level::name(state.level.get());
            state.push_plain("Info", &format!("Console log level is {name}"));
        }
        ["set", "log", "level", asked] => match level::parse(asked) {
            Some(rank) => {
                state.level.set(rank);
                let name = level::name(rank);
                state.push_plain("Info", &format!("Console log level is {name}"));
            }
            None => {
                state.push_plain(
                    "Info",
                    "set log level accepts ALL, DEBUG, INFO, WARN, ERROR, FATAL, OFF",
                );
                let name = level::name(state.level.get());
                state.push_plain("Info", &format!("Console log level is {name}"));
            }
        },
        _ => {
            let handler = state
                .service_commands
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .find(|cmd| words.starts_with(cmd.words))
                .map(|cmd| (cmd.words.len(), cmd.run.clone()));
            if let Some((prefix, run)) = handler {
                let owning = Arc::clone(state);
                let answered = tokio::task::spawn_blocking(move || {
                    let args: Vec<_> = parts[prefix..].iter().map(String::as_str).collect();
                    // The handle carries the session the command came from, so a
                    // question this handler asks is released if that session
                    // closes or expires while it waits.
                    let handle = ConsoleHandle {
                        state: owning,
                        session,
                    };
                    run.run(&args, &handle)
                })
                .await
                .unwrap_or_else(|_| CommandAnswer::One("Command failed".into()));
                // An empty answer writes no line. The pin's console handlers are
                // free to call `Output` or not, and the estate setters
                // (`EstateManagementCommands.cs` 89-243, Q727) never do: they
                // assign, save, fire the trigger and resend the handshake, and the
                // only console text in that file is `ShowEstatesCommand`'s report.
                // A blank scrollback row for each of the four would be text the pin
                // does not write, so "no answer" is "no line" and not an empty one.
                // The `Many` arm applies the same rule per record, and the pin's own
                // `Output` has no empty-record case to contradict it: the four
                // handlers that answer records (`HypergridLinker.cs` 516–545,
                // 600–676, 692–737) write usage lines, one answer line and a header
                // plus one line per row, and none of those is empty.
                match answered {
                    CommandAnswer::One(output) => {
                        if !output.is_empty() {
                            state.push_plain("Info", &output);
                        }
                    }
                    CommandAnswer::Many(records) => {
                        for record in records {
                            if !record.is_empty() {
                                state.push_plain("Info", &record);
                            }
                        }
                    }
                }
            } else {
                state.push_plain("Info", "Invalid command");
            }
        }
    }
}

fn help_tree() -> &'static str {
    "<Level Name=\"show\"><Level Name=\"version\"><Command><Module>General</Module><Shared>False</Shared><HelpText>show version</HelpText><LongHelp>Show server version</LongHelp><Description></Description></Command></Level></Level><Level Name=\"diag\"><Level Name=\"dump\"><Command><Module>General</Module><Shared>False</Shared><HelpText>diag dump</HelpText><LongHelp>Write a diagnostic snapshot to LOGDIR or .scratch</LongHelp><Description></Description></Command></Level></Level><Level Name=\"set\"><Level Name=\"log\"><Level Name=\"level\"><Command><Module>General</Module><Shared>False</Shared><HelpText>set log level</HelpText><LongHelp>Set the console logging level</LongHelp><Description></Description></Command></Level></Level></Level><Level Name=\"get\"><Level Name=\"log\"><Level Name=\"level\"><Command><Module>General</Module><Shared>False</Shared><HelpText>get log level</HelpText><LongHelp>Get the current console logging level</LongHelp><Description></Description></Command></Level></Level></Level>"
}

fn form_pairs(body: &str) -> Vec<(String, String)> {
    body.split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

fn form_get<'a>(form: &'a [(String, String)], key: &str) -> Option<&'a str> {
    form.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    out.push((high << 4) | low);
                    index += 3;
                } else {
                    out.push(b'%');
                    index += 1;
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn split_command(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in input.chars() {
        if ch == '"' {
            quoted = !quoted;
        } else if ch.is_whitespace() && !quoted {
            if !current.is_empty() {
                parts.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

fn empty(status: StatusCode, content_type: &'static str, state: &ConsoleState) -> Response {
    xml_response(status, content_type, String::new(), false, state)
}

fn xml_response(
    status: StatusCode,
    content_type: &'static str,
    body: impl Into<String>,
    close: bool,
    state: &ConsoleState,
) -> Response {
    let mut response = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type);
    if close {
        response = response.header(header::CONNECTION, "close");
    }
    if let Some(origin) = &state.origin {
        response = response.header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    }
    response
        .body(axum::body::Body::from(body.into()))
        .unwrap_or_else(|_| Response::new(axum::body::Body::from(String::new())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use axum::http::StatusCode as HttpStatus;

    fn console() -> Arc<ConsoleState> {
        opened("console-test", "console-test-pass")
    }

    fn opened(user: &str, pass: &str) -> Arc<ConsoleState> {
        state(
            user.to_owned(),
            pass.to_owned(),
            None,
            "Ferroan 0.1.0 (ferroan-region)".to_owned(),
            RuntimeLevel::new(level::INFO),
            expand_console_prompt(DEFAULT_CONSOLE_PROMPT, "Ferroan Test"),
        )
        .expect("console")
    }

    async fn text(response: Response) -> (HttpStatus, String, Option<String>) {
        let status = response.status();
        let kind = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let bytes = to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("body");
        (status, String::from_utf8_lossy(&bytes).into_owned(), kind)
    }

    #[tokio::test]
    async fn a_registered_service_command_requires_an_open_session() {
        let state = console();
        let help = r#"<Level Name="delete"><Level Name="bakes"/></Level>"#;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        state.service_commands.lock().unwrap().push(ServiceCommand {
            words: &["delete", "bakes"],
            help_xml: help,
            run: CommandRun::Plain(Arc::new(move |args| {
                tx.send(args.join(" ")).unwrap();
                "Bakes deleted".into()
            })),
        });
        assert!(state.command_help().contains(help));
        let id = Uuid::new_v4();
        let form = format!("ID={id}&COMMAND=delete bakes fixture");
        assert_eq!(
            session_command(State(state.clone()), form.clone())
                .await
                .status(),
            HttpStatus::NOT_FOUND
        );
        assert!(rx.try_recv().is_err());
        assert!(state.try_open(id));
        assert_eq!(
            session_command(State(state.clone()), form).await.status(),
            HttpStatus::OK
        );
        assert_eq!(rx.try_recv().unwrap(), "fixture");
        let (_, lines, _) = text(read_responses(State(state), Path(id.to_string())).await).await;
        assert!(lines.contains(">Bakes deleted</Line>"));
    }

    /// The dispatch runs a registered command on a blocking thread —
    /// `spawn_blocking` at the one call site in `run_command` — the execution
    /// context the grid registration's comment in
    /// `crates/ferroan-robust/src/main.rs` assumes: its closure drives the
    /// service's future with `Handle::block_on`, legal on a blocking thread
    /// and a panic on a runtime task. The closure below captures the
    /// runtime's own handle and blocks on it from the dispatch; a change
    /// that ran commands on a task instead would panic the `block_on` inside
    /// the request and the output assertion below would go red.
    #[tokio::test]
    async fn a_service_command_drives_its_future_on_a_blocking_thread() {
        let state = console();
        let handle = tokio::runtime::Handle::current();
        state.service_commands.lock().unwrap().push(ServiceCommand {
            words: &["show", "fixture"],
            help_xml: r#"<Level Name="show"><Level Name="fixture"/></Level>"#,
            run: CommandRun::Plain(Arc::new(move |_args| {
                handle.block_on(async {
                    tokio::task::yield_now().await;
                    "driven on a blocking thread".to_owned()
                })
            })),
        });
        let id = Uuid::new_v4();
        assert!(state.try_open(id));
        let form = format!("ID={id}&COMMAND=show fixture");
        assert_eq!(
            session_command(State(state.clone()), form).await.status(),
            HttpStatus::OK
        );
        let (_, lines, _) = text(read_responses(State(state), Path(id.to_string())).await).await;
        assert!(
            lines.contains(">driven on a blocking thread</Line>"),
            "{lines}"
        );
    }

    /// The records form, and the boundary the plain form loses: four records go in
    /// and four scrollback entries come out, numbered one after another as
    /// `RemoteConsole.cs` `Output` (223–250) numbers them, with the fourth
    /// record's own trailing newline still inside it and not folded into a fifth
    /// entry. The pin's `HandleShow` (`HypergridLinker.cs` 516–545) writes exactly
    /// this shape — a three-line header and one `Output` per region, each carrying
    /// embedded newlines — and Q37a2b's finding 3 was the dispatcher joining those
    /// records into the one entry.
    #[tokio::test]
    async fn a_records_command_writes_one_entry_per_record_with_its_own_number() {
        let state = console();
        state.service_commands.lock().unwrap().push(ServiceCommand {
            words: &["show", "fixture"],
            help_xml: r#"<Level Name="show"><Level Name="fixture"/></Level>"#,
            run: CommandRun::Records(Arc::new(|_args| {
                vec![
                    "Region Name".to_owned(),
                    "Location                         Region UUID".to_owned(),
                    "---".to_owned(),
                    "Fixture\n0,0 (0,0) 00000000-0000-0000-0000-000000000000\n".to_owned(),
                ]
            })),
        });
        let id = Uuid::new_v4();
        assert!(state.try_open(id));
        let form = format!("ID={id}&COMMAND=show fixture");
        assert_eq!(
            session_command(State(Arc::clone(&state)), form)
                .await
                .status(),
            HttpStatus::OK
        );
        let (_, lines, _) = text(read_responses(State(state), Path(id.to_string())).await).await;
        let numbers: Vec<&str> = lines
            .split("<Line Number=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().expect("a number follows"))
            .collect();
        assert_eq!(
            numbers,
            ["1", "2", "3", "4"],
            "one entry per record, numbered in order: {lines}"
        );
        assert!(
            lines.contains(">Fixture\n0,0 (0,0) 00000000-0000-0000-0000-000000000000\n</Line>"),
            "the record's own newlines stay inside its entry: {lines}"
        );
    }

    /// The same dispatcher with an empty record: no entry, as the plain form's
    /// empty answer writes none, and the numbers of the records around it stay
    /// consecutive because a skipped record consumes no number.
    #[tokio::test]
    async fn a_records_command_writes_no_entry_for_an_empty_record() {
        let state = console();
        state.service_commands.lock().unwrap().push(ServiceCommand {
            words: &["show", "fixture"],
            help_xml: r#"<Level Name="show"><Level Name="fixture"/></Level>"#,
            run: CommandRun::Records(Arc::new(|_args| {
                vec!["first".to_owned(), String::new(), "third".to_owned()]
            })),
        });
        let id = Uuid::new_v4();
        assert!(state.try_open(id));
        let form = format!("ID={id}&COMMAND=show fixture");
        assert_eq!(
            session_command(State(Arc::clone(&state)), form)
                .await
                .status(),
            HttpStatus::OK
        );
        let (_, lines, _) = text(read_responses(State(state), Path(id.to_string())).await).await;
        assert!(lines.contains(">first</Line>"), "{lines}");
        assert!(lines.contains(">third</Line>"), "{lines}");
        assert_eq!(lines.matches("<Line Number=").count(), 2, "{lines}");
        assert!(
            !lines.contains("></Line>"),
            "an empty record writes no blank entry: {lines}"
        );
    }

    #[tokio::test]
    async fn session_commands_match_the_client_forms() {
        let state = console();
        let (status, _, kind) =
            text(start_session(State(Arc::clone(&state)), "USER=no&PASS=no".to_owned()).await)
                .await;
        assert_eq!(status, HttpStatus::UNAUTHORIZED);
        assert_eq!(kind.as_deref(), Some("text/plain"));

        let (status, body, kind) = text(
            start_session(
                State(Arc::clone(&state)),
                "USER=console-test&PASS=console-test-pass".to_owned(),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::OK);
        assert_eq!(kind.as_deref(), Some("text/xml"));
        assert_eq!(body.matches("<ConsoleSession>").count(), 1);
        assert_eq!(body.matches("<HelpTree>").count(), 1);
        assert!(body.contains("<Prompt>Region (Ferroan Test) # </Prompt>"));
        assert!(!body.contains("console-test-pass"));
        assert!(body.contains("<Shared>False</Shared>"));
        assert!(body.contains("Name=\"show\""));
        assert!(body.contains("Name=\"version\""));
        let id = body
            .split("<SessionID>")
            .nth(1)
            .and_then(|rest| rest.split("</SessionID>").next())
            .expect("session");
        Uuid::parse_str(id).expect("uuid");

        let _drained =
            text(read_responses(State(Arc::clone(&state)), Path(id.to_owned())).await).await;
        let (status, body, _) = text(
            session_command(
                State(Arc::clone(&state)),
                format!("ID={id}&COMMAND=show \"version\""),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::OK);
        assert!(body.contains("<Result>OK</Result>"));

        let (status, body, kind) =
            text(read_responses(State(Arc::clone(&state)), Path(id.to_owned())).await).await;
        assert_eq!(status, HttpStatus::OK);
        assert_eq!(kind.as_deref(), Some("application/xml"));
        assert!(body.contains("Input=\"true\">show &quot;version&quot;</Line>"));
        assert!(body.contains(
            "Level=\"\" Prompt=\"false\" Command=\"false\" Input=\"false\">Ferroan 0.1.0 (ferroan-region)</Line>"
        ));
        assert!(body.contains(
            "Prompt=\"true\" Command=\"true\" Input=\"false\">Region (Ferroan Test) # </Line>"
        ));
        assert!(
            !body.contains("0:0:"),
            "no old-form line: the fixed ConsoleClient shows every line (TB32)"
        );
        assert!(!body.contains("console-test-pass"));

        let (status, body, _) = text(
            session_command(
                State(Arc::clone(&state)),
                format!("ID={id}&COMMAND=set \"log\" \"level\" \"debug\""),
            )
            .await,
        )
        .await;
        assert!(body.contains("<Result>OK</Result>"));
        assert_eq!(status, HttpStatus::OK);
        assert_eq!(state.level.get(), level::DEBUG);

        let (status, _, _) = text(close_session(State(state), format!("ID={id}")).await).await;
        assert_eq!(status, HttpStatus::OK);
    }

    #[tokio::test]
    async fn the_in_process_console_sends_the_version_once() {
        let state = console();
        let id = session_id(&state).await;
        let _drained =
            text(read_responses(State(Arc::clone(&state)), Path(id.clone())).await).await;
        let _ = command(&state, &id).await;
        let (_, body, _) = text(read_responses(State(Arc::clone(&state)), Path(id)).await).await;
        // The fixed `OpenSim.ConsoleClient` (Tranquillity #528) shows a line
        // with a `Number` attribute as it is, so no old `0:0:` copy (TB32).
        assert_eq!(body.matches("Ferroan 0.1.0").count(), 1, "{body}");
        assert!(!body.contains("0:0:"));
    }

    #[tokio::test]
    async fn a_missing_session_is_404() {
        let state = console();
        let (status, body, _) = text(
            session_command(
                State(state),
                "ID=not-a-session&COMMAND=show \"version\"".to_owned(),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::NOT_FOUND);
        assert!(body.is_empty());
    }

    #[tokio::test]
    async fn idle_sessions_expire_after_500_seconds_and_the_count_is_bounded() {
        let open = console_with("operator", "");
        let (status, _, _) =
            text(start_session(State(Arc::clone(&open)), "USER=operator&PASS=".to_owned()).await)
                .await;
        assert_eq!(status, HttpStatus::OK);
        let (status, _, _) = text(
            start_session(
                State(open),
                "USER=operator&PASS=not-the-password".to_owned(),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::UNAUTHORIZED);

        let state = console();
        state.set_now_ms(0);
        let id = session_id(&state).await;
        state.set_now_ms(100_000);
        assert_eq!(command(&state, &id).await, HttpStatus::OK);
        state.set_now_ms(IDLE_LIMIT_MS);
        assert_eq!(
            command(&state, &id).await,
            HttpStatus::OK,
            "500000 ms is not yet over the DoExpire threshold"
        );
        state.set_now_ms(IDLE_LIMIT_MS + 1);
        assert_eq!(command(&state, &id).await, HttpStatus::NOT_FOUND);
        let (read_status, read_body, read_kind) =
            text(read_responses(State(Arc::clone(&state)), Path(id.clone())).await).await;
        assert_eq!(read_status, HttpStatus::NOT_FOUND);
        assert_eq!(read_kind.as_deref(), Some("text/plain"));
        assert!(read_body.is_empty());

        state.set_now_ms(0);
        let polled = session_id(&state).await;
        state.set_now_ms(400_000);
        assert_eq!(
            text(read_responses(State(Arc::clone(&state)), Path(polled.clone())).await)
                .await
                .0,
            HttpStatus::OK
        );
        state.set_now_ms(400_000 + IDLE_LIMIT_MS);
        assert_eq!(command(&state, &polled).await, HttpStatus::OK);
        state.set_now_ms(400_000 + IDLE_LIMIT_MS + 1);
        assert_eq!(command(&state, &polled).await, HttpStatus::NOT_FOUND);

        state.set_now_ms(0);
        let mut opened = Vec::new();
        for _ in 0..MAX_SESSIONS {
            opened.push(session_id(&state).await);
        }
        let hits_before = refuse_hits(CONSOLE_SESSIONS);
        let (status, body, _) = text(
            start_session(
                State(Arc::clone(&state)),
                "USER=console-test&PASS=console-test-pass".to_owned(),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::SERVICE_UNAVAILABLE);
        assert!(body.is_empty());
        assert!(refuse_hits(CONSOLE_SESSIONS) > hits_before);
        assert!(ferroan_diag::metrics().contains("console.sessions"));
        state.set_now_ms(IDLE_LIMIT_MS + 1);
        let _again = session_id(&state).await;
        assert_eq!(opened.len(), MAX_SESSIONS);
    }

    fn console_with(user: &str, pass: &str) -> Arc<ConsoleState> {
        opened(user, pass)
    }

    async fn session_id(state: &Arc<ConsoleState>) -> String {
        let (status, body, _) = text(
            start_session(
                State(Arc::clone(state)),
                "USER=console-test&PASS=console-test-pass".to_owned(),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::OK);
        body.split("<SessionID>")
            .nth(1)
            .and_then(|rest| rest.split("</SessionID>").next())
            .expect("session")
            .to_owned()
    }

    async fn command(state: &Arc<ConsoleState>, id: &str) -> HttpStatus {
        let (status, _, _) = text(
            session_command(
                State(Arc::clone(state)),
                format!("ID={id}&COMMAND=show \"version\""),
            )
            .await,
        )
        .await;
        status
    }

    #[tokio::test]
    async fn an_unknown_session_is_404_on_every_form() {
        // TB31 fixed by Tranquillity #528: `CloseSession` refuses an id that
        // names no session, and `/ReadResponses` answers any id without a
        // live poll handler with `HandleHttpUnknownSession`.
        let state = console();
        let unknown = "00000000-0000-0000-0000-000000000001";
        let (status, body, kind) =
            text(close_session(State(Arc::clone(&state)), format!("ID={unknown}")).await).await;
        assert_eq!(status, HttpStatus::NOT_FOUND);
        assert_eq!(kind.as_deref(), Some("text/plain"));
        assert!(body.is_empty());
        for path in [unknown, "not-a-session"] {
            let (status, body, kind) =
                text(read_responses(State(Arc::clone(&state)), Path(path.to_owned())).await).await;
            assert_eq!(status, HttpStatus::NOT_FOUND, "{path}");
            assert_eq!(kind.as_deref(), Some("text/plain"), "{path}");
            assert!(body.is_empty(), "{path}");
        }
        let (status, body, kind) = text(unknown_session(State(Arc::clone(&state))).await).await;
        assert_eq!(status, HttpStatus::NOT_FOUND);
        assert_eq!(kind.as_deref(), Some("text/plain"));
        assert!(body.is_empty());
        let (status, body, _) = text(
            session_command(
                State(Arc::clone(&state)),
                format!("ID={unknown}&COMMAND=show%20version"),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::NOT_FOUND);
        assert!(body.is_empty());

        // A closed session's poll is refused the same way.
        let id = session_id(&state).await;
        let (status, _, _) =
            text(close_session(State(Arc::clone(&state)), format!("ID={id}")).await).await;
        assert_eq!(status, HttpStatus::OK);
        let (status, _, kind) =
            text(read_responses(State(Arc::clone(&state)), Path(id.clone())).await).await;
        assert_eq!(status, HttpStatus::NOT_FOUND);
        assert_eq!(kind.as_deref(), Some("text/plain"));
        let (status, _, _) = text(close_session(State(state), format!("ID={id}")).await).await;
        assert_eq!(status, HttpStatus::NOT_FOUND);
    }

    #[test]
    fn the_default_prompt_expands_the_region_name() {
        assert_eq!(
            expand_console_prompt(DEFAULT_CONSOLE_PROMPT, "Ferroan Test"),
            "Region (Ferroan Test) # "
        );
        assert_eq!(
            expand_console_prompt(DEFAULT_CONSOLE_PROMPT, "root"),
            "Region (root) # "
        );
        assert_eq!(
            expand_console_prompt(r"pre\\R post", "Name"),
            r"pre\\R post# "
        );
        assert_eq!(expand_console_prompt(r"\R", "Name"), r"\R# ");
        assert_eq!(expand_console_prompt(r"x\Q", "Name"), r"x\Q# ");
    }

    fn refuse_hits(limit: &str) -> u64 {
        let needle = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle))
            .and_then(|rest| rest.trim().parse().ok())
            .unwrap_or(0)
    }

    // ---- Q804: the confirm-prompt channel ----

    /// `LandManagementModule.cs` 2723-2724's question, with the region name
    /// `RefreshPrompt` (`OpenSim.cs` 826-847) puts where the template's `\R` was.
    /// The caller is Q703's; this is the channel it closes on.
    const QUESTION: &str =
        "Are you sure that you want to clear all land parcels from Ferroan Test (y or n)";

    /// The same question as `ConsoleBase.Prompt` formats it at 146,
    /// `String.Format("{0} [{1}]: ", p, def)`. The trailing space is the pin's and
    /// the scrollback keeps it: `Output` stores the text untrimmed (235) and trims
    /// only what `FireOnOutput` and `WriteLine` get (254 and 257).
    const QUESTION_LINE: &str =
        "Are you sure that you want to clear all land parcels from Ferroan Test (y or n) [n]: ";

    /// The test caller: `ask fixture`, registered the way
    /// `LandManagementModule.Initialise` 2698-2716 registers `land clear`, and
    /// answering the way 2726-2734 answers. It clears no land.
    fn register_asking(state: &Arc<ConsoleState>) {
        state.service_commands.lock().unwrap().push(ServiceCommand {
            words: &["ask", "fixture"],
            help_xml: r#"<Level Name="ask"><Level Name="fixture"/></Level>"#,
            run: CommandRun::Asking(Arc::new(|_args, handle| match handle.ask(QUESTION, "n") {
                Answer::Text(text) => format!("answered [{text}]"),
                ended => format!("ended {ended:?}"),
            })),
        });
    }

    /// Waits for the question line to be on the console, bounded: an unbounded
    /// wait would hang the test rather than fail it.
    async fn question_opens(state: &Arc<ConsoleState>) {
        tokio::time::timeout(Duration::from_secs(20), async {
            while !state.question_open() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the question opened");
    }

    /// The session's lines, in order, as `<Line …>` elements.
    async fn lines(state: &Arc<ConsoleState>, id: &str) -> String {
        text(read_responses(State(Arc::clone(state)), Path(id.to_owned())).await)
            .await
            .1
    }

    fn line(
        number: u64,
        level: &str,
        prompt: bool,
        command: bool,
        input: bool,
        text: &str,
    ) -> String {
        format!(
            "<Line Number=\"{number}\" Level=\"{level}\" Prompt=\"{prompt}\" Command=\"{command}\" Input=\"{input}\">{text}</Line>"
        )
    }

    /// One dispatch of `ask fixture`, as its own task: `session_command` does not
    /// answer until the handler returns, and the handler is waiting for the post
    /// that answers it.
    fn dispatch_ask(state: &Arc<ConsoleState>, id: &str) -> tokio::task::JoinHandle<Response> {
        let state = Arc::clone(state);
        let id = id.to_owned();
        tokio::spawn(async move {
            session_command(State(state), format!("ID={id}&COMMAND=ask fixture")).await
        })
    }

    #[tokio::test]
    async fn a_question_is_put_on_the_console_and_the_next_post_answers_it() {
        let state = console();
        register_asking(&state);
        let id = session_id(&state).await;
        state.set_prompt_wait_ms(20_000);
        let asking = dispatch_ask(&state, &id);
        question_opens(&state).await;

        // The question line is line 2: `start_session` pushed the prompt at 1.
        // Prompt is set and Command and Input are clear, as
        // `Output(p, String.Empty, true, false, false)` (RemoteConsole.cs 276)
        // writes it, and the level is empty as `String.Empty` at 224-225 makes it.
        let body = lines(&state, &id).await;
        assert!(
            body.contains(&line(2, "", true, false, false, QUESTION_LINE)),
            "{body}"
        );

        let (status, answer_body, kind) =
            text(session_command(State(Arc::clone(&state)), format!("ID={id}&COMMAND=y")).await)
                .await;
        assert_eq!(status, HttpStatus::OK);
        assert_eq!(kind.as_deref(), Some("text/xml"));
        assert!(answer_body.contains("<Result>OK</Result>"), "{answer_body}");

        let response = asking.await.expect("the dispatch finished");
        assert_eq!(response.status(), HttpStatus::OK);

        let body = lines(&state, &id).await;
        // The answer is echoed as input, `Output(cmdinput, String.Empty, false,
        // false, true)` at 309, and the handler's own line follows it at
        // `Info`. This assertion is the guard on that level: the pin writes
        // `String.Empty` for every `Output` (224–225, with 270 and 276 passing
        // it and 309 for the echo), so the oracle's mirror test does not
        // compare the handler's line against the recording — the divergence is
        // an unasserted known gap recorded in
        // `docs/testing/oracles/console-prompt.md` — and this unit test is
        // where `run_command`'s level is the thing under change.
        assert!(
            body.contains(&line(3, "", false, false, true, "y")),
            "{body}"
        );
        assert!(
            body.contains(&line(4, "Info", false, false, false, "answered [y]")),
            "{body}"
        );
        // The question is closed: `m_expectingInput` is false at 304-305, so the
        // next post is a command again.
        assert!(!state.question_open());
    }

    #[tokio::test]
    async fn an_ordinary_command_while_a_question_is_open_is_the_answer_not_a_command() {
        let state = console();
        register_asking(&state);
        let id = session_id(&state).await;
        state.set_prompt_wait_ms(20_000);
        let asking = dispatch_ask(&state, &id);
        question_opens(&state).await;

        // `show version` is a command Ferroan resolves inline. Posted while a
        // question is open it is the answer, and the version is never served:
        // `RemoteConsole.cs` 312 tests `isCommand`, which a question's `ReadLine`
        // was called with false at 276.
        let (status, _, _) = text(
            session_command(
                State(Arc::clone(&state)),
                format!("ID={id}&COMMAND=show version"),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::OK);
        asking.await.expect("the dispatch finished");

        let body = lines(&state, &id).await;
        assert!(
            body.contains(&line(3, "", false, false, true, "show version")),
            "{body}"
        );
        assert!(body.contains("answered [show version]"), "{body}");
        assert!(
            !body.contains("Ferroan 0.1.0"),
            "the post was resolved as a command: {body}"
        );
    }

    #[tokio::test]
    async fn an_empty_answer_takes_the_default_and_still_echoes_the_empty_line() {
        let state = console();
        register_asking(&state);
        let id = session_id(&state).await;
        state.set_prompt_wait_ms(20_000);
        let asking = dispatch_ask(&state, &id);
        question_opens(&state).await;

        // `COMMAND=` with no value: `DecodePostString` (584-606) splits on `=` and
        // keeps the empty value, so 549's null check passes and 556 queues "".
        let (status, _, _) =
            text(session_command(State(Arc::clone(&state)), format!("ID={id}&COMMAND=")).await)
                .await;
        assert_eq!(status, HttpStatus::OK);
        asking.await.expect("the dispatch finished");

        let body = lines(&state, &id).await;
        // The echo is the empty line the pin writes at 309, and `ConsoleBase.cs`
        // 147-148 then replaces the empty answer with the default.
        assert!(
            body.contains(&line(3, "", false, false, true, "")),
            "{body}"
        );
        assert!(body.contains("answered [n]"), "{body}");
    }

    #[tokio::test]
    async fn a_second_session_answers_the_open_question() {
        let state = console();
        register_asking(&state);
        let asker = session_id(&state).await;
        let other = session_id(&state).await;
        state.set_prompt_wait_ms(20_000);
        let asking = dispatch_ask(&state, &asker);
        question_opens(&state).await;

        // `m_InputData` and `m_DataEvent` are fields of the console, not of a
        // `ConsoleConnection` (116-125), so the second session's post answers the
        // first session's question. 109-115 names the race and leaves it.
        let (status, _, _) =
            text(session_command(State(Arc::clone(&state)), format!("ID={other}&COMMAND=y")).await)
                .await;
        assert_eq!(status, HttpStatus::OK);
        asking.await.expect("the dispatch finished");

        let body = lines(&state, &asker).await;
        assert!(
            body.contains(&line(4, "", false, false, true, "y")),
            "{body}"
        );
        assert!(body.contains("answered [y]"), "{body}");
    }

    #[tokio::test]
    async fn the_session_that_closed_releases_its_own_question() {
        let state = console();
        register_asking(&state);
        state.set_prompt_wait_ms(20_000);
        let asker = session_id(&state).await;
        // The closed session's own poll is a 404, so the scrollback is read
        // through a session that is still live.
        let other = session_id(&state).await;
        let asking = dispatch_ask(&state, &asker);
        question_opens(&state).await;

        // `HandleHttpCloseSession` (464-509) removes the connection and nothing
        // else, so at the pin the question waits on a session that no longer
        // exists. Ferroan releases it and tells the handler which.
        let (status, _, _) =
            text(close_session(State(Arc::clone(&state)), format!("ID={asker}")).await).await;
        assert_eq!(status, HttpStatus::OK);
        let response = asking.await.expect("the dispatch finished");
        assert_eq!(response.status(), HttpStatus::OK);

        let body = lines(&state, &other).await;
        assert!(body.contains(QUESTION_LINE), "{body}");
        // No echo and no answer: the question was released, not answered, so the
        // handler's line says which end it hit.
        assert!(!body.contains("Input=\"true\""), "{body}");
        assert!(body.contains("ended SessionGone"), "{body}");
        assert!(!state.question_open());
    }

    /// The release takes the slot out and does not only wake the waiter. The slot
    /// is opened here and the receiver is held and never read, so no handler is
    /// parked to wake: what the release leaves behind is the whole observation and
    /// the assertion is not a race against one.
    #[tokio::test]
    async fn a_release_takes_the_slot_out_and_leaves_nothing_to_answer_into() {
        let state = console();
        let asker = session_id(&state).await;
        let asker = Uuid::parse_str(&asker).expect("the id the console assigned");
        let (sender, receiver) = channel::<Reply>();
        state.prompts.lock().unwrap().open = Some((asker, sender));
        assert!(state.question_open());

        let (status, _, _) =
            text(close_session(State(Arc::clone(&state)), format!("ID={asker}")).await).await;
        assert_eq!(status, HttpStatus::OK);
        // The slot went with the release, the way `stop` takes it, so a post from
        // another session finds no question and is dispatched as a command
        // instead of being dropped into a channel nobody reads again.
        assert!(!state.question_open());
        assert!(matches!(state.answer("y"), Fed::Closed));
        // The release still released: the handler is told which end it hit.
        assert!(matches!(receiver.try_recv(), Ok(Reply::SessionGone)));
    }

    /// The answer path takes the slot out the same way, and the same trick makes
    /// it observable: with the receiver held and never read, nothing but `answer`
    /// can clear the slot, so what it leaves behind is the whole observation and
    /// not a race against a waking handler. The pin is the same shape — a post
    /// between `HandleHttpSessionCommand` 552–557 and the pop at 297 is appended
    /// to `m_InputData` and the next `ReadLine` resolves it, because
    /// `m_expectingInput` only clears at 304.
    #[tokio::test]
    async fn an_answer_takes_the_slot_out_and_a_second_post_is_not_swallowed() {
        let state = console();
        let asker = session_id(&state).await;
        let asker = Uuid::parse_str(&asker).expect("the id the console assigned");
        let (sender, receiver) = channel::<Reply>();
        state.prompts.lock().unwrap().open = Some((asker, sender));

        assert!(matches!(state.answer("y"), Fed::Answered));
        // The slot went with the answer, so the question is closed while the
        // handler that asked is still finishing.
        assert!(!state.question_open());
        // The text reached the question exactly once, and nothing else did.
        assert!(matches!(
            receiver.try_recv(),
            Ok(Reply::Answer(text)) if text == "y"
        ));
        assert!(receiver.try_recv().is_err());
        // A second post finds no question, so `session_command` resolves it as a
        // command instead of dropping it into a channel nobody reads again.
        assert!(matches!(state.answer("z"), Fed::Closed));
        assert!(receiver.try_recv().is_err());
    }

    #[tokio::test]
    async fn an_expired_session_releases_its_own_question() {
        let state = console();
        register_asking(&state);
        state.set_prompt_wait_ms(20_000);
        state.set_now_ms(0);
        let id = session_id(&state).await;
        let asking = dispatch_ask(&state, &id);
        question_opens(&state).await;

        // `DoExpire` (362-385) ends at the same two statements a close does —
        // remove the connection, close its poll — so an expiry leaves the
        // question open at the pin exactly as a close does.
        state.set_now_ms(IDLE_LIMIT_MS + 1);
        let (status, _, kind) =
            text(read_responses(State(Arc::clone(&state)), Path(id.clone())).await).await;
        assert_eq!(status, HttpStatus::NOT_FOUND);
        assert_eq!(kind.as_deref(), Some("text/plain"));
        // The expired session's own poll is a 404, so the scrollback is read
        // through a session opened after the sweep: one opened before it would be
        // swept by the same call. The handler's own line is the witness that the
        // expiry released the wait and not the bound — a wait nothing released ends
        // at the bound and writes `ended TimedOut`, which is excluded below, and
        // `!question_open()` taken after the await is no witness either, because
        // the handler clears the slot itself whatever ended the wait.
        let other = session_id(&state).await;
        let response = asking.await.expect("the dispatch finished");
        assert_eq!(response.status(), HttpStatus::OK);
        assert!(!state.question_open());
        let body = lines(&state, &other).await;
        assert!(body.contains(QUESTION_LINE), "{body}");
        assert!(!body.contains("Input=\"true\""), "{body}");
        assert!(body.contains("ended SessionGone"), "{body}");
    }

    #[tokio::test]
    async fn a_stopping_console_releases_the_wait_and_refuses_a_later_question() {
        let state = console();
        register_asking(&state);
        state.set_prompt_wait_ms(20_000);
        let id = session_id(&state).await;
        let asking = dispatch_ask(&state, &id);
        question_opens(&state).await;

        // `Guard::drop` stops the console. The pin has no counterpart: the process
        // simply ends with the handler's thread inside `WaitOne` (281).
        state.stop();
        let response = asking.await.expect("the dispatch finished");
        assert_eq!(response.status(), HttpStatus::OK);
        assert!(!state.question_open());

        // Which end the handler was told is read here and not at the end of the
        // test. The question asked after the stop is refused, and the handler that
        // refuses it writes `ended Stopped` too, so a whole-scrollback `contains`
        // taken later is satisfied by that second line whatever the first one
        // says — which is how a stop that released nothing read as a stop that
        // did. The bound's own outcome is excluded beside it, so the witness is
        // this handler's line and not the console's. This read is the whole
        // scrollback, so the question-line count over it is the one question the
        // console ever wrote.
        let ended = lines(&state, &id).await;
        assert_eq!(ended.matches(QUESTION_LINE).count(), 1, "{ended}");
        assert!(ended.contains("ended Stopped"), "{ended}");
        assert!(!ended.contains("ended TimedOut"), "{ended}");

        // A question asked after the stop is refused without a line, so a server
        // that is going away cannot start a wait nothing will end. `read_responses`
        // moves the session's cursor, so this read is what the refusal added and
        // nothing before it: the refusing handler's own line, and no question line.
        let (status, _, _) = text(
            session_command(
                State(Arc::clone(&state)),
                format!("ID={id}&COMMAND=ask fixture"),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::OK);
        let after = lines(&state, &id).await;
        assert!(!after.contains(QUESTION_LINE), "{after}");
        assert!(after.contains("ended Stopped"), "{after}");
    }

    #[tokio::test]
    async fn a_question_nobody_answers_ends_at_the_wait_bound() {
        let state = console();
        register_asking(&state);
        state.set_prompt_wait_ms(100);
        let id = session_id(&state).await;
        let before = refuse_hits(CONSOLE_PROMPT_WAIT);
        let asking = dispatch_ask(&state, &id);
        let response = asking.await.expect("the dispatch finished");
        assert_eq!(response.status(), HttpStatus::OK);
        assert!(refuse_hits(CONSOLE_PROMPT_WAIT) > before);
        assert!(!state.question_open(), "the bound released the slot");
        let body = lines(&state, &id).await;
        assert!(body.contains("ended TimedOut"), "{body}");
        assert!(!body.contains("Input=\"true\""), "{body}");
    }

    /// The gap `console.prompt-wait` leaves between its crossing and its ending:
    /// the bound has expired, the slot is not yet taken, and the answering post
    /// takes the slot and sends under the lock. The ending re-checks the channel
    /// after its own take, so the answer is recovered — the post was answered
    /// `200` and the text reached the handler, not dropped into a channel nobody
    /// reads again. The slot is opened here and the receiver held and never read,
    /// so no handler is parked to wake: the bound is crossed by the real wait and
    /// the ending is called directly, so the interleaving is the test's and not a
    /// race.
    #[tokio::test]
    async fn an_answer_that_lands_with_the_bound_is_delivered_not_dropped() {
        let state = console();
        let asker = session_id(&state).await;
        let asker = Uuid::parse_str(&asker).expect("the id the console assigned");
        let (sender, receiver) = channel::<Reply>();
        state.prompts.lock().unwrap().open = Some((asker, sender));

        // The bound is crossed for real: nothing is sent and the wait runs out.
        state.set_prompt_wait_ms(50);
        let crossed = wait_for_answer(&receiver, &state.prompt_wait_ms);
        assert!(matches!(crossed, Waited::TimedOut));

        // The gap: the answer's post takes the slot and sends under the lock
        // before the wait's ending has run.
        assert!(matches!(state.answer("y"), Fed::Answered));

        // The ending takes the slot — there is none left — and re-checks the
        // channel: the answer is recovered, exactly once.
        let ended = state.end_wait(Waited::TimedOut, &receiver, asker);
        assert!(
            matches!(&ended, Waited::Answered(text) if text == "y"),
            "the answer that landed with the bound was lost: {ended:?}"
        );
        assert!(receiver.try_recv().is_err());
    }

    /// The other arm of the same disjunction: the ending runs before the answer
    /// lands. It takes the slot, so the answer finds no question and is
    /// `Fed::Closed` — `session_command` resolves it as the command it spells,
    /// the pin's reading of a post after `m_expectingInput` clears at 304 — and
    /// nothing is sent into a channel nobody reads again.
    #[tokio::test]
    async fn an_answer_that_lands_after_the_bound_is_a_command_not_an_answer() {
        let state = console();
        let asker = session_id(&state).await;
        let asker = Uuid::parse_str(&asker).expect("the id the console assigned");
        let (sender, receiver) = channel::<Reply>();
        state.prompts.lock().unwrap().open = Some((asker, sender));

        state.set_prompt_wait_ms(50);
        let crossed = wait_for_answer(&receiver, &state.prompt_wait_ms);
        assert!(matches!(crossed, Waited::TimedOut));
        let ended = state.end_wait(crossed, &receiver, asker);
        assert!(
            matches!(ended, Waited::TimedOut),
            "nothing landed with the bound: {ended:?}"
        );
        assert!(!state.question_open());
        assert!(matches!(state.answer("y"), Fed::Closed));
        assert!(receiver.try_recv().is_err());
    }

    /// The bound end to end: the question is parked, the bound expires and the
    /// handler ends with `ended TimedOut`, and an answer post lands after it. No
    /// question is open by then, so the post is the command it spells — the pin
    /// resolves a post after the flag clears at 304 the same way — and the text
    /// is not lost into a channel nobody reads again. `show version` is a
    /// command Ferroan resolves, so its version line is the witness that the
    /// post was dispatched and not swallowed; the dispatch echoes it as input
    /// and writes the next prompt, as the pin's command path does, and the
    /// question stays closed.
    #[tokio::test]
    async fn a_late_answer_after_the_bound_is_dispatched_as_a_command() {
        let state = console();
        register_asking(&state);
        state.set_prompt_wait_ms(100);
        let id = session_id(&state).await;
        let asking = dispatch_ask(&state, &id);
        let response = asking.await.expect("the dispatch finished");
        assert_eq!(response.status(), HttpStatus::OK);

        let body = lines(&state, &id).await;
        assert!(body.contains("ended TimedOut"), "{body}");
        assert!(!body.contains("Input=\"true\""), "{body}");
        assert!(!state.question_open());

        // The late post: no question is open, so it is the command it spells.
        let (status, _, _) = text(
            session_command(
                State(Arc::clone(&state)),
                format!("ID={id}&COMMAND=show version"),
            )
            .await,
        )
        .await;
        assert_eq!(status, HttpStatus::OK);
        let after = lines(&state, &id).await;
        assert!(after.contains("Ferroan 0.1.0"), "{after}");
        assert!(!state.question_open(), "the post opened no question");
    }

    #[tokio::test]
    async fn a_second_question_is_refused_while_one_is_open() {
        let state = console();
        state.set_prompt_wait_ms(20_000);
        let first = session_id(&state).await;
        let second = session_id(&state).await;

        // Both handlers are parked until the test lets each one ask, so the order
        // is the test's and not a race. They have to be in flight before either
        // opens the slot: a second post once a question is open *is* the answer to
        // it (`RemoteConsole.cs` 552-557), so the bound is reached only when two
        // handlers run at once — the shape Ferroan's per-request `spawn_blocking`
        // admits and the pin's single console thread does not
        // (`RegionConsoleRunnerService.cs` 74-88).
        let gates: Arc<Mutex<HashMap<Uuid, Receiver<()>>>> = Arc::new(Mutex::new(HashMap::new()));
        let (first_tx, first_rx) = channel();
        let (second_tx, second_rx) = channel();
        gates
            .lock()
            .unwrap()
            .insert(Uuid::parse_str(&first).expect("session"), first_rx);
        gates
            .lock()
            .unwrap()
            .insert(Uuid::parse_str(&second).expect("session"), second_rx);
        let asking_gates = Arc::clone(&gates);
        state.service_commands.lock().unwrap().push(ServiceCommand {
            words: &["ask", "fixture"],
            help_xml: r#"<Level Name="ask"><Level Name="fixture"/></Level>"#,
            run: CommandRun::Asking(Arc::new(move |_args, handle| {
                let gate = asking_gates
                    .lock()
                    .unwrap()
                    .remove(&handle.session)
                    .expect("a gate for this session");
                gate.recv().expect("the test released the handler");
                match handle.ask(QUESTION, "n") {
                    Answer::Text(text) => format!("answered [{text}]"),
                    ended => format!("ended {ended:?}"),
                }
            })),
        });

        let a = dispatch_ask(&state, &first);
        let b = dispatch_ask(&state, &second);
        assert!(
            !state.question_open(),
            "both handlers are parked on their gate"
        );
        first_tx.send(()).expect("the first handler was released");
        question_opens(&state).await;
        let before = refuse_hits(CONSOLE_PROMPT_OPEN);
        second_tx.send(()).expect("the second handler was released");
        let refused = b.await.expect("the second dispatch finished");
        assert_eq!(refused.status(), HttpStatus::OK);
        assert!(refuse_hits(CONSOLE_PROMPT_OPEN) > before);

        // The refusal is the slot and not the session: the open question is still
        // the first one's, and answering it ends the run.
        assert!(state.question_open());
        let (status, _, _) =
            text(session_command(State(Arc::clone(&state)), format!("ID={first}&COMMAND=y")).await)
                .await;
        assert_eq!(status, HttpStatus::OK);
        a.await.expect("the first dispatch finished");
        let body = lines(&state, &first).await;
        assert!(body.contains("answered [y]"), "{body}");
        // The refused handler was told which end it hit and wrote no question line.
        assert!(body.contains("ended AlreadyOpen"), "{body}");
        assert_eq!(body.matches(QUESTION_LINE).count(), 1, "{body}");
    }

    #[tokio::test]
    async fn an_answer_past_the_bound_is_refused_before_it_is_kept() {
        let state = console();
        register_asking(&state);
        let id = session_id(&state).await;
        state.set_prompt_wait_ms(20_000);
        let asking = dispatch_ask(&state, &id);
        question_opens(&state).await;
        let before = refuse_hits(CONSOLE_ANSWER_BYTES);

        let long = "y".repeat(MAX_ANSWER_BYTES + 1);
        let (status, body, kind) = text(
            session_command(State(Arc::clone(&state)), format!("ID={id}&COMMAND={long}")).await,
        )
        .await;
        assert_eq!(status, HttpStatus::PAYLOAD_TOO_LARGE);
        assert_eq!(kind.as_deref(), Some("text/plain"));
        assert!(body.is_empty());
        assert!(refuse_hits(CONSOLE_ANSWER_BYTES) > before);
        // The refusal is the text and not the question: it is still open, and an
        // answer inside the bound still reaches the handler.
        assert!(state.question_open());
        let (status, _, _) =
            text(session_command(State(Arc::clone(&state)), format!("ID={id}&COMMAND=y")).await)
                .await;
        assert_eq!(status, HttpStatus::OK);
        asking.await.expect("the dispatch finished");
        let body = lines(&state, &id).await;
        assert!(body.contains("answered [y]"), "{body}");
    }
}
