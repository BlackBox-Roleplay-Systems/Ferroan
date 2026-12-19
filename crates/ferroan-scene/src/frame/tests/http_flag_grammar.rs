// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The flag grammar of the `llHTTPRequest` options loop, driven through the
//! handler: the first-pass review's check 7 named `parse_flag_int`'s
//! four-character trim against the pin's `int.TryParse` on the script's flag
//! text (`LSLSystemAPI.cs` 15092 at Pin10 7dbaf74dd6), and the grammar the
//! review's probe measured (`.scratch/probe-intparse`, .NET 10.0.15 en-US,
//! 16 December 2026) is committed in `fixtures/grid-port/measurements.txt`:
//! the six ASCII white at either end in its `sweep` section, the NUL orders
//! behind any white and the signs in its `port` section, and the digit run
//! whose only refusal is the i32 range in its `flag` section. The unit test
//! beside `the_flag_parse_holds`
//! carries the grammar's rows; this is the run that proves the handler rides
//! them — the review's own example `["\u{000B}0", "POST"]` through the
//! frame's request channel to the door's start, and three controls beside
//! it: the float flag the pin refuses and the recording carries (`r2` in
//! `fixtures/script-oracle/http-requests.txt`'s refusals section), the
//! trailing-NUL flag the old set dropped, and the leading-zero flag the old
//! digit-count rule dropped while the pin started.
//!
//! Each admission asserts what reached the door, not merely that the answer
//! stopped being a refusal: the option loop canonicalizes the flag through
//! `option.ToString()` (15160) before the module's list carries it, so the
//! recorded parameters are the pin's own spelling of the admitted flag —
//! `["0", "POST"]` for the vertical tab, `["-7", "x"]` for the zero run —
//! and the refusal runs record no start at all.
//!
//! What this does not reach is the engine's rendering of the script's list
//! into the `ListValue`s the bridge carries: the recording's scripts pass
//! integer and float literals and the replay compares them byte for byte,
//! while the control characters here ride the call's args directly — the
//! shape the bridge produces for a script-built string, and the shape the
//! handler reads.

use super::*;
use crate::http_request::{HttpDoorError, HttpStartOutcome, HttpStartWho, NIL_KEY_TEXT};
use ferroan_scripting::{HttpResponsePost, SceneArgs, SessionId};

/// The URL the stub admits: a reserved TLD no resolver answers, the shape
/// `http_throttle.rs`'s URL carries. Nothing resolves it on either side.
const GRAMMAR_URL: &str = "http://oracle.invalid/flag-grammar";

/// The stored part's UUID and its running item's, far enough apart from the
/// throttle run's ids that no two runs' items collide.
const GRAMMAR_PART: u128 = 37250;
const GRAMMAR_ITEM: u128 = 37252;

/// The request id the stub's start answers: a non-nil key, so an admitted
/// call's answer carries it and a refusal's carries the all-zeros text.
const GRAMMAR_REQUEST: u128 = 37240;

/// The longest the reply waits, the shape `object_details_replay.rs`'s wait
/// carries for one call on a loaded host.
const GRAMMAR_WAIT: Duration = Duration::from_secs(30);

/// The stub door: the throttle and the filter answer as the handler's happy
/// path needs, and `start` records the parameters the option loop
/// canonicalized into the module's list — the record is what tells the pin's
/// admission from the old set's refusal, because a refusal never reaches the
/// door at all.
struct GrammarDoor {
    calls: Mutex<Vec<String>>,
}

impl HttpRequestDoor for GrammarDoor {
    fn check_throttle(&self, local: u32, owner: Uuid) -> Result<bool, HttpDoorError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("throttle {local} {owner}"));
        Ok(true)
    }

    fn outbound_allowed(&self, url: &str) -> bool {
        self.calls.lock().unwrap().push(format!("allowed {url}"));
        true
    }

    fn start(
        &self,
        who: HttpStartWho,
        url: &str,
        parameters: &[String],
        headers: &[(String, String)],
        body: &str,
    ) -> Result<HttpStartOutcome, HttpDoorError> {
        self.calls.lock().unwrap().push(format!(
            "start {} {} {} {} {parameters:?} {headers:#?} {body:?}",
            who.local, who.item, who.object, url
        ));
        Ok(HttpStartOutcome {
            request_id: Uuid::from_u128(GRAMMAR_REQUEST),
            capped: false,
        })
    }

    fn drain(&self) -> Vec<(u32, HttpResponsePost)> {
        // Nothing completes: the stub starts no wire.
        Vec::new()
    }

    fn forget(&self, local: u32, item: Uuid) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("forget {local} {item}"));
    }
}

/// A frame with the engine's back-pressure switch off, holding the one stored
/// part and its running item — the shape `http_throttle.rs`'s `throttle_frame`
/// builds through the public constructor the region's start uses.
fn grammar_frame() -> TerrainFrame {
    let part_id = Uuid::from_u128(GRAMMAR_PART);
    let mut part = crate::xml::blank_part();
    part.uuid = part_id;
    part.owner_id = Uuid::from_u128(GRAMMAR_PART + 1);
    let mut running = crate::xml::blank_item(1);
    running.item_id = Uuid::from_u128(GRAMMAR_ITEM);
    running.inv_type = INV_TYPE_LSL;
    running.running = true;
    part.items.push(running);
    let config = Config::parse(
        "[Startup]\nphysics = Jolt\n[InWorldz.Phlox]\nHttpInFlightThrottle = false\n",
    )
    .expect("the test's own config parses");
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .expect("the frame opens")
}

