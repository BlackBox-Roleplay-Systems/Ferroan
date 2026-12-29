// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q372's review FIX: the HTTP release hook a reset runs, and the three
//! events it must not run for.
//!
//! The pin releases an item's outstanding `llHTTPRequest` requests on reset
//! and on unload, and keeps them across a state change
//! (`LSLSystemAPI.cs` 795-796, 826, 829-836 at Pin10 `7dbaf74dd6`):
//! `ReleaseScriptResources(ScriptEnd.Reset)` calls
//! `HttpRequestPlugin.RemoveEvents` and then `StopHttpRequestsInCore`, a
//! late response is dropped (`AsyncCommand/Plugins/HttpRequest.cs` 81-86,
//! 210-224, 231-256). A kill is not a release: `TerminateWithError`
//! (`PhloxExecutionScheduler.cs` 3452-3476) and `OnScriptStopped`
//! (`LSLSystemAPI.cs` 723-729) release nothing, so a killed script's
//! requests stay tracked and its late response still posts.
//!
//! Ferroan's side: the frame installs a release hook on the
//! [`SharedRuntime`] when it installs the request door
//! ([`ScriptHttpRequestDoor::forget`], the pin's `RemoveEvents` plus
//! `StopHttpRequestsInCore`), and [`ScriptThread`]'s `apply_reset` runs it
//! on the script thread at every `llResetScript` of a session that carries a
//! part local — the pin's `OnScriptReset` place
//! (`LSLSystemAPI.cs` 691-697), before the queue clears and the fresh
//! `state_entry` runs (`ResetNow`, `PhloxExecutionScheduler.cs` 841-902).
//!
//! Six runs, each on a fresh thread with its own hook recording:
//!
//! 1. a chat-driven `llResetScript` fires the hook once, with the part's
//!    local id and the item, and the fresh `state_entry` runs after it;
//! 2. a state change fires nothing — the recorded says prove the change
//!    ran, so the empty recording is the pin's StateChange arm;
//! 3. a killed script fires nothing — the `Killed` note proves the kill ran;
//! 4. a kill on a later drive fires nothing either — the same mechanism
//!    with a sleep before it, so the kill lands on the resume drive through
//!    the held session's fault close, the site a held session's fault and
//!    kill notes ride;
//! 5. a session started without a part local fires nothing at its reset —
//!    the double `entry` says prove the reset ran, so the empty recording
//!    is the local gate, not an unreset session;
//! 6. a session started through the document entry fires the hook with the
//!    same pair — the second entry that carries a part local, and the only
//!    witness that arm's plumbing has.
//!
//! The hook's arguments are what the door needs (`RemoveEvents(m_localID,
//! m_itemID, …)`'s shape); the release itself is the door's, and the
//! region-level end-to-end run is
//! `crates/ferroan-region/tests/http_reset_release.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_scripting::scene_ids::{SCENE_GET_TIME, SCENE_LISTEN};
use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, HttpReleaseHook, ListenLimits,
    ListenManager, RegionNote, RegionSink, SceneAnswer, SceneBridge, SceneCall, SceneOwner,
    SceneValue, ScriptThread, StartRouting,
};
use uuid::Uuid;

/// The frozen clock's reading, as the reset run's does: a nonzero reading so
/// the clock proves itself, and no sleeps in these scripts, so no drive ever
/// waits on time.
const T0: u64 = 5_000;

/// The driving channel and sender the chat lines ride, as the reset
/// recording's harness drives.
const CHANNEL: i32 = 7;
const DRIVER: &[u8] = b"tester";
const DRIVER_KEY: [u8; 16] = [0x74; 16];

/// The reset script: the reset recording's storm section's shape — a listen
/// on channel 7 whose line resets, and an `entry` say the fresh
/// `state_entry` repeats. After the reset the script sits in its default
/// state, so the session settles.
const RESET_SCRIPT: &str = r#"
default {
    state_entry() {
        llListen(7, "", NULL_KEY, "");
        llSay(0, "entry");
    }
    listen(integer c, string n, key k, string m) {
        if (m == "d:reset") llResetScript();
    }
}
"#;

