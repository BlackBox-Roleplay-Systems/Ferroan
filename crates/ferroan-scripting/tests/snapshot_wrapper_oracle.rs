// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.24c's snapshot recording, `fixtures/script-oracle/snapshot.txt`, and the two scripts
//! behind it.
//!
//! The row: the XML wrapper carries the queue, the detect data and the plugins around the
//! codec's blob, and a snapshot that carries stack frames is refused — the log names the
//! item, and the script is not reset and is not started empty. Unlike P4.19j's row, this one's
//! Rust side exists: `ferroan_scripting::load_snapshot` parses and decodes the very document
//! the pin wrote, so the Rust match against the file is the pass rule (#513), and every
//! comparison below runs the pin's own writer output through the port.
//!
//! The fixture is two captures. Each section rezzed a script fresh on YEngine by name (no
//! saved state, so no seeded document), ran it to a known point, and captured what
//! `XMRInstance.GetExecutionState` wrote (`XMRInstCapture.cs` 57-218) while the C# run read
//! the truth back off the live instance beside it. The queued section's script was suspended
//! with two touches on its queue and captured between events: its blob carries no stack
//! frames, its wrapper carries the two queued events with their parameters and detect
//! records, the listener's plugin block, the permissions and the four globals — and no
//! top-level `<DetectArray>`, because an idle script's `m_DetectParams` is null. The frames
//! section's script was captured mid-handler: its blob carries the stack frames the port
//! refuses, and its wrapper carries the only real top-level `<DetectArray>` a capture ever
//! has, the spinning touch's one record.
//!
//! What the fixture proves, against the port:
//!
//! - the digest is the set's own, `snapshot.sha256`, the SHA-256 of `snapshot.txt` alone;
//! - the recording names Pin10 and hashes both scripts it ran;
//! - each section's `capture` is the document `GetXMLState` answered, one line, with its
//!   `<scrpTime>` — the one wall-clock element (`XMRInstCapture.cs` 110-116) — replaced by
//!   0, and the `document` line is the SHA-256 of exactly that text, so the test extracts
//!   the same bytes the run normalized;
//! - the capture's `<State>` envelope carries the section's item and asset, read back off
//!   the envelope's own attributes rather than shape-checked;
//! - `load_snapshot` accepts the queued capture and its wrapper matches the recorded lines
//!   field for field — asset, source hash, running, doGblInit, the guarded scrpTime at the
//!   normalized 0, the permissions, the empty top-level detect — while the decoded blob
//!   matches the instance's own fields the section recorded: migration version, doGblInit,
//!   state code, event code, the absent new-state-code marker, the null ehArgs a completed
//!   handler leaves (`XMRInstAbstract.cs` 561), and all eleven global arrays, length for
//!   length and kept entry for kept entry;
//! - the queued wrapper's `<EventQueue>` is the two touches, event for event: the name, the
//!   one int parameter, and the detect record's ten fields against the run's own `qevent`,
//!   `qparam` and `qdetect` lines; its `<Plugins>` is the writer's flat list — the tag, the
//!   count and the listener's seven values — against the `pluginentry` lines;
//! - `load_snapshot` refuses the frames capture: `LoadFailure::Frames`, the refusal naming
//!   the item under `script.snapshot-frames` (the log line itself is the companion binary's
//!   proof), and the blob alone refuses at its first frame;
//! - the frames capture's wrapper still parses: its top-level `<DetectArray>` carries the
//!   spinning touch's one record, ten fields against the `detectrec` lines, and its queue
//!   and plugins are empty, as the section requires;
//! - every line of the recording is classified, so a kind the row does not name cannot
//!   arrive.
//!
//! The expectations the fixtures cannot falsify, and where each one comes from. Every one is
//! a literal written in this file rather than a read of one of the four fixture files:
//!
//! - the pin revision `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, from `docs/REFERENCES.md`
//!   at Pin10;
//! - the engine name `YEngine` both sections ask for and require the item on, the pin's
//!   `YEngine.ScriptEngineName` (`XMREngine.cs` 1107-1112);
//! - `eventcode` `21` in the frames section, `ScriptEventCode.touch_start`
//!   (`MMRScriptEventCode.cs` 68) — the instance's own field at the capture, the proof the
//!   refusal rests on a handler really in flight;
//! - `dequeued` `2` and `3`: the two events the run loop takes before the queued section's
//!   suspend (`state_entry`, then the region-start `changed` the engine posts itself,
//!   `XMRInstCtor.cs` 393-423), and those plus the touch in the frames section;
//! - `said` `entry`, and `entry` + `spin start`: the say literals the two
//!   scripts hold in the handlers that run — `snapshot.lsl`'s `state_entry` says `entry`
//!   and its `touch_start` never runs; `snapshot-frames.lsl`'s handler says `spin start`
//!   and then spins in an empty infinite loop. Every loop back-edge carries a generated
//!   CheckRun ("called in each iteration of a loop to see if running too long",
//!   `MMRScriptCodeGen.cs` 3508, `XMRInstAbstract.cs` 629-633), and the capture sets its
//!   hold before it takes the run lock (`XMRInstCapture.cs` 75-79), so the hold can be
//!   taken only at that back-edge label — one constant call site whose saved values are
//!   constants — and the recorded frame is identical run to run;
//! - the frames section's `eh-args` `1` and its one `System.Int32` `1`: the grab path's own
//!   one-object array (`XMREvents.cs` 46 and 179, the `touch_start` the run posts), and the
//!   blob's ehArgs there is unreadable by design — the refusal is terminal;
//! - `migration-version` `12`, the writer's own static (`XMRInstMain.cs` 164), which the
//!   blob's lead byte and the wrapper's attribute both carry and the port names
//!   `MIGRATION_VERSION`;
//! - the eleven slot names and their order, `SendArrays`' order
//!   (`XMRInstAbstract.cs` 43-63), which the recording's `arraynull`/`arraylen`/`kept` lines
//!   are keyed by;
//! - the frames section's `stackframes` at least one: the hibernate the capture forces put
//!   the handler's frame on the chain (`CaptureStackFrame`, `XMRInstAbstract.cs` 645; the
//!   swallow that ends the unwind at `XMRScriptUThread.cs` 50-54), and the section's own
//!   require fails the generation otherwise — the recording can only carry what the run
//!   required.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};
use uuid::Uuid;