/// One `llHTTPRequest` scene call on the frame's request channel — the
/// bridge's own shape (`object_details_replay.rs`'s `scene_call_answer`) —
/// with the option list's items as the bridge would carry them, and the
/// answer the frame's loop gave.
fn grammar_call(frame: &TerrainFrame, options: Vec<Vec<u8>>) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_HTTP_REQUEST,
                owner: SceneOwner::Part(Uuid::from_u128(GRAMMAR_PART)),
                session: SessionId::Item(Uuid::nil()),
                item: Some(Uuid::from_u128(GRAMMAR_ITEM)),
                args: SceneArgs {
                    texts: vec![GRAMMAR_URL.as_bytes().to_vec(), Vec::new()],
                    lists: vec![options.into_iter().map(ListValue::Text).collect()],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(GRAMMAR_WAIT)
        .expect("the frame did not answer")
}

/// The review's example and its three controls through the real handler: the
/// vertical tab's flag starts with the pair canonicalized as the pin's
/// `option.ToString()` writes it, the trailing NUL and the leading-zero
/// runs start alike, and the float flag the pin refuses still shouts the
/// recording's own text and answers the all-zeros key with no start.
#[test]
fn the_handler_starts_what_the_pins_parse_admits() {
    let frame = grammar_frame();
    let door = Arc::new(GrammarDoor {
        calls: Mutex::new(Vec::new()),
    });
    frame
        .set_http_request_door(Some(Arc::clone(&door) as Arc<dyn HttpRequestDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    // The finding's own example: the vertical tab leads the flag 0
    // (HTTP_METHOD) and the probe's `finding-example` row answers 0, so the
    // pin admits the call. The old four-character set refused it here with
    // the "Invalid flag" shout.
    let answer = grammar_call(
        &frame,
        vec!["\u{000B}0".as_bytes().to_vec(), b"POST".to_vec()],
    );
    match &answer {
        SceneAnswer::ValueDelayed {
            value, shout: None, ..
        } => match value {
            SceneValue::Key(text) => assert_eq!(
                text,
                Uuid::from_u128(GRAMMAR_REQUEST).to_string().as_bytes(),
                "the admitted call's answer is not the started request's key"
            ),
            other => panic!("the admitted call answered {other:?}"),
        },
        other => panic!("the pin admits the call; the handler answered {other:?}"),
    }
    let calls = door.calls.lock().unwrap().clone();
    assert!(
        calls.iter().any(|call| call.contains(r#"["0", "POST"]"#)),
        "the door did not start the canonicalized pair: {calls:?}"
    );

    // The trailing NUL: the probe's `nul-order` row `"7\0"` answers, so the
    // flag 2 (HTTP_BODY_MAXLENGTH) rides and its raw value rides beside it.
    door.calls.lock().unwrap().clear();
    let answer = grammar_call(
        &frame,
        vec!["2\u{0000}".as_bytes().to_vec(), b"1024".to_vec()],
    );
    assert!(
        matches!(&answer, SceneAnswer::ValueDelayed { value, .. }
            if matches!(value, SceneValue::Key(text) if text == Uuid::from_u128(GRAMMAR_REQUEST).to_string().as_bytes())),
        "the trailing-NUL flag answered {answer:?}"
    );
    let calls = door.calls.lock().unwrap().clone();
    assert!(
        calls.iter().any(|call| call.contains(r#"["2", "1024"]"#)),
        "the door did not start the NUL-trimmed pair: {calls:?}"
    );

    // The leading-zero run: the probe's `leading-zero` rows answer 7 for
    // `-00000000007`, and the unknown flag rides to the module canonicalized
    // as the pin's `option.ToString()` writes it (15160). The old
    // digit-count rule refused the run at ten digits.
    door.calls.lock().unwrap().clear();
    let answer = grammar_call(
        &frame,
        vec!["-00000000007".as_bytes().to_vec(), b"x".to_vec()],
    );
    assert!(
        matches!(&answer, SceneAnswer::ValueDelayed { value, .. }
            if matches!(value, SceneValue::Key(text) if text == Uuid::from_u128(GRAMMAR_REQUEST).to_string().as_bytes())),
        "the leading-zero flag answered {answer:?}"
    );
    let calls = door.calls.lock().unwrap().clone();
    assert!(
        calls.iter().any(|call| call.contains(r#"["-7", "x"]"#)),
        "the door did not start the canonicalized zero run: {calls:?}"
    );

    // The control the pin refuses: the float flag reads "1.000000" through
    // `GetLSLStringItem` and `int.TryParse` refuses it — the recording's own
    // `r2` case — so the shout is the pin's text and the answer is the
    // all-zeros key with no start behind it.
    door.calls.lock().unwrap().clear();
    let answer = grammar_call(&frame, vec![b"1.000000".to_vec(), b"x".to_vec()]);
    match &answer {
        SceneAnswer::ValueDelayed { value, shout, .. } => {
            match value {
                SceneValue::Key(text) => assert_eq!(
                    text,
                    NIL_KEY_TEXT.as_bytes(),
                    "the refused call's answer is not the all-zeros key"
                ),
                other => panic!("the refusal answered {other:?}"),
            }
            assert_eq!(
                shout.as_deref(),
                Some("Script error: Invalid flag passed in parameters list of llHTTPRequest."),
                "the refusal's shout is not the pin's text"
            );
        }
        other => panic!("the pin refuses the float flag; the handler answered {other:?}"),
    }
    let calls = door.calls.lock().unwrap().clone();
    assert!(
        !calls.iter().any(|call| call.starts_with("start ")),
        "the refused call reached the door: {calls:?}"
    );
}
