// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The engine's `HttpInFlightThrottle` off, against the control the pin's own
//! recording carries: `fixtures/script-oracle/sleeps.txt`'s `http-capped`
//! section (Q271, P4.19o) runs the same refused call twice — once with the
//! switch on and once with `[InWorldz.Phlox] HttpInFlightThrottle = false` set
//! on the region's config (`Sleeps.cs` 289, 653-662) — and records
//! `capped wake 80` against `capped-off wake none`, the refusal shouted the
//! same either way (`Sleeps.cs` 695-698, 720-723). The fixture guard at
//! `crates/ferroan-scripting/src/sleeps.rs` 289-308 holds the nine lines; this
//! is the run that produces them.
//!
//! [`HTTP_CAPPED_DELAY_MS`] sits behind that one switch at two of the handler's
//! three reads: the throttle refusal's (`frame.rs` 19123) and the capped start's
//! (19326). Both are driven here, on and off, through the region-start path the
//! production start runs and the real bridge, so a handler that dropped a guard
//! parks 80 ms with the switch off and one that dropped the sleep parks nothing
//! with it on. The park the switch-on side must answer is the recording's own
//! `capped wake 80` line read under the fixture's digest, and not the constant
//! the handler rides: the constant is the expected value nowhere in this file,
//! so a constant moved off the pin's figure reddens the run beside one that
//! drops a sleep. Each pair is the control for the other: the same call, the
//! same door answers, the same path, and only the config's key between them.
//!
//! The refusal's text is anchored to the same recording beside the park. This is
//! the one `llHTTPRequest` refusal the `http-requests` set does not carry — that
//! recording holds no throttle refusal at all — while every other refusal the row
//! ports is compared byte for byte there, so without this run a handler that
//! rewrote or dropped the shout would pass the workspace. Both refusal runs' says
//! are therefore compared to the recording's own `said` and `said-off` lines,
//! decoded from the fixture's hex under its digest and its pin header, and both
//! capped runs' says are compared empty: the cap answers the all-zeros key with
//! no shout (`LSLSystemAPI.cs` 15176-15179), which is the other half of the
//! refusal's shape and why the two runs' say lists differ.
//!
//! Three things differ from the recording and are not what this measures. The
//! recording's refusal is *earned* — the module's per-prim burst of three
//! empties on the fourth call in a stopped-rate second (`Sleeps.cs` 678-694) —
//! where the stub below refuses the first; the two gated reads sit after the
//! door's answer either way. The recording drives the call from a `touch_start`
//! and this drives it from `state_entry`, the handler being the same body and
//! the park its own. And the recording's harness reads the wake off a frozen
//! engine clock while this reads `RegionScriptOutcome::Started`'s own seconds,
//! compared the way `notecard_replay.rs` 1792 compares a recorded wake.
//!
//! What this does not reach is the handler's first read — the queue-pressure
//! park at `frame.rs` 19087-19103, which needs a genuinely full queue and the
//! frame exposes no public post to fill one with. `http_pressure.rs`'s module
//! doc records that gap and carries `queue_pressure_sleep`'s own readings; with
//! no script runtime the depth reads `None` and the park is none either way, so
//! an off run cannot tell that read apart here.

use super::*;
use crate::http_request::HttpStartOutcome;
use ferroan_scripting::HttpResponsePost;
use sha2::{Digest, Sha256};

/// The recording's own URL (`Sleeps.cs` 49): a reserved TLD no resolver
/// answers, which the pin's filter lets through on the DNS error. The stub
/// answers the filter, so nothing resolves it on either side.
const THROTTLE_URL: &str = "http://oracle.invalid/sleeps";

/// The two stored parts' local ids, far enough apart that no part's owner or
/// item id collides with the other's.
const FIRST_PART: u128 = 37210;
const SECOND_PART: u128 = 37230;

/// DEBUG_CHANNEL, the channel the recording's `said` lines carry and the one
/// the handler's first shout rides (`sleeps.txt` 73, 77).
const DEBUG_CHANNEL: i32 = 2147483647;