use ferroan_scripting::{
    DecodeFailure, DetectParam, GlobalArray, HandlerState, LoadFailure, ParamValue,
    SNAPSHOT_FRAMES_ROUTE, StateDocument, Value, decode_snapshot, load_snapshot, parse_state_doc,
};

/// The Pin10 revision in `docs/REFERENCES.md`, which every recording names.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The engine both sections ask `CreateScriptInstances` for and require the item on: the
/// pin's `YEngine.ScriptEngineName` (`XMREngine.cs` 1107-1112).
const ENGINE: &str = "YEngine";

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A canonical UUID string: the shape the item, asset, granter, key, group and owner ids
/// have.
fn is_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(i, byte)| match i {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// The value of one double-quoted attribute of the capture's `<State>` root tag, which is
/// where `GetXMLState` writes the engine, the item and the asset (`XMREngine.cs`
/// 1146-1162). The root comes first in the document, so its attributes are the first
/// spelling of each name.
fn state_attr(document: &str, name: &str) -> String {
    let root = document
        .lines()
        .next()
        .unwrap_or_else(|| panic!("the capture has no first line"));
    let needle = format!("{name}=\"");
    let rest = root
        .split_once(&needle)
        .unwrap_or_else(|| panic!("the capture's root carries no {name} attribute"))
        .1;
    rest.split_once('"')
        .unwrap_or_else(|| panic!("the {name} attribute of the capture's root is not closed"))
        .0
        .to_owned()
}

/// One `<x, y, z>` or `<x, y, z, s>` field as its doubles. The recording renders a vector
/// or rotation with the tool's own `Vec`/`Quat` over the round-trip format (`RestoredQueue.cs`
/// 900-903), and the capture's detect attributes carry `LSL_Types`' own six-decimal
/// rendering (`XMRInstCapture.cs` 253-301); the two texts are never compared with each
/// other, both are parsed and the numbers are compared within the rendering's precision
/// (`near_fields`).
fn numbers(text: &str) -> Vec<f64> {
    text.strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or_else(|| {
            panic!("a vector or rotation field that is not wrapped in angle brackets: {text}")
        })
        .split(',')
        .map(|field| {
            field.trim().parse().unwrap_or_else(|error| {
                panic!("a vector field that is not a number: {field}: {error}")
            })
        })
        .collect()
}

fn vec3(text: &str) -> [f64; 3] {
    let fields = numbers(text);
    assert_eq!(
        fields.len(),
        3,
        "a vector field that is not three numbers: {text}"
    );
    [fields[0], fields[1], fields[2]]
}

fn quat(text: &str) -> [f64; 4] {
    let fields = numbers(text);
    assert_eq!(
        fields.len(),
        4,
        "a rotation field that is not four numbers: {text}"
    );
    [fields[0], fields[1], fields[2], fields[3]]
}

/// The capture's detect attributes render at six decimals, so a number read off the capture
/// is rounded by at most half of its last decimal place — 5e-7. The two sides' numbers are
/// compared within 1e-6: the rendering fits, and any difference a misread field could make
/// is orders of magnitude past it.
const DETECT_NEAR: f64 = 1e-6;

fn near_fields(got: &[f64], want: &[f64], what: &str) {
    assert_eq!(
        got.len(),
        want.len(),
        "{what}: the two renderings disagree on the count"
    );
    for (index, (g, w)) in got.iter().zip(want.iter()).enumerate() {
        assert!(
            (g - w).abs() <= DETECT_NEAR,
            "{what} field {index} is {g} against {w}, past the six-decimal rendering"
        );
    }
}

/// One decoded blob value as the text the recording writes it in: integers and floats at
/// their round-trip forms, booleans the way `bool.ToString` writes them, vectors and
/// rotations in the tool's `<x, y, z>` rendering. A variant the recording does not write
/// stops the test by name rather than being compared as a guess.
fn value_text(value: &Value<'_>) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::I32(value) => value.to_string(),
        Value::LslInt(value) => value.to_string(),
        Value::F64(bits) => f64::from_bits(*bits).to_string(),
        Value::LslFloat(bits) => f64::from_bits(*bits).to_string(),
        Value::F32(bits) => f32::from_bits(*bits).to_string(),
        Value::Bool(value) => {
            if *value {
                "True".to_owned()
            } else {
                "False".to_owned()
            }
        }
        Value::Char(value) => value.to_string(),
        Value::Str(value) => (*value).to_owned(),
        Value::LslStr(Some(value)) => (*value).to_owned(),
        Value::LslStr(None) => "null".to_owned(),
        Value::Vector { x, y, z } => format!(
            "<{}, {}, {}>",
            f64::from_bits(*x),
            f64::from_bits(*y),
            f64::from_bits(*z)
        ),
        Value::Rotation { x, y, z, s } => format!(
            "<{}, {}, {}, {}>",
            f64::from_bits(*x),
            f64::from_bits(*y),
            f64::from_bits(*z),
            f64::from_bits(*s)
        ),
        other => panic!("the recording does not write this blob value: {other:?}"),
    }
}

