// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q245's review fix, re-homed onto the listen manager by Q366: the
//! registration past the per-script cap is refused with the pin's -1 and no
//! script error, the session's count stops at the cap, and the refusal is the
//! pin's.
//!
//! The pin's `llListen` hands the registration to the listen manager and
//! returns what `Add` answers (`LSLSystemAPI.cs` 5324-5353); `Add` refuses
//! the listen past `MaxListensPerScript` with -1 and no script error, before
//! the handle scan, so a refused call consumes no handle
//! (`PhloxListenManager.cs` 255-261, 272-276), and the code default of that
//! cap is 65 (`PhloxListenManager.cs` 110-113, `DefaultMaxListensPerScript`;
//! the shipped ini's 64 is a later config read, and Ferroan's
//! `ListenLimits::default()` carries the same code default today).
//!
//! Ferroan's seam (`executor.cpp`'s `ll_listen`, the P4.6 counting binding
//! Q245's reset zeroes on a state change or a reset) counted without bound:
//! a looping script drove the session's signed `active_listens` past its
//! domain — overflow is undefined behaviour — and the count diverged from
//! the pin's refused-past-cap behaviour. Q245's review fix capped that seam
//! at 65 with the pin's -1 and the refusal's readout.
//!
//! Q366 (P4.F3.3) retired the seam with the four generated listen bindings,
//! which answer from the region frame's own `ListenManager` on the frame's
//! thread (D39), so the cap, the -1 and the readout are the manager's now and
//! the session's count follows the answers: `ferroan_session_listen_armed`
//! counts the registrations the manager answered with a positive handle, and
//! the -1 a cap, a text bound or a refused pattern answers counts for
//! nothing. This run installs a bridge over a real [`ListenManager`] for the
//! reason `tests/timer_run.rs` carries one — a run with no frame has its
//! `llListen` refused at the scene call — and reads the cap through it, so
//! the refusal is the manager's and not a stand-in's.
//!
//! This test runs a script that arms 70 listens in one `state_entry` on the
//! script thread's bound engine and reads back what the script itself tallied
//! — every call's answer as its own count, the first and last handle, and the
//! session's live listen count — beside the five refusals' readouts under
//! `script.listen-per-script`, the id the manager's own refusals report. A
//! manager without the cap answers "armed 70 refused 0" and moves no counter;
//! one at 64 answers "armed 64 refused 6"; an off-by-one bound answers
//! "armed 66 refused 4". The recording of the pin's refused 65th listen
//! (`fixtures/script-oracle/listens.txt`, P4.19c) is the manager's at the
//! shipped 64; this is the manager's at the code default 65, the same rule the
//! pin runs with no ini.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, ListenLimits, ListenManager, RegionNote, RegionSink,
    SceneAnswer, SceneBridge, SceneCall, SceneOwner, SceneValue, ScriptThread, StartRouting,
    scene_ids::SCENE_LISTEN,
};
use uuid::Uuid;

/// The cap the manager stops at, from the crate's own constant (the pin's
/// `DefaultMaxListensPerScript`). P4.6's seam carried a `LISTEN_PER_SCRIPT_CAP`
/// of its own beside it and Q366 retired the seam, so the manager's constant
/// is the only one left; the runtime assertions below are what tie this run to
/// it.
const LISTEN_CAP: i64 = ferroan_scripting::DEFAULT_MAX_LISTENS_PER_SCRIPT;

const _: () = assert!(
    LISTEN_CAP == 65,
    "the per-script listen cap moved off the manager's DEFAULT_MAX_LISTENS_PER_SCRIPT"
);

/// The frozen clock the session starts under, as the reset run freezes it.
const T0: u64 = 5_000;

/// The calls the script arms: five past the cap of 65.
const CALLS: i32 = 70;

/// The readouts of one limit id, counted from the diag metrics. Only this
/// test runs in this binary, and only the manager's refusal raises
/// `script.listen-per-script` here, so the delta over its own run is sound
/// with cargo's test threads — the same reasoning `tests/numeric.rs`'s
/// `refuse_hits` carries for `script.perlin-octaves`.
fn refuse_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// The script's own tally of its 70 `llListen` calls: every answer counted
/// as it arrives, the first and last handle kept, and the summary said on
/// channel 0 where the read-back can see it.
///
/// The name varies per call, and it has to. The pin's `Add` hands back the
/// handle of an active listen whose channel, host, key, regex bitfield, name
/// and message all match *before* it reaches the cap
/// (`PhloxListenManager.cs` 244-261 at Pin10 `7dbaf74dd6`), so 70 calls with
/// one set of filters arm one listen and answer 1 seventy times. P4.6's seam
/// counted a handle per call and never reused, which is how this script came
/// to read 70 identical calls; with the seam retired the calls have to be
/// distinct to reach the cap at all. The reuse ordering itself is
/// `src/listens.rs`'s own cases, and this run reads the cap.
const SCRIPT: &str = r#"
integer armed;
integer refused;
integer first;
integer last;
default {
    state_entry() {
        integer i;
        integer h;
        for (i = 0; i < CALLS; i++) {
            h = llListen(7, "n" + (string)i, NULL_KEY, "");
            if (h < 0) {
                refused = refused + 1;
            } else {
                armed = armed + 1;
                if (first == 0) {
                    first = h;
                }
                last = h;
            }
        }
        llSay(0, "armed " + (string)armed + " refused " + (string)refused + " first " + (string)first + " last " + (string)last);
    }
}
"#;

