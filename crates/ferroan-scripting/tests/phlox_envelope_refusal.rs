// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! P4.15's refusal of the Phlox carried-state envelope, against the pin's own
//! recording `fixtures/script-oracle/phlox-envelope.txt` (Q252).
//!
//! The C# side of the recording is `tools/script-oracle/Sets/PhloxEnvelope.cs`
//! (P4.15): the run rezzes a script on the pin's Phlox engine, lets it reach
//! the idle point a carried capture is taken at, and asks the engine for the
//! state exactly as an object serialization does — `PhloxEngine.GetXMLState`
//! (`PhloxEngine.cs` 1665-1689), whose answer is `CarriedStateXml` (1702-1715) over the
//! captured protobuf. The recording carries the real envelope's own shape
//! (the `Engine`, `UUID`, `Asset` and `Version` attributes, the
//! `<ScriptState>` child) and the fixture's envelope — the pin's writer over
//! the captured state with the four run-varying fields pinned, so the fixture
//! regenerates byte for byte.
//!
//! This binary is the refusal's proof, end to end through the real path:
//! [`ScriptThread::region_start_document`] answers the recording's envelope
//! with [`ScheduleError::PhloxEnvelope`], the report named the item and the
//! engine under `script.phlox-envelope` in the diagnostic ring (this binary's
//! one report under the route, so its one line is this call's — the pattern
//! `snapshot_refusal.rs` sets), the sink took nothing (the script is neither
//! reset nor started empty: the fixture script's `state_entry` says `entry`,
//! and an empty start would have said it), and nothing is held — the same
//! item refuses a second time rather than answering "already held", which a
//! held session would, and the run-time mark the arm published before the
//! read is retired with the refusal (Q510), so the frame reads no dead
//! session's records. The gate beside them classifies the recording's
//! envelope as the Phlox envelope and no other document as it: the first-line
//! `Phlox` alias and an unknown engine's name stay the form refusal the fresh
//! start falls back from, and the two names this reader takes — `YEngine` and
//! `XEngine` — pass the gate, a YEngine snapshot being P4.24a through P4.24e's
//! document and not a refusal of this row. The review's oversize window
//! runs through the same path: an envelope past Ferroan's document bound but
//! within the pin's own read cap (`MaxCarriedStateXmlChars`,
//! `PhloxEngine.cs` 1656, declined only above at 1726-1731) is classified by
//! the admission head gate from its opening tag — the `Engine` attribute
//! riding it before the blob (1707, 1711-1713) — and refuses the same way,
//! its oversized bytes never copied, its blob stretched from the recording's
//! own envelope to the cap's exact byte count.
//!
//! The ring's rate limiter keeps one line per route per minute, so exactly
//! one test here reports under the route, and the second and third refusals'
//! reports — the second start's and the oversize envelope's — are the
//! suppressed ones; the count assertion reads the item, not the route.

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use sha2::{Digest, Sha256};
use uuid::Uuid;

use ferroan_scripting::{
    CHANGED_REGION_START, DocumentError, EngineLayout, PHLOX_ENVELOPE_ROUTE, RegionNote,
    RegionSink, ScheduleError, ScriptThread, SessionId, StartRouting, plan_document,
};

/// The recording itself.
const RECORDING: &str = include_str!("../../../fixtures/script-oracle/phlox-envelope.txt");
/// The recording's script — the one the pin's run rezzed, and the source this
/// binary's starts carry.
const SCRIPT: &str = include_str!("../../../fixtures/script-oracle/phlox-envelope.lsl");
/// The recording's own digest file, as the sibling replay tests carry it.
const RECORDING_SHA256: &str =
    include_str!("../../../fixtures/script-oracle/phlox-envelope.sha256");
/// The Pin10 revision in `docs/REFERENCES.md`, which the recording names.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The pin's read cap on the envelope: `MaxCarriedStateXmlChars`
/// (`PhloxEngine.cs` 1656) = `((64 + 1) * 0x20000 + 2) / 3 * 4 + 1024`
/// (`RuntimeState.cs` 23, `MemoryInfo.cs` 26) = 11,360,600 characters; the
/// envelope is ASCII, so the cap's characters are bytes. The literals, not
/// this crate's constants: a test derived from a constant cannot kill a
/// mutation of it.
const PIN_CAP_BYTES: usize = 11_360_600;

/// Ferroan's document bound, `DOCUMENT_BYTES` = 8 * 1024 * 1024 = 8,388,608,
/// a literal for the same reason as the cap.
const DOCUMENT_BOUND_BYTES: usize = 8 * 1024 * 1024;

