// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q372's review FIX, end to end through the real path: a reset before the
//! response delivers no event.
//!
//! The plan's oracle for this row (P4.F3.8) names the case "A reset before
//! the response (no event)"; the pin releases the item's outstanding
//! `llHTTPRequest` requests on reset — `HttpRequestPlugin.RemoveEvents` and
//! `StopHttpRequestsInCore` (`LSLSystemAPI.cs` 826, 829-836 at Pin10
//! `7dbaf74dd6`) — and drops the late response (`HttpRequest.cs` 81-86,
//! 210-224). The pin's own cleanup test drives the reset from chat
//! (`ScriptCleanupTests.cs` 365-386); the region-level replay carries no
//! reset section, because the replay has no listen-injection seam at region
//! level and a self-driven reset script never settles. This run is the
//! gap's coverage instead, in the shape the per-region cap's door test gave
//! its oracle case (`docs/found/Q372.md` records both): the frame with the
//! real [`ScriptHttpRequestDoor`] over the real [`ScriptHttp`], an inline
//! gated transport in place of the pin's `HttpClient`, and the script started
//! through the region-start path the production region start runs.
//!
//! The run: the script's `state_entry` says "requested", starts one request
//! at the held route — the transport holds the send — sleeps half a second
//! and calls `llResetScript`; the `http_response` handler says "event". The
//! reset runs the frame's release hook (installed with the door, run by
//! `apply_reset` on the script thread — the pin's `OnScriptReset` place),
//! which forgets the request and stops the in-flight send's entry. The test
//! waits for the second "requested" — the fresh `state_entry`, which the
//! hook's synchronous run precedes, so by then the entry is stopped —
//! releases the held send, and holds a window over the response: the
//! stopped entry completes nothing (`HttpRequestModule.cs` 766's `Removed`
//! guard), so no event is delivered and "event" is never said.
//!
//! The loop is the script's own: each reset starts a fresh cycle that never
//! settles, which the replay's sections avoid by answering a script that is
//! still held. The run asserts inside the first cycles and stops; the
//! transport's gate keeps every later send from answering, and dropping the
//! release channel at the end lets the door's worker drain its queue with
//! instant failures instead of hanging it for its timeout.
//!
//! What the run proves, and what a wrong implementation does instead:
//!
//! - with the release hook wired, the stopped response completes nothing:
//!   no "event", no `http_response` in the ran trace however it would have
//!   landed, and `dropped_count` stays 0 — the release went through the
//!   stop, not through the drain's ownership check;
//! - with the hook's call removed from `apply_reset`, the released response
//!   applies to the still-tracked entry and completes: the frame posts it,
//!   and the script's own reset cycle then drops it from the posted queue
//!   before any drive runs it — "event" is never said, but the ran trace
//!   carries the `http_response` under `false`, which is the witness the
//!   say alone is not (the queue clear would hide the post from it);
//! - with the hook installed but the release deferred (a queued note or a
//!   polled drain), the release could land after the fresh `state_entry`'s
//!   own request is tracked — the second "requested" is the witness that
//!   the run releases only after the synchronous release has run.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use ferroan_region::script_http::{Dns, HttpConfig, ScriptHttp};
use ferroan_region::script_http_door::{HttpWire, HttpWireResult, ScriptHttpRequestDoor};
use ferroan_scene::http_request::HttpRequestDoor;
use ferroan_scene::notecard::ASSET_TYPE_LSL_TEXT;
use ferroan_scene::{
    EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup, ObjectPart, RegionNote,
    RegionScriptItem, TerrainFrame, blank_part,
};
use ferroan_scripting::RanEvent;
use uuid::Uuid;

/// The longest the run waits for the first two cycles' marks. The script's
/// own half-second sleeps reach the second "requested" in about a second;
/// the bound carries a loaded host with room, as the replay's wait does.
const RESET_WAIT: Duration = Duration::from_secs(30);

/// The window held over the released response: the frame pumps every tick
/// and the replay's quiet window is 1.5 s, so a delivery that was going to
/// happen has landed well inside this.
const RESET_QUIET: Duration = Duration::from_secs(3);

