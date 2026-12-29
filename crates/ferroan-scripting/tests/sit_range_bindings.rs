// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q542's ten sit-range and stand-target bindings across the shim's request
//! side: the operand each of the ten `.cpp` fragments reads off the Lua stack,
//! the slot it puts it in, and the `SceneArgs` block the bridge receives.
//!
//! `bindings_generated.rs` holds the generated tables to the sources they are
//! generated from and says in as many words what that does not prove: "What
//! this test does not prove is that the generated code is correct C++ or Rust:
//! the conformance suite and the script-oracle recordings run every binding
//! through a real script, and those are the pass rule for the behaviour."
//! Neither of those two reaches these ten. The conformance suite runs pinned
//! LSL conformance cases and no Ferroan binding, and `sit_ranges_replay.rs` in
//! `ferroan-scene` reads `fixtures/script-oracle/sit-ranges.txt` and compares
//! its lines but runs no LSL. So before this file nothing in the workspace put
//! an operand index or an operand kind of one of the ten against a real
//! script: an `args.floats[0]` that should have been `args.vectors[0]`, a
//! `scene_float(L, 2)` that should have read `L, 1`, a link number read at the
//! slot the vector sits in, or a count the fragment never set, would have
//! passed every test there is.
//!
//! The script is Lua and not LSL for the reason `part_camera_entries.rs` gives:
//! the LSL front end compiles a call against the builtin table the engine
//! declares, so an LSL source cannot ask what a registration filled, while Lua
//! resolves `ossl.osGetLinkSitActiveRange` on the table at run time. The `ossl`
//! table is the one `register_scene(L, "ossl")` fills in `populate_say`
//! (`executor.cpp` 10603), the default-script run this file rez's into, and the
//! same run `scene_answer.rs` drives.
//!
//! One script calls all ten in the markers' own id order, each with operands no
//! other call's could be confused with — four distinct link numbers, two
//! distinct floats and two distinct vectors, none of them equal to any other —
//! and the recording bridge answers each with the one kind its marker's
//! `result` names, so the answer side is crossed as well and a fragment whose
//! id and whose result kind disagree fails here rather than at the frame's arm.
//! A call that raised — a vector read where a number sat, an operand past the
//! stack — stops the run, and the length assertion below catches the short
//! recording instead of passing it. The handlers behind the ids are proved in
//! `crates/ferroan-scene`, through `Scene::scene_call`, the frame's own
//! dispatch; what is proved here is the marshalling that reaches them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use ferroan_scripting::scene_ids::{
    SCENE_GET_LINK_SIT_ACTIVE_RANGE, SCENE_GET_LINK_STAND_TARGET, SCENE_GET_SIT_ACTIVE_RANGE,
    SCENE_GET_SIT_TARGET_POS, SCENE_GET_SIT_TARGET_ROT, SCENE_GET_STAND_TARGET,
    SCENE_SET_LINK_SIT_ACTIVE_RANGE, SCENE_SET_LINK_STAND_TARGET, SCENE_SET_SIT_ACTIVE_RANGE,
    SCENE_SET_STAND_TARGET,
};
use ferroan_scripting::{
    EngineLayout, RezError, RezRouting, SceneAnswer, SceneArgs, SceneBridge, SceneCall, SceneValue,
    ScriptThread,
};

/// The recording bridge. It keeps every call the ten raise, in the order the
/// script made them, and answers each with the one kind its marker's `result`
/// names: `void` for the four writers, `float` for the two range readers,
/// `vector` for the three position and offset readers and `rotation` for the
/// orientation. That is the ten and the match is exhaustive over them, so a
/// stale table panics rather than answering a kind the marker does not name —
/// which is how the first run of this file failed, on the tenth call, the
/// link stand-target reader left out of the vector arm and answered `Void`
/// where its marker names `vector`. The answers are figures no operand in the
/// script also is, so a value that reaches the recording from the answer side
/// rather than the request side is visible as a difference.
struct Recorder(Arc<Mutex<Vec<SceneCall>>>);