/// One CLR type name and text as the `ParamValue` the port's allow-list resolves them to,
/// the same allow-list resolution `ReadXTypedValue` makes (`IsAllowedXStateType`,
/// `XMRInstCtor.cs` 1179-1186). A type the comparison does not map stops the test by name.
fn param_value_for(clr_type: &str, text: &str) -> ParamValue {
    match clr_type {
        "System.Int32" => ParamValue::Integer(text.parse().expect("an Int32 text that is not one")),
        "System.Int64" => ParamValue::Long(text.parse().expect("an Int64 text that is not one")),
        "System.Double" => ParamValue::Float(text.parse().expect("a Double text that is not one")),
        "System.Single" => ParamValue::Single(text.parse().expect("a Single text that is not one")),
        "System.Boolean" => ParamValue::Bool(text == "True"),
        "System.String" => ParamValue::Text(text.to_owned()),
        "OpenMetaverse.UUID" => {
            ParamValue::Uuid(text.parse().expect("a UUID text that is not one"))
        }
        other => panic!("the recording writes a {other} the comparison does not map"),
    }
}

// ── The recording ─────────────────────────────────────────────────────────────

/// One section of the recording: its name and the lines it carries, in order.
struct Section {
    name: String,
    lines: Vec<String>,
}

impl Section {
    /// The tab-separated fields of every line keyed `key`, the key stripped. A longer key
    /// that starts with `key` — `eh-arg` against `eh-args`, `frame` against the header's
    /// `frames-script` — does not match, because what follows the key has to be a tab.
    fn fields(&self, key: &str) -> Vec<Vec<&str>> {
        self.lines
            .iter()
            .filter_map(|line| line.strip_prefix(key))
            .filter_map(|rest| rest.strip_prefix('\t'))
            .map(|rest| rest.split('\t').collect())
            .collect()
    }

    /// The one line keyed `key`, and its single value.
    fn value(&self, key: &str) -> &str {
        let found = self.fields(key);
        assert_eq!(
            found.len(),
            1,
            "{} holds {} {key} lines",
            self.name,
            found.len()
        );
        assert_eq!(found[0].len(), 1, "{key} carries {} fields", found[0].len());
        found[0][0]
    }

    /// The text of every `said` line, in order.
    fn said(&self) -> Vec<&str> {
        self.lines
            .iter()
            .filter_map(|line| line.strip_prefix("said\t"))
            .collect()
    }
}

/// The recording parsed into its three header lines and its two sections.
fn recording() -> (String, String, String, Vec<Section>) {
    let text = include_str!("../../../fixtures/script-oracle/snapshot.txt");
    let mut pin = None;
    let mut script = None;
    let mut frames_script = None;
    let mut sections: Vec<Section> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("pin ") {
            pin = Some(rest.to_owned());
        } else if let Some(rest) = line.strip_prefix("script ") {
            script = Some(rest.to_owned());
        } else if let Some(rest) = line.strip_prefix("frames-script ") {
            frames_script = Some(rest.to_owned());
        } else if let Some(name) = line.strip_prefix("section ") {
            sections.push(Section {
                name: name.to_owned(),
                lines: Vec::new(),
            });
        } else if let Some(section) = sections.last_mut() {
            section.lines.push(line.to_owned());
        } else {
            panic!("a line before any section: {line}");
        }
    }
    (
        pin.expect("the recording names no pin"),
        script.expect("the recording names no script"),
        frames_script.expect("the recording names no frames-script"),
        sections,
    )
}

// ── The section's comparisons ─────────────────────────────────────────────────

/// The capture and its document line: one line, the normalized scrpTime, the envelope's
/// own item and asset, and the SHA-256 of exactly the text recorded.
fn compare_capture(section: &Section) -> String {
    let capture = section.value("capture");
    assert!(
        !capture.contains('\n') && !capture.contains('\r'),
        "the capture is not one line"
    );
    assert!(
        capture.contains("<scrpTime>0</scrpTime>"),
        "the capture's scrpTime is not the normalized 0 the run recorded"
    );
    assert_eq!(section.value("scrp-time"), "normalized");
    assert_eq!(
        section.value("document"),
        sha256(capture),
        "{} does not hash the capture it recorded",
        section.name
    );
    assert_eq!(state_attr(capture, "Engine"), ENGINE);
    assert_eq!(
        state_attr(capture, "UUID"),
        section.value("item"),
        "{}'s capture envelope carries a different item than its item line",
        section.name
    );
    assert_eq!(
        state_attr(capture, "Asset"),
        section.value("asset"),
        "{}'s capture envelope carries a different asset than its asset line",
        section.name
    );
    capture.to_owned()
}