/// The run's ids, in the row's own 0x372 block: the placed prim the replay's
/// sections share, and the item and asset this run's own.
const RESET_PART: u128 = 0x1111;
const RESET_ITEM: u128 = 0x372_0035;
const RESET_ASSET: u128 = 0x372_0045;
const PRIM_OWNER: u128 = 0x2222;
const PRIM_NAME: &str = "Prim";
const PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// The route's port. The replay's sections carry 45371-45377 and 45399;
/// this run's own, so no two runs in the tree share one. The transport is
/// inline, so the port matters only to the outbound filter's exception line
/// the module's config carries, as in the replay.
const RESET_PORT: i32 = 45_378;

/// The debug channel the shouts ride (`SlConst.cs` 77).
const DEBUG_CHANNEL: i32 = 2147483647;

/// The script: say, ask, sleep, reset — and answer the event with a mark.
/// The reset is the script's own, which is why the loop never settles and
/// the run stops inside the first cycles.
const RESET_SCRIPT: &str = r#"default
{
    state_entry()
    {
        llSay(0, "requested");
        llHTTPRequest("http://127.0.0.1:45378/held", [], "");
        llSleep(0.5);
        llResetScript();
    }

    http_response(key id, integer status, list metadata, string body)
    {
        llSay(0, "event");
    }
}
"#;

/// The module's config for this run: the pin's defaults with this run's port
/// through the outbound filter's exception line, and the four rate fields
/// raised so no call the script makes is rate-throttled — the script's cycles
/// ask twice a second, and a throttle refusal would stop it.
fn reset_config() -> HttpConfig {
    let mut config = HttpConfig::pin_defaults(0);
    config.except = format!("127.0.0.1:{RESET_PORT}");
    config.prim_per_sec = 1000.0;
    config.prim_burst = 50.0;
    config.owner_per_sec = 1000.0;
    config.owner_burst = 50.0;
    config
}

/// The placed prim the script rezzes into, as the replay's sections build
/// theirs: the owner, the default shape, no scale, the run's name and UUID,
/// at the replay's position with an identity rotation and no velocity.
fn reset_part() -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(RESET_PART);
    part.owner_id = Uuid::from_u128(PRIM_OWNER);
    part.name = PRIM_NAME.to_owned();
    part.group_position = PRIM_AT;
    part.velocity = [0.0; 3];
    part.rotation = [0.0, 0.0, 0.0, 1.0];
    part.items.push(InventoryItem {
        item_id: Uuid::from_u128(RESET_ITEM),
        parent_part_id: Uuid::nil(),
        asset_id: Uuid::from_u128(RESET_ASSET),
        parent_id: Uuid::nil(),
        inv_type: INV_TYPE_LSL,
        asset_type: ASSET_TYPE_LSL_TEXT,
        name: "script".to_owned(),
        description: String::new(),
        creation_date: 0,
        creator_id: Uuid::nil().to_string(),
        xml_creator_data: None,
        owner_id: Uuid::nil(),
        last_owner_id: Uuid::nil(),
        group_id: Uuid::nil(),
        next_permissions: 0,
        current_permissions: 0,
        base_permissions: 0,
        everyone_permissions: 0,
        group_permissions: 0,
        flags: 0,
        experience_id: Uuid::nil(),
        running: true,
        perms_granter: Uuid::nil(),
        perms_mask: 0,
        owner_changed: false,
    });
    part
}

/// The frame: one group holding the placed part. The script thread and its
/// [`SharedRuntime`] come with the frame's own construction, and the door's
/// release hook rides the runtime when the test installs the door — the
/// production wiring, not a test seam.
fn reset_frame() -> Arc<TerrainFrame> {
    Arc::new(
        TerrainFrame::with_objects(
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![reset_part()],
            }]),
            None,
        )
        .unwrap(),
    )
}

/// The path a wire's URL names, as the replay reads it off the request line.
fn wire_path(wire: &HttpWire) -> String {
    match wire.url.find("://") {
        Some(scheme) => {
            let rest = &wire.url[scheme + 3..];
            match rest.find('/') {
                Some(slash) => rest[slash..].to_owned(),
                None => "/".to_owned(),
            }
        }
        None => wire.url.clone(),
    }
}

/// The gated transport: every send is recorded, then waits for the test's
/// release on the one channel; the answer is the route's own. The timeout
/// keeps a test that failed before its release from hanging the door's
/// worker, and a timeout's or a dropped channel's answer is the pin's own
/// failure shape — which the module completes as nothing for a stopped
/// entry and as 499 for a tracked one, neither of which the run asserts on
/// after its window.
struct GatedTransport {
    seen: Arc<Mutex<Vec<String>>>,
    hold: mpsc::Receiver<()>,
}

