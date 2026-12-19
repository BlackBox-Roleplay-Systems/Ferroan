// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.13b's Rust match against the restored-queue recording,
//! `fixtures/script-oracle/restoredqueue.txt`.
//!
//! The C# side of the recording is Q266's (P4.19j), and
//! `tests/restored_queue_oracle.rs` is its recording-fidelity half: that file
//! checks the recording against the three fixtures it was made from, and this
//! one is the other half the manager's #513 decision leaves to the row that
//! implements the behavior — P4.13b (Q248), whose pass rule the plan makes
//! this file: "The restored queue has the same events in the same order,
//! with the same detect records. An empty detect array stays empty."
//!
//! The plan stage — [`ferroan_scripting::plan_document`]'s read of each
//! document's `<Queue>` element against the pin's Queue case
//! (`XMRInstCtor.cs` 959-1050) — is checked against the recording's
//! `qevent`, `qparam`, `qdetect` and `qtouch` lines of the stopped section,
//! which is the section that lists the reader's work: every event of both
//! fixture documents, in the document's order, each with its parameter count,
//! its detect count, its detect shape, its parameters as the reader's own
//! type-and-text answers, and every detect record field for field — the ten
//! fields the reader assigns and the six surface-touch fields the
//! `DetectParams` constructor holds and the reader never assigns. The two
//! documents carry the same `<Queue>` and differ only in the `Running` flag,
//! the item and the asset, so the match runs against both plans and the two
//! queues must be one queue.
//!
//! The wrong implementations the checklist asks for fail on these same
//! lines. A reader that sorted the queue reddens the `qevent` sequence, whose
//! order is the document's and not alphabetical; one that dropped an event
//! reddens the count and the sequence — the recording's five include `timer`,
//! the event the script has no handler for and the run loop takes off the
//! queue and runs nothing, so a reader that filtered the queue by handlers
//! carries four and not five; one that dropped a detect record reddens the
//! `qdetect` count and its fields, and one that filled an empty detect array
//! with a default record reddens the two zero-detect events — the empty
//! `<Detected/>` element and the absent element, both of which stay empty.
//! [`the_document_order_tells_sort_and_filter_apart`] proves the recording's
//! own order and its `timer` are what tell those two apart, and the engine
//! stage's wiring — [`the_start_carries_the_plan_s_queue`] — drives the real
//! script thread so the plan with its queue is the plan `region_start_document`
//! answers. Every document the fixtures carry has one `<Queue>` and one of
//! each inner element, so a reader that replaced the queue, or an event's
//! parameter or detect list, on a repeated element instead of appending to the
//! one list the read holds would match all of them;
//! [`the_repeated_elements_accumulate`] plans the document that tells the
//! appending read and the replacing one apart.
//!
//! One predicate decides every text-child skip `plan_document` makes, and two
//! cases below pin it at the two arms this row did not write: the pin's
//! `XmlDocument` drops only the XML whitespace production at load, so
//! [`the_variables_text_child_the_loader_keeps_fails_the_document`] and
//! [`the_list_text_child_the_loader_keeps_fails_the_document`] hold a U+00A0
//! child of `<Variables>` and of a `type="list"` element each refusing the
//! whole document the way the pin's null attribute read refuses it, beside the
//! newline control that still plans.
//! [`the_unprotected_reads_fail_the_whole_document`] holds the same three at
//! the `<Queue>`, `<Params>` and `<Detected>` levels.
//!
//! The delivery of the queue — the run loop taking the events off, the
//! `dequeued` and `queue` counts, and the `said` lines the recording's running
//! section carries — is the engine row's half this plan stage hands over: the
//! recording's script reads the detect records through `llDetectedName`,
//! `llDetectedKey`, `llDetectedOwner`, `llDetectedType` and
//! `llDetectedLinkNumber`, and those five getters' bindings are not on main
//! (Q494 landed the four pose and geometry getters the script also reads;
//! the identity getters are Q493's, in review and not merged), so
//! `restoredqueue.lsl` does not compile in Ferroan's engine yet and no
//! engine stage can say the recording's `said` lines. [Found](../../../docs/found/Q248.md)
//! records the split and the pin's arms below are checked at their throw and
//! degradation shapes beside the match.
//!
//! The pin is Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
//! (docs/REFERENCES.md); the recording names it, and the fixtures were
//! generated at it by `tools/script-oracle`'s restoredqueue set (Q266). The
//! recording's `requested`/`held` lines name the C# side's own engine choice
//! and are that row's, not this file's.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::{
    CHANGED_REGION_START, DocumentError, EngineLayout, ParamValue, Plan, RegionSink, RestoredEvent,
    RestoredParam, ScriptThread, StartRouting, assign_global_slots, plan_document, state_names,
    tokenize,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The recording's script, `fixtures/script-oracle/restoredqueue.lsl`.
const SCRIPT: &str = include_str!("../../../fixtures/script-oracle/restoredqueue.lsl");
/// The running section's document.
const DOCUMENT: &str = include_str!("../../../fixtures/script-oracle/restoredqueue.xml");
/// The stopped section's document: the same `<Queue>`, `Running` false.
const STOPPED_DOC: &str = include_str!("../../../fixtures/script-oracle/restoredqueue-stopped.xml");
/// The recording itself.
const RECORDING: &str = include_str!("../../../fixtures/script-oracle/restoredqueue.txt");
/// The set's own digest, written by the oracle beside the recording.
const DIGEST: &str = include_str!("../../../fixtures/script-oracle/restoredqueue.sha256");
/// The Pin10 revision the recording names and the fixtures were generated at.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The script's slot map and state-name table, from its own tokens: the
/// script declares no globals, and its one state is `default`.
fn tables() -> (Vec<ferroan_scripting::Global>, Vec<String>) {
    let parsed = tokenize(SCRIPT).unwrap_or_else(|e| panic!("tokenize: {e}"));
    (
        assign_global_slots(&parsed.tokens),
        state_names(&parsed.tokens),
    )
}

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One section of the recording: its name and the lines it carries, in
/// order. The lines are kept whole; the field split below is the key's.
#[derive(Clone)]
struct Section {
    name: String,
    lines: Vec<String>,
}

impl Section {
    /// The tab-separated fields of every line keyed `key`, in order. A longer
    /// key that starts with `key` — `state-entry` against `state` — does not
    /// match, because the separator has to be the tab.
    fn fields(&self, key: &str) -> Vec<Vec<&str>> {
        self.lines
            .iter()
            .filter_map(|line| line.strip_prefix(key))
            .filter_map(|rest| rest.strip_prefix('\t'))
            .map(|rest| rest.split('\t').collect())
            .collect()
    }

    /// The one line keyed `key`, its text after the tab.
    fn only(&self, key: &str) -> String {
        let found = self.fields(key);
        assert_eq!(
            found.len(),
            1,
            "{} holds {} {key} lines",
            self.name,
            found.len()
        );
        found[0].join("\t")
    }
}