/// The section head against the parsed wrapper: everything the wrapper itself carries,
/// plus the engine lines the run's own walk wrote.
fn compare_head(section: &Section, document: &StateDocument) {
    assert!(
        is_uuid(section.value("item")),
        "{} carries no item",
        section.name
    );
    assert!(
        is_uuid(section.value("asset")),
        "{} carries no asset",
        section.name
    );
    assert_eq!(section.value("requested"), ENGINE);
    assert_eq!(
        section.value("held"),
        ENGINE,
        "{} ran on an engine other than YEngine, so the capture is another writer's",
        section.name
    );
    assert_eq!(section.value("state"), "default");
    assert_eq!(
        document.asset,
        section.value("asset"),
        "{}'s wrapper asset",
        section.name
    );
    assert_eq!(
        document.source_hash,
        section.value("source-hash"),
        "{}'s wrapper SourceHash is not the instance's",
        section.name
    );
    assert_eq!(
        document.running,
        section.value("running") == "true",
        "{}'s wrapper Running flag",
        section.name
    );
    assert_eq!(
        document.do_gbl_init,
        section.value("dogblinit") == "true",
        "{}'s wrapper DoGblInit flag",
        section.name
    );
    assert_eq!(
        document.migration_version,
        section.value("migration-version"),
        "{}'s wrapper MigrationVersion attribute",
        section.name
    );
    assert_eq!(
        document.permissions.granter.to_string(),
        section.value("perms-granter"),
        "{}'s wrapper Permissions granter",
        section.name
    );
    assert_eq!(
        document.permissions.mask,
        section
            .value("perms-mask")
            .parse()
            .expect("a perms-mask that is not a number"),
        "{}'s wrapper Permissions mask",
        section.name
    );
    assert_eq!(
        document.scrp_time,
        Some(0.0),
        "{}'s wrapper scrpTime",
        section.name
    );
}

/// One detect record's line against the parsed record, field for field in the writer's own
/// order (`XMRInstCapture.cs` 253-301). The numbers are parsed and compared as numbers:
/// the line carries the tool's rendering and the capture carries `LSL_Types`' six-decimal
/// one, and the two agree within the rendering's precision (`near_fields`).
fn compare_detect_line(
    line: &[&str],
    event_index: usize,
    record_index: usize,
    detect: &DetectParam,
) {
    assert_eq!(
        line.len(),
        12,
        "a detect line carries {} fields",
        line.len()
    );
    assert_eq!(
        line[0],
        event_index.to_string(),
        "a detect line's event index"
    );
    assert_eq!(
        line[1],
        record_index.to_string(),
        "a detect line's record index"
    );
    assert!(is_uuid(line[2]), "a detect line's key is not a UUID");
    assert_eq!(line[2], detect.key.to_string(), "a detect record's key");
    near_fields(
        &vec3(line[3]),
        &detect.offset_pos,
        "a detect record's offset",
    );
    assert_eq!(
        line[4]
            .parse::<i32>()
            .expect("a detect link number that is not one"),
        detect.link_num,
        "a detect record's link number"
    );
    assert!(is_uuid(line[5]), "a detect line's group is not a UUID");
    assert_eq!(line[5], detect.group.to_string(), "a detect record's group");
    assert_eq!(line[6], detect.name, "a detect record's name");
    assert!(is_uuid(line[7]), "a detect line's owner is not a UUID");
    assert_eq!(line[7], detect.owner.to_string(), "a detect record's owner");
    near_fields(
        &vec3(line[8]),
        &detect.position,
        "a detect record's position",
    );
    near_fields(
        &quat(line[9]),
        &detect.rotation,
        "a detect record's rotation",
    );
    assert_eq!(
        line[10]
            .parse::<i32>()
            .expect("a detect type that is not a number"),
        detect.kind,
        "a detect record's type"
    );
    near_fields(
        &vec3(line[11]),
        &detect.velocity,
        "a detect record's velocity",
    );
}

/// The top-level `<DetectArray>` against the `detect` and `detectrec` lines.
fn compare_top_detect(section: &Section, document: &StateDocument) {
    assert_eq!(
        section.value("detect"),
        document.detect.len().to_string(),
        "{}'s detect count is not what the wrapper carries",
        section.name
    );
    assert_eq!(
        document.detect_skipped, 0,
        "{}'s wrapper skips a detect record",
        section.name
    );
    let records = section.fields("detectrec");
    assert_eq!(
        records.len(),
        document.detect.len(),
        "{} carries {} detectrec lines for {} records",
        section.name,
        records.len(),
        document.detect.len()
    );
    for (rank, detect) in document.detect.iter().enumerate() {
        compare_detect_line(&records[rank], 0, rank + 1, detect);
    }
}