/// The state-change script: the reset recording's timer section's shape — a
/// listen line changes the state, and the new state says so and holds no
/// listen, so the session settles. The state change is the pin's
/// `ScriptEnd.StateChange`, whose `ReleaseScriptResources` arm releases no
/// HTTP (`LSLSystemAPI.cs` 807-838).
const STATE_SCRIPT: &str = r#"
default {
    state_entry() {
        llListen(7, "", NULL_KEY, "");
        llSay(0, "entry");
    }
    listen(integer c, string n, key k, string m) {
        if (m == "d:go") state quiet;
    }
}
state quiet {
    state_entry() {
        llSay(0, "quiet");
    }
}
"#;

/// The kill script, as the IntKill recording's: the modulus is read from a
/// run-time value so no compiler folding answers the call, `llGetTime() *
/// 0.0` is 0.0 and the cast 0, and the pin's `llModPow` reduces modulo 0 —
/// `DivideByZeroException`, the script dies with the engine's error, and
/// "after" is never said (`LSLSystemAPI.cs` 1518-1527, Q336).
const KILL_SCRIPT: &str = r#"default {
    state_entry() {
        llSay(0, "before");
        integer m = (integer)(llGetTime() * 0.0);
        llModPow(1, 0, m);
        llSay(0, "after");
    }
}
"#;

/// The kill script with the sleep before the fatal call, as the int-kill
/// recording's later-drive sibling carries: the sleep parks the start, and
/// the drive the scheduler resumes it with meets the kill — the held
/// session's fault close, not the first drive inside the start.
const LATER_KILL_SCRIPT: &str = r#"default {
    state_entry() {
        llSay(0, "before");
        llSleep(0.05);
        integer m = (integer)(llGetTime() * 0.0);
        llModPow(1, 0, m);
        llSay(0, "after");
    }
}
"#;

/// The scene-call bridge the region path installs (Q432c, Q510), as the
/// int-kill run's stands in for the frame: the kill script's one scene call
/// is `llGetTime`, answered here as the pin's fresh-script reading stands in
/// for the frame's. The reset and state-change scripts arm a listen as the
/// recording's scripts do, and Q366 (P4.F3.3) retired P4.6's counting seam
/// with the generated `llListen` binding, so that call now reaches the scene
/// too: a run with no frame would be refused "scene call without a host" and
/// the script would fault before its `entry` say, which is the witness runs 1,
/// 2, 5 and 6 rest on. It is answered from a real [`ListenManager`], the way
/// the reset run's and the cap run's bridges answer it, and the handle these
/// scripts ignore is the manager's. Any other call is a shape these tests do
/// not run and answers the refusal.
struct KillTimeBridge(Mutex<ListenManager>);

impl KillTimeBridge {
    fn new() -> Self {
        Self(Mutex::new(ListenManager::new(ListenLimits::default())))
    }
}

impl SceneBridge for KillTimeBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        if call.func == SCENE_GET_TIME {
            return SceneAnswer::Value(SceneValue::Float(0.0));
        }
        if call.func != SCENE_LISTEN || call.args.texts.len() != 3 {
            return SceneAnswer::Failed(format!("the kill bridge has no {}", call.func).into());
        }
        let (Some(item), Some(channel)) = (call.item, call.args.ints.first()) else {
            return SceneAnswer::Failed("llListen arrived without its item or its channel".into());
        };
        let mut listens = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let host = match call.owner {
            SceneOwner::Part(host) => host,
            SceneOwner::Local(_) => Uuid::nil(),
        };
        SceneAnswer::Value(SceneValue::Int(listens.add(
            item,
            host,
            *channel,
            &String::from_utf8_lossy(&call.args.texts[0]),
            Uuid::parse_str(&String::from_utf8_lossy(&call.args.texts[1])).unwrap_or_default(),
            &String::from_utf8_lossy(&call.args.texts[2]),
        )))
    }

    /// The release the drive makes at a script end the pin releases on (Q366's
    /// review FIX), over the manager this bridge answers `llListen` from: the
    /// frame's own bridge sends the release to the frame's thread, and this one
    /// holds the registrations itself, so it applies them here. Without it a run
    /// with no frame would release nothing at its reset and its state change and
    /// would not be the production path's.
    fn release_listens(&self, item: Option<Uuid>, forget: bool) {
        let Some(item) = item else {
            return;
        };
        let mut listens = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if forget {
            listens.forget(item);
        } else {
            listens.remove_all(item);
        }
    }
}