impl GatedTransport {
    fn run(&self, wire: HttpWire) -> HttpWireResult {
        let path = wire_path(&wire);
        self.seen.lock().unwrap().push(path);
        match self.hold.recv_timeout(Duration::from_secs(60)) {
            Ok(()) => {}
            Err(_) => {
                return HttpWireResult::Failure {
                    status_code: None,
                    message: "the held send was never released".to_owned(),
                };
            }
        }
        HttpWireResult::Response {
            status: 200,
            location: None,
            body: "held-body".to_owned(),
            content_length: Some("held-body".len() as i64),
        }
    }

    /// The handle to the sends the transport saw, taken before the transport
    /// moves into the door's worker.
    fn seen_handle(&self) -> Arc<Mutex<Vec<String>>> {
        Arc::clone(&self.seen)
    }
}

/// The transport closure the door takes: one send at a time on the door's
/// worker thread, every send recorded, every answer the gate's own.
fn wire_transport(
    transport: GatedTransport,
) -> impl FnMut(HttpWire) -> HttpWireResult + Send + 'static {
    move |wire: HttpWire| transport.run(wire)
}

/// The real module over this crate's request module and the real door over
/// it, with the gated transport and the engine's `HttpInFlightThrottle` on,
/// as the replay's door is built.
fn reset_door(transport: GatedTransport) -> Arc<ScriptHttpRequestDoor> {
    let module = Arc::new(Mutex::new(
        ScriptHttp::new(reset_config(), &Dns::default()).unwrap(),
    ));
    Arc::new(ScriptHttpRequestDoor::new(
        module,
        Dns::default(),
        wire_transport(transport),
        true,
    ))
}

/// Everything the sink handed over, in order. A fault or a kill is a failure
/// of the run itself — a refusal stops the script, and the run's marks never
/// arrive — so it panics here with the reason rather than stalling the wait.
#[derive(Default)]
struct Notes {
    says: Vec<ferroan_scene::HostSay>,
    /// The drives' completion notes as the engine hands them: the event and
    /// whether it ran (`true`) or a queue clear dropped it without running
    /// (`false`). The run's delivery trace reads this list — a response the
    /// release stopped is never posted, so no `http_response` appears here
    /// in either field.
    ran: Vec<(RanEvent, bool)>,
}

impl Notes {
    fn push(&mut self, note: RegionNote) {
        match note {
            RegionNote::Says(more) => self.says.extend(more),
            RegionNote::Ran(more) => self.ran.extend(more),
            RegionNote::Fault(fault) => panic!("the session faulted: {fault}"),
            RegionNote::Killed { message } => panic!("the script was killed: {message}"),
        }
    }

    /// The `http_response` entries of the ran trace, however they landed.
    fn http_ran(&self) -> Vec<(RanEvent, bool)> {
        self.ran
            .iter()
            .copied()
            .filter(|(event, _)| *event == RanEvent::HttpResponse)
            .collect()
    }

    /// The channel-0 lines as text, in order.
    fn lines(&self) -> Vec<String> {
        self.says
            .iter()
            .filter(|say| say.channel == 0)
            .map(|say| String::from_utf8_lossy(&say.message).into_owned())
            .collect()
    }

    /// The DEBUG_CHANNEL shouts, as text — a refusal or a throttle shout
    /// lands here, and this run expects none.
    fn shouts(&self) -> Vec<String> {
        self.says
            .iter()
            .filter(|say| say.channel == DEBUG_CHANNEL)
            .map(|say| String::from_utf8_lossy(&say.message).into_owned())
            .collect()
    }

    fn count(&self, line: &str) -> usize {
        self.lines().iter().filter(|said| *said == line).count()
    }
}

/// Collects the sink's notes until `want(notes)` or the deadline, as the
/// replay's collect does.
fn collect_into(rx: &mpsc::Receiver<RegionNote>, notes: &mut Notes, want: impl Fn(&Notes) -> bool) {
    let until = Instant::now() + RESET_WAIT;
    while !want(notes) {
        let left = until.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "the flow stalled: {:?}", notes.lines());
        match rx.recv_timeout(left.min(Duration::from_millis(200))) {
            Ok(note) => notes.push(note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the sink went away: {:?}", notes.lines())
            }
        }
    }
}

