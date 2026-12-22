// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The eight `llHTTPRequest` refusal pauses against the control the pin's own
//! recording carries: `fixtures/script-oracle/sleeps.txt`'s `http-refusals`
//! section (Q372's first-pass review, check 4). The review named the gap: the
//! handler ports the refusal pauses the pin's bodies run — the 1000 ms
//! `ScriptSleep` on the outbound filter's refusal (`OutboundAllowed`
//! 15193-15201 at Pin10 7dbaf74dd6) and on the media type check's (15154-15158),
//! and the 15 ms `ChatSleep` behind `ScriptShoutError` on the odd-options
//! (15084-15088), invalid-flag (15090-15095) and valueless-custom-header
//! (15100-15103) refusals, under the engine's `ChatThrottle` (258-261,
//! 269-273, 304) — and no test read any of them: the replay compares says,
//! dumps and hit counts and reads its outcome's sleep in the cap section
//! alone, `http_throttle.rs` measures the two 80 ms reads and
//! `http_pressure.rs` / `http_queue_pressure.rs` the pressure park, so a
//! handler that dropped `sleep_ms = 1000;` or `sleep_ms = 15;` passed the
//! workspace.
//!
//! The recording the fix anchors to is the oracle's own: the `http-refusals`
//! section runs each refusal on a real Phlox engine at the pin over the frozen
//! clock (`Sleeps.cs`'s `RunHttpRefusalsSection`) and reads back the wake and
//! the run state, with the chat throttle on and off — 1000 ms and Sleeping on
//! the two one-second refusals either way, their sleeps unconditional, and
//! 15 ms with Sleeping on the three parameter refusals with the throttle on,
//! none with Waiting with it off. The last three cases are the section's
//! negative controls and answer the review's second half: the custom-header
//! refusals the pin answers with no pause at all — the Content-Type runtime
//! error's plain `ShoutError` (`LSLSystemAPI.cs` 15114-15118 over 658-663), the
//! proxy- prefix name (15129-15134) and the 253-unit cut (15137-15140), both
//! YEngine's error (15212-15219) — so a handler that gave any of them the 15 ms
//! reads a wake here where the recording reads none. This run drives each of
//! the eight through the frame's real request channel — `Request::ScriptScene`,
//! the bridge's own answer shape, the one `http_flag_grammar.rs` carries — and
//! compares [`SceneAnswer::ValueDelayed`]'s `sleep_ms` to the figures the
//! recording carries, read under the fixture's digest and its pin header, never
//! to a literal in `frame.rs`. The two states are the gate's two readings: a
//! handler that dropped either pause parks 0 and fails its runs, one that gated
//! the second on the chat throttle fails the off one-second runs, one that
//! dropped the gate fails the off parameter runs, and one that added a pause to
//! any of the three custom-header refusals fails all six of their runs.
//!
//! Each refusal's answer is checked for the shape the refusal family carries —
//! a shout the pin's bodies run inside the call, and no reach to the door's
//! start, the refusal having answered before it — but not for its text or its
//! value: the `http-requests` recording's refusals and mimetype sections
//! compare both byte for byte through the replay, and the engine's honoring of
//! a non-zero `sleep_ms` is the 80 ms pair's (`http_throttle.rs`, the replay's
//! cap section). What this run adds is the eight figures the pin's engine left
//! and the gate between them.

use super::*;
use crate::http_request::{HttpDoorError, HttpStartOutcome, HttpStartWho};
use ferroan_scripting::{HttpResponsePost, SceneArgs, SessionId};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// The URL the recording's option-loop cases request (`Sleeps.cs`'s
/// `SleepHttpUrl`): a reserved TLD no resolver answers, which the pin's filter
/// lets through on the DNS error so each call reaches its own refusal. The
/// stub answers the filter either way, so nothing resolves it here.
const REFUSAL_URL: &str = "http://oracle.invalid/sleeps";

/// The URL the recording's filter case requests (`HttpRequests.cs` 1138's r5):
/// a private IPv4 the filter's default blacklist refuses with no DNS lookup.
const REFUSAL_FILTERED_URL: &str = "http://10.1.2.3/x";

/// The stored part's UUID and its running item's, far enough apart from the
/// grammar and throttle runs' ids that no two runs' items collide.
const REFUSAL_PART: u128 = 37260;

