// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q484b's (P4.G9.10b) `async-cap` section against a real frame: the eight
//! `llRequestUsername` calls of `fixtures/script-oracle/service.lsl` — the pin's
//! own bytes, hashed against `fixtures/script-oracle/service.txt` below — driven
//! through the region-start path on the frame's script thread, answered by the
//! region's account reach, and delivered by the prim-wide fan-out the pin runs
//! (`PostDataserverToPrim`, `PhloxEngine.cs` 2137-2163 at Pin10).
//!
//! The section moved here from `crates/ferroan-scripting/src/events.rs`, where
//! Q273 replayed it against a lane body registered under the name. Q484b owns
//! the function and the pin posts the answer to the **prim**, so the name is a
//! scene call and a lane worker cannot reach the delivery (D-Q370); the recorded
//! expectations are compared here **unchanged**, line for line, against the
//! quantities this row's cap produces, except the one number below that this row
//! does not reproduce. The recording file, its digest and its eight script hashes
//! are asserted before anything runs, so the replay cannot drift from the bytes
//! the pin wrote.
//!
//! # What each recorded line is read against
//!
//! The pin's rig read four numbers out of its scheduler and wrote them as the
//! section's first four lines (`Service.cs` 438-442): `workers` is the async
//! lane's live worker count, `queued` the count behind them, `parked` the number
//! of scripts each held in its own call and `entered` the number that got as far
//! as the body. Three of the four are read here from
//! [`TerrainFrame::name_request_stats`], which is the frame's own accounting of
//! the cap the two requests take a place under
//! ([`NAME_REQUEST_PLACES`](crate::name_requests::NAME_REQUEST_PLACES), the pin's
//! `MAX_ASYNC_WORKERS`). Two of the four are Ferroan's reading of a pin
//! quantity and not the same mechanism; one of those two is matched with its
//! divergence recorded, and the other is not matched at all:
//!
//!   * `parked` — **not reproduced, and this replay leaves the line unmatched.**
//!     The pin's eight scripts sit in `Status.Syscall` until their bodies
//!     finish, because `RunAsync` completes the syscall in the body's `finally`
//!     (`SyscallShim.cs` 1096-1104 at Pin10). Ferroan's call answers the query
//!     key inside the call — the key is owed at `LSLSystemAPI.cs` 4905 before any
//!     lookup runs — so a Ferroan script is *not* parked in a syscall while its
//!     lookup is outstanding, and no frame observable reads that state a second
//!     way. The readout's own `outstanding` is `places + waiters`, the two
//!     counters the other two lines already read, so matching it against this
//!     line decodes the expectation from the quantity under test and passes
//!     whatever the cap did. The session read-back cannot take its place either:
//!     [`RunState`] has two variants, `Waiting` — "idle or queued"
//!     (`crates/ferroan-scripting/src/thread.rs` 585-593) — and `Sleeping`, and
//!     neither is the pin's `Syscall`, so all eight read `Waiting` whether or not
//!     their lookups are outstanding and the value carries nothing about the
//!     quantity. The eight sessions are started and every say they make is
//!     compared below; how many of them hold a lookup outstanding is not
//!     witnessed here.
//!   * `entered` — the pin's six entered the service through six workers. The
//!     region's account worker is one task that runs its lookups one at a time
//!     (`crates/ferroan-region/src/account_drive.rs`), so Ferroan's count is the
//!     lookups the frame handed the worker, which is the same six: the cap held
//!     six and the two behind it had been handed nothing.
//!
//! The says are the scripts' own, compared byte for byte, and the names they are
//! answered with come out of the recording's own `ds` lines rather than out of a
//! table written beside them: the reach below maps each of the eight keys to the
//! name the pin's recording says, so the supply and the expectation are the same
//! bytes.
//!
//! Every assertion is against the pin's lines: `llRequestUsername`
//! (`LSLSystemAPI.cs` 4900-4931), its `RunAsync` shim (`SyscallShim.cs`
//! 4570-4580), the cap (`PhloxExecutionScheduler.cs` 209, 3480-3523) and the
//! fan-out (`PhloxEngine.cs` 2137-2163).

use super::notecard_replay::{notecard_config, notecard_frame, script_row};
use super::*;
use crate::name_requests::{
    AccountAnswer, AccountFacts, AccountFuture, AccountNames, AccountQuery,
};
use ferroan_scripting::{RegionNote, RunState};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The frozen clock's base, nonzero as the notecard replay's is, so every wake
/// is an offset from it and proves itself.
const CAP_T0: u64 = 5_000;