/// The `<EventQueue>` against the `queue`, `qevent`, `qparam` and `qdetect` lines: the
/// events in the capture's order, each with its name, its parameters resolved through the
/// allow-list and its detect records field for field.
fn compare_queue(section: &Section, document: &StateDocument) {
    let count: usize = section
        .value("queue")
        .parse()
        .expect("a queue count that is not a number");
    assert_eq!(
        document.queue.len(),
        count,
        "{}'s wrapper queues {} events and the run recorded {count}",
        section.name,
        document.queue.len()
    );
    let qevents = section.fields("qevent");
    assert_eq!(
        qevents.len(),
        count,
        "{} carries the wrong number of qevent lines",
        section.name
    );
    let qparams = section.fields("qparam");
    let qdetects = section.fields("qdetect");
    let mut param_at = 0usize;
    let mut detect_at = 0usize;
    for (index, event) in document.queue.iter().enumerate() {
        let line = &qevents[index];
        assert_eq!(line.len(), 4, "a qevent line carries {} fields", line.len());
        assert_eq!(
            line[0],
            (index + 1).to_string(),
            "the qevent lines are not numbered in order"
        );
        assert_eq!(line[1], event.name, "queue event {}'s name", index + 1);
        assert_eq!(
            line[2],
            event.params.len().to_string(),
            "queue event {}'s parameter count",
            index + 1
        );
        assert_eq!(
            line[3],
            event.detect.len().to_string(),
            "queue event {}'s detect count",
            index + 1
        );
        for (rank, param) in event.params.iter().enumerate() {
            let line = &qparams[param_at];
            param_at += 1;
            assert_eq!(line.len(), 4, "a qparam line carries {} fields", line.len());
            assert_eq!(
                line[0],
                (index + 1).to_string(),
                "a qparam line's event index"
            );
            assert_eq!(line[1], rank.to_string(), "a qparam line's parameter index");
            assert_eq!(
                &param_value_for(line[2], line[3]),
                param,
                "queue event {} parameter {} is not what the capture carries",
                index + 1,
                rank
            );
        }
        for (rank, detect) in event.detect.iter().enumerate() {
            let line = &qdetects[detect_at];
            detect_at += 1;
            compare_detect_line(line, index + 1, rank + 1, detect);
        }
    }
    assert_eq!(
        param_at,
        qparams.len(),
        "the qparam lines are not the capture's parameters"
    );
    assert_eq!(
        detect_at,
        qdetects.len(),
        "the qdetect lines are not the capture's records"
    );
}

/// The `<Plugins>` against the `plugins` and `pluginentry` lines: the writer's flat list —
/// the tag, the count and the entries — element for element, each resolved through the
/// same allow-list the port reads it with.
fn compare_plugins(section: &Section, document: &StateDocument) {
    let count: usize = section
        .value("plugins")
        .parse()
        .expect("a plugin count that is not a number");
    assert_eq!(
        document.plugins.len(),
        count,
        "{}'s wrapper carries {} plugin entries and the run recorded {count}",
        section.name,
        document.plugins.len()
    );
    let entries = section.fields("pluginentry");
    assert_eq!(
        entries.len(),
        count,
        "{} carries the wrong number of pluginentry lines",
        section.name
    );
    for (index, line) in entries.iter().enumerate() {
        assert_eq!(
            line.len(),
            3,
            "a pluginentry line carries {} fields",
            line.len()
        );
        assert_eq!(
            line[0],
            index.to_string(),
            "the pluginentry lines are not numbered in order"
        );
        assert_eq!(
            &param_value_for(line[1], line[2]),
            &document.plugins[index],
            "plugin entry {index} is not what the capture carries"
        );
    }
    // The queued section's script arms one listen, so the flat list opens with the tag and
    // the count (AsyncCommandManager.cs 391-403) and carries at least that one entry; the
    // frames section's script arms none and the wrapper is empty, which the count line above
    // already says.
    if count > 0 {
        assert!(
            count >= 3,
            "a plugin block of {count} entries is not tag, count and entries"
        );
        assert_eq!(
            document.plugins[0],
            ParamValue::Text("listener".to_owned()),
            "the plugin block does not open with the listener tag"
        );
        assert_eq!(
            document.plugins[1],
            ParamValue::Integer((count - 2) as i32),
            "the plugin block's count is not its entry count"
        );
    }
}

/// The eleven slot names as the recording keys them, in `SendArrays`' order.
const SLOT_NAMES: [&str; 11] = [
    "arr",
    "chars",
    "floats",
    "integers",
    "lists",
    "objects",
    "rotations",
    "strings",
    "vectors",
    "sdt-objects",
    "sdt-interfaces",
];

/// One shape line per slot and in `SendArrays`' order — a file-order scan, so a mix of
/// `arraynull` and `arraylen` lines is checked in the order the run wrote them — and no kept
/// line for a slot outside the eleven: the counts the classification below writes are backed
/// by this and by the per-slot comparisons, not by the lines counting themselves.
fn assert_shape_lines(section: &Section) {
    let mut names: Vec<&str> = Vec::new();
    for line in &section.lines {
        for (key, width) in [("arraynull", 1usize), ("arraylen", 2)] {
            let Some(rest) = line
                .strip_prefix(key)
                .and_then(|rest| rest.strip_prefix('\t'))
            else {
                continue;
            };
            let fields: Vec<&str> = rest.split('\t').collect();
            assert_eq!(
                fields.len(),
                width,
                "a {key} line carries {} fields",
                fields.len()
            );
            names.push(fields[0]);
            break;
        }
    }
    assert_eq!(
        names, SLOT_NAMES,
        "{}'s shape lines are not the eleven slots in SendArrays' order",
        section.name
    );
    for line in section.fields("kept") {
        assert!(
            SLOT_NAMES.contains(&line[0]),
            "a kept line names the {} slot, which is not one of the eleven",
            line[0]
        );
    }
}