/// The recording parsed into its header and its two sections. The header
/// slots are filled only before the first `section` line.
fn recording() -> (String, String, String, Vec<Section>) {
    let mut pin = None;
    let mut engine = None;
    let mut script = None;
    let mut sections: Vec<Section> = Vec::new();
    let mut header = true;
    for line in RECORDING.lines() {
        if header {
            if let Some(name) = line.strip_prefix("section ") {
                sections.push(Section {
                    name: name.to_owned(),
                    lines: Vec::new(),
                });
                header = false;
            } else if let Some(rest) = line.strip_prefix("pin ") {
                pin = Some(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("engine ") {
                engine = Some(rest.to_owned());
            } else if let Some(rest) = line.strip_prefix("script ") {
                script = Some(rest.to_owned());
            } else {
                panic!("a line before any section: {line}");
            }
        } else if let Some(name) = line.strip_prefix("section ") {
            sections.push(Section {
                name: name.to_owned(),
                lines: Vec::new(),
            });
        } else if let Some(section) = sections.last_mut() {
            section.lines.push(line.to_owned());
        } else {
            panic!("a line with no section: {line}");
        }
    }
    (
        pin.expect("the recording names no pin"),
        engine.expect("the recording carries no engine"),
        script.expect("the recording names no script"),
        sections,
    )
}

/// A vector's or rotation's fields as the tool's `Num` prints them: the
/// double's shortest round-trip text under the invariant culture, which for
/// the document's own values is the document's text back at itself. Rust's
/// `f64` display is the same shortest round trip, so the rendering is the
/// plan's held value and not the document's text re-read.
fn render_vec(value: [f64; 3]) -> String {
    format!("<{}, {}, {}>", value[0], value[1], value[2])
}

/// A rotation's four fields, as `render_vec`.
fn render_quat(value: [f64; 4]) -> String {
    format!("<{}, {}, {}, {}>", value[0], value[1], value[2], value[3])
}

/// The surface fields the reader never assigns, rendered as the tool's
/// `qtouch` line prints them: the `float` fields at Rust's `f32` display,
/// which answers `-1` and `0` for the constructor's values.
fn render_touch_st(value: [f32; 3]) -> String {
    format!("<{}, {}, {}>", value[0], value[1], value[2])
}

/// The recording's tie to its fixtures: the digest covers the recording, the
/// script line is `restoredqueue.lsl`'s hash, the pin is the one the fixtures
/// were generated at, and each section's `document` line is the hash of the
/// fixture that section was fed — the stopped listing against the stopped
/// document, the running counts against the running one.
#[test]
fn the_recording_ties_to_its_fixtures() {
    let (pin, engine, script_hash, sections) = recording();
    assert_eq!(
        sha256(RECORDING),
        DIGEST.trim(),
        "the digest does not cover the recording"
    );
    assert_eq!(pin, PIN, "the recording names another pin");
    assert_eq!(
        script_hash,
        sha256(SCRIPT),
        "the recording is not of restoredqueue.lsl"
    );
    assert_eq!(
        sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["stopped", "running"],
        "the recording's sections are not the row's two"
    );
    assert_eq!(
        sections[0].only("document"),
        sha256(STOPPED_DOC),
        "the stopped section is not a recording of its fixture"
    );
    assert_eq!(
        sections[1].only("document"),
        sha256(DOCUMENT),
        "the running section is not a recording of its fixture"
    );
    assert_eq!(engine, "YEngine");
}

/// The plan stage, the row's whole listing: every `qevent`, `qparam`,
/// `qdetect` and `qtouch` line of the stopped section against
/// `plan_document`'s read of the document that section lists, and the running
/// section's document read to the same queue — the two fixtures carry the
/// same `<Queue>`, and a reader that read the two documents to different
/// queues would not be the pin's reader.
///
/// The expected values are the recording's own lines, which Q266's test ties
/// to the documents; nothing here is copied out of the cited C# lines.
#[test]
fn the_plan_keeps_the_recording_s_queue() {
    let (globals, names) = tables();
    assert_eq!(names, ["default"], "the fixture script's state table");
    let (_pin, _engine, _script, sections) = recording();
    let stopped = &sections[0];
    let plan = plan_document(STOPPED_DOC.as_bytes(), &globals, &names)
        .expect("the stopped document plans");
    let running =
        plan_document(DOCUMENT.as_bytes(), &globals, &names).expect("the running document plans");
    assert_eq!(
        running.queue, plan.queue,
        "the two fixtures carry the same <Queue> and the reader read them \
         to different queues"
    );
    assert!(!plan.queue.is_empty(), "the reader kept no queue at all");

    // The events: the count, the order and the per-event columns. The
    // sequence is compared position by position, so a reader that sorted the
    // queue or dropped an event reddens here — and the recording's five
    // include `timer`, the event the script has no handler for, so a reader
    // that filtered by handlers reddens here too.
    let qevents = stopped.fields("qevent");
    assert_eq!(
        qevents.len(),
        plan.queue.len(),
        "the recording lists {} events and the plan keeps {}",
        qevents.len(),
        plan.queue.len()
    );
    for (position, (line, event)) in qevents.iter().zip(&plan.queue).enumerate() {
        assert_eq!(line.len(), 5, "a qevent line carries 5 fields");
        assert_eq!(
            line[0],
            (position + 1).to_string(),
            "the qevent lines are not numbered in order"
        );
        assert_eq!(line[1], event.name, "event {}'s name", position + 1);
        assert_eq!(
            line[2],
            event.params.len().to_string(),
            "{} carries {} parameters and the plan's event carries {}",
            event.name,
            line[2],
            event.params.len()
        );
        assert_eq!(
            line[3],
            event.detect.len().to_string(),
            "{} carries {} detect records and the plan's event carries {}: \
             the row's empty detect array has to stay empty",
            event.name,
            line[3],
            event.detect.len()
        );
        // The shape column is the document's, which Q266's test ties to the
        // recording; the plan's side of it is the detect count above — both
        // zero-detect shapes stay empty, and the two are different cases the
        // column tells apart.
        assert!(
            matches!(line[4], "present" | "empty-element" | "absent"),
            "a qevent line's shape is not one of the three: {}",
            line[4]
        );
        if line[4] != "present" {
            assert_eq!(
                event.detect.len(),
                0,
                "{}'s detect shape {} kept records",
                event.name,
                line[4]
            );
        }
    }

    // The parameters: the reader's own type-and-text answers, in the
    // document's order. The recording's three are all `LSLInteger`, and the
    // expected value is the line's own text parsed here — the trivial parse
    // of a simple integer, not a second run of Ferroan's walk.
    let qparams = stopped.fields("qparam");
    let param_total: usize = plan.queue.iter().map(|event| event.params.len()).sum();
    assert_eq!(
        qparams.len(),
        param_total,
        "the recording lists {} parameters and the plan keeps {}",
        qparams.len(),
        param_total
    );
    let mut at = 0usize;
    for (position, event) in plan.queue.iter().enumerate() {
        for (rank, param) in event.params.iter().enumerate() {
            let line = &qparams[at];
            at += 1;
            assert_eq!(line.len(), 3, "a qparam line carries 3 fields");
            assert_eq!(
                line[0],
                (position + 1).to_string(),
                "a qparam line's event index"
            );
            assert_eq!(
                line[1], param.type_attr,
                "{} parameter {}'s type",
                event.name, rank
            );
            assert_eq!(
                param.value,
                ParamValue::Integer(line[2].parse::<i32>().expect("the line's integer")),
                "{} parameter {}'s value",
                event.name,
                rank
            );
        }
    }
    assert_eq!(at, qparams.len(), "the qparam lines ran out");

    // The detect records: all twelve fields of all six records, position by
    // position. A record that lost a field, two records that swapped places
    // or a field read from the wrong event reddens here — the keys, the
    // link numbers and the positions are distinct across the six, as
    // `RestoredQueue.cs`'s header names.
    let qdetects = stopped.fields("qdetect");
    let detect_total: usize = plan.queue.iter().map(|event| event.detect.len()).sum();
    assert_eq!(
        qdetects.len(),
        detect_total,
        "the recording lists {} detect records and the plan keeps {}",
        qdetects.len(),
        detect_total
    );
    let mut at = 0usize;
    for (position, event) in plan.queue.iter().enumerate() {
        for (rank, record) in event.detect.iter().enumerate() {
            let line = &qdetects[at];
            at += 1;
            assert_eq!(line.len(), 12, "a qdetect line carries 12 fields");
            assert_eq!(
                line[0],
                (position + 1).to_string(),
                "{} record {}'s event index",
                event.name,
                rank
            );
            assert_eq!(line[1], (rank + 1).to_string(), "record numbering");
            assert_eq!(
                record.key.to_string(),
                line[2],
                "{} record {}'s key",
                event.name,
                rank
            );
            assert_eq!(
                render_vec(record.offset_pos),
                line[3],
                "{} record {}'s grab: the document's `pos` attribute",
                event.name,
                rank
            );
            assert_eq!(
                record.link_num.to_string(),
                line[4],
                "{} record {}'s link number",
                event.name,
                rank
            );
            assert_eq!(
                record.group.to_string(),
                line[5],
                "{} record {}'s group",
                event.name,
                rank
            );
            assert_eq!(
                record.name, line[6],
                "{} record {}'s name",
                event.name, rank
            );
            assert_eq!(
                record.owner.to_string(),
                line[7],
                "{} record {}'s owner",
                event.name,
                rank
            );
            assert_eq!(
                render_vec(record.position),
                line[8],
                "{} record {}'s position",
                event.name,
                rank
            );
            assert_eq!(
                render_quat(record.rotation),
                line[9],
                "{} record {}'s rotation",
                event.name,
                rank
            );
            assert_eq!(
                record.kind.to_string(),
                line[10],
                "{} record {}'s type",
                event.name,
                rank
            );
            assert_eq!(
                render_vec(record.velocity),
                line[11],
                "{} record {}'s velocity",
                event.name,
                rank
            );
        }
    }
    assert_eq!(at, qdetects.len(), "the qdetect lines ran out");

    // The six surface-touch fields the reader does not assign: the
    // `DetectParams` constructor's, on every record the plan keeps, against
    // the one `qtouch` line. A port that filled them from a scene query, or
    // left them at zero, answers the script's `llDetectedTouch*` differently
    // from the pin's and reddens here.
    let qtouch = stopped.fields("qtouch");
    assert_eq!(qtouch.len(), 1, "the recording carries one qtouch line");
    assert_eq!(qtouch[0].len(), 6, "a qtouch line carries 6 fields");
    for event in &plan.queue {
        for (rank, record) in event.detect.iter().enumerate() {
            assert_eq!(
                render_touch_st(record.touch_st),
                qtouch[0][0],
                "{} record {}'s touch ST",
                event.name,
                rank
            );
            assert_eq!(
                render_touch_st(record.touch_normal),
                qtouch[0][1],
                "{} record {}'s touch normal",
                event.name,
                rank
            );
            assert_eq!(
                render_touch_st(record.touch_binormal),
                qtouch[0][2],
                "{} record {}'s touch binormal",
                event.name,
                rank
            );
            assert_eq!(
                render_touch_st(record.touch_pos),
                qtouch[0][3],
                "{} record {}'s touch position",
                event.name,
                rank
            );
            assert_eq!(
                render_touch_st(record.touch_uv),
                qtouch[0][4],
                "{} record {}'s touch UV",
                event.name,
                rank
            );
            assert_eq!(
                record.touch_face.to_string(),
                qtouch[0][5],
                "{} record {}'s touch face",
                event.name,
                rank
            );
        }
    }
}

/// The recording's own order and its `timer` are what tell a sorting reader
/// and a filtering reader apart from the pin's: the document's event names
/// are not their sorted order, and the event the run loop dequeues and runs
/// nothing for is in the plan's queue at the document's position — while the
/// running section's `said` lines carry no line for it.
#[test]
fn the_document_order_tells_sort_and_filter_apart() {
    let (globals, names) = tables();
    let plan = plan_document(STOPPED_DOC.as_bytes(), &globals, &names)
        .expect("the stopped document plans");
    let (_pin, _engine, _script, sections) = recording();
    let names_held: Vec<&str> = plan.queue.iter().map(|event| event.name.as_str()).collect();
    let mut sorted = names_held.clone();
    sorted.sort_unstable();
    assert_ne!(
        names_held, sorted,
        "the document's order is the alphabetical order, so a reader that \
         sorted would match the recording"
    );
    assert!(
        names_held.contains(&"timer"),
        "the plan's queue dropped the event the script has no handler for"
    );
    let said_names: Vec<String> = sections[1]
        .lines
        .iter()
        .filter_map(|line| line.strip_prefix("said\t"))
        .map(|rest| rest.split(' ').next().unwrap_or_default().to_owned())
        .collect();
    // The recording's ten said lines, their payload the event name first and
    // space-separated after the `said` tab, so a line for `timer` would be
    // named here; the guard is what keeps the absence below from passing on a
    // parse that examined nothing.
    assert!(
        !said_names.is_empty(),
        "the running section's said lines parsed to nothing"
    );
    assert!(
        !said_names.iter().any(|name| name == "timer"),
        "the running section says a line for the event the script has no \
         handler for"
    );
}

/// The pin's arms at the throw shapes the recording does not carry
/// (`XMRInstCtor.cs` 959-1050, 1087-1090): the missing `event` attribute,
/// the missing `type` attribute on a parameter item, the missing `pos` —
/// TB295/TB318's one unguarded read — and the trailing-separator `pos`, all
/// failing the whole document with `Xstate fail decode`; the text child with
/// content where the pin's DOM would have dropped it at load; and the child
/// of `<Queue>` that is not an event item at all.
#[test]
fn the_unprotected_reads_fail_the_whole_document() {
    let (globals, names) = tables();
    let fail = |document: String, why: &str| {
        let error = plan_document(document.as_bytes(), &globals, &names).expect_err(why);
        assert!(
            matches!(&error, DocumentError::Decode(text) if text == "Xstate fail decode"),
            "{why}: the document failed as {error:?}, not the fail decode"
        );
    };

    assert!(
        !STOPPED_DOC.contains("<event>"),
        "the substitution's target must be the document's own"
    );

    // The missing `event` attribute (966): the null dereference reaches the
    // bare catch.
    fail(
        STOPPED_DOC.replace("<event event=\"no_sensor\">", "<event>"),
        "the missing event attribute",
    );

    // The missing `pos` (982-983), TB295/TB318's asymmetry: the one attribute
    // the guarded block does not protect.
    fail(
        STOPPED_DOC.replace(" pos=\"&lt;1.25, 2.5, 3.75&gt;\"", ""),
        "the missing pos attribute",
    );

    // The trailing-separator `pos`: the vector constructor's unguarded third
    // component throws, and the throw leaves the loop the way the absent
    // attribute's does.
    fail(
        STOPPED_DOC.replace("pos=\"&lt;1.25, 2.5, 3.75&gt;\"", "pos=\"&lt;1.25, 2.5,\""),
        "the trailing-separator pos",
    );

    // The missing `type` attribute on a parameter item (1189-1190): the same
    // null dereference inside `ReadXTypedValue`.
    fail(
        STOPPED_DOC.replace(
            "<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">3</Item>",
            "<Item>3</Item>",
        ),
        "the missing parameter type attribute",
    );

    // A child of `<Queue>` that is not an event item: the reader never checks
    // the child's name, so the element reaches the `event` attribute read and
    // its null dereference fails the document.
    fail(
        STOPPED_DOC.replace("<Queue>", "<Queue><stray/>"),
        "the stray child of Queue",
    );

    // A text child with content inside `<Queue>`: the pin's DOM drops only
    // the whitespace at load, and a content text node is the item whose
    // `Attributes` is null.
    fail(
        STOPPED_DOC.replace("<Queue>", "<Queue>stray"),
        "the stray text child of Queue",
    );

    // The same two arms inside the `<Params>` and `<Detected>` children:
    // the pin's `ReadXTypedValue` takes a text child as one item and the
    // `Detected` loop takes it as one record, and the missing `type` and
    // `pos` attribute reads are the same null dereference the Queue-level
    // text child raises.
    fail(
        STOPPED_DOC.replace("<Params>", "<Params>stray"),
        "the text child of Params",
    );
    fail(
        STOPPED_DOC.replace("<Detected>", "<Detected>stray"),
        "the text child of Detected",
    );

    // The loader keeps what the XML whitespace production does not cover:
    // a U+00A0 text node is significant content to the pin's `XmlDocument`
    // — measured at its loader, where only #x20, #x9, #xD and #xA drop —
    // and it reaches the same reads the stray text above reaches. Rust's
    // `trim` would drop it as Unicode whitespace; the reader tests the XML
    // whitespace set.
    fail(
        STOPPED_DOC.replace("<Queue>", "<Queue>\u{a0}"),
        "the U+00A0 text child of Queue",
    );
    fail(
        STOPPED_DOC.replace("<Params>", "<Params>\u{a0}"),
        "the U+00A0 text child of Params",
    );
    fail(
        STOPPED_DOC.replace("<Detected>", "<Detected>\u{a0}"),
        "the U+00A0 text child of Detected",
    );
}

/// The `<Variables>` case hands every child to `ReadXTypedValue`, which reads
/// the `name` attribute (`XMRInstCtor.cs` 890-893, 1166-1168), and the pin's
/// loader drops only the XML whitespace production — measured 2026-12-18 at
/// this host's .NET, where a U+00A0 node survives and each of #x20, #x9, #xD
/// and #xA drops. The two cases are what the arm's predicate decides: the
/// document's own newlines are the whitespace the load drops and the plan
/// carries the queue, while a U+00A0 child is significant content whose null
/// attribute read fails the whole document. A `trim` skip answers both alike —
/// it drops the U+00A0 child and accepts the document the pin refuses — which
/// is the divergence the first-pass review's check 7 named on this arm and on
/// `read_list`'s, and the loader's measurement is
/// [found](../../../docs/found/Q248.md).
#[test]
fn the_variables_text_child_the_loader_keeps_fails_the_document() {
    let (globals, names) = tables();
    let plan_with_variables = |variables: &str| {
        let document = STOPPED_DOC.replace(
            "<Variables/>",
            &format!("<Variables>{variables}</Variables>"),
        );
        assert_ne!(
            document, STOPPED_DOC,
            "the substitution's target must be the document's own"
        );
        plan_document(document.as_bytes(), &globals, &names)
    };

    // The control: the newlines are the production the pin's load drops, the
    // element carries no entry, and the fixture's queue still rides the plan.
    let plan = plan_with_variables("\n  \n").expect("the dropped whitespace plans");
    assert!(
        plan.outcomes.is_empty(),
        "the control's whitespace children are not entries: {:?}",
        plan.outcomes
    );
    assert_eq!(
        plan.queue.len(),
        5,
        "the control plans the fixture's five events"
    );

    // U+00A0 is not in that production: the pin's loader keeps the node, its
    // `name` attribute read is the null dereference, and the bare catch fails
    // the whole document.
    let error = plan_with_variables("\u{a0}").expect_err("the kept text child fails the document");
    assert!(
        matches!(&error, DocumentError::Decode(text) if text == "Xstate fail decode"),
        "the document failed as {error:?}, not the fail decode"
    );
}

/// The same predicate on the list arm: `ReadXList` takes every child of a
/// `type="list"` element as one item and `ReadXTypedValue` reads the item's
/// `type` attribute (`XMRInstCtor.cs` 1155-1163, 1188-1193), so a text child
/// the pin's loader keeps fails the document there as it does at the
/// `<Variables>` level, and the newlines are still dropped with the entry read.
#[test]
fn the_list_text_child_the_loader_keeps_fails_the_document() {
    let (globals, names) = tables();
    let integer = "<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">1</Item>";
    let string = "<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLString\">two</Item>";
    let plan_with_tail = |tail: &str| {
        let variables = format!(
            "<Variables><Variable name=\"gl\" type=\"list\">{integer}{string}{tail}</Variable></Variables>"
        );
        let document = STOPPED_DOC.replace("<Variables/>", &variables);
        assert_ne!(
            document, STOPPED_DOC,
            "the substitution's target must be the document's own"
        );
        plan_document(document.as_bytes(), &globals, &names)
    };

    // The control: the list's own newlines are dropped, its two items read
    // through the same walk, and the fixture's queue still rides the plan.
    let plan = plan_with_tail("\n  \n").expect("the dropped whitespace plans");
    let outcome_names: Vec<&str> = plan
        .outcomes
        .iter()
        .map(|outcome| outcome.name.as_str())
        .collect();
    assert_eq!(
        outcome_names,
        vec!["gl"],
        "the control reads the one list entry and nothing else"
    );
    assert_eq!(
        plan.queue.len(),
        5,
        "the control plans the fixture's five events"
    );

    // U+00A0 is one item to this loop: its `type` attribute read is the null
    // dereference, and the whole document fails.
    let error = plan_with_tail("\u{a0}").expect_err("the kept text child fails the document");
    assert!(
        matches!(&error, DocumentError::Decode(text) if text == "Xstate fail decode"),
        "the document failed as {error:?}, not the fail decode"
    );
}

/// The inner switch matches the qualified name, so a prefixed child of the
/// `<event>` item takes no case: the pin's `Name` for `<y:Params>` is
/// `y:Params` and its switch has no such case, and the reader's
/// `namespaced` skip answers the same skip. The event keeps its own
/// parameters and records and the prefixed ones add nothing — a reader
/// without the skip reads the prefixed children as the pin's never does.
#[test]
fn the_prefixed_children_take_no_case() {
    let (globals, names) = tables();
    let document = STOPPED_DOC.replace(
        "<event event=\"touch_start\">",
        "<event event=\"touch_start\" xmlns:y=\"urn:q248\"><y:Params><Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">9</Item></y:Params><y:Detected><detect pos=\"&lt;9.5, 9.5, 9.5&gt;\"/></y:Detected>",
    );
    assert_ne!(
        document, STOPPED_DOC,
        "the substitution's target must be the document's own"
    );
    let plan = plan_document(document.as_bytes(), &globals, &names)
        .expect("the prefixed children are skipped, not refused");
    let first = &plan.queue[0];
    assert_eq!(first.name, "touch_start");
    assert_eq!(
        first.params.len(),
        1,
        "the prefixed Params added a parameter the pin's switch never reads"
    );
    assert_eq!(
        first.detect.len(),
        2,
        "the prefixed Detected added a record the pin's switch never reads"
    );
    assert!(
        first
            .detect
            .iter()
            .all(|record| record.offset_pos != [9.5, 9.5, 9.5]),
        "the prefixed detect record entered the queue"
    );
}

/// The inner switch takes a name, and a text child's name is `#text`, which no
/// case carries — so the pin's loop skips it, whitespace or not
/// (`XMRInstCtor.cs` 962-1046, the `switch (evt.Name)` at 971 with its two
/// cases and no default). Every fixture document's own newlines inside an
/// `<event>` are the whitespace half of that skip, and the prefixed-children
/// case above is the element half; the content half had no case at all, which
/// the briefed self-review's check 4 finding named and the battery's
/// content-text refusal confirmed by surviving all twelve tests. A reader that
/// refused a content text child here would match every document the row's
/// fixtures carry and diverge from the pin, so this is the case that tells the
/// two apart.
#[test]
fn the_event_takes_no_case_for_a_text_child() {
    let (globals, names) = tables();
    let document = STOPPED_DOC.replace(
        "<event event=\"touch_start\">",
        "<event event=\"touch_start\">stray text",
    );
    assert_ne!(
        document, STOPPED_DOC,
        "the substitution's target must be the document's own"
    );
    let plan = plan_document(document.as_bytes(), &globals, &names)
        .expect("the content text child takes no case, as the pin's switch skips it");
    let first = &plan.queue[0];
    assert_eq!(first.name, "touch_start");
    assert_eq!(
        first.params.len(),
        1,
        "the text child displaced the parameter the switch still reads"
    );
    assert_eq!(first.params[0].value, ParamValue::Integer(3));
    assert_eq!(
        first.detect.len(),
        2,
        "the text child displaced the records the switch still reads"
    );
    assert_eq!(
        plan.queue.len(),
        5,
        "the queue keeps its five events and their order"
    );
}

/// The pin's arms at the degradation shapes the recording does not carry:
/// the guarded block's per-block guard — an absent attribute abandons itself
/// and every later one in the block's order, and the record is still added —
/// against the malformed texts that soften it: the `TryParse` reads answer
/// 0 and the zero key and the block continues, the vector constructors answer
/// the zero vector, the rotation constructor answers the **identity**
/// quaternion and not the declared default's zero, and only the trailing
/// separator throws — into the empty catch, as an absent one does.
#[test]
fn the_guarded_block_cascades_and_degrades() {
    let (globals, names) = tables();
    // One record, every attribute, as the fixture's first detect element
    // carries it — the vector and rotation attributes escaped the way the
    // fixture escapes them, the DOM answering the unescaped text.
    const FULL: &str = r#"<detect pos="&lt;1.25, 2.5, 3.75&gt;" linkNum="1" group="00000000-0000-0000-0000-00000000c001" name="Alpha" owner="00000000-0000-0000-0000-00000000b001" position="&lt;10.5, 20.25, 30.125&gt;" rotation="&lt;0, 0, 0.382683, 0.92388&gt;" type="1" velocity="&lt;-1.5, 0, 2.25&gt;">00000000-0000-0000-0000-00000000a001</detect>"#;
    assert!(STOPPED_DOC.contains(FULL), "the fixture's own record");
    let plan_of = |detect: &str| {
        let document = STOPPED_DOC.replace(FULL, detect);
        if detect != FULL {
            assert_ne!(document, STOPPED_DOC, "the substitution must land");
        }
        plan_document(document.as_bytes(), &globals, &names)
            .expect("the substituted document plans")
            .queue[0]
            .detect[0]
            .clone()
    };
    let nil = Uuid::nil();
    let zero_quat = [0.0f64; 4];
    let identity = [0.0f64, 0.0, 0.0, 1.0];

    // The full record reads to itself, first: the plan's copy against the
    // recording's own columns is the match test's; this is the baseline the
    // degradations below differ from.
    let full = plan_of(FULL);
    assert_eq!(full.link_num, 1);
    assert_eq!(full.name, "Alpha");
    assert_eq!(full.kind, 1);
    assert_eq!(render_vec(full.offset_pos), "<1.25, 2.5, 3.75>");
    assert_eq!(render_vec(full.position), "<10.5, 20.25, 30.125>");
    assert_eq!(render_quat(full.rotation), "<0, 0, 0.382683, 0.92388>");
    assert_eq!(render_vec(full.velocity), "<-1.5, 0, 2.25>");
    assert_eq!(full.key.to_string(), "00000000-0000-0000-0000-00000000a001");

    // An absent `linkNum` (998): the null dereference abandons all eight —
    // the block's order is the pin's, and the record is still added (1040).
    let no_link = plan_of(&FULL.replace(" linkNum=\"1\"", ""));
    assert_eq!(no_link.link_num, 0);
    assert_eq!(no_link.group, nil, "the cascade left the group");
    assert_eq!(no_link.name, "", "the cascade left the name");
    assert_eq!(no_link.owner, nil, "the cascade left the owner");
    assert_eq!(no_link.position, [0.0; 3], "the cascade left the position");
    assert_eq!(
        no_link.rotation, zero_quat,
        "the cascade left the rotation at the declared default — the zero \
         quaternion, not the identity a malformed text answers"
    );
    assert_eq!(no_link.kind, 0, "the cascade left the type");
    assert_eq!(no_link.velocity, [0.0; 3], "the cascade left the velocity");
    // The unguarded `pos` survived: it is read before the block.
    assert_eq!(render_vec(no_link.offset_pos), "<1.25, 2.5, 3.75>");
    assert_eq!(
        no_link.key.to_string(),
        "00000000-0000-0000-0000-00000000a001",
        "the key is read after the block and the record is still added"
    );

    // An absent `group` (1001): seven attributes stay, the parsed `linkNum`
    // with them.
    let no_group = plan_of(&FULL.replace(" group=\"00000000-0000-0000-0000-00000000c001\"", ""));
    assert_eq!(no_group.link_num, 1, "the attributes before the gap read");
    assert_eq!(no_group.name, "");
    assert_eq!(no_group.owner, nil);
    assert_eq!(no_group.rotation, zero_quat);

    // An absent `rotation` (1012): the block abandons itself and the two
    // attributes after it — `type` and `velocity` are not read.
    let no_rotation = plan_of(&FULL.replace(" rotation=\"&lt;0, 0, 0.382683, 0.92388&gt;\"", ""));
    assert_eq!(
        no_rotation.position,
        [10.5, 20.25, 30.125],
        "before the gap"
    );
    assert_eq!(no_rotation.rotation, zero_quat, "the declared default");
    assert_eq!(no_rotation.kind, 0, "the attributes after the gap stay");
    assert_eq!(
        no_rotation.velocity, [0.0; 3],
        "the attributes after the gap stay"
    );

    // A malformed `linkNum` (999) and `type` (1016): `int.TryParse` answers
    // false and leaves the out parameter's 0 — the block continues.
    let bad_ints = plan_of(
        &FULL
            .replace("linkNum=\"1\"", "linkNum=\"one\"")
            .replace(" type=\"1\"", " type=\"two\""),
    );
    assert_eq!(bad_ints.link_num, 0);
    assert_eq!(bad_ints.kind, 0);
    assert_eq!(bad_ints.name, "Alpha", "the block continued past both");
    assert_eq!(bad_ints.velocity, [-1.5, 0.0, 2.25]);

    // A malformed `group` (1002) and `owner` (1007): `UUID.TryParse` answers
    // false and leaves the zero key — the block continues.
    let bad_uuids = plan_of(
        &FULL
            .replace(
                " group=\"00000000-0000-0000-0000-00000000c001\"",
                " group=\"not-a-uuid\"",
            )
            .replace(
                " owner=\"00000000-0000-0000-0000-00000000b001\"",
                " owner=\"also-not-a-uuid\"",
            ),
    );
    assert_eq!(bad_uuids.group, nil);
    assert_eq!(bad_uuids.owner, nil);
    assert_eq!(bad_uuids.name, "Alpha");
    assert_eq!(bad_uuids.kind, 1);

    // A malformed `position` (1010) and `velocity` (1019): the `Vector3` span
    // constructor answers the zero vector on any failure that is not the
    // trailing separator — and this text's failure is a failed parse.
    let bad_vectors = plan_of(
        &FULL
            .replace(
                " position=\"&lt;10.5, 20.25, 30.125&gt;\"",
                " position=\"&lt;x, y, z&gt;\"",
            )
            .replace(
                " velocity=\"&lt;-1.5, 0, 2.25&gt;\"",
                " velocity=\"&lt;a, b, c&gt;\"",
            ),
    );
    assert_eq!(bad_vectors.position, [0.0; 3]);
    assert_eq!(bad_vectors.velocity, [0.0; 3]);
    assert_eq!(bad_vectors.kind, 1, "the block continued");

    // A malformed `rotation` (1013): the `Quaternion` span constructor
    // answers the **identity** quaternion — not the declared default's zero
    // quaternion — and the block continues.
    let bad_rotation = plan_of(&FULL.replace(
        " rotation=\"&lt;0, 0, 0.382683, 0.92388&gt;\"",
        " rotation=\"garbage\"",
    ));
    assert_eq!(
        bad_rotation.rotation, identity,
        "the constructor's failure arm"
    );
    assert_eq!(bad_rotation.kind, 1, "the block continued");

    // The component texts the pin's parse answers, which the self-review's
    // second finding asked for and which measure the other way from its
    // prescription: both span constructors read every component with
    // `double.TryParse(slice, NumberStyles.Float, Utils.EnUsCulture)`
    // (`LSL_Types.cs` 129, 146, 160 and 527, 548, 569, 586), and en-US's own
    // symbols are `NaN`, `∞` and `-∞` — measured at this host's .NET, where
    // the two symbols parse and the words `Infinity`, `infinity` and `inf`
    // throw `FormatException`. So a NaN or a U+221E component is **carried**
    // and the word is a component failure: the identity for the quaternion,
    // the zero vector for the vector. A reader that refused the two symbols
    // — the refusal this finding prescribed — would answer the degraded shape
    // where the pin carries the value, and one that took every text would
    // carry the word; the battery's symbol-refusal mutation is that first
    // reader, applied on purpose.
    let nan_rotation = plan_of(&FULL.replace(
        " rotation=\"&lt;0, 0, 0.382683, 0.92388&gt;\"",
        " rotation=\"&lt;0, 0, 0, NaN&gt;\"",
    ));
    assert!(
        nan_rotation.rotation[3].is_nan(),
        "the pin's NaNSymbol carries: {:?}",
        nan_rotation.rotation
    );
    assert_eq!(&nan_rotation.rotation[..3], &[0.0, 0.0, 0.0]);
    let symbol_rotation = plan_of(&FULL.replace(
        " rotation=\"&lt;0, 0, 0.382683, 0.92388&gt;\"",
        " rotation=\"&lt;0, 0, 0, \u{221e}&gt;\"",
    ));
    assert_eq!(
        symbol_rotation.rotation[3],
        f64::INFINITY,
        "en-US's PositiveInfinitySymbol is U+221E, not the word"
    );
    let word_rotation = plan_of(&FULL.replace(
        " rotation=\"&lt;0, 0, 0.382683, 0.92388&gt;\"",
        " rotation=\"&lt;0, 0, 0, Infinity&gt;\"",
    ));
    assert_eq!(
        word_rotation.rotation, identity,
        "the word is no symbol of en-US: the component's failure arm"
    );
    let nan_pos = plan_of(&FULL.replace(
        "pos=\"&lt;1.25, 2.5, 3.75&gt;\"",
        "pos=\"&lt;NaN, 0, 0&gt;\"",
    ));
    assert!(
        nan_pos.offset_pos[0].is_nan(),
        "the unguarded read carries what the pin's parse answers: {:?}",
        nan_pos.offset_pos
    );
    let word_pos = plan_of(&FULL.replace(
        "pos=\"&lt;1.25, 2.5, 3.75&gt;\"",
        "pos=\"&lt;Infinity, 0, 0&gt;\"",
    ));
    assert_eq!(word_pos.offset_pos, [0.0; 3], "the vector's failure arm");

    // The trailing separator — the one shape that throws — costs the
    // attribute and every later one as an absent one does: `position` with
    // it leaves four fields at their defaults, `rotation` three, `velocity`
    // one (`Q266`'s found doc measures the three against the pin's
    // compiled assemblies).
    let tail_position = plan_of(&FULL.replace(
        " position=\"&lt;10.5, 20.25, 30.125&gt;\"",
        " position=\"&lt;10.5, 20.25,\"",
    ));
    assert_eq!(
        tail_position.position, [0.0; 3],
        "the attribute's own default"
    );
    assert_eq!(tail_position.rotation, zero_quat);
    assert_eq!(tail_position.kind, 0);
    assert_eq!(tail_position.velocity, [0.0; 3]);
    let tail_rotation = plan_of(&FULL.replace(
        " rotation=\"&lt;0, 0, 0.382683, 0.92388&gt;\"",
        " rotation=\"&lt;0, 0, 0.382683,\"",
    ));
    assert_eq!(tail_rotation.rotation, zero_quat);
    assert_eq!(tail_rotation.kind, 0);
    let tail_velocity = plan_of(&FULL.replace(
        " velocity=\"&lt;-1.5, 0, 2.25&gt;\"",
        " velocity=\"&lt;-1.5, 0,\"",
    ));
    assert_eq!(tail_velocity.velocity, [0.0; 3], "nothing is after it");
    assert_eq!(tail_velocity.kind, 1, "the attribute before it read");

    // A malformed key text (1025-1026): the parse answers the zero key, and
    // the record is still added with its ten fields.
    let bad_key = plan_of(&FULL.replace(
        ">00000000-0000-0000-0000-00000000a001</detect>",
        ">not-a-uuid</detect>",
    ));
    assert_eq!(bad_key.key, nil);
    assert_eq!(bad_key.name, "Alpha");
}

/// The parameter walk the `<Params>` items take: the same `ReadXTypedValue`
/// the `<Variables>` entries take (`XMRInstCtor.cs` 1188-1229), added to the
/// parameter list whatever it answers — including the null an
/// unallow-listed type answers, which the pin adds like any other answer and
/// the delivery's cast is what refuses. The recording carries one integer
/// parameter per event; these are the walk's other shapes at the document the
/// row's fixtures leave untouched.
#[test]
fn the_parameter_walk_answers_what_the_pin_answers() {
    let (globals, names) = tables();
    let item = "<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">3</Item>";
    assert!(STOPPED_DOC.contains(item), "the fixture's own item");
    let plan_with = |params: &str| {
        let document = STOPPED_DOC.replace(item, params);
        assert_ne!(document, STOPPED_DOC, "the substitution must land");
        plan_document(document.as_bytes(), &globals, &names)
            .expect("the substituted document plans")
            .queue[0]
            .params
            .clone()
    };

    // The integer parameter, hex and overflow: `LSLInteger`'s own walk, the
    // leading-number parse whose overflow answers -1.
    let hex = plan_with(&item.replace(">3<", ">0x1F<"));
    assert_eq!(hex[0].value, ParamValue::Integer(31));
    let overflow = plan_with(&item.replace(">3<", ">2147483648<"));
    assert_eq!(overflow[0].value, ParamValue::Integer(-1));

    // The other five allowed types and the UUID parse, each at its own
    // attribute spelling.
    let every = plan_with(&format!(
        "{item}\
         <Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLFloat\">1.25</Item>\
         <Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLString\">txt</Item>\
         <Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+Vector3\">&lt;1, 2, 3&gt;</Item>\
         <Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+Quaternion\">&lt;1, 0, 0, 0&gt;</Item>\
         <Item type=\"OpenMetaverse.UUID\">00000000-0000-0000-0000-00000000a001</Item>\
         <Item type=\"System.Int32\">7</Item>"
    ));
    assert_eq!(every.len(), 7, "the parameters keep their order and count");
    assert_eq!(every[0].value, ParamValue::Integer(3));
    assert_eq!(every[1].value, ParamValue::Float(1.25));
    assert_eq!(every[2].value, ParamValue::Text("txt".to_owned()));
    assert_eq!(every[3].value, ParamValue::Vector([1.0, 2.0, 3.0]));
    assert_eq!(every[4].value, ParamValue::Rotation([1.0, 0.0, 0.0, 0.0]));
    assert_eq!(
        every[5].value,
        ParamValue::Uuid(
            Uuid::parse_str("00000000-0000-0000-0000-00000000a001").expect("the fixture's key")
        )
    );
    assert_eq!(every[6].value, ParamValue::Integer(7));
    assert_eq!(every[6].type_attr, "System.Int32");

    // The list type: the nested items, each read through the same walk.
    let list = plan_with(
        "<Item type=\"list\">\
             <Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">5</Item>\
             <Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">6</Item>\
         </Item>",
    );
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].value,
        ParamValue::List(vec![ParamValue::Integer(5), ParamValue::Integer(6)])
    );

    // The unallow-listed type: the null the pin adds to the parameter list.
    let unknown = plan_with("<Item type=\"System.Diagnostics.Process\">3</Item>");
    assert_eq!(unknown.len(), 1, "the null is added like any other answer");
    assert_eq!(unknown[0].value, ParamValue::Null);

    // A text the conversion refuses fails the whole document, as the pin's
    // `Convert.ChangeType` throw reaches the bare catch.
    let document = STOPPED_DOC.replace(item, "<Item type=\"System.Int32\">x</Item>");
    assert_ne!(document, STOPPED_DOC, "the substitution must land");
    let error = plan_document(document.as_bytes(), &globals, &names)
        .expect_err("the refused conversion fails the document");
    assert!(
        matches!(&error, DocumentError::Decode(text) if text == "Xstate fail decode"),
        "the document failed as {error:?}"
    );
}