/// The request id the stub's start would answer. None of the eight refusals
/// reaches the start; the id exists so a mutant that let one through answers a
/// key the run's assertions then refuse.
const REFUSAL_REQUEST: u128 = 37240;

/// The longest the reply waits, the shape `http_flag_grammar.rs` carries for
/// one call on a loaded host.
const REFUSAL_WAIT: Duration = Duration::from_secs(30);

/// The pin the `sleeps` recording is of, the literal `sleeps.rs` binds to
/// REFERENCES.md's OpenSim-Tranquillity row.
const SLEEPS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The door stub the runs install: the throttle passes every call (the
/// recording's harness runs at the pin's default burst and each case is the
/// prim's first call, `Sleeps.cs`'s bucket reading), the filter answers as the
/// case needs, and `start` records — a refusal that reached it is the run's
/// failure, named here so the assertion can say which call got through.
struct RefusalDoor {
    /// `outbound_allowed`'s answer for the call in flight.
    allowed: AtomicBool,
    calls: Mutex<Vec<String>>,
}

impl HttpRequestDoor for RefusalDoor {
    fn check_throttle(&self, local: u32, owner: Uuid) -> Result<bool, HttpDoorError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("throttle {local} {owner}"));
        Ok(true)
    }

    fn outbound_allowed(&self, url: &str) -> bool {
        self.calls.lock().unwrap().push(format!("allowed {url}"));
        self.allowed.load(Ordering::SeqCst)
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
            "start {} {} {} {} {} {} {}",
            who.local,
            who.item,
            who.object,
            url,
            parameters.len(),
            headers.len(),
            body.len()
        ));
        Ok(HttpStartOutcome {
            request_id: Uuid::from_u128(REFUSAL_REQUEST),
            capped: false,
        })
    }

    fn drain(&self) -> Vec<(u32, HttpResponsePost)> {
        // Nothing completes: no refusal starts a wire.
        Vec::new()
    }

    fn forget(&self, local: u32, item: Uuid) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("forget {local} {item}"));
    }
}

