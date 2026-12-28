// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q520's seven sun bindings across the shim's own edges: the operand each of
//! the seven `.cpp` fragments reads off the Lua stack, the slot it puts it in,
//! the `SceneArgs` block the bridge receives, and — for the two markers that
//! carry no `gate=` key — the master switch's stop in front of all of it.
//!
//! `bindings_generated.rs` holds the generated tables to the sources they are
//! generated from and says in as many words what that does not prove: "What
//! this test does not prove is that the generated code is correct C++ or Rust:
//! the conformance suite and the script-oracle recordings run every binding
//! through a real script, and those are the pass rule for the behaviour."
//! Neither of those two reaches these seven. The conformance suite runs pinned
//! LSL conformance cases and no Ferroan binding, and the row's recording set
//! `sun-settings` exists but stops at the frame's door: the replay in
//! `ferroan-scene` posts each call straight to the frame's dispatch, runs no
//! script, and hand-builds the argument block, so an `args.floats[0]` that
//! should have been another slot, a `scene_int(L, 2, args, 1)` that should
//! have read `L, 1`, or a `float_count` left at zero — the hazard this row's
//! own entry names, because the field exists on the C++ block and not on the
//! Rust mirror and a marker that leaves it there "drops the value silently" —
//! would have passed every test there is.
//! The first test here is the Q542 shape (`sit_range_bindings.rs`) turned on
//! the seven: the script is Lua and not LSL for the reason that file gives,
//! one script calls all seven in the markers' id order, each with operands no
//! other call's could be confused with — four distinct floats, three distinct
//! integers and four distinct parameter names, none equal to any other and none
//! equal to the answer the bridge gives — and the recording bridge keeps every
//! `SceneCall` the fragments raise and answers each with the one kind its
//! marker's `result` names, so the answer side is crossed as well. A call that
//! raised — a number read where a string sat, an operand past the stack — stops
//! the run, and the length assertion below catches the short recording instead
//! of passing it.
//!
//! The second test is the shape `numeric.rs`'s perlin switch-off run carries,
//! on the two bare markers: with the master switch off, the generated arm stops
//! `osGetCurrentSunHour` and `osGetSunParam` with the switch's own text
//! (`OsslGate.cs` 115-119) before either call reaches the bridge, and the
//! positive control at the end proves the bridge is wired on that path — the
//! empty recording above is the switch's doing and not a wire that never
//! connects. The five `gate=handler` names are the frame's to stop and answer,
//! and the replay in `ferroan-scene` witnesses that; what is proved here is the
//! marshalling that reaches them and the stop that keeps a bare name's call off
//! the bridge.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use ferroan_config::Config;
use ferroan_scripting::scene_ids::{
    SCENE_GET_CURRENT_SUN_HOUR, SCENE_GET_SUN_PARAM, SCENE_SET_ESTATE_SUN_SETTINGS,
    SCENE_SET_REGION_SUN_SETTINGS, SCENE_SET_SUN_PARAM, SCENE_SUN_GET_PARAM, SCENE_SUN_SET_PARAM,
};
use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, OsslGate, RegionNote, RegionSink, RezError, RezRouting,
    SceneAnswer, SceneArgs, SceneBridge, SceneCall, SceneValue, ScheduleError, ScriptThread,
    StartRouting,
};
use uuid::Uuid;

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The pause that ends a start's note drain.
const SETTLE: Duration = Duration::from_millis(500);

/// The recording bridge. It keeps every call the seven raise, in the order the
/// script made them, and answers each with the one kind its marker's `result`
/// names: `float` for the three readers and `void` for the four writers. That
/// is the seven and the match is exhaustive over them, so a stale table panics
/// rather than answering a kind the marker does not name. The answer is a
/// figure no operand in the script also is, so a value that reaches the
/// recording from the answer side rather than the request side is visible as a
/// difference.
struct Recorder(Arc<Mutex<Vec<SceneCall>>>);

impl Recorder {
    /// The one answer the bridge gives `call`, by the kind its marker names.
    fn answer(func: i32) -> SceneAnswer {
        match func {
            SCENE_GET_CURRENT_SUN_HOUR | SCENE_GET_SUN_PARAM | SCENE_SUN_GET_PARAM => {
                SceneAnswer::Value(SceneValue::Float(-7.25))
            }
            SCENE_SET_ESTATE_SUN_SETTINGS
            | SCENE_SET_REGION_SUN_SETTINGS
            | SCENE_SET_SUN_PARAM
            | SCENE_SUN_SET_PARAM => SceneAnswer::Value(SceneValue::Void),
            other => panic!("id {other} is not one of the seven, so this table is stale"),
        }
    }
}

