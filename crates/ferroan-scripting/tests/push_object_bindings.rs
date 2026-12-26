// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q468's `llPushObject` at the scene boundary: the four arguments cross as
//! the marker's `kvvi` names them — the id's canonical text, the impulse and
//! the `ang_impulse` in the engine's two vector slots, in the order the pin's
//! shim pops them (`SyscallShim.cs` 2748-2757: `local` first, then
//! `ang_impulse`, then `impulse`, then `id` — so vector slot 0 is the
//! impulse and slot 1 the angular one the body never reads), and the `local`
//! flag as the one integer.
//!
//! The two vectors are the reason the test exists in this shape: a binding
//! that filled both slots from one stack index, or filled them the other way
//! round, would still carry two vectors and still push — the pin's own body
//! ignores the second, so nothing downstream of the boundary would notice.
//! The capture reads the bits, and the two literals below are distinguishable
//! enough that a swap or a duplicate fails here.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use ferroan_scripting::scene_ids::SCENE_PUSH_OBJECT;
use ferroan_scripting::{
    EngineLayout, RezError, RezRouting, SceneAnswer, SceneBridge, SceneCall, SceneValue,
    ScriptThread,
};

/// The id the script passes, as the engine's canonical text renders it — the
/// form `UUID.ToString()` writes and the pin's body parses back (6590).
const TARGET_KEY: &[u8] = b"00000000-0000-0000-0000-0000468000fe";

/// The script makes the one scene call the bridge captures and then says the
/// one line. Every literal is exactly representable as an `f32`, so the
/// capture compares bits, not tolerances.
const PUSH_SOURCE: &[u8] = b"default
{
    state_entry()
    {
        llPushObject((key)\"00000000-0000-0000-0000-0000468000fe\",
            <3.0, 1.0, -2.5>, <0.0, 0.0, 5.0>, 1);
        llSay(0, \"push crossed\");
    }
}
";

/// The bridge captures every call it is handed and answers the void the
/// marker names — the only answer the generated arm admits for this binding.
struct CapturingBridge {
    calls: Mutex<Vec<SceneCall>>,
}

impl SceneBridge for CapturingBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        self.calls
            .lock()
            .expect("the capture does not poison")
            .push(call);
        SceneAnswer::Value(SceneValue::Void)
    }
}

#[test]
fn ll_push_object_crosses_its_id_impulse_and_local_to_the_scene_call() {
    let bridge = Arc::new(CapturingBridge {
        calls: Mutex::new(Vec::new()),
    });
    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(bridge.clone())
        .expect("the bridge installs");

    let (tx, rx) = mpsc::channel();
    worker
        .rez_script(
            468,
            PUSH_SOURCE,
            true,
            RezRouting {
                object: 4680,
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
        "push crossed",
        "the script did not reach its say"
    );

    let calls = bridge.calls.lock().expect("the capture does not poison");
    assert_eq!(calls.len(), 1, "the script makes exactly one scene call");
    let call = &calls[0];
    assert_eq!(call.func, SCENE_PUSH_OBJECT);
    assert_eq!(call.args.texts.len(), 1, "the id argument is one text");
    assert_eq!(
        call.args.texts[0].as_slice(),
        TARGET_KEY,
        "the id argument is not its exact canonical text"
    );
    assert_eq!(
        call.args.vectors.len(),
        2,
        "the two vectors are the impulse and the unread angular one"
    );
    assert_eq!(
        call.args.vectors[0],
        [3.0, 1.0, -2.5],
        "vector slot 0 is not the impulse the pin's shim pops third"
    );
    assert_eq!(
        call.args.vectors[1],
        [0.0, 0.0, 5.0],
        "vector slot 1 is not the angular impulse the pin's shim pops second"
    );
    assert_eq!(call.args.ints.len(), 1, "the local flag is one integer");
    assert_eq!(
        call.args.ints[0], 1,
        "the integer is not the local flag the pin's shim pops first"
    );
    assert!(call.args.floats.is_empty(), "the marker carries no float");
    assert!(call.args.lists.is_empty(), "the marker carries no list");
    worker.stop().expect("the thread stops");
}
