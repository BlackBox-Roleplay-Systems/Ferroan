// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The fan-out's bound check reported once for the prim — the shape
//! `http_post_bound.rs`'s header leaves unmeasured. That run reads
//! `over_post_bound`'s two caps and says the once-per-prim reporting is "argued
//! from the loop's shape and the notecard fan-out's precedent, not measured";
//! the self-review's check 4 names what follows from that: nothing reddens if the
//! `refuse` and the `continue` move inside the per-item loop or are dropped,
//! because no run counts the readouts the fan-out raises.
//!
//! This run drives the fan-out the way the prim's own pump does. The frame holds
//! one part whose stored inventory carries two LSL items, one of them running a
//! script whose `http_response` handler says it heard, and a door stub whose
//! drain answers two posts in order: one a byte past the request id's cap and one
//! under both caps. The frame's loop pumps the door, so the readout is the
//! frame's own and not the test's, and the count is what the row promises —
//! `docs/LIMITS.md`'s `script.http-response-post-bytes` states one over-bound
//! answer reports once for the prim, not once per script, and the notecard
//! fan-out's run (`notecard_replay.rs`'s
//! `an_over_cap_segment_answer_is_refused_once_before_the_fanout_copies`) counts
//! the same way for the dataserver post.
//!
//! Both posts ride so neither reading is alone. A loop that reports per item
//! reads two here, the part holding two LSL items, and one that drops the check
//! hands the over-bound post to the thread — which refuses it per post and
//! reports per script — so the count moves off one either way; and the under-bound
//! post's `http_response` reaching the script is what makes the over-bound one's
//! silence a measurement rather than a rig that never delivers. The caps' own
//! readings stay `http_post_bound.rs`'s and the post's texts stay the replay's.

use super::*;
use crate::http_request::{HttpDoorError, HttpStartOutcome, HttpStartWho};
use ferroan_scripting::{HttpResponsePost, RegionNote};

/// The stored part's UUID, its owner's and its two LSL items', beside the
/// grammar, throttle, refusal-pause and queue-park runs' ids so no two runs'
/// items collide.
const FANOUT_PART: u128 = 37262;
const FANOUT_OWNER: u128 = 37263;
const FANOUT_ITEM_MAIN: u128 = 37264;
const FANOUT_ITEM_SECOND: u128 = 37266;

/// The request id's cap as `docs/LIMITS.md`'s row states it, written as a
/// literal for the reason `http_post_bound.rs` gives: a change to the constant
/// reddens here and not only in the row.
const FANOUT_KEY_BYTES: usize = 64;

/// The longest the reply waits and the tick the run polls at, the shapes the
/// notecard fan-out's run carries for its readout.
const FANOUT_WAIT: Duration = Duration::from_secs(30);
const FANOUT_TICK: Duration = Duration::from_millis(5);

/// The running item's script: the `state_entry` say the default runner's
/// admissibility needs (`http_queue_pressure.rs`'s header records the refusal)
/// and an `http_response` handler whose say is how this run reads a post the
/// fan-out lets through — the event's four arguments as the row's own scripts
/// carry them (`fixtures/script-oracle/http-requests.lsl` 28).
const FANOUT_SCRIPT: &[u8] = b"default\n\
    {\n\
        state_entry()\n\
        {\n\
            llSay(0, \"fanout-entered\");\n\
        }\n\
        http_response(key id, integer status, list metadata, string body)\n\
        {\n\
            llSay(0, \"fanout-heard\");\n\
        }\n\
    }\n";

/// The stub door: the throttle and the filter answer as the pump's happy path
/// needs, `start` records what reached it, and `drain` answers the posts the test
/// armed one per call — the pump drains every tick, so a post that stayed would
/// report on every tick and read as many refusals as the frame ticked.
struct FanoutDoor {
    calls: Mutex<Vec<String>>,
    pending: Mutex<Vec<Vec<(u32, HttpResponsePost)>>>,
    drains: AtomicUsize,
}

impl HttpRequestDoor for FanoutDoor {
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
        _parameters: &[String],
        _headers: &[(String, String)],
        _body: &str,
    ) -> Result<HttpStartOutcome, HttpDoorError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("start {} {} {}", who.local, who.item, url));
        Ok(HttpStartOutcome {
            request_id: Uuid::nil(),
            capped: false,
        })
    }

    fn drain(&self) -> Vec<(u32, HttpResponsePost)> {
        let index = self.drains.fetch_add(1, Ordering::SeqCst);
        self.pending
            .lock()
            .unwrap()
            .get(index)
            .cloned()
            .unwrap_or_default()
    }

    fn forget(&self, local: u32, item: Uuid) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("forget {local} {item}"));
    }
}