/// The routing these starts carry: no stored choice, on a region with the
/// shipped ini's layout, as the reset run's do. None of these scripts
/// carries a `//YEngine:` header, so the routing never decides anything.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// One run: the thread, its sink, the start's answer, the collected says and
/// the hook recording. The pump is the reset run's bounded settle — the
/// return of one drain is not a synchronization point, and the hook fires
/// inside the drive that applies the reset, so the wait must run rounds
/// until the pump drove nothing and the drain collected nothing.
struct Session {
    thread: ScriptThread,
    notes: Receiver<RegionNote>,
    started: Receiver<Result<(), String>>,
    item: Uuid,
    now: u64,
    said: Vec<String>,
    killed: bool,
    /// Every note collected so far, the settle loop's quiet witness.
    collected: usize,
    fired: Arc<Mutex<Vec<(u32, Uuid)>>>,
}

impl Session {
    /// The ordinary region start, as runs 1 to 5 carry it.
    fn start(source: &str, tag: u128, local: Option<u32>) -> Session {
        Self::begin(source, tag, local, None)
    }

    /// The document start, as run 6 carries it: the entry the region's restore
    /// and document paths run, which carries the part local into the held
    /// session through its own plumbing. One harness with `start`, so the two
    /// runs cannot drift apart and the difference stays exactly the entry the
    /// command goes through.
    ///
    /// The document is empty, so the read refuses it and the start falls back
    /// to the fresh default state like every other document failure does. The
    /// run's witness is the local that arm stores in the held session, not the
    /// document's parse, and the fallback is the documented behaviour of an
    /// unreadable one.
    fn start_document(source: &str, tag: u128, local: Option<u32>) -> Session {
        Self::begin(source, tag, local, Some(b""))
    }

    /// The run's start: a fresh thread, the hook installed with its
    /// recording, the frozen clock, and the session started with
    /// `local` — the part local the frame resolves at the admission and the
    /// reset's release hands to the door. `document` is `None` for the
    /// ordinary region start and `Some` for the document start.
    fn begin(source: &str, tag: u128, local: Option<u32>, document: Option<&[u8]>) -> Session {
        let thread = ScriptThread::start().unwrap();
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        let runtime = thread.shared_runtime();
        let fired: Arc<Mutex<Vec<(u32, Uuid)>>> = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&fired);
        let hook: HttpReleaseHook = Arc::new(move |local: u32, item: Uuid| {
            recorder.lock().unwrap().push((local, item));
        });
        runtime.set_http_release_hook(Some(hook));
        thread
            .set_scene_bridge(Arc::new(KillTimeBridge::new()))
            .unwrap();
        thread.set_region_clock(Some(T0)).unwrap();
        let item = Uuid::from_u128(tag);
        let asset = Uuid::from_u128(tag.wrapping_add(0x0090_0000));
        let (dtx, drx) = mpsc::channel::<Result<(), String>>();
        match document {
            None => thread
                .region_start_async(
                    item,
                    asset,
                    source.as_bytes(),
                    CHANGED_REGION_START,
                    true,
                    0,
                    true,
                    false,
                    sink,
                    routing(),
                    None,
                    local,
                    None,
                    Box::new(move |result| {
                        let _ = dtx.send(result.map(|_| ()).map_err(|e| format!("{e:?}")));
                    }),
                )
                .unwrap(),
            Some(document) => thread
                .region_start_document_async(
                    item,
                    asset,
                    source.as_bytes(),
                    document,
                    CHANGED_REGION_START,
                    true,
                    sink,
                    routing(),
                    None,
                    local,
                    None,
                    Box::new(move |result| {
                        let _ = dtx.send(result.map(|_| ()).map_err(|e| format!("{e:?}")));
                    }),
                )
                .unwrap(),
        };
        let mut session = Session {
            thread,
            notes: rx,
            started: drx,
            item,
            now: T0,
            said: Vec::new(),
            killed: false,
            collected: 0,
            fired,
        };
        session.settle();
        session
    }

    /// One chat line on the driving channel, as the recording's harness
    /// drives.
    fn drive(&self, message: &str) {
        self.thread
            .post_listen(self.item, CHANNEL, DRIVER, DRIVER_KEY, message.as_bytes())
            .unwrap();
    }

    /// The bounded wait: pump-and-drain rounds until two consecutive rounds
    /// are quiet — the pump drove nothing and the drain collected no new
    /// note — under a deadline whose failure carries the partial says.
    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut quiet_rounds = 0;
        loop {
            let report = self.thread.set_region_clock(Some(self.now)).unwrap();
            assert!(
                !report.capped,
                "the drain hit a cap after {} passes and {} drives",
                report.passes, report.drives
            );
            let seen = self.collected;
            self.drain_notes();
            let quiet = report.drives == 0 && self.collected == seen;
            if quiet {
                quiet_rounds += 1;
                if quiet_rounds >= 2 {
                    break;
                }
            } else {
                quiet_rounds = 0;
            }
            assert!(
                Instant::now() < deadline,
                "the session never settled within the bound: said {:?}, killed {}",
                self.said,
                self.killed
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn drain_notes(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            self.collected += 1;
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        if say.channel == DEBUG_CHANNEL {
                            // The kill shout: the engine's error text, the
                            // pin's `e.Message`. The run's witness is the
                            // `Killed` note, so the shout is not collected.
                            continue;
                        }
                        assert_eq!(
                            say.channel,
                            0,
                            "the script said off channel 0: {}",
                            String::from_utf8_lossy(&say.message)
                        );
                        self.said
                            .push(String::from_utf8(say.message).expect("the says are text"));
                    }
                }
                RegionNote::Ran(_) => {}
                RegionNote::Fault(message) => panic!("the drive faulted: {message}"),
                RegionNote::Killed { .. } => self.killed = true,
            }
        }
    }

    /// The start's answer: the record a clean start hands, the engine's
    /// error a killed start carries.
    fn start_result(&self) -> Result<(), String> {
        self.started
            .recv_timeout(Duration::from_secs(30))
            .expect("the start answered")
    }

    /// The hook's recordings so far, as `(part local, item)` pairs in order.
    fn fired(&self) -> Vec<(u32, Uuid)> {
        self.fired.lock().unwrap().clone()
    }

    fn said_count(&self, line: &str) -> usize {
        self.said.iter().filter(|said| *said == line).count()
    }

    fn stop(mut self) {
        self.thread.stop().unwrap();
    }
}