/// How long a replay waits for a say the frame owes it: the answer travels the
/// frame's request loop and the script thread's command queue, and a loaded host
/// stretches both.
const CAP_WAIT: Duration = Duration::from_secs(30);

/// The pacing of the wait loops: a pump every two milliseconds.
const CAP_TICK: Duration = Duration::from_millis(2);

/// The asker's prim and its eight script items, in the Q484b numbering. One prim
/// and not eight, so the fan-out is exercised on the way: every answer posts to
/// all eight and each script says only the line whose query is its own, which is
/// what the pin's `PostDataserverToPrim` does and what the recording's eight
/// `ds` lines are.
const CAP_ROOT_UUID: u128 = 0x484_0001;
const CAP_ITEM_BASE: u128 = 0x484_0011;

/// The recording, byte for byte, and its digest.
const SERVICE_TXT: &str = include_str!("../../../../../fixtures/script-oracle/service.txt");
const SERVICE_SHA: &str = include_str!("../../../../../fixtures/script-oracle/service.sha256");
/// The scripts behind the recording's markers.
const SERVICE_LSL: &str = include_str!("../../../../../fixtures/script-oracle/service.lsl");

/// The section this replay owns and the number of scripts it holds.
const CAP_SECTION: &str = "async-cap";
const CAP_SCRIPTS: usize = 8;

/// The region's user-account reach for this replay: each of the eight keys the
/// recording's scripts ask for, answered with the name the recording's own `ds`
/// line for that script carries, split the way the pin's body joins it at
/// `LSLSystemAPI.cs` 4927.
///
/// The pin's rig installed an account service behind a gate and seeded the
/// accounts with it (`Service.cs` 421-424, `CreateUserWithInventory(h.Scene,
/// "Lane", "User" + i, …)`). The names are the same here and the supply is the
/// recording, so a name this file answers with is a name the pin recorded and
/// nothing in between spells it twice.
struct RecordingAccounts {
    names: HashMap<[u8; 16], (String, String)>,
}

impl AccountNames for RecordingAccounts {
    fn name_by_key(
        &self,
        _scope: Uuid,
        agent: Uuid,
    ) -> AccountFuture<'_, Option<(String, String)>> {
        let found = self.names.get(agent.as_bytes()).cloned();
        Box::pin(async move { found })
    }

    fn key_by_name(
        &self,
        _scope: Uuid,
        _first: &str,
        _last: &str,
    ) -> AccountFuture<'_, Option<Uuid>> {
        // `llName2Key` is not this section's subject: the pin routes it to the
        // service lane and not to the async lane (`Shim_llName2Key` is `Defer`,
        // `SyscallShim.cs` 6286-6290 at Pin10), and no script here calls it.
        Box::pin(async move { None })
    }

    fn facts_by_key(&self, _scope: Uuid, _agent: Uuid) -> AccountFuture<'_, Option<AccountFacts>> {
        // Q485's two requests are not this section's subject either: their
        // lookups leave the frame on the same queue the recording's eight
        // scripts' jobs ride, but the recording carries no data-code cell, and
        // the row's own replay fixtures do the answering.
        Box::pin(async move { None })
    }
}

/// The eight sessions' drive: the thread's frozen clock, the sink's notes, and
/// what they have said so far.
struct Cap {
    thread: Arc<ScriptThread>,
    notes: std::sync::mpsc::Receiver<RegionNote>,
    items: Vec<Uuid>,
    now: u64,
    says: Vec<String>,
}

impl Cap {
    /// The drain at the current reading. It must converge.
    fn pump(&mut self) {
        let report = self
            .thread
            .set_region_clock(Some(self.now))
            .expect("the pump runs");
        assert!(!report.capped, "the drain hit a cap");
    }

    /// The frozen clock to `now`, and the pump at it.
    fn step_to(&mut self, now: u64) {
        self.now = now;
        self.pump();
    }