/// One global slot as the recording writes it: its shape line's answer — `None` for an
/// `arraynull` line, the length for an `arraylen` one — and its kept entries.
fn slot_shape(section: &Section, name: &str) -> Option<usize> {
    for line in section.fields("arraylen") {
        assert_eq!(
            line.len(),
            2,
            "an arraylen line carries {} fields",
            line.len()
        );
        if line[0] == name {
            return Some(
                line[1]
                    .parse()
                    .expect("an arraylen length that is not a number"),
            );
        }
    }
    for line in section.fields("arraynull") {
        assert_eq!(
            line.len(),
            1,
            "an arraynull line carries {} fields",
            line.len()
        );
        if line[0] == name {
            return None;
        }
    }
    panic!("the recording carries no shape line for the {name} slot")
}

fn kept_entries(section: &Section, name: &str) -> Vec<(usize, String)> {
    section
        .fields("kept")
        .into_iter()
        .filter(|line| {
            assert_eq!(line.len(), 3, "a kept line carries {} fields", line.len());
            line[0] == name
        })
        .map(|line| {
            (
                line[1].parse().expect("a held index that is not a number"),
                line[2].to_owned(),
            )
        })
        .collect()
}

/// The eleven global arrays against the `arraynull`, `arraylen` and `kept` lines: every
/// slot's shape, every kept entry's text, and nothing the recording does not name. The
/// blob's null and empty slots both answer `None` from `get`, which is all the comparison
/// needs: the recording's `arraynull` and `arraylen 0` lines are the run's own reading of
/// the same null-or-empty shape.
fn compare_globals(section: &Section, handler: &HandlerState) {
    let arrays = handler.arrays();
    for (name, array) in [
        ("arr", GlobalArray::Arrays),
        ("chars", GlobalArray::Chars),
        ("floats", GlobalArray::Floats),
        ("integers", GlobalArray::Integers),
        ("lists", GlobalArray::Lists),
        ("objects", GlobalArray::Objects),
        ("rotations", GlobalArray::Rotations),
        ("strings", GlobalArray::Strings),
        ("vectors", GlobalArray::Vectors),
        ("sdt-objects", GlobalArray::SdtObjects),
        ("sdt-interfaces", GlobalArray::SdtInterfaces),
    ] {
        match slot_shape(section, name) {
            None => assert!(
                arrays.get(array, 0).is_none(),
                "the {name} slot records no array and the blob carries one"
            ),
            Some(len) => {
                for index in 0..len {
                    assert!(
                        arrays.get(array, index).is_some(),
                        "the blob's {name} array ends before the recorded length {len}"
                    );
                }
                assert!(
                    arrays.get(array, len).is_none(),
                    "the blob's {name} array is longer than the recorded {len}"
                );
            }
        }
        for (index, text) in kept_entries(section, name) {
            let value = arrays.get(array, index).unwrap_or_else(|| {
                panic!("the recording holds {name} entry {index} and the blob's array does not")
            });
            assert_eq!(
                value_text(&value),
                text,
                "the blob's held {name} entry {index} is not what the run recorded"
            );
        }
    }
}

/// The instance's ehArgs against the `eh-args` and `eh-arg` lines. `CallSEH` nulls `ehArgs`
/// when the handler returns (`XMRInstAbstract.cs` 561), so the queued section's capture —
/// taken between events, its `state_entry` and the region-start `changed` both complete —
/// carries the null slot: the run records `eh-args` null, the blob's leading value is
/// `Value::Null`, and the comparison ends there. The frames section's capture is
/// mid-handler, where `ehArgs` still holds the touch's one int; that blob's ehArgs is
/// unreadable by design — the refusal is terminal — and the recorded line there is the
/// C#-side truth. The text column of an `eh-arg` line is compared and its CLR type column
/// is not: the blob's value graph carries no UUID variant, so a type comparison there
/// would be a guess.
fn compare_eh_args(section: &Section, handler: &HandlerState) {
    let head = section.value("eh-args");
    let args = section.fields("eh-arg");
    if head == "null" {
        assert!(
            args.is_empty(),
            "the run recorded {} eh-arg lines for null ehArgs",
            args.len()
        );
        assert!(
            matches!(handler.eh_args(), Value::Null),
            "the blob's ehArgs is not null: {:?}",
            handler.eh_args()
        );
        return;
    }
    let count: usize = head.parse().expect("an eh-args count that is not a number");
    assert_eq!(
        args.len(),
        count,
        "the run recorded {} eh-arg lines for {count}",
        args.len()
    );
    let items = match handler.eh_args() {
        Value::Array { items, .. } => items,
        Value::List(items) => items,
        other => panic!("the blob's ehArgs is not an array: {other:?}"),
    };
    assert_eq!(
        items.len(),
        count,
        "the blob's ehArgs carries {} values and the run recorded {count}",
        items.len()
    );
    for (index, line) in args.iter().enumerate() {
        assert_eq!(
            line.len(),
            3,
            "an eh-arg line carries {} fields",
            line.len()
        );
        assert_eq!(
            line[0],
            index.to_string(),
            "the eh-arg lines are not numbered in order"
        );
        assert_eq!(
            value_text(
                &items
                    .get(index)
                    .expect("an eh-arg line past the blob's ehArgs")
            ),
            line[2],
            "eh-arg {index} is not what the blob carries"
        );
    }
}