/// The longest a test waits for a note the start has not handed over yet.
const DRAIN: Duration = Duration::from_millis(250);

/// One recording line's value, `keyword<TAB>value`.
fn fact(keyword: &str) -> String {
    let prefix = format!("{keyword}\t");
    let value = RECORDING
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("the recording carries no {keyword} line"));
    value.to_owned()
}

/// The recording's `item` line, parsed.
fn item() -> Uuid {
    Uuid::parse_str(&fact("item")).expect("the recording's item is a UUID")
}

/// A sink that hands every note to the test, as `variables_restore.rs`'s does.
fn channel_sink() -> (RegionSink, Receiver<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    (sink, rx)
}

/// Every note the start handed over. A refusal hands none: the sink is empty
/// before the call returns, and the read ends at the first empty one.
fn drained_notes(notes: &Receiver<RegionNote>) -> Vec<RegionNote> {
    let mut seen = Vec::new();
    while let Ok(note) = notes.recv_timeout(DRAIN) {
        seen.push(note);
    }
    seen
}

/// The routing the start carries: the shipped layout, Phlox the default with
/// both engines loaded, as `variables_restore.rs`'s does.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The recording's envelope: its own SHA-256 line proves the extracted line
/// whole, and its attributes are the real run's — the same writer, the same
/// ids.
fn envelope() -> String {
    let envelope = fact("envelope");
    assert_eq!(
        sha256_hex(envelope.as_bytes()),
        fact("document"),
        "the envelope line is not the one the recording digests"
    );
    assert!(
        envelope.starts_with("<State Engine=\"InWorldz.Phlox\" ")
            && envelope.contains("Version=\"1\"")
            && envelope.contains(&format!("UUID=\"{}\"", fact("envelope-uuid")))
            && envelope.contains(&format!("Asset=\"{}\"", fact("envelope-asset")))
            && envelope.contains("<ScriptState>"),
        "the envelope is not the shape the recording names: {envelope}"
    );
    envelope
}

/// The recording's envelope with its blob stretched to exactly `total`
/// bytes: the pin writer's own opening and closing tags, and base64 filler
/// where the captured state was. The filler stands in for the captured
/// state — Ferroan never decodes the blob, and the pin's cap is the length
/// check at `SetXMLState` 1726-1731 — and an 'A' run is valid base64,
/// decoding to zeroes. The pin's own writer can never carry a blob this
/// large (a script's memory is `MemoryInfo.MAX_MEMORY`, 128 KiB,
/// `MemoryInfo.cs` 26); the window exists for the documents an object
/// brings from elsewhere, and the head is the recording's, digest-proven by
/// `envelope()`.
fn over_bound_envelope(total: usize) -> String {
    let envelope = envelope();
    let open = "<ScriptState>";
    let head_end = envelope
        .find(open)
        .expect("the recording's envelope carries the child")
        + open.len();
    let tail_start = envelope
        .find("</ScriptState>")
        .expect("the recording's envelope closes the child");
    assert!(tail_start > head_end, "the recording's blob is empty");
    let head = &envelope[..head_end];
    let tail = &envelope[tail_start..];
    assert!(
        total > head.len() + tail.len(),
        "the cap leaves room for a blob"
    );
    let mut out = String::with_capacity(total);
    out.push_str(head);
    out.push_str(&"A".repeat(total - head.len() - tail.len()));
    out.push_str(tail);
    assert_eq!(out.len(), total);
    assert!(
        out.starts_with("<State Engine=\"InWorldz.Phlox\" "),
        "the stretched envelope keeps the recording's head"
    );
    out
}

/// The recorded shape facts the gate and the worker must agree with.
fn recorded_shape() {
    assert_eq!(
        RECORDING_SHA256.trim(),
        sha256_hex(RECORDING.as_bytes()),
        "phlox-envelope.sha256 is not the digest of phlox-envelope.txt"
    );
    assert_eq!(
        RECORDING
            .lines()
            .next()
            .map(|line| line.strip_prefix("pin ").unwrap_or_default())
            .unwrap_or_default(),
        PIN,
        "the recording is not generated at the Pin10 revision"
    );
    let script = RECORDING
        .lines()
        .find_map(|line| line.strip_prefix("script "))
        .expect("the recording carries the script hash");
    assert_eq!(
        script,
        sha256_hex(SCRIPT.as_bytes()),
        "the recording's script is not the script this binary starts"
    );
    assert_eq!(fact("engine"), "InWorldz.Phlox");
    assert_eq!(fact("version"), "1");
    assert_eq!(fact("child"), "ScriptState");
    assert_eq!(fact("blob-decodes"), "true");
    assert_eq!(
        Uuid::parse_str(&fact("item")).expect("item"),
        Uuid::parse_str(&fact("envelope-uuid")).expect("envelope uuid"),
        "the envelope's UUID is the item it was written for"
    );
    assert_eq!(
        Uuid::parse_str(&fact("asset")).expect("asset"),
        Uuid::parse_str(&fact("envelope-asset")).expect("envelope asset"),
        "the envelope's Asset is the asset it was written for"
    );
}