/// A frame holding one part whose stored inventory carries two LSL items, the
/// shape `http_queue_pressure.rs`'s `park_frame` builds with a second item beside
/// the running one: the fan-out posts to every LSL item of the prim, so the count
/// the run reads is the prim's and not one script's. Both items are stored as
/// text assets, the type the fan-out filters on.
fn fanout_frame() -> TerrainFrame {
    let part_id = Uuid::from_u128(FANOUT_PART);
    let mut part = crate::xml::blank_part();
    part.uuid = part_id;
    part.owner_id = Uuid::from_u128(FANOUT_OWNER);
    for item in [FANOUT_ITEM_MAIN, FANOUT_ITEM_SECOND] {
        let mut stored = crate::xml::blank_item(1);
        stored.item_id = Uuid::from_u128(item);
        stored.inv_type = INV_TYPE_LSL;
        stored.asset_type = ASSET_TYPE_LSL_TEXT;
        stored.running = true;
        part.items.push(stored);
    }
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

/// The running item's script through the frame, the run that installs the thread
/// the fan-out posts to. The sink's channel comes back held open for the run's
/// duration, and the run's own says are what the assertions read.
fn start_fanout_script(frame: &TerrainFrame) -> mpsc::Receiver<RegionNote> {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(FANOUT_ITEM_MAIN),
        part_id: Uuid::from_u128(FANOUT_PART),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, FANOUT_SCRIPT, true, sink, shipped_layout())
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

/// One over-bound answer reports once for a prim whose inventory carries two LSL
/// items, and the post under both caps reaches the script beside it.
#[test]
fn an_over_bound_post_reports_once_for_a_prim_of_two_scripts() {
    let frame = fanout_frame();
    let notes = start_fanout_script(&frame);
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(FANOUT_PART))
        .expect("the stored part has no local id");

    let door = Arc::new(FanoutDoor {
        calls: Mutex::new(Vec::new()),
        pending: Mutex::new(vec![
            // The over-bound post: the request id a byte past the cap, the body
            // under its own, so the check reads the id's pair as
            // `http_post_bound.rs` records.
            vec![(
                local,
                HttpResponsePost {
                    request_id: vec![b'i'; FANOUT_KEY_BYTES + 1],
                    status: 200,
                    body: vec![b'x'; 8],
                },
            )],
            // The post under both caps: the module's own 36-character id text
            // and a body well inside, which reports nothing and must be heard.
            vec![(
                local,
                HttpResponsePost {
                    request_id: vec![b'a'; 36],
                    status: 200,
                    body: vec![b'y'; 8],
                },
            )],
        ]),
        drains: AtomicUsize::new(0),
    });
    frame
        .set_http_request_door(Some(Arc::clone(&door) as Arc<dyn HttpRequestDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let refusals = |metrics: &str| -> u64 {
        metrics
            .lines()
            .find(|line| {
                line.starts_with(
                    "ferroan_limit_hits_total{limit=\"script.http-response-post-bytes\",action=\"refuse\"}",
                )
            })
            .and_then(|line| line.rsplit(' ').next())
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    };
    let before = refusals(&ferroan_diag::metrics());

    // The frame's loop pumps the door: wait for the readout and for the script
    // to hear the post under the caps, then let the pass settle before counting,
    // the order the notecard fan-out's run keeps so a mid-pass observation cannot
    // stand in for the finished one.
    let deadline = Instant::now() + FANOUT_WAIT;
    let mut says: Vec<String> = Vec::new();
    let mut reported = false;
    let mut heard = false;
    loop {
        while let Ok(note) = notes.try_recv() {
            if let RegionNote::Says(more) = note {
                for say in more {
                    says.push(String::from_utf8_lossy(&say.message).into_owned());
                }
            }
        }
        reported |= refusals(&ferroan_diag::metrics()).saturating_sub(before) >= 1;
        heard |= says.iter().any(|say| say == "fanout-heard");
        if reported && heard {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the fan-out neither reported the over-bound post nor delivered the one under the caps: \
             reported {reported}, heard {heard}, says {says:?}"
        );
        std::thread::sleep(FANOUT_TICK);
    }
    std::thread::sleep(Duration::from_millis(50));

    assert_eq!(
        refusals(&ferroan_diag::metrics()).saturating_sub(before),
        1,
        "the over-bound post did not report exactly once for the prim, which holds two LSL items"
    );
    assert!(
        says.iter().any(|say| say == "fanout-entered"),
        "the running script never entered: {says:?}"
    );
    assert!(
        heard,
        "the post under both caps never reached the script, so this run's silence proves nothing: \
         {says:?}"
    );
}