/// The row's "an empty detect array stays empty", as its two shapes: the
/// empty `<Detected/>` element and no `<Detected>` element at all both leave
/// the plan's event with no records, and a reader that filled an empty array
/// with a default record would carry one where the pin carries none.
#[test]
fn the_empty_detect_shapes_stay_empty() {
    let (globals, names) = tables();
    let plan = plan_document(STOPPED_DOC.as_bytes(), &globals, &names)
        .expect("the stopped document plans");
    let by_name = |name: &str| {
        plan.queue
            .iter()
            .find(|event| event.name == name)
            .unwrap_or_else(|| panic!("the plan's queue has no {name}"))
    };
    let empty_element = by_name("no_sensor");
    let absent = by_name("on_rez");
    assert!(
        STOPPED_DOC.contains("<event event=\"no_sensor\">\n<Detected/>\n</event>"),
        "the fixture's empty element"
    );
    let on_rez = STOPPED_DOC
        .split("<event event=\"on_rez\">")
        .nth(1)
        .and_then(|rest| rest.split("</event>").next())
        .expect("the fixture's on_rez event");
    assert!(
        !on_rez.contains("<Detected"),
        "the fixture's on_rez event carries a <Detected> element after all"
    );
    assert!(
        empty_element.detect.is_empty(),
        "the empty <Detected/> element kept records"
    );
    assert!(
        absent.detect.is_empty(),
        "the absent <Detected> element kept records"
    );
    assert_eq!(
        empty_element.params.len(),
        0,
        "no_sensor carries no parameters"
    );
    assert_eq!(
        absent.params.len(),
        1,
        "on_rez carries the parameter the document queues"
    );
}