/// The gate's sender, in a newtype the test declares after the door. Rust
/// drops locals in reverse declaration order, so a failed assertion unwinds
/// through the channel's close first: every held and queued send answers the
/// failure shape at once and the door's drop-join returns at once, instead of
/// the worker burning its 60-second timeout per send on the failure path the
/// run exists to keep honest — the shape the door's own drop test carries,
/// with the close standing in for its release send.
struct ReleaseGate(mpsc::Sender<()>);

/// The run: a reset before the response delivers no event.
#[test]
fn a_reset_before_the_response_delivers_no_event() {
    let frame = reset_frame();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let transport = GatedTransport {
        seen: Arc::new(Mutex::new(Vec::new())),
        hold: release_rx,
    };
    let seen = transport.seen_handle();
    let door = reset_door(transport);
    // The sender moves into the guard only now, so the guard is the local
    // declared after the door and the first to drop when an assertion
    // unwinds, closing the channel while the worker is still held.
    let release = ReleaseGate(release_tx);
    // The production install: the door reaches the frame, and the frame puts
    // the release hook on the script thread's runtime with it.
    frame
        .set_http_request_door(Some(Arc::clone(&door) as Arc<dyn HttpRequestDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: ferroan_scene::RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(RESET_ITEM),
        part_id: Uuid::from_u128(RESET_PART),
        asset_id: Uuid::from_u128(RESET_ASSET),
    };
    let outcome = frame
        .start_region_script(
            item,
            RESET_SCRIPT.as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let _ = outcome;

    let mut notes = Notes::default();
    // Phase one: the first cycle asked and was reset — the second "requested"
    // is the fresh `state_entry`, which the hook's synchronous run precedes.
    collect_into(&rx, &mut notes, |notes| notes.count("requested") >= 2);
    assert!(
        notes.shouts().is_empty(),
        "the run shouted before the release: {:?}",
        notes.shouts()
    );
    // The first send reached the wire: the release below answers a send the
    // transport really ran, so the window's silence is not a send that never
    // left.
    let sent = seen.lock().unwrap().len();
    assert!(sent >= 1, "the held send never reached the wire");

    // The release: the held send answers now, after the reset — and after
    // the reset's release has run, the second mark being its witness.
    release.0.send(()).unwrap();

    // Phase two: the window over the answered send. The frame pumps every
    // tick and the script thread drives every post, so an event that was
    // going to be delivered is delivered inside this.
    let until = Instant::now() + RESET_QUIET;
    while Instant::now() < until {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(note) => notes.push(note),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the sink went away: {:?}", notes.lines())
            }
        }
    }

    // The verdicts: no event, no shout, and the release went through the
    // stop — the stopped entry completed nothing, so the drain never saw a
    // response to drop, and `dropped_count` stayed 0. A run whose release
    // only forgot the id would answer the window with a drop instead.
    assert!(
        notes.count("event") == 0,
        "the reset's late response was delivered: {:?}",
        notes.lines()
    );
    // The delivery's own trace, and the witness the say alone is not: the
    // script's reset cycle clears the posted queue every half-second, so a
    // response the release failed to stop is posted by the frame and then
    // dropped by the next reset's queue clear — never said, but in the ran
    // trace under `false` (or delivered under `true`, were a drive to run it
    // first). The stopped entry completes nothing, so neither lands.
    assert!(
        notes.http_ran().is_empty(),
        "the reset's late response was posted: {:?}",
        notes.http_ran()
    );
    assert!(
        notes.shouts().is_empty(),
        "the run shouted in the window: {:?}",
        notes.shouts()
    );
    assert_eq!(
        door.dropped_count(),
        0,
        "the drain dropped a response the stop should have completed nothing for"
    );
    assert!(
        notes.lines().iter().all(|line| line == "requested"),
        "the run said an unexpected line: {:?}",
        notes.lines()
    );
    assert!(
        notes.count("requested") >= 2,
        "the cycles did not run: {:?}",
        notes.lines()
    );

    // Teardown: dropping the release channel answers every held and queued
    // send with the failure shape at once, so the door's worker drains its
    // queue instead of hanging on its timeout while the frame comes down.
    drop(release);
}