    /// The notes the sink has handed over so far, in arrival order. A fault is
    /// the section's failure and not a note to keep: the pin's eight scripts
    /// reach `Waiting` and say their two lines each, and a script the engine
    /// faults says neither.
    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        self.says
                            .push(String::from_utf8_lossy(&say.message).into_owned());
                    }
                }
                RegionNote::Ran(_) => {}
                other => panic!("a session handed {other:?}; the pin's scripts only say"),
            }
        }
    }

    /// Pump and drain until a say equals `text`, or [`CAP_WAIT`] passes.
    fn wait_say(&mut self, text: &str) {
        let deadline = Instant::now() + CAP_WAIT;
        loop {
            self.drain();
            if self.says.iter().any(|say| say == text) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the say {text:?} never arrived: {:?}",
                self.says
            );
            self.pump();
            std::thread::sleep(CAP_TICK);
        }
    }

    /// The first session rests: every say handed over, no fault, and the session
    /// waiting with nothing queued.
    fn wait_rest(&mut self) {
        let deadline = Instant::now() + CAP_WAIT;
        loop {
            self.drain();
            let state = self
                .thread
                .session_state(self.items[0])
                .expect("the state reads")
                .expect("the session is held");
            if state.runstate == RunState::Waiting && state.queue.is_empty() && state.wake.is_none()
            {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the first session did not rest: {state:?}"
            );
            self.pump();
            std::thread::sleep(CAP_TICK);
        }
    }
}

/// The recording's shape: the scripts with their hashes, and the `async-cap`
/// section's lines in order.
fn recording() -> (Vec<(String, String)>, Vec<String>) {
    let mut scripts: Vec<(String, String)> = Vec::new();
    let mut recorded: Vec<String> = Vec::new();
    let mut section = String::new();
    for line in SERVICE_TXT.lines() {
        if let Some(rest) = line.strip_prefix("script ") {
            let (name, sha) = rest.split_once(' ').expect("a script line carries a hash");
            scripts.push((name.to_owned(), sha.to_owned()));
        } else if let Some(name) = line.strip_prefix("section ") {
            section = name.to_owned();
        } else if section == CAP_SECTION {
            recorded.push(line.to_owned());
        }
    }
    (scripts, recorded)
}

/// One script's body, rebuilt from `service.lsl` marker to marker the way
/// `events.rs` rebuilds it, so what runs is what the hash check reads.
fn body_of(name: &str) -> String {
    let mut body = String::new();
    let mut inside = false;
    for line in SERVICE_LSL.lines() {
        if let Some(rest) = line.strip_prefix("// == ") {
            inside = rest.strip_suffix(" ==") == Some(name);
            continue;
        }
        if inside {
            body.push_str(line);
            body.push('\n');
        }
    }
    assert!(!body.is_empty(), "service.lsl carries a {name} body");
    body
}

/// The eight `async-` scripts in the recording's order, each with the key its
/// own body asks for: the argument the pin's `UUID.TryParse` reads at
/// `LSLSystemAPI.cs` 4902.
fn async_scripts() -> Vec<(String, [u8; 16])> {
    let mut names: Vec<String> = Vec::new();
    for line in SERVICE_LSL.lines() {
        if let Some(rest) = line.strip_prefix("// == ") {
            let stripped = rest
                .strip_suffix(" ==")
                .expect("a marker ends with the name");
            if stripped.starts_with("async-") {
                names.push(stripped.to_owned());
            }
        }
    }
    names
        .into_iter()
        .map(|name| {
            let body = body_of(&name);
            let key = request_key(&body).unwrap_or_else(|| panic!("{name} asks for a key"));
            (name, key)
        })
        .collect()
}

/// The key inside a script's `llRequestUsername("…")` call.
fn request_key(body: &str) -> Option<[u8; 16]> {
    let (_, rest) = body.split_once("llRequestUsername(\"")?;
    let text = rest.split_once('"')?.0.to_owned();
    let parsed = crate::objects::omv_uuid_parsed(&text)?;
    Some(*parsed.as_bytes())
}

