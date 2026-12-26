// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q479's six sit-target bindings on the real execution path: one LSL script
//! rez'd through the engine with a capturing bridge installed, the shape
//! Q496's `scene_key_text.rs` and Q505's `scene_answer.rs` carry. The replay
//! (`crates/ferroan-scene/src/frame/tests/sit_target_replay.rs`) fills
//! `SceneArgs` the way the markers' `args` letters fill them, so it mirrors
//! the markers; what this drives is the path the markers generate — the
//! engine's own type checks at the stack positions the C++ readers name, the
//! generated per-kind count checks against the marker's `args`, the decode
//! into `SceneArgs`, and the kind admission against the marker's `result` —
//! with the script's literals as the only source of the expected figures. A
//! marker whose letters, a reader's stack position or a result kind were
//! wrong fails the run here instead of passing by being restated.
//!
//! The signatures the script is written against are the pin's and the
//! engine's: `LSLSystemAPI.cs` at Pin10 `7dbaf74dd6` — `llSitTarget`
//! 4038-4042 (`vector`, `rotation`, void), `llLinkSitTarget` 4096-4101
//! (`integer`, `vector`, `rotation`, void), `llAvatarOnSitTarget` 4069-4074
//! (nothing, `key`), `llAvatarOnLinkSitTarget` 4103-4112 (`integer`, `key`),
//! `llUnSit` 4075-4095 (`key`, void) and `llSitOnLink` 21196-21252 (`key`,
//! `integer`, integer), declared by the engine at builtins.txt 478, 263, 18,
//! 17, 513 and 477 of secondlife/slua `a02d459`. What the bridge answers
//! stands in for the frame's answer — the handlers behind it are the
//! replay's — and each answer is the kind the pin's body gives and the
//! marker names: void for the three writers, a key for the two readers and an
//! integer for `llSitOnLink`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use ferroan_scripting::scene_ids::{
    SCENE_AVATAR_ON_LINK_SIT_TARGET, SCENE_AVATAR_ON_SIT_TARGET, SCENE_LINK_SIT_TARGET,
    SCENE_SIT_ON_LINK, SCENE_SIT_TARGET, SCENE_UN_SIT,
};
use ferroan_scripting::{
    EngineLayout, RezError, RezRouting, SceneAnswer, SceneArgs, SceneBridge, SceneCall, SceneOwner,
    SceneValue, ScriptThread,
};

/// The rezzed script's part, the local id every captured call's owner must
/// carry, and the script's own id in the rez count.
const OBJECT: u64 = 4790;
const SCRIPT_ID: u64 = 479;

/// The two keys the script passes, each a distinct UUID text so a crossed
/// slot is readable from the failure alone, and the two distinct keys the
/// bridge answers the readers with.
const SIT_KEY: &[u8] = b"00000000-0000-0000-0000-000000000123";
const LINK_KEY: &[u8] = b"00000000-0000-0000-0000-000000000456";
const ANSWERED_KEY_A: &[u8] = b"11111111-2222-3333-4444-555555555555";
const ANSWERED_KEY_B: &[u8] = b"66666666-7777-8888-9999-aaaaaaaaaaaa";

/// The integer the bridge answers `llSitOnLink` with — the pin's
/// `XP_ERROR_NOT_EXPERIENCE`, the code the handler gives a script no
/// experience was bound to.
const ANSWERED_INT: i32 = -3;