/// The pin the `sleeps` recording is of, the literal `sleeps.rs` binds to
/// REFERENCES.md's OpenSim-Tranquillity row.
const SLEEPS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The recording's `http-capped` section in its own right: its lines in the
/// recording's order, stopping at the next section's heading, so no reader of
/// the section can reach a neighbouring one's lines. The digest is checked
/// first, so what the readers below return are the pinned recording's and not
/// an edited copy's, and the pin header is checked beside it for the same
/// reason `sleeps.rs` 130-131 checks it.
fn the_http_capped_section() -> Vec<String> {
    let text = include_str!("../../../../../fixtures/script-oracle/sleeps.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/sleeps.sha256");
    let measured: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        measured,
        digest.trim(),
        "the digest does not cover sleeps.txt, so the lines read below are not the \
         pinned recording's"
    );
    let all: Vec<&str> = text.lines().collect();
    let pin_line = format!("pin {SLEEPS_PIN}");
    assert!(
        all.iter().any(|line| *line == pin_line),
        "sleeps.txt is not the recording at {SLEEPS_PIN}"
    );
    let mut section: Vec<String> = Vec::new();
    let mut inside = false;
    for line in &all {
        if *line == "section http-capped" {
            inside = true;
            section.push((*line).to_owned());
            continue;
        }
        if inside {
            if line.starts_with("section ") {
                break;
            }
            section.push((*line).to_owned());
        }
    }
    assert_eq!(
        section.first().map(String::as_str),
        Some("section http-capped"),
        "the recording holds no http-capped section"
    );
    section
}

/// The park the recording's switch-on side left, in the seconds
/// `RegionScriptOutcome::Started`'s `sleep` carries: the section's
/// `capped wake 80` line, the figure the pin's engine left when the switch
/// parks the refusal and the capped start alike (`Sleeps.cs` 692-694), the
/// line the fixture guard at `sleeps.rs` 289-308 holds. The handler's own
/// constant is not the expected value here: a constant moved off the pin's
/// figure reddens this run beside one that drops a sleep, the recording being
/// the anchor on both sides, the way the refusal's text is.
fn the_pin_s_capped_park() -> f32 {
    let section = the_http_capped_section();
    let line = section
        .iter()
        .find(|line| line.starts_with("capped wake "))
        .unwrap_or_else(|| panic!("the http-capped section carries no `capped wake` line"));
    let wake: u32 = line
        .strip_prefix("capped wake ")
        .and_then(|rest| rest.trim().parse().ok())
        .unwrap_or_else(|| panic!("the capped wake is a figure, not none: {line}"));
    assert!(
        wake > 0,
        "the recording parks nothing with the switch on: {line}"
    );
    wake as f32 / 1000.0
}

/// The refusal the pin's server shouted, read off the recording rather than
/// written here: the section carries the bytes on both sides of the switch
/// (`said` at 73 with the throttle on and `said-off` at 77 with it off), the
/// tool hexed them off `h.SaidOn`'s DEBUG_CHANNEL entry (`Sleeps.cs`
/// 695-698, 720-723). Returning them is what anchors the handler's text to
/// the pin: a handler that rewrote or dropped the shout reads different bytes
/// than the ones this run produces, and the literal in `frame.rs` is not the
/// expected value anywhere in this file.
fn the_pin_s_refusal() -> (Vec<u8>, Vec<u8>) {
    let section = the_http_capped_section();
    let hex_of = |prefix: &str| -> Vec<u8> {
        let line = section
            .iter()
            .find(|line| line.starts_with(prefix))
            .unwrap_or_else(|| panic!("the http-capped section carries no {prefix} line"));
        let rest = match line.strip_prefix(prefix) {
            Some(rest) => rest,
            None => panic!("the {prefix} line has no rest: {line}"),
        };
        let (channel, hex) = rest
            .split_once(' ')
            .unwrap_or_else(|| panic!("a {prefix} line carries channel and hex: {line}"));
        assert_eq!(
            channel.parse::<i32>(),
            Ok(DEBUG_CHANNEL),
            "the refusal is not on DEBUG_CHANNEL: {line}"
        );
        let bytes: Vec<u8> = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let two =
                    std::str::from_utf8(pair).unwrap_or_else(|error| panic!("the hex: {error}"));
                u8::from_str_radix(two, 16).unwrap_or_else(|error| panic!("the hex: {error}"))
            })
            .collect();
        assert!(!bytes.is_empty(), "the {prefix} line carries no bytes");
        bytes
    };
    (hex_of("said "), hex_of("said-off "))
}

/// The door stub the two runs install: the answers the handler's gated reads
/// need, and the record of the calls it took, so a test proves which path ran
/// and not merely how long the script parked. The two answers are atomics
/// because one frame serves both runs and the door is installed once.
struct ThrottleDoor {
    /// `check_throttle`'s answer: false is the pin's refusal — the prim's or the
    /// owner's bucket empty — and true lets the call through to `start`.
    throttled: AtomicBool,
    /// `start`'s `capped`: the plugin's in-flight cap refused without starting
    /// (`AsyncCommand/Plugins/HttpRequest.cs` 182-194), which is the pin's
    /// `out capped` the body reads at 15176-15179.
    capped: AtomicBool,
    calls: Mutex<Vec<String>>,
}

