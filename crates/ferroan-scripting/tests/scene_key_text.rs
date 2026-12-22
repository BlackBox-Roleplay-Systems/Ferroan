// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q496's key text at the scene boundary — the exact canonical UUID text a
//! compressed key crosses as, asserted through both readers the row's
//! bindings use: the marker reader's text slot (`scene_key`, the top-level
//! key argument) and the list walk's `LST_KEY` arm (the parameter list).
//!
//! The engine's compressed key holds its 16 binary bytes, and a leading zero
//! byte stops `strlen`, so the shim renders each one to its 36 hyphenated
//! characters before the boundary and the arena stores that render. The Rust
//! side reads each stored text as one run of `text_len` bytes from the
//! pointer it was handed, and a run stays within one allocated object only
//! when the text owns its buffer: `std::deque` does not promise its bytes are
//! contiguous across its chunks, and MSVC's chunk for `uint8_t` is 16 bytes,
//! so the flat byte deque this arena used to hold splits every 36-character
//! render across three allocations and the bytes past the first are unrelated
//! heap — the Windows-only failure the three `object_details_replay` tests
//! carried. Each rendered text is now its own `std::string`, whose buffer
//! holds its `size()` characters on every standard library.
//!
//! What this test pins is the text, not merely its non-emptiness: a
//! corrupted render is a different text, and a test that only checks a key
//! arrived as a non-empty key text cannot tell a corrupted one from the
//! real thing — which is why the gltf walk test stayed green through the
//! defect. Sixteen distinct parameter literals give the walk sixteen
//! distinguishable renders; measured on a Linux host with libstdc++, the
//! flat-byte shape returns heap garbage for one of them — the render that
//! crosses a 512-byte node boundary reads back as a prefix of itself plus
//! unrelated heap, deterministically, and a standalone reproduction of the
//! same insert sequence shows the same split. Under MSVC's 16-byte chunks
//! every render crosses, which is the Windows failure.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use ferroan_scripting::scene_ids::SCENE_GET_OBJECT_DETAILS;
use ferroan_scripting::{
    EngineLayout, ListValue, RezError, RezRouting, SceneAnswer, SceneBridge, SceneCall, SceneValue,
    ScriptThread,
};

/// The key argument and the sixteen parameter literals, each a distinct
/// compressed key — fourteen leading zero bytes and a distinct two-digit
/// hex tail — so every render is distinguishable from every other.
const TOP_KEY: &[u8] = b"00000000-0000-0000-0000-000000001111";

const PARAM_TEXTS: [&[u8]; 16] = [
    b"00000000-0000-0000-0000-000000000001",
    b"00000000-0000-0000-0000-000000000002",
    b"00000000-0000-0000-0000-000000000003",
    b"00000000-0000-0000-0000-000000000004",
    b"00000000-0000-0000-0000-000000000005",
    b"00000000-0000-0000-0000-000000000006",
    b"00000000-0000-0000-0000-000000000007",
    b"00000000-0000-0000-0000-000000000008",
    b"00000000-0000-0000-0000-000000000009",
    b"00000000-0000-0000-0000-00000000000a",
    b"00000000-0000-0000-0000-00000000000b",
    b"00000000-0000-0000-0000-00000000000c",
    b"00000000-0000-0000-0000-00000000000d",
    b"00000000-0000-0000-0000-00000000000e",
    b"00000000-0000-0000-0000-00000000000f",
    b"00000000-0000-0000-0000-000000000010",
];

/// The script makes the one scene call the bridge captures: the row's key
/// argument and a sixteen-key parameter list, then says the one line. The
/// answer the bridge returns is an empty list the script never reads.
const DETAILS_SOURCE: &[u8] = b"default
{
    state_entry()
    {
        llGetObjectDetails((key)\"00000000-0000-0000-0000-000000001111\",
            [(key)\"00000000-0000-0000-0000-000000000001\",
             (key)\"00000000-0000-0000-0000-000000000002\",
             (key)\"00000000-0000-0000-0000-000000000003\",
             (key)\"00000000-0000-0000-0000-000000000004\",
             (key)\"00000000-0000-0000-0000-000000000005\",
             (key)\"00000000-0000-0000-0000-000000000006\",
             (key)\"00000000-0000-0000-0000-000000000007\",
             (key)\"00000000-0000-0000-0000-000000000008\",
             (key)\"00000000-0000-0000-0000-000000000009\",
             (key)\"00000000-0000-0000-0000-00000000000a\",
             (key)\"00000000-0000-0000-0000-00000000000b\",
             (key)\"00000000-0000-0000-0000-00000000000c\",
             (key)\"00000000-0000-0000-0000-00000000000d\",
             (key)\"00000000-0000-0000-0000-00000000000e\",
             (key)\"00000000-0000-0000-0000-00000000000f\",
             (key)\"00000000-0000-0000-0000-000000000010\"]);
        llSay(0, \"params crossed\");
    }
}
";

/// The bridge captures every call it is handed and answers the empty list.
struct CapturingBridge {
    calls: Mutex<Vec<SceneCall>>,
}

impl SceneBridge for CapturingBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        self.calls
            .lock()
            .expect("the capture does not poison")
            .push(call);
        SceneAnswer::Value(SceneValue::List(Vec::new()))
    }
}

#[test]
fn a_compressed_key_crosses_the_scene_boundary_as_its_exact_canonical_text() {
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
            496,
            DETAILS_SOURCE,
            true,
            RezRouting {
                object: 4242,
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
        "params crossed",
        "the script did not reach its say"
    );

    let calls = bridge.calls.lock().expect("the capture does not poison");
    assert_eq!(calls.len(), 1, "the script makes exactly one scene call");
    let call = &calls[0];
    assert_eq!(call.func, SCENE_GET_OBJECT_DETAILS);
    assert_eq!(call.args.texts.len(), 1);
    assert_eq!(
        call.args.texts[0].as_slice(),
        TOP_KEY,
        "the marker reader's key argument is not its exact canonical text"
    );
    assert_eq!(call.args.lists.len(), 1);
    let list = &call.args.lists[0];
    assert_eq!(list.len(), PARAM_TEXTS.len());
    for (at, value) in list.iter().enumerate() {
        assert_eq!(
            value,
            &ListValue::Key(PARAM_TEXTS[at].to_vec()),
            "parameter {} did not cross as its exact canonical text",
            at + 1
        );
    }
    worker.stop().expect("the thread stops");
}