/// The recording's `ds i <name>` lines in script order: the name script `i` is
/// owed, and the name the reach answers its lookup with.
fn recorded_names(recorded: &[String]) -> Vec<String> {
    (0..CAP_SCRIPTS)
        .map(|index| {
            let prefix = format!("ds {index} ");
            recorded
                .iter()
                .find_map(|line| line.strip_prefix(&prefix).map(str::to_owned))
                .unwrap_or_else(|| panic!("the recording carries a `{prefix}…` line"))
        })
        .collect()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The eight scripts run, the cap observed saturated, the eight answers posted,
/// the cap empty again and the sixteen says the recording carries: one test,
/// because the section is one measurement and splitting it would let the
/// saturated state be observed without the answers that follow from it.
#[test]
fn the_async_cap_section_replays_against_the_frame() {
    // The recording is the pin's bytes and the digest is the oracle's. Both are
    // asserted before anything runs, so a regenerated recording reddens here
    // rather than replaying quietly against new numbers.
    assert_eq!(
        sha256(SERVICE_TXT.as_bytes()),
        SERVICE_SHA.trim(),
        "the service recording's digest"
    );
    let (scripts, recorded) = recording();
    assert_eq!(
        recorded.len(),
        22,
        "the section's lines: four at the cap, eight asks, eight answers, two after"
    );
    let bodies = async_scripts();
    assert_eq!(
        bodies.len(),
        CAP_SCRIPTS,
        "service.lsl carries the recording's eight async scripts"
    );
    for (name, _) in &bodies {
        let recorded_sha = scripts
            .iter()
            .find(|(script, _)| script == name)
            .unwrap_or_else(|| panic!("the recording carries a hash for {name}"))
            .1
            .clone();
        assert_eq!(
            sha256(body_of(name).as_bytes()),
            recorded_sha,
            "the replay runs the pin's own {name}"
        );
    }

    // The names come out of the recording, so the supply and the expectation are
    // the same bytes; the eight keys must be distinct or the reach would answer
    // one name for two scripts.
    let names = recorded_names(&recorded);
    let mut reach = HashMap::new();
    let mut table = RecordingAccounts {
        names: HashMap::new(),
    };
    for ((_, key), name) in bodies.iter().zip(&names) {
        let mut parts = name.splitn(2, ' ');
        let first = parts.next().unwrap_or_default().to_owned();
        let last = parts.next().unwrap_or_default().to_owned();
        table.names.insert(*key, (first, last));
        reach.insert(*key, name.clone());
    }
    assert_eq!(
        table.names.len(),
        CAP_SCRIPTS,
        "the eight keys are distinct, or the recording's names are not one each"
    );

    // The asker's prim: eight script items and nothing else, so every answer's
    // fan-out reaches all eight and only the asker's own query says anything.
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(CAP_ROOT_UUID);
    for index in 0..CAP_SCRIPTS {
        part.items.push(script_row(
            CAP_ITEM_BASE + index as u128,
            &format!("async-{index}"),
        ));
    }
    let frame = notecard_frame(notecard_config(""), vec![part]);
    frame
        .set_account_names(Some(Arc::new(table)))
        .expect("the reach installs")
        .blocking_wait()
        .expect("the reach is installed");

    let thread = frame
        .script_thread_handle()
        .expect("the frame has a script thread")
        .blocking_wait()
        .expect("the handle answers")
        .expect("the frame started a script thread");
    thread
        .set_region_clock(Some(CAP_T0))
        .expect("the clock freezes");
    let (tx, notes) = mpsc::channel();

    let mut items = Vec::new();
    for (index, (name, _)) in bodies.iter().enumerate() {
        let item_id = Uuid::from_u128(CAP_ITEM_BASE + index as u128);
        items.push(item_id);
        let sink: RegionSink = Box::new({
            let tx = tx.clone();
            move |note| {
                let _ = tx.send(note);
            }
        });
        frame
            .start_region_script(
                RegionScriptItem {
                    item_id,
                    part_id: Uuid::from_u128(CAP_ROOT_UUID),
                    asset_id: Uuid::nil(),
                },
                body_of(name).as_bytes(),
                true,
                sink,
                shipped_layout(),
            )
            .expect("the frame is running")
            .blocking_wait()
            .expect("the start answers");
    }
    let mut cap = Cap {
        thread,
        notes,
        items,
        now: CAP_T0,
        says: Vec::new(),
    };

    // The cap, saturated: six places held, two behind them and six lookups handed
    // to the region's worker. Three of the recording's first four lines are
    // compared unchanged. The fourth, `parked`, is the one this replay does not
    // reproduce, per the header, and asserting that the recording still carries
    // exactly one of it is what reports the line's loss instead of letting it drop
    // quietly out of the comparison below.
    let stats = frame.name_request_stats();
    let not_reproduced: Vec<&String> = recorded
        .iter()
        .filter(|line| line.starts_with("parked "))
        .collect();
    assert_eq!(
        not_reproduced.len(),
        1,
        "the recording carries one `parked` line; this replay leaves it unmatched, \
         so nothing else would report its loss or its duplication"
    );
    let mut matched: Vec<String> = Vec::new();
    for line in &recorded {
        let (key, value) = line.split_once(' ').unwrap_or((line.as_str(), ""));
        let observed = match key {
            "workers" if value == "6" => Some(stats.places),
            "queued" if value == "2" => Some(stats.waiters),
            "entered" => Some(stats.entered),
            _ => None,
        };
        if let Some(observed) = observed {
            assert_eq!(value, observed.to_string(), "async-cap {line}");
            matched.push(line.clone());
        }
    }
    assert_eq!(matched.len(), 3, "the recording's three reproduced lines");

    // The gate opens: every job the frame handed the worker is answered with the
    // name the recording says. Each answer gives its place back and lets the
    // next waiting request run, so the drain runs to all eight and not to the
    // six the cap admitted.
    let mut inbox = frame.account_inbox().expect("the inbox is there");
    let mut answered = 0usize;
    let deadline = Instant::now() + CAP_WAIT;
    while answered < CAP_SCRIPTS {
        match inbox.try_recv() {
            Ok(job) => {
                let AccountQuery::ByKey(agent) = job.query else {
                    panic!("the section asks no key lookup")
                };
                let name = reach
                    .get(agent.as_bytes())
                    .unwrap_or_else(|| panic!("the reach answers a name nobody recorded"));
                let mut parts = name.splitn(2, ' ');
                let first = parts.next().unwrap_or_default().to_owned();
                let last = parts.next().unwrap_or_default().to_owned();
                frame
                    .account_resolved(job, AccountAnswer::Name(Some((first, last))))
                    .expect("the answer posts");
                answered += 1;
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                assert!(
                    Instant::now() < deadline,
                    "only {answered} of the eight lookups were handed to the worker"
                );
                std::thread::sleep(CAP_TICK);
            }
            Err(error) => panic!("the account queue ended early: {error}"),
        }
    }
    drop(inbox);

    // The answers have landed, so the cap is empty again: the recording's last
    // two lines. The frame processes each answer on its own request loop, so the
    // read waits for the last one rather than racing it — and a place the frame
    // never gave back would leave the count above zero and time this out, which
    // is what the two lines are for.
    let drained_deadline = Instant::now() + CAP_WAIT;
    let drained = loop {
        let stats = frame.name_request_stats();
        if stats.places == 0 && stats.waiters == 0 {
            break stats;
        }
        assert!(
            Instant::now() < drained_deadline,
            "the cap did not drain: {stats:?}"
        );
        std::thread::sleep(CAP_TICK);
    };
    for line in &recorded {
        let after = line
            .strip_prefix("workers after ")
            .map(|value| (line.as_str(), value, drained.places))
            .or_else(|| {
                line.strip_prefix("queued after ")
                    .map(|value| (line.as_str(), value, drained.waiters))
            });
        if let Some((line, value, observed)) = after {
            assert_eq!(value, observed.to_string(), "async-cap {line}");
            matched.push(line.to_owned());
        }
    }

    // The scripts wake on the hundred the pin's `SysReturn` leaves at 4905, say
    // the key they were owed, and then the event the fan-out posted. The
    // recording writes the eight asks and then the eight `ds` lines; the order
    // each script keeps is its own, ask before event, and the waits below prove
    // one pair at a time.
    cap.step_to(CAP_T0 + 100);
    for (index, name) in names.iter().enumerate().take(CAP_SCRIPTS) {
        cap.wait_say(&format!("ask {index} key"));
        cap.wait_say(&format!("ds {index} {name}"));
    }
    for line in &recorded {
        if line.starts_with("ask ") || line.starts_with("ds ") {
            assert!(
                cap.says.iter().any(|say| say == line),
                "async-cap {line} was never said"
            );
            matched.push(line.clone());
        }
    }

    // Coverage: every recorded line of the section is matched once and nothing
    // else is claimed — the check Q273's own test ran over the whole recording,
    // narrowed here to the section this file owns. The lines this replay does not
    // reproduce are subtracted from the recording rather than left to fail the
    // comparison, and the assertion above holds them to exactly one each.
    let mut want: HashMap<&str, usize> = HashMap::new();
    for line in &matched {
        *want.entry(line.as_str()).or_default() += 1;
    }
    let mut got: HashMap<&str, usize> = HashMap::new();
    for line in &recorded {
        if not_reproduced.contains(&line) {
            continue;
        }
        *got.entry(line.as_str()).or_default() += 1;
    }
    assert_eq!(
        got, want,
        "a recorded line is neither matched by the frame, or one is matched twice"
    );
    assert_eq!(
        matched.len(),
        recorded.len() - not_reproduced.len(),
        "every recorded line but the ones this replay does not reproduce is \
         matched once"
    );

    // And nothing the recording does not carry was said: the fan-out posts every
    // answer to all eight scripts and each of them says only its own line, so
    // the sixteen says are the whole of it.
    cap.wait_rest();
    cap.drain();
    let said = recorded
        .iter()
        .filter(|line| line.starts_with("ask ") || line.starts_with("ds "))
        .count();
    assert_eq!(
        cap.says.len(),
        said,
        "the sessions said {:?}, the recording carries {said} says",
        cap.says
    );
}