impl HttpRequestDoor for ThrottleDoor {
    fn check_throttle(&self, local: u32, owner: Uuid) -> Result<bool, HttpDoorError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("throttle {local} {owner}"));
        Ok(self.throttled.load(Ordering::SeqCst))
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
        let capped = self.capped.load(Ordering::SeqCst);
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
            request_id: if capped {
                Uuid::nil()
            } else {
                Uuid::from_u128(37220)
            },
            capped,
        })
    }

    fn drain(&self) -> Vec<(u32, HttpResponsePost)> {
        // Nothing completes: the refused call never starts, and the capped one
        // starts nothing the pin's plugin would track.
        Vec::new()
    }

    fn forget(&self, local: u32, item: Uuid) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("forget {local} {item}"));
    }
}

/// One stored prim with the running LSL item it carries, and the item the
/// region start takes: the shape `remote_data_door_frame` builds for Q443's
/// handler tests, per part so two runs on one frame do not share an item.
fn stored_part(local: u128) -> (ObjectPart, RegionScriptItem) {
    let part_id = Uuid::from_u128(local);
    let mut part = crate::xml::blank_part();
    part.uuid = part_id;
    part.owner_id = Uuid::from_u128(local + 1);
    let mut running = crate::xml::blank_item(1);
    running.item_id = Uuid::from_u128(local + 2);
    running.inv_type = INV_TYPE_LSL;
    running.running = true;
    part.items.push(running);
    (
        part,
        RegionScriptItem {
            item_id: Uuid::from_u128(local + 2),
            part_id,
            asset_id: Uuid::nil(),
        },
    )
}

/// A frame with the engine's switch set, holding the two parts and their items.
/// The switch is the frame's own reading of `[InWorldz.Phlox]
/// HttpInFlightThrottle` (`frame/scene_open.rs` 192, 353) taken through the public
/// constructor the region's start uses, so the test turns the real key and not a
/// test-only field — the way the pin's harness sets it
/// (`Sleeps.cs` 218: `cfg.Configs["InWorldz.Phlox"].Set(...)`).
fn throttle_frame(in_flight_throttle: bool) -> (TerrainFrame, [RegionScriptItem; 2]) {
    let value = if in_flight_throttle { "true" } else { "false" };
    let config = Config::parse(&format!(
        "[Startup]\nphysics = Jolt\n[InWorldz.Phlox]\nChatThrottle = false\nHttpInFlightThrottle = {value}\n"
    ))
    .expect("the test's own config parses");
    let (first, first_item) = stored_part(FIRST_PART);
    let (second, second_item) = stored_part(SECOND_PART);
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![first, second],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .expect("the frame opens");
    (frame, [first_item, second_item])
}