/// 1. The reset fires the hook: once, with the part's local id and the item,
///    the pair the door's `forget` takes (`RemoveEvents(m_localID, m_itemID,
///    …)`'s shape), and the fresh `state_entry`'s second `entry` say proves
///    the reset ran and the release ran with it.
#[test]
fn a_reset_fires_the_hook_with_the_part_local_and_the_item() {
    let mut session = Session::start(RESET_SCRIPT, 0x372_0031, Some(7));
    assert!(session.start_result().is_ok(), "the start was refused");
    session.drive("d:reset");
    session.settle();
    assert_eq!(
        session.fired(),
        vec![(7, session.item)],
        "the reset did not fire the hook once with (7, item): {:?}",
        session.fired()
    );
    assert_eq!(
        session.said_count("entry"),
        2,
        "the reset did not run a fresh state_entry: {:?}",
        session.said
    );
    session.stop();
}

/// 2. A state change fires nothing: the change ran — `entry` then `quiet`,
///    the pin's StateChange shape — and the hook recording stays empty, as
///    `ReleaseScriptResources`' StateChange arm keeps the requests
///    (`LSLSystemAPI.cs` 807-838).
#[test]
fn a_state_change_fires_nothing() {
    let mut session = Session::start(STATE_SCRIPT, 0x372_0032, Some(7));
    assert!(session.start_result().is_ok(), "the start was refused");
    session.drive("d:go");
    session.settle();
    assert_eq!(
        session.said,
        ["entry".to_string(), "quiet".to_string()],
        "the state change did not run: {:?}",
        session.said
    );
    assert!(
        session.fired().is_empty(),
        "the state change fired the release hook: {:?}",
        session.fired()
    );
    session.stop();
}