/// The accumulation rule the reader states beside its queue and the pin's
/// switch carries: the case's lists are the ones the whole read holds, so a
/// repeated element appends to them — two `<Queue>` elements append to the one
/// `eventQueue` (`XMRInstCtor.cs` 820, 959, 1048), made once before the switch
/// and reached again by the second element, and a second `<Params>` or
/// `<Detected>` inside one `<event>` appends to that event's own parameter
/// list and detect list (972-978, 979-1043), the inner lists made fresh per
/// event item (963-964). Every document the fixtures carry has one `<Queue>`
/// and one of each inner element, so a reader that replaced a list on each
/// element instead of appending would match all of them; this test plans the
/// document that tells the two apart — two `<Queue>` elements, and the first
/// event carrying two `<Params>` and two `<Detected>` children — and reads the
/// events, the parameters and the detect records in the document's order with
/// the counts summed across both elements.
#[test]
fn the_repeated_elements_accumulate() {
    let (globals, names) = tables();
    // The anchors are the fixture's own shapes, each carried once: the
    // `touch_start` event's parameter item and its `<Detected>` closing, and
    // the document's queue closing. The substitutions add a second `<Params>`
    // and a second `<Detected>` to that event and a second `<Queue>` element
    // after the first, every added value distinct from the fixture's.
    let params_anchor = "<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">3</Item>\n</Params>";
    let detects_anchor = "</Detected>\n</event>\n<event event=\"no_sensor\">";
    let queue_anchor = "</Queue>\n</ScriptState>";
    for anchor in [params_anchor, detects_anchor, queue_anchor] {
        assert!(
            STOPPED_DOC.contains(anchor),
            "the substitution's anchor is not the fixture's own"
        );
    }
    let document = STOPPED_DOC
        .replace(
            params_anchor,
            "<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">3</Item>\n</Params>\n<Params>\n<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">4</Item>\n</Params>",
        )
        .replace(
            detects_anchor,
            "</Detected>\n<Detected>\n<detect pos=\"&lt;9.5, 9.5, 9.5&gt;\" linkNum=\"9\" name=\"Theta\">00000000-0000-0000-0000-00000000a009</detect>\n</Detected>\n</event>\n<event event=\"no_sensor\">",
        )
        .replace(
            queue_anchor,
            "</Queue>\n<Queue>\n<event event=\"listen\">\n<Params>\n<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">11</Item>\n</Params>\n</event>\n<event event=\"communicate\">\n<Detected>\n<detect pos=\"&lt;7.5, 7.5, 7.5&gt;\" linkNum=\"7\" name=\"Iota\">00000000-0000-0000-0000-00000000a007</detect>\n</Detected>\n</event>\n</Queue>\n</ScriptState>",
        );
    assert_ne!(document, STOPPED_DOC, "the substitutions must land");
    let plan = plan_document(document.as_bytes(), &globals, &names)
        .expect("the accumulated document plans");

    // The events: both queues' items in the document's order, the count
    // summed across the two elements. A reader that replaced the queue on the
    // second element carries the second queue's two alone.
    let held_names: Vec<&str> = plan.queue.iter().map(|event| event.name.as_str()).collect();
    assert_eq!(
        held_names,
        [
            "touch_start",
            "no_sensor",
            "sensor",
            "on_rez",
            "timer",
            "listen",
            "communicate"
        ],
        "the two <Queue> elements do not accumulate in the document's order"
    );

    // The first event: the two `<Params>` appended, in the document's order,
    // and the two `<Detected>` appended, in the document's order. A reader
    // that replaced either list on the second element carries the second
    // element's alone.
    let first = &plan.queue[0];
    assert_eq!(
        first.params.len(),
        2,
        "the second <Params> element replaced the first"
    );
    assert_eq!(first.params[0].value, ParamValue::Integer(3));
    assert_eq!(first.params[1].value, ParamValue::Integer(4));
    assert_eq!(
        first.detect.len(),
        3,
        "the second <Detected> element replaced the first"
    );
    assert_eq!(
        render_vec(first.detect[0].offset_pos),
        "<1.25, 2.5, 3.75>",
        "the first element's first record"
    );
    assert_eq!(
        render_vec(first.detect[1].offset_pos),
        "<4.5, 5.5, 6.5>",
        "the first element's second record"
    );
    assert_eq!(
        render_vec(first.detect[2].offset_pos),
        "<9.5, 9.5, 9.5>",
        "the second element's record, after the first element's"
    );
    assert_eq!(
        first.detect[2].key.to_string(),
        "00000000-0000-0000-0000-00000000a009",
        "the second element's record's key"
    );

    // The second queue's events carry their own items: the accumulation is
    // over the elements' children, and the second queue's read is its own.
    assert_eq!(plan.queue[5].name, "listen");
    assert_eq!(plan.queue[5].params.len(), 1);
    assert_eq!(plan.queue[5].params[0].value, ParamValue::Integer(11));
    assert_eq!(plan.queue[6].name, "communicate");
    assert_eq!(plan.queue[6].detect.len(), 1);
    assert_eq!(
        render_vec(plan.queue[6].detect[0].offset_pos),
        "<7.5, 7.5, 7.5>"
    );
    assert_eq!(
        plan.queue[6].detect[0].key.to_string(),
        "00000000-0000-0000-0000-00000000a007"
    );
}