/// A byte string's SHA-256 as lowercase hex, the digest test's own reader.
fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The refusal, end to end: the recording's envelope refused through the real
/// path, the report naming the item and the engine, nothing said, nothing
/// held, and the item refusing a second time instead of answering "already
/// held".
#[test]
fn the_phlox_envelope_refuses_the_start_and_names_the_item() {
    recorded_shape();
    let envelope = envelope();
    let item = item();
    let asset = Uuid::parse_str(&fact("asset")).expect("the recording's asset");

    // The gate classifies the recording's envelope as the Phlox envelope
    // before any thread runs.
    assert_eq!(
        plan_document(envelope.as_bytes(), &[], &[]),
        Err(DocumentError::PhloxEnvelope),
        "the recorded envelope must refuse as the Phlox envelope"
    );

    let before = ferroan_diag::render();
    assert!(
        !before.contains(&item.to_string()),
        "the ring already carries this item's line, so this test would prove nothing"
    );

    let thread = ScriptThread::start().expect("the script thread starts");
    let (sink, notes) = channel_sink();
    let refused = thread.region_start_document(
        item,
        asset,
        SCRIPT.as_bytes(),
        envelope.as_bytes(),
        CHANGED_REGION_START,
        true,
        sink,
        routing(),
        None,
        None,
    );
    let error = refused.expect_err("the envelope must refuse");
    let ScheduleError::PhloxEnvelope(refusal) = error else {
        panic!("the start answered {error:?}, not the Phlox envelope refusal");
    };
    assert_eq!(refusal.item, item, "the refusal names a different item");
    // The route as a literal, not as the constant the field was built from:
    // a constant-vs-constant compare can never fail, and the route is this
    // row's report channel only if the literal is this string.
    assert_eq!(refusal.route, "script.phlox-envelope");
    assert!(
        refusal.message.contains(&item.to_string()),
        "the refusal's message does not name the item: {}",
        refusal.message
    );
    assert!(
        refusal.message.contains("engine=InWorldz.Phlox"),
        "the refusal's message does not name the engine: {}",
        refusal.message
    );

    // The report reached the ring: this binary's one line under the route,
    // and it is this call's — the item names it. Without the `log_boundary`
    // call in `refuse_phlox_envelope` the count stays 0 and this fails.
    let after = ferroan_diag::render();
    assert_eq!(after.matches(&item.to_string()).count(), 1);
    let line = after
        .lines()
        .find(|line| line.contains(&item.to_string()))
        .expect("the refusal is in the diagnostic ring");
    assert!(line.contains(PHLOX_ENVELOPE_ROUTE), "{line}");

    // Nothing was said and nothing faulted: the script is neither reset nor
    // started empty — the fixture script's `state_entry` says `entry`, and an
    // empty start would have said it through the sink.
    let seen = drained_notes(&notes);
    assert!(
        seen.is_empty(),
        "the refused start handed notes over, so the script ran: {seen:?}"
    );

    // Nothing is held: the item refuses a second time rather than answering
    // "already held", which a kept session would. The second report is the
    // rate limiter's suppressed one; the count above still reads one.
    let (sink2, notes2) = channel_sink();
    let again = thread.region_start_document(
        item,
        asset,
        SCRIPT.as_bytes(),
        envelope.as_bytes(),
        CHANGED_REGION_START,
        true,
        sink2,
        routing(),
        None,
        None,
    );
    assert!(
        matches!(again, Err(ScheduleError::PhloxEnvelope(_))),
        "the second start must refuse the same way, got {again:?}"
    );
    assert!(
        drained_notes(&notes2).is_empty(),
        "the second refused start handed notes over"
    );
    assert!(
        thread
            .region_state(item)
            .expect("the state reads")
            .is_none(),
        "the refused start left the item held"
    );

    // The mark the arm published before the read is retired with the refusal,
    // as a faulted start's is (Q510): the frame answers a dead session's run
    // time from these marks, and a refused start left none of it behind. A
    // refusal without the retirement reads `Some(0.0)` here.
    assert!(
        thread
            .shared_runtime()
            .runtime_s(SessionId::Item(item))
            .is_none(),
        "the refused start left its run-time mark behind"
    );

    // P4.15's review FIX: the pin keeps an envelope up to its own read cap
    // (`MaxCarriedStateXmlChars`, `PhloxEngine.cs` 1656), so an envelope
    // past Ferroan's document bound but within the pin's cap refuses the
    // same way through the real path: the admission head gate classifies it
    // from the opening tag the pin's writer puts the Engine attribute on
    // (1707), before the blob (1711-1713), the oversized bytes are never
    // copied, and the worker's Phlox arm answers. The report is the rate
    // limiter's suppressed one by now — the ring's one line is the first
    // refusal's, asserted above — so this section asserts the answer, not
    // the ring.
    let over_bound = over_bound_envelope(PIN_CAP_BYTES);
    assert!(
        over_bound.len() > DOCUMENT_BOUND_BYTES && over_bound.len() <= PIN_CAP_BYTES,
        "the case must sit in the window the pin keeps"
    );
    let (sink3, notes3) = channel_sink();
    let refused = thread.region_start_document(
        item,
        asset,
        SCRIPT.as_bytes(),
        over_bound.as_bytes(),
        CHANGED_REGION_START,
        true,
        sink3,
        routing(),
        None,
        None,
    );
    let ScheduleError::PhloxEnvelope(refusal) =
        refused.expect_err("the oversize envelope must refuse")
    else {
        panic!("the oversize envelope answered something else");
    };
    assert_eq!(refusal.item, item, "the refusal names a different item");
    // The route as a literal, as the first refusal's is: the constant-vs-
    // constant compare can never fail.
    assert_eq!(refusal.route, "script.phlox-envelope");
    assert!(
        refusal.message.contains(&item.to_string()),
        "the refusal's message does not name the item: {}",
        refusal.message
    );
    assert!(
        refusal.message.contains("engine=InWorldz.Phlox"),
        "the refusal's message does not name the engine: {}",
        refusal.message
    );
    assert!(
        drained_notes(&notes3).is_empty(),
        "the oversize refusal handed notes over, so the script ran"
    );
    assert!(
        thread
            .region_state(item)
            .expect("the state reads")
            .is_none(),
        "the oversize refusal left the item held"
    );
    assert!(
        thread
            .shared_runtime()
            .runtime_s(SessionId::Item(item))
            .is_none(),
        "the oversize refusal left its run-time mark behind"
    );
}