/// 3. A killed script fires nothing: the kill ran — the `Killed` note, and
///    "after" never said — and the hook recording stays empty. The pin's
///    `TerminateWithError` releases no HTTP (`PhloxExecutionScheduler.cs`
///    3452-3476): a killed script's requests stay tracked, and its late
///    response still posts to its prim's siblings.
#[test]
fn a_killed_script_fires_nothing() {
    let mut session = Session::start(KILL_SCRIPT, 0x372_0033, Some(7));
    // The start's answer is not the witness here: a loaded host can stall
    // the first drive's window and park the start on the engine's
    // punishment sleep, answering a record while the kill waits for the
    // resume drive (the int-kill run's recorded shapes). The `Killed` note
    // is the kill, whichever drive met it, and the settle below pumps the
    // resume drive.
    session.settle();
    assert!(
        session.killed,
        "the kill script was not killed: said {:?}",
        session.said
    );
    assert_eq!(
        session.said,
        ["before".to_string()],
        "the killed script said past the kill: {:?}",
        session.said
    );
    assert!(
        session.fired().is_empty(),
        "the kill fired the release hook: {:?}",
        session.fired()
    );
    session.stop();
}

/// 4. A kill on a later drive fires nothing: the sleep parks the start and
///    the resume drive meets the kill, so the notes ride the held session's
///    fault close — the shared site every delivery path's fault and kill
///    notes go through. The pin releases no HTTP there either
///    (`TerminateWithError`, `PhloxExecutionScheduler.cs` 3452-3476), and
///    this is the run that guards the adjudication at that site: a release
///    wired into the fault close reddens here while the start-path kill run
///    above stays green.
#[test]
fn a_kill_on_a_later_drive_fires_nothing() {
    let mut session = Session::start(LATER_KILL_SCRIPT, 0x372_0036, Some(7));
    session.settle();
    assert!(
        !session.killed,
        "the start did not park on its sleep: said {:?}",
        session.said
    );
    assert_eq!(
        session.said,
        ["before".to_string()],
        "the parked drive said past its sleep: {:?}",
        session.said
    );
    // The frozen clock steps past the sleep's deadline and the pump resumes
    // the session; the resume drive meets the kill.
    session.now += 1_000;
    session.settle();
    assert!(
        session.killed,
        "the resume drive did not meet the kill: said {:?}",
        session.said
    );
    assert_eq!(
        session.said,
        ["before".to_string()],
        "the killed script said past the kill: {:?}",
        session.said
    );
    assert!(
        session.fired().is_empty(),
        "the later-drive kill fired the release hook: {:?}",
        session.fired()
    );
    session.stop();
}

/// 5. A session without a part local releases nothing at its reset: the
///    reset ran — the double `entry` says — and the hook stays empty, the
///    local gate rather than an unreset session. A restored session carries
///    no part local either, holding no request, its scene calls being
///    refused.
#[test]
fn a_session_without_a_part_local_releases_nothing_at_its_reset() {
    let mut session = Session::start(RESET_SCRIPT, 0x372_0034, None);
    assert!(session.start_result().is_ok(), "the start was refused");
    session.drive("d:reset");
    session.settle();
    assert_eq!(
        session.said_count("entry"),
        2,
        "the reset did not run a fresh state_entry: {:?}",
        session.said
    );
    assert!(
        session.fired().is_empty(),
        "a reset without a part local fired the hook: {:?}",
        session.fired()
    );
    session.stop();
}

/// 6. The document start's reset fires the hook too, with the same
///    `(local, item)` pair the ordinary start's does. This is the run the
///    document arm's own claim needed: `region_start_document_async` carries
///    the part local into the held session on its own plumbing, and without a
///    run here that plumbing has no witness — dropping the `local,` from the
///    document arm's `RegionHeld` literal, or the argument that feeds it,
///    leaves runs 1 to 5 green because every one of them starts through
///    `region_start_async`. The empty document refuses its read and the start
///    falls back to the fresh default state, so the double `entry` says carry
///    the same weight they do in run 1: the reset ran and the release ran
///    with it.
#[test]
fn a_document_started_reset_fires_the_hook_with_the_part_local() {
    let mut session = Session::start_document(RESET_SCRIPT, 0x372_0035, Some(9));
    assert!(
        session.start_result().is_ok(),
        "the document start was refused"
    );
    session.drive("d:reset");
    session.settle();
    assert_eq!(
        session.fired(),
        vec![(9, session.item)],
        "the document start's reset did not fire the hook once with (9, item): {:?}",
        session.fired()
    );
    assert_eq!(
        session.said_count("entry"),
        2,
        "the reset did not run a fresh state_entry: {:?}",
        session.said
    );
    session.stop();
}
