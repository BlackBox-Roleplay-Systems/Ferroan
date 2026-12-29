// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The queue-pressure park read by the handler, against the recording's own
//! three figures. `http_pressure.rs`'s header carried the gap: the park's
//! arithmetic was tested against `fixtures/script-oracle/sleeps.txt`'s
//! `http-pressure` section (48 ms at 63 queued, 1 ms at 39 and none at 38),
//! but no run proved the handler's own depth read feeds them — the read takes
//! the session's publication from the runtime the region start installs
//! (`SharedRuntime::queue_depth`; the thread publishes at the drive's start,
//! through `SharedRuntime::note_queue_depth` in
//! `crates/ferroan-scripting/src/runtime.rs`), and a test that wants a figure
//! has to put one there. The old blocker the header named — "Ferroan's frame
//! exposes no public post" — is obsolete: the
//! publication seam is public, so this run publishes the recording's figures
//! from the test side and drives the call the bridge drives.
//!
//! The frame runs the region start's script thread — the entry the production
//! region start runs, the shape `time_replay.rs` carries — which installs the
//! runtime the handler reads; `HttpInFlightThrottle = true`
//! (`PhloxEngine.cs` 311) is the engine's back-pressure switch the park
//! rides. Each call answers the park its published figure costs, so a handler
//! that skipped the depth read — answering the none-of-a-depth reading for
//! every session — reddens on the 63's 48 ms.

use super::*;
use crate::http_request::{HttpDoorError, HttpStartOutcome, HttpStartWho};
use ferroan_scripting::{HttpResponsePost, RegionNote, SceneArgs, SessionId};

/// The stored part's UUID and its running item's, beside the grammar run's
/// and the throttle run's ids so no two runs' items collide.
const PARK_PART: u128 = 37254;
const PARK_ITEM: u128 = 37256;

/// The request id the stub's start answers: a non-nil key, so the admitted
/// call's answer carries it and the park is the only figure the answer's
/// sleep reads.
const PARK_REQUEST: u128 = 37242;

/// The URL the stub admits: a reserved TLD no resolver answers, the shape the
/// grammar run's URL carries. Nothing resolves it on either side.
const PARK_URL: &str = "http://oracle.invalid/queue-park";

/// The longest the reply waits, the shape `http_flag_grammar.rs`'s wait
/// carries for one call on a loaded host.
const PARK_WAIT: Duration = Duration::from_secs(30);

/// The script the start runs. The default-script runner refuses a run whose
/// `state_entry` says nothing (`state_entry did not say`, executor.cpp 2995 —
/// the note `scale_replay.rs`'s write run carries), so the marker say keeps
/// the run admissible; the test compares nothing the script says.
const PARK_SCRIPT: &[u8] = b"default\n\
    {\n\
        state_entry()\n\
        {\n\
            llSay(0, \"park\");\n\
        }\n\
    }\n";

/// The stub door: the throttle and the filter answer as the handler's happy
/// path needs, and `start` records what reached it — the record ties each
/// answer to the call behind it.
struct ParkDoor {
    calls: Mutex<Vec<String>>,
}

impl HttpRequestDoor for ParkDoor {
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
            request_id: Uuid::from_u128(PARK_REQUEST),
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

/// A frame with the engine's back-pressure switch on, holding the one stored
/// part and its running item — the shape `http_flag_grammar.rs`'s
/// `grammar_frame` builds, with the switch the park rides set.
fn park_frame() -> TerrainFrame {
    let part_id = Uuid::from_u128(PARK_PART);
    let mut part = crate::xml::blank_part();
    part.uuid = part_id;
    part.owner_id = Uuid::from_u128(PARK_PART + 1);
    let mut running = crate::xml::blank_item(1);
    running.item_id = Uuid::from_u128(PARK_ITEM);
    running.inv_type = INV_TYPE_LSL;
    running.running = true;
    part.items.push(running);
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n[InWorldz.Phlox]\nChatThrottle = false\nHttpInFlightThrottle = true\n")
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

/// The start of the replay item through the frame — the run that installs the
/// runtime the handler's depth read takes, as the region start does. The
/// sink's channel comes back held open for the run's duration.
fn start_park_script(frame: &TerrainFrame) -> mpsc::Receiver<RegionNote> {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(PARK_ITEM),
        part_id: Uuid::from_u128(PARK_PART),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, PARK_SCRIPT, true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
        }
        other => panic!("the run did not start: {other:?}"),
    }
    rx
}

/// One `llHTTPRequest` scene call on the frame's request channel — the
/// bridge's own shape, `http_flag_grammar.rs`'s `grammar_call` carries — on
/// the running item's session, the one the test published the depth for.
fn park_call(frame: &TerrainFrame, session: SessionId) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_HTTP_REQUEST,
                owner: SceneOwner::Part(Uuid::from_u128(PARK_PART)),
                session,
                item: Some(Uuid::from_u128(PARK_ITEM)),
                args: SceneArgs {
                    texts: vec![PARK_URL.as_bytes().to_vec(), b"park body".to_vec()],
                    lists: vec![vec![
                        ListValue::Text(b"0".to_vec()),
                        ListValue::Text(b"POST".to_vec()),
                    ]],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(PARK_WAIT)
        .expect("the frame did not answer")
}

/// The recording's three figures through the handler's own depth read: 63
/// queued parks the recording's 48 ms, 39 parks its 1 ms, and 38 — the
/// threshold's other side — parks nothing, leaving the handler's default. The
/// depth is published through the runtime's own seam, as the thread publishes
/// it at the drive's start, so the read under test is the handler's and no
/// other. The three figures are read out of `sleeps.txt`'s `http-pressure`
/// section by `http_pressure.rs`'s reader, under that file's digest and pin
/// header, so this run's expectations are the pinned recording's and no literal
/// in this file is one.
#[test]
fn the_handler_parks_what_the_published_depth_costs() {
    let frame = park_frame();
    let _rx = start_park_script(&frame);
    let thread = frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread");
    let runtime = thread.shared_runtime();
    let session = SessionId::Item(Uuid::from_u128(PARK_ITEM));

    let door = Arc::new(ParkDoor {
        calls: Mutex::new(Vec::new()),
    });
    frame
        .set_http_request_door(Some(Arc::clone(&door) as Arc<dyn HttpRequestDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let figures = super::http_pressure::the_pin_s_pressure_figures();
    for (depth, wake) in &figures {
        // A figure the recording answers with no wake parks nothing, and the
        // handler leaves its default behind.
        let want = wake.unwrap_or(0);
        runtime.note_queue_depth(session, *depth);
        let answer = park_call(&frame, session);
        match &answer {
            SceneAnswer::ValueDelayed {
                value,
                sleep_ms,
                shout: None,
            } => {
                assert_eq!(
                    *sleep_ms, want,
                    "the depth {depth} did not park the recording's {want} ms"
                );
                match value {
                    SceneValue::Key(text) => assert_eq!(
                        text,
                        Uuid::from_u128(PARK_REQUEST).to_string().as_bytes(),
                        "the admitted call's answer is not the started request's key"
                    ),
                    other => panic!("the admitted call answered {other:?}"),
                }
            }
            other => panic!("the call answered {other:?}"),
        }
    }

    // Each call reached the start: the parks rode admitted calls, and the
    // record ties one answer to every figure the recording carries.
    let calls = door.calls.lock().unwrap().clone();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.starts_with("start "))
            .count(),
        figures.len(),
        "the calls did not each reach the door: {calls:?}"
    );
}