impl Recorder {
    /// The one answer the bridge gives `call`, by the kind its marker names.
    fn answer(func: i32) -> SceneAnswer {
        match func {
            SCENE_GET_SIT_TARGET_POS | SCENE_GET_STAND_TARGET | SCENE_GET_LINK_STAND_TARGET => {
                SceneAnswer::Value(SceneValue::Vector([-1.0, -2.0, -3.0]))
            }
            SCENE_GET_SIT_TARGET_ROT => {
                SceneAnswer::Value(SceneValue::Rotation([0.25, 0.0, 0.0, 0.75]))
            }
            SCENE_GET_SIT_ACTIVE_RANGE | SCENE_GET_LINK_SIT_ACTIVE_RANGE => {
                SceneAnswer::Value(SceneValue::Float(-4.5))
            }
            SCENE_SET_SIT_ACTIVE_RANGE
            | SCENE_SET_LINK_SIT_ACTIVE_RANGE
            | SCENE_SET_STAND_TARGET
            | SCENE_SET_LINK_STAND_TARGET => SceneAnswer::Value(SceneValue::Void),
            other => panic!("id {other} is not one of the ten, so this table is stale"),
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

/// The script's ten calls, in the markers' id order, and the `ll.Say` that ends
/// it. Every operand is distinct from every other: `17.75` and `12.75` are the
/// two floats, `(15, 16, 17)` and `(10, 11, 12)` the two vectors, and `2`, `3`,
/// `4` and `5` the four link numbers, so a fragment reading the wrong stack
/// slot reads a value no other call carries and the compare below says so.
const SOURCE: &[u8] = b"ossl.osGetSitTargetPos()\n\
                            ossl.osGetSitTargetRot()\n\
                            ossl.osSetSitActiveRange(17.75)\n\
                            ossl.osSetLinkSitActiveRange(2, 12.75)\n\
                            ossl.osSetStandTarget(vector(15, 16, 17))\n\
                            ossl.osSetLinkStandTarget(3, vector(10, 11, 12))\n\
                            ossl.osGetSitActiveRange()\n\
                            ossl.osGetLinkSitActiveRange(4)\n\
                            ossl.osGetStandTarget()\n\
                            ossl.osGetLinkStandTarget(5)\n\
                            ll.Say(0, \"ten\")";

/// The line the run says, and the only one it may say.
const SAID: &str = "ten";

/// The id and the argument block each of the ten should reach the bridge with,
/// in the markers' own id order. The floats and the vector components are the
/// operands the script above passes and are exact in binary32, so the compare
/// is an equality and not a tolerance.
fn expected() -> Vec<(i32, SceneArgs)> {
    fn args(ints: Vec<i32>, floats: Vec<f32>, vectors: Vec<[f32; 3]>) -> SceneArgs {
        SceneArgs {
            ints,
            floats,
            vectors,
            ..SceneArgs::default()
        }
    }
    vec![
        (SCENE_GET_SIT_TARGET_POS, args(vec![], vec![], vec![])),
        (SCENE_GET_SIT_TARGET_ROT, args(vec![], vec![], vec![])),
        (
            SCENE_SET_SIT_ACTIVE_RANGE,
            args(vec![], vec![17.75], vec![]),
        ),
        (
            SCENE_SET_LINK_SIT_ACTIVE_RANGE,
            args(vec![2], vec![12.75], vec![]),
        ),
        (
            SCENE_SET_STAND_TARGET,
            args(vec![], vec![], vec![[15.0, 16.0, 17.0]]),
        ),
        (
            SCENE_SET_LINK_STAND_TARGET,
            args(vec![3], vec![], vec![[10.0, 11.0, 12.0]]),
        ),
        (SCENE_GET_SIT_ACTIVE_RANGE, args(vec![], vec![], vec![])),
        (
            SCENE_GET_LINK_SIT_ACTIVE_RANGE,
            args(vec![4], vec![], vec![]),
        ),
        (SCENE_GET_STAND_TARGET, args(vec![], vec![], vec![])),
        (SCENE_GET_LINK_STAND_TARGET, args(vec![5], vec![], vec![])),
    ]
}

#[test]
fn the_ten_sit_range_bindings_reach_the_bridge_with_the_operands_their_fragments_read() {
    let sink: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(Arc::new(Recorder(Arc::clone(&sink))))
        .expect("the bridge installs");

    let (tx, rx) = std::sync::mpsc::channel();
    worker
        .rez_script(
            542,
            SOURCE,
            false,
            RezRouting {
                object: 54200,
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
        .recv_timeout(Duration::from_secs(30))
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
        "the script raised ten calls and the bridge kept {}, so one of the ten \
         stopped the run at the shim: {:?}",
        calls.len(),
        calls.iter().map(|call| call.func).collect::<Vec<_>>()
    );

    // One owner for all ten: the part the rezzed script belongs to, carried
    // the same way on every call. Which variant it is is the frame's to
    // resolve and not this file's, so the assertion is that the ten agree and
    // not what they agree on.
    let owners: Vec<_> = calls.iter().map(|call| call.owner).collect();
    assert!(
        owners.windows(2).all(|pair| pair[0] == pair[1]),
        "the ten calls did not carry one owner: {owners:?}"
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