/// A frame with the engine's back-pressure on — the recording's harness runs
/// with the pin's default (`Sleeps.cs`'s `HttpHarness`) — and the chat
/// throttle as given, through the same `[InWorldz.Phlox]` key the frame reads
/// (`throttles.rs` 83, `PhloxEngine.cs` 304) and the pin's harness sets. The
/// shape `http_throttle.rs`'s `throttle_frame` builds through the public
/// constructor the region's start uses.
fn refusal_frame(chat_throttle: bool) -> TerrainFrame {
    let part_id = Uuid::from_u128(REFUSAL_PART);
    let mut part = crate::xml::blank_part();
    part.uuid = part_id;
    part.owner_id = Uuid::from_u128(REFUSAL_PART + 1);
    let mut running = crate::xml::blank_item(1);
    running.item_id = Uuid::from_u128(REFUSAL_PART + 2);
    running.inv_type = INV_TYPE_LSL;
    running.running = true;
    part.items.push(running);
    let value = if chat_throttle { "true" } else { "false" };
    let config = Config::parse(&format!(
        "[Startup]\nphysics = Jolt\n[InWorldz.Phlox]\nHttpInFlightThrottle = true\nChatThrottle = {value}\n"
    ))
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
/// bridge's own shape, the one `http_flag_grammar.rs`'s `grammar_call`
/// carries — with the option list's items as the bridge would carry them, and
/// the answer the frame's loop gave.
fn refusal_call(frame: &TerrainFrame, url: &str, options: &[Vec<u8>]) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_HTTP_REQUEST,
                owner: SceneOwner::Part(Uuid::from_u128(REFUSAL_PART)),
                session: SessionId::Item(Uuid::nil()),
                item: Some(Uuid::from_u128(REFUSAL_PART + 2)),
                args: SceneArgs {
                    texts: vec![url.as_bytes().to_vec(), Vec::new()],
                    lists: vec![
                        options
                            .iter()
                            .map(|item| ListValue::Text(item.clone()))
                            .collect(),
                    ],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(REFUSAL_WAIT)
        .expect("the frame did not answer")
}

/// The pin's refusal pauses, read off the recording rather than written here:
/// `sleeps.txt`'s `http-refusals` section carries the wake the pin's engine
/// left after each of the eight refusals and the run state behind it, with the
/// chat throttle on and off, the tool reading them off the frozen clock
/// (`Sleeps.cs`'s `RunHttpRefusalsSection`/`RunRefusal`). Returning them is
/// what anchors the handler's pauses to the pin: a handler that dropped,
/// re-gated or added a pause reads different milliseconds than the ones this
/// run produces, and no literal in `frame.rs` is the expected value anywhere
/// in this file.
///
/// The digest is checked first, so the figures are the pinned recording's and
/// not an edited copy's, and the pin header is checked beside it for the same
/// reason `sleeps.rs` 130-131 checks it.
fn the_pin_s_refusal_pauses() -> BTreeMap<String, (Option<u32>, String)> {
    let text = include_str!("../../../../../fixtures/script-oracle/sleeps.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/sleeps.sha256");
    let measured: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        measured,
        digest.trim(),
        "the digest does not cover sleeps.txt, so the pauses read below are not the \
         pinned recording's"
    );
    let all: Vec<&str> = text.lines().collect();
    let pin_line = format!("pin {SLEEPS_PIN}");
    assert!(
        all.iter().any(|line| *line == pin_line),
        "sleeps.txt is not the recording at {SLEEPS_PIN}"
    );
    // The section's own lines, in the recording's order and stopping at the
    // next section's heading, so no figure can be read off a neighbouring one.
    let mut section: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in &all {
        if *line == "section http-refusals" {
            inside = true;
            section.push(line);
            continue;
        }
        if inside {
            if line.starts_with("section ") {
                break;
            }
            section.push(line);
        }
    }
    assert_eq!(
        section.first().copied(),
        Some("section http-refusals"),
        "the recording holds no http-refusals section"
    );
    let mut pauses: BTreeMap<String, (Option<u32>, String)> = BTreeMap::new();
    for line in &section[1..] {
        if *line == "chat-throttle true" || *line == "chat-throttle false" {
            continue;
        }
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(
            words.len(),
            5,
            "a pause line is the case's name, its wake and its state: {line}"
        );
        assert_eq!(words[1], "wake", "a pause line carries its wake: {line}");
        assert_eq!(words[3], "state", "a pause line carries its state: {line}");
        let wake =
            if words[2] == "none" {
                None
            } else {
                Some(words[2].parse::<u32>().unwrap_or_else(|error| {
                    panic!("the wake is a figure or none: {line}: {error}")
                }))
            };
        assert!(
            pauses
                .insert(words[0].to_owned(), (wake, words[4].to_owned()))
                .is_none(),
            "the recording repeats a pause line: {line}"
        );
    }
    pauses
}