/// The wiring, end to end through the real script thread: the document's
/// plan — with its queue — is the plan `region_start_document` answers, and
/// the stopped document holds its session unrun with the queue read. The
/// script is a minimal stand-in and not `restoredqueue.lsl`: the recording's
/// script reads the five identity getters Q493's bindings have not landed
/// (this file's header names the split), so the engine stage that says the
/// recording's `said` lines is the delivery row's, and this stage says what
/// the row's own half owes — the read's queue rides the start's plan.
#[test]
fn the_start_carries_the_plan_s_queue() {
    let thread = ScriptThread::start().expect("the script thread starts");
    // A stopped start says nothing: the sink is the empty one.
    let sink: RegionSink = Box::new(|_note| {});
    let routing = StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    };
    let source = b"default { state_entry() { llSay(0, \"entry\"); } }";
    let item = Uuid::parse_str("00000000-0000-0000-0000-000000000248").expect("the test's item");
    let asset = Uuid::parse_str("00000000-0000-0000-0000-000000000249").expect("the test's asset");
    let start = thread
        .region_start_document(
            item,
            asset,
            source,
            STOPPED_DOC.as_bytes(),
            CHANGED_REGION_START,
            false,
            sink,
            routing,
            None,
            None,
        )
        .expect("the restore starts");
    assert!(
        start.failure.is_none(),
        "the document planned: {:?}",
        start.failure
    );
    let plan: &Plan = start.plan.as_ref().expect("the document was planned");
    let expected_names: Vec<&str> =
        ["touch_start", "no_sensor", "sensor", "on_rez", "timer"].to_vec();
    let held_names: Vec<&str> = plan.queue.iter().map(|event| event.name.as_str()).collect();
    assert_eq!(
        held_names, expected_names,
        "the start's plan carries the document's queue in its order"
    );
    let first: &RestoredEvent = &plan.queue[0];
    assert_eq!(
        first.params,
        vec![RestoredParam {
            type_attr: "OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger".to_owned(),
            value: ParamValue::Integer(3),
        }],
        "the start's plan carries the parameters"
    );
    assert_eq!(
        first.detect.len(),
        2,
        "the start's plan carries the records"
    );
    // The stopped document holds its session unrun: the queue is the reader's
    // work and nothing has taken an event off.
    let held = thread.region_state(item).expect("the read").expect("held");
    assert!(!held.finished, "the stopped session was driven");
}