/// Whether the script declares a handler for an event. The match is at the start of a line,
/// as the restored-queue run's check is: `changed(` at a line start is the handler, and a
/// mention inside another line is not.
fn script_declares(script: &str, event: &str) -> bool {
    script.lines().any(|line| {
        line.trim_start()
            .strip_prefix(event)
            .is_some_and(|rest| rest.starts_with('('))
    })
}

/// The P4.24c recording against the row: the frameless capture's wrapper and blob read
/// back through the port and matched field for field, and the frames capture refused with
/// the item named.
#[test]
fn the_snapshot_recording_is_what_the_row_names() {
    let text = include_str!("../../../fixtures/script-oracle/snapshot.txt");
    let digest = include_str!("../../../fixtures/script-oracle/snapshot.sha256");
    let script = include_str!("../../../fixtures/script-oracle/snapshot.lsl");
    let frames_script = include_str!("../../../fixtures/script-oracle/snapshot-frames.lsl");

    assert_eq!(
        sha256(text),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let (pin, script_hash, frames_script_hash, sections) = recording();
    assert_eq!(pin, PIN);
    assert_eq!(
        script_hash,
        sha256(script),
        "the recording does not hash the script it ran"
    );
    assert_eq!(
        frames_script_hash,
        sha256(frames_script),
        "the recording does not hash the frames script it ran"
    );
    // The engine's own region-start changed only queues when the script declares a handler
    // for it: PostEvent drops an event the script has no handler for in any state
    // (XMRInstRun.cs 56-60), and a fresh instance on StateSource.RegionStart posts the
    // changed itself (XMRInstCtor.cs 419-420). The `dequeued` counts below rest on both
    // scripts declaring it, read off the fixtures and not off the recording.
    assert!(
        script_declares(script, "changed"),
        "snapshot.lsl declares no changed handler, so the region-start changed cannot queue"
    );
    assert!(
        script_declares(frames_script, "changed"),
        "snapshot-frames.lsl declares no changed handler, so the region-start changed cannot queue"
    );
    assert_eq!(
        sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["queued", "frames"],
        "the recording's sections are not the row's two"
    );
    assert_ne!(
        sections[0].value("item"),
        sections[1].value("item"),
        "both sections ran on one item, so the two captures are not independent"
    );

    // ── The queued section: the clean capture ─────────────────────────────────
    let queued = &sections[0];
    let capture = compare_capture(queued);
    let item: Uuid = queued
        .value("item")
        .parse()
        .expect("an item that is not a UUID");
    let loaded =
        load_snapshot(item, capture.as_bytes()).expect("the frameless capture does not load");
    let document = &loaded.document;
    let handler = &loaded.handler;

    compare_head(queued, document);
    assert_eq!(
        queued.value("eventcode"),
        "-1",
        "the queued capture was taken mid-event"
    );
    assert_eq!(
        handler.event_code, -1,
        "the blob's eventCode is not the idle one"
    );
    assert_eq!(queued.value("statecode"), "0");
    assert_eq!(
        handler.state_code, 0,
        "the blob's stateCode is not the default state's"
    );
    assert_eq!(queued.value("new-state-code"), "-1");
    assert_eq!(
        handler.new_state_code, None,
        "the blob carries a new-state-code marker"
    );
    assert_eq!(
        handler.migration_version, 12,
        "the blob's migration version is not the writer's"
    );
    assert_eq!(handler.do_gbl_init, document.do_gbl_init);
    assert_eq!(queued.value("dequeued"), "2");
    assert_eq!(
        queued.value("stackframes"),
        "0",
        "the queued capture carries frames"
    );
    compare_eh_args(queued, handler);
    compare_top_detect(queued, document);
    compare_queue(queued, document);
    compare_plugins(queued, document);
    compare_globals(queued, handler);
    assert_shape_lines(queued);
    assert_eq!(
        queued.said(),
        vec!["entry"],
        "the queued section's script said something else than its state_entry's one line"
    );

    // ── The frames section: the refusal ───────────────────────────────────────
    let frames = &sections[1];
    let capture = compare_capture(frames);
    let parsed =
        parse_state_doc(capture.as_bytes()).expect("the frames capture's wrapper does not parse");
    compare_head(frames, &parsed);

    // The wrapper still parses and still carries its queue, detect and plugins around the
    // blob: the top-level detect is the spinning touch's one record, and the queue and the
    // plugins are empty, as the section's requires hold them.
    compare_top_detect(frames, &parsed);
    assert_eq!(frames.value("queue"), "0");
    assert!(
        parsed.queue.is_empty(),
        "the frames capture's wrapper queues events"
    );
    assert_eq!(frames.value("plugins"), "0");
    assert!(
        parsed.plugins.is_empty(),
        "the frames capture's wrapper carries plugin entries"
    );
    assert!(frames.fields("pluginentry").is_empty());

    // The refusal: the load answers the frame failure, naming the item under the route.
    let item: Uuid = frames
        .value("item")
        .parse()
        .expect("an item that is not a UUID");
    let failure = load_snapshot(item, capture.as_bytes())
        .expect_err("a snapshot carrying stack frames must be refused");
    let LoadFailure::Frames(refusal) = failure else {
        panic!("the frames capture's load answered {failure:?}, not the frame refusal");
    };
    assert_eq!(refusal.item, item, "the refusal names a different item");
    assert_eq!(refusal.route, SNAPSHOT_FRAMES_ROUTE);
    assert!(
        refusal.message.contains(&item.to_string()),
        "the refusal's message does not name the item: {}",
        refusal.message
    );
    assert!(
        refusal.message.contains("stack-frames"),
        "the refusal's message does not name the reason: {}",
        refusal.message
    );
    assert!(
        refusal.message.contains("not reset"),
        "the refusal's message does not say the script is not reset: {}",
        refusal.message
    );

    // The blob alone refuses at its first frame: the wrapper above parsed, so the failure
    // is the blob's, and it is the frame failure and not a shape one.
    assert!(
        matches!(
            decode_snapshot(parsed.snapshot.as_slice()),
            Err(DecodeFailure::Frames)
        ),
        "the frames capture's blob does not refuse at its first frame"
    );

    // The C#-side truths the refusal rests on: the handler was in flight, the chain carries
    // its frames, and the run's own requires hold the counts the recording carries.
    assert_eq!(
        frames.value("eventcode"),
        "21",
        "the frames capture is not inside touch_start"
    );
    let frame_count: usize = frames
        .value("stackframes")
        .parse()
        .expect("a stackframes count that is not a number");
    assert!(frame_count >= 1, "the frames section recorded no frames");
    let frame_lines = frames.fields("frame");
    assert_eq!(
        frame_lines.len(),
        frame_count,
        "the frame lines are not the chain's"
    );
    for (index, line) in frame_lines.iter().enumerate() {
        assert_eq!(line.len(), 3, "a frame line carries {} fields", line.len());
        assert_eq!(
            line[0],
            index.to_string(),
            "the frame lines are not numbered in order"
        );
        assert!(
            !line[1].is_empty(),
            "a frame line carries an empty function name"
        );
        line[2]
            .parse::<i32>()
            .expect("a frame call number that is not one");
    }
    assert_eq!(frames.value("statecode"), "0");
    assert_eq!(frames.value("new-state-code"), "-1");
    assert_eq!(frames.value("dequeued"), "3");
    assert_eq!(frames.value("eh-args"), "1");
    let eh_args = frames.fields("eh-arg");
    assert_eq!(
        eh_args.len(),
        1,
        "the frames section recorded {} eh-arg lines",
        eh_args.len()
    );
    assert_eq!(
        eh_args[0],
        vec!["0", "System.Int32", "1"],
        "the frames section's ehArgs is not the touch's one int"
    );
    // The frames script declares no globals, so no slot holds an entry; the shape lines are
    // the run's reading and the classification below counts them.
    assert!(
        frames.fields("kept").is_empty(),
        "the frames section holds a global entry"
    );
    for name in SLOT_NAMES {
        match slot_shape(frames, name) {
            None => {}
            Some(0) => {}
            Some(len) => panic!("the frames section's {name} slot holds {len} entries"),
        }
    }
    assert_shape_lines(frames);
    assert_eq!(
        frames.said(),
        vec!["entry", "spin start"],
        "the frames section's script said something else than its two reached handlers"
    );

    // ── Every line is classified ──────────────────────────────────────────────
    let mut want: BTreeMap<&str, usize> = BTreeMap::new();
    for (key, count) in [
        ("pin", 1),
        ("script", 1),
        ("frames-script", 1),
        ("section", 2),
        ("item", 2),
        ("asset", 2),
        ("source-hash", 2),
        ("requested", 2),
        ("held", 2),
        ("state", 2),
        ("running", 2),
        ("eventcode", 2),
        ("statecode", 2),
        ("dogblinit", 2),
        ("new-state-code", 2),
        ("migration-version", 2),
        ("dequeued", 2),
        ("perms-granter", 2),
        ("perms-mask", 2),
        ("eh-args", 2),
        ("eh-arg", 1),
        ("stackframes", 2),
        ("detect", 2),
        ("queue", 2),
        ("plugins", 2),
        ("scrp-time", 2),
        ("capture", 2),
        ("document", 2),
        ("frame", frame_count),
        ("detectrec", parsed.detect.len()),
        (
            "pluginentry",
            sections[0]
                .value("plugins")
                .parse::<usize>()
                .expect("a plugin count that is not a number"),
        ),
        ("qevent", 2),
        ("qparam", 2),
        ("qdetect", 2),
        ("said", 3),
    ] {
        *want.entry(key).or_default() += count;
    }
    for key in ["arraynull", "arraylen", "kept"] {
        let count = text
            .lines()
            .filter(|line| line.starts_with(&format!("{key}\t")))
            .count();
        if count > 0 {
            *want.entry(key).or_default() += count;
        }
    }
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for line in text.lines() {
        let key = line
            .split(['\t', ' '])
            .next()
            .filter(|token| !token.is_empty())
            .unwrap_or_else(|| panic!("an empty recording line"));
        *seen.entry(key).or_default() += 1;
    }
    assert_eq!(
        seen, want,
        "the recording carries a line nothing classifies"
    );
}