/// The eight refusals on both sides of the gate: each parks the milliseconds
/// the pin's engine left on the frozen clock and leaves the script in the run
/// state behind it, the shout the pin's bodies run rides the answer, and none
/// of them reaches the door's start — the eight answer before it.
#[test]
fn the_eight_refusal_pauses_match_the_pins_recording() {
    // The eight cases in the recording's order and the call each one drives:
    // the name the recording spells, the URL, the option list the bridge would
    // carry for the recording's own script, and the filter's answer (`false`
    // is the refusal, `true` lets the call through to the option loop). The
    // first five option lists are the recording's scripts' own — r1's `[1]`,
    // r2's `[1.0, "x"]`, r3's `[5, "X-A"]` and the mimetype section's
    // `[HTTP_MIMETYPE, "json"]` (`HttpRequests.cs` 1124, 1128, 1131, 1216),
    // the flag as the list writes it. The last three are the custom-header
    // refusals the pin answers with no pause: a `Content-Type` pair
    // (`LSLSystemAPI.cs` 15114-15118), a `proxy-` name (15129-15134) and a
    // name and value of 130 characters each, 260 against the 253-unit cut
    // (15137-15140), each of them past every other bound the loop reads
    // before it.
    let cases: [(&str, &str, Vec<Vec<u8>>, bool); 8] = [
        ("filter", REFUSAL_FILTERED_URL, Vec::new(), false),
        (
            "mime",
            REFUSAL_URL,
            vec![b"1".to_vec(), b"json".to_vec()],
            true,
        ),
        ("odd-options", REFUSAL_URL, vec![b"1".to_vec()], true),
        (
            "invalid-flag",
            REFUSAL_URL,
            vec![b"1.0".to_vec(), b"x".to_vec()],
            true,
        ),
        (
            "valueless-custom-header",
            REFUSAL_URL,
            vec![b"5".to_vec(), b"X-A".to_vec()],
            true,
        ),
        (
            "content-type",
            REFUSAL_URL,
            vec![
                b"5".to_vec(),
                b"Content-Type".to_vec(),
                b"text/plain".to_vec(),
            ],
            true,
        ),
        (
            "proxy-name",
            REFUSAL_URL,
            vec![
                b"5".to_vec(),
                b"Proxy-Connection".to_vec(),
                b"keep-alive".to_vec(),
            ],
            true,
        ),
        (
            "header-cut",
            REFUSAL_URL,
            vec![b"5".to_vec(), vec![b'a'; 130], vec![b'b'; 130]],
            true,
        ),
    ];

    let pauses = the_pin_s_refusal_pauses();
    let mut want: Vec<String> = Vec::new();
    for (name, _, _, _) in &cases {
        want.push((*name).to_owned());
        want.push(format!("{name}-off"));
    }
    want.sort();
    let mut keys: Vec<&str> = pauses.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        want.iter().map(String::as_str).collect::<Vec<_>>(),
        "the http-refusals section does not carry exactly the eight refusals with \
         the chat throttle on and off"
    );

    for (chat_throttle, suffix) in [(true, ""), (false, "-off")] {
        let frame = refusal_frame(chat_throttle);
        let door = Arc::new(RefusalDoor {
            allowed: AtomicBool::new(true),
            calls: Mutex::new(Vec::new()),
        });
        frame
            .set_http_request_door(Some(Arc::clone(&door) as Arc<dyn HttpRequestDoor>))
            .unwrap()
            .blocking_wait()
            .unwrap();

        for (name, url, options, allowed) in &cases {
            let key = format!("{name}{suffix}");
            let (want_wake, want_state) = pauses
                .get(&key)
                .unwrap_or_else(|| panic!("the recording holds no {key} line"));
            door.allowed.store(*allowed, Ordering::SeqCst);
            door.calls.lock().unwrap().clear();
            let answer = refusal_call(&frame, url, options);
            match &answer {
                SceneAnswer::ValueDelayed {
                    value,
                    sleep_ms,
                    shout,
                } => {
                    let want_ms = (*want_wake).unwrap_or(0);
                    assert_eq!(
                        *sleep_ms, want_ms,
                        "the {key} refusal parked {sleep_ms} ms, not the {want_ms} ms the \
                         pin's engine left (wake {:?})",
                        want_wake
                    );
                    // The run state the recording reads: a pause leaves the
                    // script asleep, none leaves it waiting.
                    match want_state.as_str() {
                        "Sleeping" => assert!(
                            *sleep_ms > 0,
                            "the {key} refusal left the script asleep for nothing"
                        ),
                        "Waiting" => assert_eq!(
                            *sleep_ms, 0,
                            "the {key} refusal parked while the recording reads Waiting"
                        ),
                        other => panic!("the recording's {key} state is not a run state: {other}"),
                    }
                    // The shout the pin's bodies run inside the call: the
                    // filter and the media type answer YEngine's error, the
                    // three parameter refusals `ScriptShoutError`'s, the
                    // Content-Type refusal the plain `ShoutError` and the
                    // proxy- name and the cut YEngine's error again. The texts
                    // are the replay's, compared byte for byte there.
                    assert!(
                        shout.is_some(),
                        "the {key} refusal ran no shout, which its body does"
                    );
                    // The value is the key the marker's result kind names;
                    // which of the pin's two zero answers each family returns
                    // is the replay's too.
                    assert!(
                        matches!(value, SceneValue::Key(_)),
                        "the {key} refusal did not answer a key: {value:?}"
                    );
                }
                other => panic!("the {key} refusal answered {other:?}, not a delayed value"),
            }
            let calls = door.calls.lock().unwrap().clone();
            assert!(
                !calls.iter().any(|call| call.starts_with("start ")),
                "the {key} refusal reached the door's start, which its body answers before: \
                 {calls:?}"
            );
            assert!(
                calls.iter().any(|call| call.starts_with("throttle ")),
                "the {key} refusal did not carry the call to the throttle: {calls:?}"
            );
        }
    }
}