/// One run: the stub's two answers set, the door installed, the item started
/// through the region-start path with the recording's own call, and the seconds
/// the start left parked read back beside the calls the stub took and the says
/// the start's first drive made — the handler's first shout rides the answer, so
/// it is in there on DEBUG_CHANNEL as `remote_load_replay.rs` 3105-3117 reads
/// one.
fn park(
    frame: &TerrainFrame,
    door: &Arc<ThrottleDoor>,
    item: RegionScriptItem,
    throttled: bool,
    capped: bool,
) -> (f32, Vec<String>, Vec<HostSay>) {
    door.calls.lock().unwrap().clear();
    door.throttled.store(throttled, Ordering::SeqCst);
    door.capped.store(capped, Ordering::SeqCst);
    frame
        .set_http_request_door(Some(Arc::clone(door) as Arc<dyn HttpRequestDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();
    let source = format!(
        "default {{\n    state_entry() {{\n        llHTTPRequest(\"{THROTTLE_URL}\", [], \"\");\n    }}\n}}\n"
    );
    let started = frame
        .start_region_script(
            item,
            source.as_bytes(),
            true,
            Box::new(|_| {}),
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    match started {
        RegionScriptOutcome::Started { sleep, says, .. } => {
            (sleep, door.calls.lock().unwrap().clone(), says)
        }
        other => panic!("the item did not start: {other:?}"),
    }
}

/// The recording's control on both gated reads: the refusal parks the
/// recording's own wake figure with the switch on and nothing with it off, on
/// the throttle refusal and on the capped start alike — and the call record
/// says the two runs took the two different paths the switch gates, not one
/// path twice. The refusal's shouted text and the park figure are read off the
/// same recording, so the one `llHTTPRequest` refusal the `http-requests` set
/// does not carry is anchored to the pin here and not to the literal or the
/// constant in `frame.rs`.
#[test]
fn the_in_flight_throttle_off_parks_nothing_on_either_refusal() {
    let door = Arc::new(ThrottleDoor {
        throttled: AtomicBool::new(false),
        capped: AtomicBool::new(false),
        calls: Mutex::new(Vec::new()),
    });
    let owner = Uuid::from_u128(FIRST_PART + 1);
    let (on_refusal, off_refusal) = the_pin_s_refusal();
    let on_park = the_pin_s_capped_park();

    // ── The switch on: the recording's `capped wake 80` ──────────────────────
    let (on_frame, on_items) = throttle_frame(true);

    // The throttle refusal: the door refuses, so the handler answers before the
    // filter and before the start, and the recording's figure is the refusal's
    // own park.
    let (sleep, calls, says) = park(&on_frame, &door, on_items[0], false, false);
    assert!(
        (sleep - on_park).abs() < 1e-6,
        "the switch on did not park the refusal on the recording's wake figure: {sleep}"
    );
    assert_eq!(
        calls.len(),
        1,
        "the refusal's call took the door {} times, not once: {calls:?}",
        calls.len()
    );
    assert!(
        calls[0].starts_with("throttle ") && calls[0].ends_with(&format!(" {owner}")),
        "the refusal did not carry the prim's own owner to the throttle: {:?}",
        calls[0]
    );
    // The shout the pin's server heard, byte for byte: the recording's `said`
    // line with the throttle on, which is the only place in either recording the
    // refusal's text is carried.
    assert_eq!(
        says,
        vec![HostSay {
            channel: DEBUG_CHANNEL,
            message: on_refusal.clone(),
        }],
        "the refusal did not shout what the pin's server shouted"
    );

    // The capped start: the throttle lets the call through, the filter admits
    // the URL and the option walk is clean, so the start's cap is what refuses.
    let (sleep, calls, says) = park(&on_frame, &door, on_items[1], true, true);
    assert!(
        (sleep - on_park).abs() < 1e-6,
        "the switch on did not park the capped start on the recording's wake figure: {sleep}"
    );
    assert_eq!(
        calls.len(),
        3,
        "the capped start took the door {} calls, not three: {calls:?}",
        calls.len()
    );
    assert_eq!(
        calls[1],
        format!("allowed {THROTTLE_URL}"),
        "the filter did not run on the script's own URL: {:?}",
        calls[1]
    );
    // The cap refuses with the all-zeros key and no shout (15176-15179), which
    // is the other half of the refusal's shape and the reason the two runs' say
    // lists differ.
    assert!(
        says.is_empty(),
        "the capped start shouted, which the cap's refusal does not: {says:?}"
    );
    // The start's own arguments: the URL is the script's and the three counts
    // are the clean option walk's — no parameter, the nine simulator headers
    // and no body. The grouping UUID is the measured part of it: this run's prim
    // is the group's *second* part, and `m_host.ParentGroup?.UUID ??
    // m_host.UUID` (15170, the group's UUID being its root part's,
    // `SceneObjectGroup.cs` 2033-2036) groups the cap by the first part's UUID,
    // not by the calling prim's own — which is the first run's owner assertion's
    // other half, `CheckThrottle` taking the calling prim's owner (15059) while
    // the start takes the group's root.
    let object = Uuid::from_u128(FIRST_PART);
    assert!(
        calls[2].starts_with("start ")
            && calls[2].ends_with(&format!(" {object} {THROTTLE_URL} 0 9 0")),
        "the start did not carry the script's own arguments to the door: {:?}",
        calls[2]
    );

    // ── The switch off: the recording's `capped-off wake none` ───────────────
    let (off_frame, off_items) = throttle_frame(false);

    let (sleep, calls, says) = park(&off_frame, &door, off_items[0], false, false);
    assert_eq!(
        sleep, 0.0,
        "the switch off still parked the refusal, as the recording's control says \
         it does not: {sleep}"
    );
    assert_eq!(
        calls.len(),
        1,
        "the switch off changed the refusal's path, which the control says it does \
         not: {calls:?}"
    );
    // The control's own shout line, `said-off`: the switch takes the park away
    // and leaves the text, so this run is compared to the recording's off line
    // and not to the on one.
    assert_eq!(
        says,
        vec![HostSay {
            channel: DEBUG_CHANNEL,
            message: off_refusal.clone(),
        }],
        "the switch off changed the refusal's shout, which the control says it does \
         not"
    );

    let (sleep, calls, says) = park(&off_frame, &door, off_items[1], true, true);
    assert_eq!(
        sleep, 0.0,
        "the switch off still parked the capped start, as the recording's control \
         says it does not: {sleep}"
    );
    assert_eq!(
        calls.len(),
        3,
        "the switch off changed the capped start's path, which the control says it \
         does not: {calls:?}"
    );
    assert!(
        says.is_empty(),
        "the switch off made the capped start shout: {says:?}"
    );
}