/// The routing these starts carry, as the reset run's: no stored choice, on a
/// region with the shipped ini's layout. The script carries no `//YEngine:`
/// header, so the routing never decides anything here.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The scene-call bridge this run's `llListen` rides (Q366). The region frame
/// installs one at startup and every scene call runs through it (Q432c); a run
/// with no frame installs one of its own, and without one the generated
/// binding's `scene_invoke` is refused with "scene call without a host" and the
/// script faults where the pin's answered. P4.6 (Q240) stood an `llListen` seam
/// beside the timer binding that counted the session's handles, Q245 capped it,
/// and Q366 retired it with the four generated bindings; this bridge answers
/// from a real [`ListenManager`] — the manager the frame's own handlers own and
/// the one whose cap this test is about — so the call stays on the real path
/// and the refusal, the handles and the readout are the manager's. It answers
/// `llListen` alone: the script arms no other scene call, and anything else
/// arriving is refused rather than answered from nowhere.
struct ListenBridge(Mutex<ListenManager>);

impl ListenBridge {
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(
            ListenManager::new(ListenLimits::default()),
        )))
    }
}

impl SceneBridge for ListenBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let mut listens = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (Some(item), Some(channel)) = (call.item, call.args.ints.first()) else {
            return SceneAnswer::Failed("llListen arrived without its item or its channel".into());
        };
        if call.func != SCENE_LISTEN || call.args.texts.len() != 3 {
            return SceneAnswer::Failed("a run with no frame answers only llListen".into());
        }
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

/// The manager answers the listen past the per-script cap with the pin's -1
/// and no script error, the session's count stops at the cap, and the handles
/// run 1 up to the cap the way the pin's scan does.
#[test]
fn the_listen_manager_refuses_past_the_cap_and_the_count_stops_there() {
    let source = SCRIPT.replace("CALLS", &CALLS.to_string());
    let thread = ScriptThread::start().unwrap();
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let item = Uuid::from_u128(0x0245_0000_0000_0000_0000_0000_0000_00c5);
    let asset = Uuid::from_u128(item.as_u128().wrapping_add(0x0090_0000));
    let hits_before = refuse_hits(ferroan_diag::SCRIPT_LISTEN_PER_SCRIPT);
    thread.set_region_clock(Some(T0)).unwrap();
    thread.set_scene_bridge(ListenBridge::new()).unwrap();
    thread
        .region_start(
            item,
            asset,
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
        )
        .unwrap();
    // The drain waits for the completion note itself. One pass over a quiet
    // channel is not a synchronization point here: the script's 70-call
    // handler can be preempted mid-drive under load, and the completing
    // drive hands its say and its ran note over microseconds apart, so a
    // single pass can catch the one and miss the other. Each round pumps —
    // a command round trip on the script thread, which runs the queued
    // resumes and must converge, a capped drain leaving the comparison
    // resting on a half-run session — and drains again until the trace
    // holds the completion or the bound expires.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut said: Vec<String> = Vec::new();
    let mut events: Vec<String> = Vec::new();
    loop {
        while let Ok(note) = rx.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        assert_eq!(
                            say.channel,
                            0,
                            "the script said off channel 0: {}",
                            String::from_utf8_lossy(&say.message)
                        );
                        said.push(String::from_utf8(say.message).expect("the says are text"));
                    }
                }
                RegionNote::Ran(ran) => {
                    for (event, ran_ok) in ran {
                        events.push(format!(
                            "{event} {}",
                            if ran_ok { "ran" } else { "dropped" }
                        ));
                    }
                }
                other => panic!("the session handed {other:?}"),
            }
        }
        if events.iter().any(|event| event == "STATE_ENTRY ran") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the handler never completed within the bound: said {said:?}, events {events:?}"
        );
        let report = thread.set_region_clock(Some(T0)).unwrap();
        assert!(
            !report.capped,
            "the drain hit a cap after {} passes and {} drives",
            report.passes, report.drives
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let state = thread
        .session_state(item)
        .unwrap()
        .expect("the session is held");
    // The script's own tally: the 65 calls up to the cap answered with the
    // handles 1 to 65 — the pin numbers its listens from 1, 0 never being a
    // handle (PhloxListenManager.cs 272-276) — and the five past the cap
    // answered with -1 and no script error, which is why the tally ran at
    // all instead of the script faulting.
    assert_eq!(
        said,
        vec!["armed 65 refused 5 first 1 last 65".to_string()],
        "the script's tally of the 70 llListen calls"
    );
    // The session's live count stopped at the cap: a looping script cannot
    // grow it past the cap, which is the bound the review fix adds.
    assert_eq!(
        state.listens, 65,
        "the session's listen count did not stop at the cap"
    );
    // The handler ran to completion: the -1 refusals raised no script error,
    // as the pin's carry (the manager answers -1 and no script error, so the
    // script keeps running with the value in hand).
    assert_eq!(
        events,
        vec!["STATE_ENTRY ran".to_string()],
        "the handler did not complete"
    );
    // The five refusals each report under the manager's own limit id: the
    // counter moves by exactly the refused calls, and the rendered readout
    // carries the cap, the count the refused listen would have made and the
    // route — the promise docs/LIMITS.md's row makes for this id, asserted
    // in the shape tests/numeric.rs's octave bound asserts its own, so a
    // refusal that moved no counter, or one that reported the cap in place
    // of the count, fails here.
    assert_eq!(
        refuse_hits(ferroan_diag::SCRIPT_LISTEN_PER_SCRIPT),
        hits_before + 5,
        "each of the five refused listens should report one hit under script.listen-per-script"
    );
    let report = ferroan_diag::render();
    assert!(
        report.contains(
            "limit script.listen-per-script hard refuse configured=65 observed=66 route=script listen"
        ),
        "the refusal's readout should carry the cap and the count: {report}"
    );
}