impl SceneBridge for Recorder {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let answer = Self::answer(call.func);
        self.0
            .lock()
            .expect("the recorder's mutex is not poisoned")
            .push(call);
        answer
    }
}

/// The script's seven calls, in the markers' id order, and the `ll.Say` that
/// ends it. Every operand is distinct from every other: `13.5`, `14.5`, `15.5`
/// and `16.5` the four floats, `21`, `22` and `23` the three integers, and the
/// four parameter names below, so a fragment reading the wrong stack slot reads
/// a value no other call carries and the compare below says so.
const SOURCE: &[u8] = b"ossl.osGetCurrentSunHour()\n\
                            ossl.osGetSunParam(\"day_length\")\n\
                            ossl.osSetEstateSunSettings(21, 13.5)\n\
                            ossl.osSetRegionSunSettings(22, 23, 14.5)\n\
                            ossl.osSetSunParam(\"year_length\", 15.5)\n\
                            ossl.osSunGetParam(\"day_night_offset\")\n\
                            ossl.osSunSetParam(\"update_interval\", 16.5)\n\
                            ll.Say(0, \"seven\")";

/// The line the run says, and the only one it may say.
const SAID: &str = "seven";

/// The id and the argument block each of the seven should reach the bridge
/// with, in the markers' own id order. The floats are the operands the script
/// above passes and are exact in binary32, so the compare is an equality and
/// not a tolerance. The texts are the parameter names the fragments copy into
/// the block's text slots.
fn expected() -> Vec<(i32, SceneArgs)> {
    fn args(texts: Vec<Vec<u8>>, ints: Vec<i32>, floats: Vec<f32>) -> SceneArgs {
        SceneArgs {
            texts,
            ints,
            floats,
            ..SceneArgs::default()
        }
    }
    vec![
        (SCENE_GET_CURRENT_SUN_HOUR, args(vec![], vec![], vec![])),
        (
            SCENE_GET_SUN_PARAM,
            args(vec![b"day_length".to_vec()], vec![], vec![]),
        ),
        (
            SCENE_SET_ESTATE_SUN_SETTINGS,
            args(vec![], vec![21], vec![13.5]),
        ),
        (
            SCENE_SET_REGION_SUN_SETTINGS,
            args(vec![], vec![22, 23], vec![14.5]),
        ),
        (
            SCENE_SET_SUN_PARAM,
            args(vec![b"year_length".to_vec()], vec![], vec![15.5]),
        ),
        (
            SCENE_SUN_GET_PARAM,
            args(vec![b"day_night_offset".to_vec()], vec![], vec![]),
        ),
        (
            SCENE_SUN_SET_PARAM,
            args(vec![b"update_interval".to_vec()], vec![], vec![16.5]),
        ),
    ]
}

#[test]
fn the_seven_sun_bindings_reach_the_bridge_with_the_operands_their_fragments_read() {
    let sink: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(Arc::new(Recorder(Arc::clone(&sink))))
        .expect("the bridge installs");

    let (tx, rx) = mpsc::channel();
    worker
        .rez_script(
            520,
            SOURCE,
            false,
            RezRouting {
                object: 52000,
                flags: 0,
                layout: EngineLayout::new("InWorldz.Phlox"),
            },
            |_say| {},
            move |result: Result<_, RezError>| {
                let _ = tx.send(result);
            },
        )
        .expect("the rez is accepted");
    let say = rx
        .recv_timeout(WAIT)
        .expect("the rez answered")
        .unwrap_or_else(|error| panic!("the script did not run clean: {error:?}"));
    assert_eq!(
        String::from_utf8_lossy(&say.message),
        SAID,
        "the run did not reach its own last line, so a call raised before it"
    );
    worker.stop().expect("the thread stops");

    let calls = sink.lock().expect("the recorder is not poisoned").clone();
    let want = expected();
    assert_eq!(
        calls.len(),
        want.len(),
        "the script raised seven calls and the bridge kept {}, so one of the \
         seven stopped the run at the shim: {:?}",
        calls.len(),
        calls.iter().map(|call| call.func).collect::<Vec<_>>()
    );

    // One owner for all seven: the part the rezzed script belongs to, carried
    // the same way on every call. Which variant it is is the frame's to
    // resolve and not this file's, so the assertion is that the seven agree
    // and not what they agree on.
    let owners: Vec<_> = calls.iter().map(|call| call.owner).collect();
    assert!(
        owners.windows(2).all(|pair| pair[0] == pair[1]),
        "the seven calls did not carry one owner: {owners:?}"
    );

    for (index, (want_func, want_args)) in want.iter().enumerate() {
        let call = &calls[index];
        assert_eq!(
            call.func, *want_func,
            "call {index} reached the bridge as id {}, not the id of the name \
             the script called",
            call.func
        );
        assert_eq!(
            call.args, *want_args,
            "call {index} (id {want_func}) reached the bridge with {:?}, not \
             the operands its fragment reads",
            call.args
        );
    }
}