/// One LSL script calling all six in the row's order, each with literals no
/// other argument carries, and saying the three answers the bridge gives
/// back. Every numeric literal is a power-of-two fraction, so the f32 the
/// argument block holds is the literal exactly and the assertions compare
/// the values, not printed text; the two integers and the two keys are
/// distinct from every other argument's, so a swapped stack position or a
/// crossed slot changes what a slot holds.
const SOURCE: &[u8] = b"default
{
    state_entry()
    {
        llSitTarget(<0.5, -1.25, 3.75>, <0.5, 0.25, 0.125, 0.0625>);
        llLinkSitTarget(3, <2.5, 0.125, -0.5>, <1.5, -0.5, 0.25, 0.125>);
        key sitter = llAvatarOnSitTarget();
        key link_sitter = llAvatarOnLinkSitTarget(7);
        llUnSit((key)\"00000000-0000-0000-0000-000000000123\");
        integer code = llSitOnLink((key)\"00000000-0000-0000-0000-000000000456\", 2);
        llSay(0, \"a=\" + (string)sitter + \"|b=\" + (string)link_sitter + \"|r=\" + (string)code);
    }
}
";

/// The bridge captures every call it is handed and answers each in the kind
/// the pin's body gives and the marker names: the two readers their distinct
/// keys, `llSitOnLink` the integer, and everything else — the row's three
/// writers — nothing, as their bodies answer.
struct SitBridge {
    calls: Mutex<Vec<SceneCall>>,
}

impl SceneBridge for SitBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let answer = match call.func {
            SCENE_AVATAR_ON_SIT_TARGET => {
                SceneAnswer::Value(SceneValue::Key(ANSWERED_KEY_A.to_vec()))
            }
            SCENE_AVATAR_ON_LINK_SIT_TARGET => {
                SceneAnswer::Value(SceneValue::Key(ANSWERED_KEY_B.to_vec()))
            }
            SCENE_SIT_ON_LINK => SceneAnswer::Value(SceneValue::Int(ANSWERED_INT)),
            _ => SceneAnswer::Value(SceneValue::Void),
        };
        self.calls
            .lock()
            .expect("the capture does not poison")
            .push(call);
        answer
    }
}

/// The six calls cross in the script's order, each carrying the part the rez
/// named, and each call's whole argument block is exactly what its marker's
/// letters and the C++ reader's stack positions put there: the offset in the
/// vector slot and the rotation in the rotation slot for `llSitTarget`; the
/// link number, the offset and the rotation for `llLinkSitTarget`; nothing at
/// all for `llAvatarOnSitTarget`; the link number for
/// `llAvatarOnLinkSitTarget`; the key's exact canonical text for `llUnSit`;
/// the key's text and the link number for `llSitOnLink`. The one say carries
/// the three answers back as the script reads them — the two keys as the
/// canonical texts the bridge answered, compressed to the engine's key and
/// rendered back by the script's own `(string)` cast, and the integer as its
/// decimal.
#[test]
fn the_six_calls_cross_the_boundary_in_their_markers_slots() {
    let bridge = Arc::new(SitBridge {
        calls: Mutex::new(Vec::new()),
    });
    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(bridge.clone())
        .expect("the bridge installs");

    let (tx, rx) = mpsc::channel();
    worker
        .rez_script(
            SCRIPT_ID,
            SOURCE,
            true,
            RezRouting {
                object: OBJECT,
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
        .recv_timeout(Duration::from_secs(60))
        .expect("the rez answered")
        .unwrap_or_else(|error| panic!("the script did not run clean: {error:?}"));

    let want = format!(
        "a={}|b={}|r={}",
        String::from_utf8_lossy(ANSWERED_KEY_A),
        String::from_utf8_lossy(ANSWERED_KEY_B),
        ANSWERED_INT
    );
    assert_eq!(
        String::from_utf8_lossy(&say.message),
        want,
        "the script did not read the three answers back as its markers name them"
    );

    let calls = bridge.calls.lock().expect("the capture does not poison");
    assert_eq!(
        calls.len(),
        6,
        "the script makes exactly the row's six calls, got {}",
        calls.len()
    );
    let want_ids = [
        SCENE_SIT_TARGET,
        SCENE_LINK_SIT_TARGET,
        SCENE_AVATAR_ON_SIT_TARGET,
        SCENE_AVATAR_ON_LINK_SIT_TARGET,
        SCENE_UN_SIT,
        SCENE_SIT_ON_LINK,
    ];
    for (call, want) in calls.iter().zip(want_ids) {
        assert_eq!(
            call.func, want,
            "the calls do not arrive in the script's order"
        );
        assert_eq!(
            call.owner,
            SceneOwner::Local(OBJECT),
            "a call does not carry the part the rez named"
        );
    }

    // Each call's whole block, every kind named: an argument of any kind the
    // marker does not declare, or one in another kind's slot, fails here.
    let want_args = [
        // llSitTarget(vector offset, rotation rot)
        SceneArgs {
            vectors: vec![[0.5f32, -1.25, 3.75]],
            rotations: vec![[0.5f32, 0.25, 0.125, 0.0625]],
            ..SceneArgs::default()
        },
        // llLinkSitTarget(integer link, vector offset, rotation rot)
        SceneArgs {
            ints: vec![3],
            vectors: vec![[2.5f32, 0.125, -0.5]],
            rotations: vec![[1.5f32, -0.5, 0.25, 0.125]],
            ..SceneArgs::default()
        },
        // llAvatarOnSitTarget()
        SceneArgs::default(),
        // llAvatarOnLinkSitTarget(integer linknumber)
        SceneArgs {
            ints: vec![7],
            ..SceneArgs::default()
        },
        // llUnSit(key id)
        SceneArgs {
            texts: vec![SIT_KEY.to_vec()],
            ..SceneArgs::default()
        },
        // llSitOnLink(key agent_id, integer link)
        SceneArgs {
            texts: vec![LINK_KEY.to_vec()],
            ints: vec![2],
            ..SceneArgs::default()
        },
    ];
    for (call, want) in calls.iter().zip(want_args) {
        assert_eq!(
            &call.args, &want,
            "call {} crossed its arguments in other than its marker's slots",
            call.func
        );
    }

    worker.stop().expect("the thread stops");
}

/// The `result` letter's enforcement on the real path: the bridge answers the
/// key binding with an integer — the kind another binding's marker names —
/// and the run dies at the kind admission, "scene call answered a value the
/// binding does not name", before the script reads the answer. A marker whose
/// `result` named the wrong kind would answer here instead of refusing, and
/// the say the script would have made would arrive.
#[test]
fn an_answer_the_markers_result_does_not_name_is_refused() {
    struct WrongKindBridge;

    impl SceneBridge for WrongKindBridge {
        fn call(&self, call: SceneCall) -> SceneAnswer {
            if call.func == SCENE_AVATAR_ON_SIT_TARGET {
                SceneAnswer::Value(SceneValue::Int(7))
            } else {
                SceneAnswer::Value(SceneValue::Void)
            }
        }
    }

    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(Arc::new(WrongKindBridge))
        .expect("the bridge installs");

    let (tx, rx) = mpsc::channel();
    worker
        .rez_script(
            SCRIPT_ID,
            SOURCE,
            true,
            RezRouting {
                object: OBJECT,
                flags: 0,
                layout: EngineLayout::new("InWorldz.Phlox"),
            },
            |_say| {},
            move |result: Result<_, RezError>| {
                let _ = tx.send(result);
            },
        )
        .expect("the rez is accepted");
    let result = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("the rez answered");
    let Err(error) = result else {
        panic!(
            "the integer answer to the key binding ran clean; the refusal is the \
             marker's own and the script never reaches its say"
        );
    };
    let text = error.to_string();
    assert!(
        text.contains("scene call answered a value the binding does not name"),
        "the run did not die at the kind admission, its error: {text}"
    );
    worker.stop().expect("the thread stops");
}