/// The gate's other half: only the Phlox envelope refuses as itself. The
/// first-line alias, another engine's name and a YEngine document are not
/// this row's refusal — the first two stay the form refusal the fresh start
/// falls back from, and the YEngine document is P4.24a through P4.24e's.
#[test]
fn only_the_phlox_envelope_refuses_as_itself() {
    let envelope = envelope();

    // The alias: no envelope the pin writes carries it (`PhloxEngineHeader.cs`
    // 69-75 — the alias is a first-line rule), so it stays the form refusal.
    let alias = envelope.replace("Engine=\"InWorldz.Phlox\"", "Engine=\"Phlox\"");
    assert_ne!(alias, envelope);
    assert!(
        matches!(
            plan_document(alias.as_bytes(), &[], &[]),
            Err(DocumentError::Form(_))
        ),
        "the alias must stay the form refusal"
    );

    // An unknown engine's name: the form refusal the fresh start falls back
    // from, as every name outside the two this reader takes refuses.
    let unknown = envelope.replace("Engine=\"InWorldz.Phlox\"", "Engine=\"SomeEngine\"");
    assert_ne!(unknown, envelope);
    assert!(
        matches!(
            plan_document(unknown.as_bytes(), &[], &[]),
            Err(DocumentError::Form(_))
        ),
        "an unknown engine's name must stay the form refusal"
    );

    // The two names this reader takes pass the gate — a YEngine snapshot is
    // P4.24a through P4.24e's document, not a refusal of this row, and XEngine
    // is the reader's own other name. The read goes on past the gate and
    // fails where this reader fails: no `<Variables>` child. Neither is the
    // Phlox envelope refusal.
    for engine in ["YEngine", "XEngine"] {
        let own = envelope.replace("Engine=\"InWorldz.Phlox\"", &format!("Engine=\"{engine}\""));
        assert_ne!(own, envelope);
        let error = plan_document(own.as_bytes(), &[], &[])
            .expect_err("the document without <Variables> still refuses");
        assert!(
            !matches!(error, DocumentError::PhloxEnvelope),
            "a {engine} document must not be the Phlox envelope refusal, got {error:?}"
        );
        assert!(
            matches!(error, DocumentError::Decode(_)),
            "a {engine} document must fail where this reader fails, got {error:?}"
        );
    }
}