/// The two scripts the switch-off test drives, one per bare name: the call is
/// the script's only statement, so a stop is the switch's and nothing said
/// precedes it.
const HOUR_SOURCE: &[u8] =
    b"default\n{\n    state_entry()\n    {\n        llSay(0, (string)osGetCurrentSunHour());\n    }\n}\n";
const PARAM_SOURCE: &[u8] =
    b"default\n{\n    state_entry()\n    {\n        llSay(0, (string)osGetSunParam(\"day_length\"));\n    }\n}\n";

/// The pin's master-switch text, verbatim (`OsslGate.cs` 115-119).
const DENIAL: &str = "OSSL Permission Error: All unsafe OSSL funtions disabled";

/// A gate from ini text, shared the way the region frame shares it: the
/// script thread holds an `Arc` of the same gate the frame installed.
fn gate(ini: &str) -> Arc<OsslGate> {
    Arc::new(
        OsslGate::new(&Config::parse(ini).expect("the [OSSL] text parses"))
            .expect("the gate reads"),
    )
}

/// The routing a region-start test hands the script thread: no stored choice,
/// on a region with the shipped ini's layout (Phlox the default, both engines
/// loaded, no saved state). Neither source carries a `//YEngine:` header, so
/// the routing selects nothing and the start stays on Phlox.
fn test_routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The notes one region start leaves, until the sink is quiet.
fn notes(rx: &mpsc::Receiver<RegionNote>) -> Vec<RegionNote> {
    let mut out = Vec::new();
    let mut wait = WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        out.push(note);
        wait = SETTLE;
    }
    out
}

fn start(
    worker: &ScriptThread,
    item: u128,
    asset: Uuid,
    source: &[u8],
) -> (Result<(), ScheduleError>, Vec<RegionNote>) {
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let result = worker
        .region_start(
            Uuid::from_u128(item),
            asset,
            source,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .map(|_| ());
    (result, notes(&rx))
}

#[test]
fn the_master_switch_stops_the_two_bare_names_before_the_bridge() {
    let sink: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(Arc::new(Recorder(Arc::clone(&sink))))
        .expect("the bridge installs");
    worker
        .set_ossl_gate(gate("[OSSL]\nAllowOSFunctions = false\n"))
        .expect("the switch goes off");

    let asset = Uuid::from_u128(0x5200_00aa);
    for (name, source, item) in [
        ("osGetCurrentSunHour", HOUR_SOURCE, 0x5200_0001u128),
        ("osGetSunParam", PARAM_SOURCE, 0x5200_0002),
    ] {
        let (result, said) = start(&worker, item, asset, source);
        assert_eq!(
            result,
            Err(ScheduleError::Engine(DENIAL.to_owned())),
            "the {name} call did not stop with the master switch's text"
        );
        assert!(
            matches!(said.last(), Some(RegionNote::Killed { message }) if message == DENIAL),
            "the {name} run's last note is not the switch's stop: {said:?}"
        );
    }
    assert!(
        sink.lock()
            .expect("the recorder is not poisoned")
            .is_empty(),
        "the switch let a call reach the bridge: the stop is not in front"
    );

    // The positive control: with the switch back on, the same thread's next
    // start answers and the call reaches the bridge, so the empty recording
    // above is the switch's doing and not a bridge this path never wires.
    worker
        .set_ossl_gate(gate("[OSSL]\nAllowOSFunctions = true\n"))
        .expect("the switch goes back on");
    let (result, _) = start(&worker, 0x5200_0003, asset, HOUR_SOURCE);
    result.expect("the start answers with the switch on");
    let calls = sink.lock().expect("the recorder is not poisoned").clone();
    assert_eq!(
        calls.len(),
        1,
        "the answered call did not reach the bridge: {calls:?}"
    );
    assert_eq!(calls[0].func, SCENE_GET_CURRENT_SUN_HOUR);
    worker.stop().expect("the thread stops");
}
