// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.13a's Rust match against the `<Variables>` recording,
//! `fixtures/script-oracle/variables.txt`.
//!
//! The C# side of the recording is `tests/variables_oracle.rs` (P4.19i, #513);
//! this is the other half #513 left to P4.13a: the full Rust match against the
//! file, end to end through the real script thread. The plan stage —
//! [`ferroan_scripting::plan_document`]'s read of the document against the
//! script's own slot and state-name tables — is checked line for line against
//! the recording here, and the wrong implementations the checklist asks for
//! are checked against the same lines: a restore by name alone answers 99 for
//! the second `gi`, a restore that keeps `state_entry` says "entry two", a
//! reader that drops the routed list's null item restores a document the pin
//! fails, a reader that drops an unparsable UUID's entry answers an empty
//! key where the pin answers the canonical zero, and a restore that placed
//! the key as a plain string cannot say the recording's lines through the
//! key gate (`the_restored_key_is_a_key_not_a_plain_string`).
//!
//! The engine stage — [`ferroan_scripting::ScriptThread::region_start_document`]'s
//! start through the pinned engine's state import — is checked against the
//! same file's `said` lines: the restore says the recording's seven lines (the
//! two composites held as the engine's own frozen five-decimal capture, the
//! documented divergence in `docs/found/Q247.md`), no `state_entry` say rides
//! in, the stopped section holds paused and says nothing, and a refused
//! document falls back to the fresh default start the pin answers a failed
//! read with. The execution time beside them: a document start folds its
//! first drive only when its drive ran (Q772's fold at the document arm),
//! and a refused document's fresh fallback folds like the ordinary start.
//! The arms the recording does not carry are checked at the pin's own shapes
//! beside them: the decode arms at the pin's own throw shapes — the routed
//! list's unknown-type items, the trailing-separator composites, the
//! overflowing integer entries that place the pin's `-1`, the refused
//! `<Running>` text and CLR conversion that fail the document whole, and the
//! unparsable vector and quaternion components that place the constructor's
//! zero and identity — and the state name the script's table lacks, which
//! the pin's search resolves to the default index and imports into `default`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use ferroan_scripting::{
    CHANGED_REGION_START, DOCUMENT_BYTES, DocumentError, EngineLayout, EntryRefusal, Global,
    HostSay, Outcome, OutcomeKind, RegionEvent, RegionNote, RegionSink, ScriptThread, StartRouting,
    assign_global_slots, plan_document, state_names, tokenize,
};
use uuid::Uuid;

/// The recording's script, `fixtures/script-oracle/variables.lsl`.
const SCRIPT: &str = include_str!("../../../fixtures/script-oracle/variables.lsl");
/// The restore section's document.
const DOCUMENT: &str = include_str!("../../../fixtures/script-oracle/variables.xml");
/// The stopped section's document.
const STOPPED: &str = include_str!("../../../fixtures/script-oracle/variables-stopped.xml");
/// The recording itself.
const RECORDING: &str = include_str!("../../../fixtures/script-oracle/variables.txt");
/// The recording's gk entry UUID text.
const RECORDED_GK_UUID: &str = "00000000-0000-0000-0000-000000003333";
/// The canonical zero a failed `UUID.TryParse` answers: the TryParse the pin
/// calls initializes its out parameter to a zero UUID and every failure path
/// returns it (`UUID.cs` 851-857), and `ReadXTypedValue` returns the out
/// parameter whatever the bool said (`XMRInstCtor.cs` 1198-1202).
const ZERO_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// The script's slot map and state-name table, from its own tokens.
fn tables() -> (Vec<Global>, Vec<String>) {
    let parsed = tokenize(SCRIPT).unwrap_or_else(|e| panic!("tokenize: {e}"));
    (
        assign_global_slots(&parsed.tokens),
        state_names(&parsed.tokens),
    )
}

/// One entry's recording line, the shape `RecordGlobals` writes.
fn line(outcome: &Outcome) -> String {
    match &outcome.kind {
        OutcomeKind::Global { array, value } => format!(
            "global {} {} {} {}",
            outcome.name, outcome.label, array, value
        ),
        OutcomeKind::Refused { why } => format!(
            "refused {} {} {}",
            outcome.name,
            outcome.label,
            why.as_str()
        ),
    }
}

/// The recording's `global`/`refused` lines for one section, in order.
fn recorded_section(section: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut inside = false;
    for line in RECORDING.lines() {
        if let Some(rest) = line.strip_prefix("section ") {
            inside = rest == section;
            continue;
        }
        if inside && (line.starts_with("global ") || line.starts_with("refused ")) {
            lines.push(line.to_owned());
        }
    }
    assert!(
        !lines.is_empty(),
        "the recording carries no {section} entries"
    );
    lines
}

/// The longest a test waits for a note the start has not handed over yet.
/// Everything a start says reaches the sink before the call returns, so
/// this only bounds the final empty read; it is far under any load a
/// buffered note could take to arrive.
const DRAIN: Duration = Duration::from_millis(250);

/// The routing the recording's starts carry: the requested layout, Phlox
/// the default with both engines loaded, as `region_trace.rs`'s routing
/// does. The recording's `requested`/`held` lines name the C# side's own
/// routing decision; the thread's is the same layout.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// A sink that hands every note to the test, as `region_trace.rs`'s does.
fn channel_sink() -> (RegionSink, Receiver<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    (sink, rx)
}

/// Every note the start handed over: the says in order. The start call has
/// returned, so everything the worker sent is already buffered; the read
/// ends at the first empty one.
fn start_says(notes: &Receiver<RegionNote>) -> Vec<HostSay> {
    let mut says = Vec::new();
    loop {
        match notes.recv_timeout(DRAIN) {
            Ok(RegionNote::Says(more)) => says.extend(more),
            Ok(RegionNote::Ran(_)) => {}
            Ok(RegionNote::Fault(fault)) => panic!("the session faulted: {fault}"),
            Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
            Err(mpsc::RecvTimeoutError::Timeout) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                break;
            }
        }
    }
    says
}

/// One say as its text, the shape the recording's `said` lines carry. The
/// fixture script says on channel 0 everywhere.
fn say_text(say: &HostSay) -> String {
    assert_eq!(say.channel, 0, "the fixture script says on channel 0");
    String::from_utf8(say.message.clone()).expect("the fixture script says text")
}

/// The restore recording's two composite lines in the pinned engine's own
/// text — the frozen capture the byte-for-byte comparison uses.
///
/// The pin's C# engine renders `Vector3` and `Quaternion` through
/// `"0.000000"` — six decimals (LSL_Types.cs 178, 694); the pinned SLua
/// engine renders LSL vectors and quaternions through `"%5.5f"` — five
/// decimals, the Second Life shape (`lveclib.cpp` 360, `llsl.cpp` 1085).
/// The values are the same and the render belongs to the engine, not to
/// this row: the engine patch adds the state import and nothing else
/// (docs/found/Q247.md). Each engine line is the recording's line at the
/// engine's precision — the fixture's components are unambiguous at the
/// fifth decimal, so the engine's `%5.5f` and Rust's `{:.5}` round them
/// the same way. Frozen here so neither a recording edit nor a test-code
/// edit can move them quietly: a key that no longer matches the recording
/// fails the comparison loudly, and a regenerated fixture re-derives both
/// lines from a run of the engine itself. The restore test's byte-for-byte
/// comparison against the engine's actual output verifies both constants
/// on every run — a constant that does not match what the engine says
/// fails the suite, which is the verification a capture file would add.
const ENGINE_RESTORE_LINES: [(&str, &str); 2] = [
    (
        "two gv <1.500000, 2.500000, 3.500000>",
        "two gv <1.50000, 2.50000, 3.50000>",
    ),
    (
        "two gr <0.000000, 0.000000, 0.707107, 0.707107>",
        "two gr <0.00000, 0.00000, 0.70711, 0.70711>",
    ),
];

/// One recorded `said` line as the comparison's expected text: the two
/// composite lines in the engine's frozen capture, every other line byte
/// for byte against the recording.
fn expected_say(recorded: &str) -> String {
    for (line, engine) in ENGINE_RESTORE_LINES {
        if line == recorded {
            return (*engine).to_owned();
        }
    }
    recorded.to_owned()
}

/// The recording's `said` lines for one section, as say texts.
fn recorded_says(section: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut inside = false;
    for line in RECORDING.lines() {
        if let Some(rest) = line.strip_prefix("section ") {
            inside = rest == section;
            continue;
        }
        if inside && let Some(rest) = line.strip_prefix("said ") {
            lines.push(rest.to_owned());
        }
    }
    lines
}

/// One section's recorded `running` fact, parsed from the recording's own
/// line — the plan's flag is compared against it, not against a literal.
fn recorded_running(section: &str) -> bool {
    match section_fact(section, "running").as_str() {
        "true" => true,
        "false" => false,
        other => panic!("the recording's {section} running line carries {other:?}"),
    }
}

/// The recording's `state` line resolved through the script's own name
/// table: the index the plan and the engine must land on. Derived, not a
/// literal, so a regenerated recording with a different state name moves
/// the expectation through the same table the reader walks — and a name the
/// script does not declare reddens here. The table itself is pinned as the
/// fixture script's literal before the resolution: the expectation must not
/// follow the function under test, so a wrong `state_names` reddens here in
/// every test that reads it, the same literal
/// `the_plan_matches_the_recording_line_for_line` holds.
fn recorded_state_index(section: &str) -> i32 {
    let (_, names) = tables();
    assert_eq!(
        names,
        ["default", "two"],
        "the fixture script's state table, pinned independently of the reader"
    );
    let name = section_fact(section, "state");
    let index = names
        .iter()
        .position(|entry| entry == &name)
        .unwrap_or_else(|| panic!("the script's state table carries no {name}"));
    i32::try_from(index).expect("the name table is short")
}

/// One placed entry's payload out of the blob, by its `_g` name: the kind
/// byte and the bytes the encoder wrote for it. The walk follows the blob's
/// own shape (`encode_blob`): the u32 count, then per entry the u16 name
/// length, the `_g` name and the kind's payload, skipping each entry the
/// walk passes.
fn blob_payload<'a>(blob: &'a [u8], wanted: &[u8]) -> Option<(&'a [u8], u8)> {
    let mut rest = &blob[4..];
    loop {
        let name_len = u16::from_le_bytes(rest[0..2].try_into().ok()?) as usize;
        let entry_name = rest.get(2..2 + name_len)?;
        let mut value = rest.get(2 + name_len..)?;
        let kind = *value.first()?;
        value = &value[1..];
        let skip = payload_len(kind, value)?;
        if entry_name == wanted {
            return Some((value.get(..skip)?, kind));
        }
        rest = value.get(skip..)?;
    }
}

/// The payload bytes one kind's entry carries after its kind byte, the
/// snapshot encoder's kinds (`write_doc_value`): the integer and the float
/// four bytes wide, the string a u32 length and its bytes, the vector three
/// floats, the rotation four, and the list a u32 count and its items.
fn payload_len(kind: u8, value: &[u8]) -> Option<usize> {
    Some(match kind {
        1 | 2 => 4,
        3 => 4 + u32::from_le_bytes(value[0..4].try_into().ok()?) as usize,
        4 => 12,
        5 => 16,
        6 => {
            let count = u32::from_le_bytes(value[0..4].try_into().ok()?) as usize;
            let mut inner = &value[4..];
            for _ in 0..count {
                let item_kind = *inner.first()?;
                inner = &inner[1..];
                let item_skip = payload_len(item_kind, inner)?;
                inner = inner.get(item_skip..)?;
            }
            value.len() - inner.len()
        }
        _ => return None,
    })
}

/// A fact line of one section, as its value.
fn section_fact(section: &str, key: &str) -> String {
    let prefix = format!("{key} ");
    let mut inside = false;
    for line in RECORDING.lines() {
        if let Some(rest) = line.strip_prefix("section ") {
            inside = rest == section;
            continue;
        }
        if inside && let Some(rest) = line.strip_prefix(prefix.as_str()) {
            return rest.to_owned();
        }
    }
    panic!("the recording's {section} section carries no {key} line");
}

#[test]
fn the_plan_matches_the_recording_line_for_line() {
    let (globals, names) = tables();
    // The tables come from the script's own tokens: default first, then the
    // one state block, in source order (MMRScriptCodeGen.cs 236-252).
    assert_eq!(names, ["default", "two"]);
    let plan = plan_document(DOCUMENT.as_bytes(), &globals, &names)
        .unwrap_or_else(|e| panic!("the restore document: {e}"));
    assert_eq!(plan.state_name, section_fact("restore", "state"));
    assert_eq!(plan.state_index, recorded_state_index("restore"));
    assert_eq!(plan.running, recorded_running("restore"));

    let produced: Vec<String> = plan.outcomes.iter().map(line).collect();
    assert_eq!(produced, recorded_section("restore"));

    let stopped = plan_document(STOPPED.as_bytes(), &globals, &names)
        .unwrap_or_else(|e| panic!("the stopped document: {e}"));
    assert_eq!(stopped.running, recorded_running("stopped"));
    assert_eq!(stopped.state_index, recorded_state_index("stopped"));
    let stopped_lines: Vec<String> = stopped.outcomes.iter().map(line).collect();
    assert_eq!(stopped_lines, recorded_section("stopped"));
}

#[test]
fn the_blob_carries_the_seven_placed_globals() {
    let (globals, names) = tables();
    let plan = plan_document(DOCUMENT.as_bytes(), &globals, &names).unwrap();
    // Seven entries: the script's seven globals, in slot order.
    assert_eq!(u32::from_le_bytes(plan.blob[0..4].try_into().unwrap()), 7);
    // The first entry is gi, the integer 7, kind 1.
    let rest = &plan.blob[4..];
    let name_len = u16::from_le_bytes(rest[0..2].try_into().unwrap()) as usize;
    assert_eq!(name_len, b"_ggi".len());
    assert_eq!(&rest[2..2 + name_len], b"_ggi");
    assert_eq!(rest[2 + name_len], 1);
    assert_eq!(
        i32::from_le_bytes(rest[3 + name_len..7 + name_len].try_into().unwrap()),
        7
    );
    // Every placed name is a `_g` global of the script.
    let _ = &globals;
}

#[test]
fn a_restore_by_name_alone_is_the_second_gi() {
    // The recording's shape that a name-only restore gets wrong: the second
    // `gi` carries a bare CLR type the reader converts and drops, so the slot
    // keeps the 7 the first entry placed. A restore that went by name would
    // answer 99.
    let (globals, names) = tables();
    let plan = plan_document(DOCUMENT.as_bytes(), &globals, &names).unwrap();
    let last = plan.outcomes.last().unwrap();
    assert_eq!(last.name, "gi");
    assert_eq!(
        last.kind,
        OutcomeKind::Refused {
            why: EntryRefusal::TypeNotAccepted
        }
    );
    // And the held value the comparison saw is still the first entry's 7.
    assert!(plan.outcomes.iter().any(|o| o.name == "gi"
        && o.kind
            == OutcomeKind::Global {
                array: "iarIntegers",
                value: "7".to_owned()
            }));
}

#[test]
fn an_unparsable_uuid_entry_places_the_zero_and_refuses_the_line() {
    // The recording's own gk entry is the parseable arm of the
    // `OpenMetaverse.UUID` type — asserted line for line above and said end
    // to end. This is the other arm: text that fails `UUID.TryParse`
    // (`XMRInstCtor.cs` 1198-1202) answers the canonical zero, and the
    // routing arm stores its `ToString()` (`XMRInstCtor.cs` 938-946) — the
    // zero places like any other string-routed value, and a reader that
    // dropped the entry instead would leave the slot at main's initialized
    // value (docs/found/Q247.md names the divergence). The outcome line is
    // the recording's held comparison: the placed zero is not the asked
    // text, so the entry refuses with the same type-not-accepted the
    // recorded second `gi` earns. The end-to-end test below reads the zero
    // out of the script's key slot.
    let broken = DOCUMENT.replace(RECORDED_GK_UUID, "not-a-uuid");
    assert_ne!(
        broken, DOCUMENT,
        "the recording's gk entry carries the UUID"
    );
    let (globals, names) = tables();
    let plan = plan_document(broken.as_bytes(), &globals, &names)
        .expect("the zero fallback places the entry");
    let gk = plan
        .outcomes
        .iter()
        .find(|outcome| outcome.name == "gk")
        .expect("the gk entry");
    assert_eq!(
        gk.kind,
        OutcomeKind::Refused {
            why: EntryRefusal::TypeNotAccepted
        },
        "the held comparison drops the entry whose asked text it did not place"
    );
    // The blob still carries the seven placements, and the canonical zero
    // rides in it: the failed parse placed, where a dropping reader would
    // carry six and no zero text.
    assert_eq!(
        u32::from_le_bytes(plan.blob[0..4].try_into().unwrap()),
        7,
        "the zero places like any other string-routed value"
    );
    assert!(
        plan.blob
            .windows(ZERO_UUID.len())
            .any(|window| window == ZERO_UUID.as_bytes()),
        "the blob carries the canonical zero"
    );
}

#[test]
fn a_document_the_pin_fails_is_refused_whole() {
    let (globals, names) = tables();
    // The routed list's null item: Size throws, the document fails
    // (TB295's shape, LSL_Types.cs 830-831).
    let null_item = DOCUMENT.replace(
        "<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLString\">two</Item>",
        "<Item type=\"No.Such.Type\"></Item>",
    );
    assert_ne!(null_item, DOCUMENT);
    let error = plan_document(null_item.as_bytes(), &globals, &names)
        .expect_err("the null-item list must fail the document");
    assert!(
        matches!(&error, DocumentError::Decode(text) if text.contains("List.Size")),
        "{error}"
    );

    // The same item under a name whose slot is another array drops with the
    // entry instead: the charge only runs for a routed list
    // (XMRInstCtor.cs 950-956 — listNames answers only the lists' names).
    let unrouted = DOCUMENT.replace("name=\"gl\"", "name=\"gv\"");
    assert_ne!(unrouted, DOCUMENT);
    let plan = plan_document(unrouted.as_bytes(), &globals, &names)
        .expect("the unrouted null-item list must drop, not fail");
    assert!(plan.outcomes.iter().any(|o| o.name == "gv"
        && o.kind
            == OutcomeKind::Refused {
                why: EntryRefusal::TypeNotAccepted
            }));
    // And the vector the first gv entry placed still holds.
    assert!(plan.outcomes.iter().any(|o| o.name == "gv"
        && o.kind
            == OutcomeKind::Global {
                array: "iarVectors",
                value: "<1.5, 2.5, 3.5>".to_owned()
            }));
}

#[test]
fn the_form_gates_refuse_what_setxmlstate_refused() {
    let (globals, names) = tables();
    // No Engine attribute: SetXMLState's GetAttribute answers empty.
    let no_engine = DOCUMENT.replace(" Engine=\"XEngine\"", "");
    let error = plan_document(no_engine.as_bytes(), &globals, &names)
        .expect_err("a document without Engine must refuse");
    assert!(matches!(error, DocumentError::Form(_)), "{error}");

    // The wrong engine name refuses the same.
    let wrong_engine = DOCUMENT.replace("Engine=\"XEngine\"", "Engine=\"Phlox\"");
    assert!(matches!(
        plan_document(wrong_engine.as_bytes(), &globals, &names).unwrap_err(),
        DocumentError::Form(_)
    ));

    // A repeated attribute is not well-formed to the pin's LoadXml.
    let doubled = DOCUMENT.replace("name=\"gi\"", "name=\"gi\" name=\"gi\"");
    assert!(matches!(
        plan_document(doubled.as_bytes(), &globals, &names).unwrap_err(),
        DocumentError::Form(_)
    ));

    // Malformed XML refuses.
    assert!(matches!(
        plan_document(b"<State Engine=\"XEngine\"><ScriptState>", &globals, &names).unwrap_err(),
        DocumentError::Form(_)
    ));

    // A second ScriptState anywhere fails the count gate.
    let nested = DOCUMENT.replace(
        "</ScriptState>",
        "<ScriptState></ScriptState></ScriptState>",
    );
    let error = plan_document(nested.as_bytes(), &globals, &names)
        .expect_err("two ScriptState elements must fail the count");
    assert!(
        matches!(&error, DocumentError::Decode(text) if text.contains("<ScriptState> missing")),
        "{error}"
    );

    // The native capture form is another row's reader.
    let native = DOCUMENT.replace("<ScriptState>", "<ScriptState Engine=\"YEngine\">");
    assert!(matches!(
        plan_document(native.as_bytes(), &globals, &names).unwrap_err(),
        DocumentError::Form(_)
    ));
}
/// The recording's script with one gate added, the round-6 review's ask:
/// state two's `changed` says the recording's seven lines only when the
/// restored `gk` compares equal to a `key` literal carrying the recording's
/// own gk text. Both operands are statically keys, so the compiler keeps the
/// comparison as the engine's key equality — the string desugaring at
/// LSLCompiler.cpp 256-284 fires on a key-against-string mix only — and key
/// equality compares interned UTAG_UUID userdata (`push_uuid_common`
/// llsl.cpp 1142-1188 at SLua a02d459a: the same text interns to the same
/// userdata). A restore that placed the key as a plain Lua string cannot say
/// the recording's lines: the comparison on a value that is not one answers
/// false and the else line is said — the mutation check (write_globals' key
/// branch disabled) observes exactly that, the seven lines never arriving.
/// `snapshot_globals.rs`' hand script carries the same reading on the
/// snapshot side, including the `if (gk)` type error at llsl.cpp 909-926.
/// The else line exists so a false comparison fails the says comparison
/// loudly instead of silently saying six lines. The literal is checked
/// against the recording at run time, so a regenerated recording with a
/// different gk fails this file loudly too.
const GATE_SCRIPT: &str = r#"integer gi;
float gf;
string gs;
key gk;
vector gv;
rotation gr;
list gl;

report(string where)
{
    llSay(0, where + " gi " + (string)gi);
    llSay(0, where + " gf " + (string)gf);
    llSay(0, where + " gs " + (string)gs);
    llSay(0, where + " gk " + (string)gk);
    llSay(0, where + " gv " + (string)gv);
    llSay(0, where + " gr " + (string)gr);
    llSay(0, where + " gl " + llDumpList2String(gl, "|"));
}

default
{
    state_entry() { llSay(0, "entry"); }
    changed(integer n) { report("default"); }
}

state two
{
    state_entry() { llSay(0, "entry two"); }
    changed(integer n)
    {
        if (gk == (key)"00000000-0000-0000-0000-000000003333")
        {
            report("two");
        }
        else
        {
            llSay(0, "two gk not-a-key");
        }
    }
}
"#;

/// The recording's `global gk` line's value text, parsed at run time.
fn recorded_gk_text() -> String {
    section_fact("restore", "global gk key iarStrings")
}

/// The restore's key is a key: the row's own fail condition — "a key the
/// script can tell from a string fails the row" — checked through the real
/// start with the gate script above. The expected says are the recording's
/// seven lines and nothing else: they come out only when `gk == (key)<the
/// recording's gk text>` holds, which needs the placed value to be the
/// engine's key userdata and not the plain string a string-kind push leaves.
/// The value and its text are the recording's (`global gk key iarStrings`
/// and the seven `said` lines); the comparison's answer for that text is the
/// pinned engine's key semantics, the reading `snapshot_globals.rs` already
/// carries for the same engine.
#[test]
fn the_restored_key_is_a_key_not_a_plain_string() {
    let gk = recorded_gk_text();
    assert_eq!(
        gk, RECORDED_GK_UUID,
        "the recording's gk entry carries the UUID the gate script compares against"
    );
    assert!(
        GATE_SCRIPT.contains(RECORDED_GK_UUID),
        "the gate script compares against the recording's gk text"
    );
    let item = Uuid::parse_str(&section_fact("restore", "item")).expect("the recording's item");
    let asset = Uuid::parse_str(&section_fact("restore", "asset")).expect("the recording's asset");
    let thread = ScriptThread::start().expect("the script thread starts");
    let (sink, notes) = channel_sink();
    let start = thread
        .region_start_document(
            item,
            asset,
            GATE_SCRIPT.as_bytes(),
            DOCUMENT.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the restore starts");
    assert_eq!(
        start.current_state,
        recorded_state_index("restore"),
        "the recording's `state` line, through the script's own name table"
    );
    assert!(start.failure.is_none());
    // The gate passed and the seven lines are the recording's: a plain
    // string in the slot answers the comparison false and the else line is
    // said (the mutation check's observed shape), and the comparison below
    // is red.
    let says: Vec<String> = start_says(&notes).iter().map(say_text).collect();
    let want: Vec<String> = recorded_says("restore")
        .iter()
        .map(|line| expected_say(line))
        .collect();
    assert_eq!(
        says, want,
        "the recording's lines ride through the key gate, so the restored gk is a key"
    );
}

/// The restore section end to end through the real script thread: the
/// recording's seven `said` lines are the imported state's changed
/// handler reading the placed globals back, in order, and nothing else.
/// No `state_entry` say rides in — the import cleared the pending events,
/// so the start answers `changed` alone (the recording's
/// `state-entry none`). A restore that kept the pending events would say
/// "entry two" first and fail this comparison.
#[test]
fn the_restore_end_to_end_says_the_recording_lines() {
    let item = Uuid::parse_str(&section_fact("restore", "item")).expect("the recording's item");
    let asset = Uuid::parse_str(&section_fact("restore", "asset")).expect("the recording's asset");
    let thread = ScriptThread::start().expect("the script thread starts");
    let (sink, notes) = channel_sink();
    let start = thread
        .region_start_document(
            item,
            asset,
            SCRIPT.as_bytes(),
            DOCUMENT.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the restore starts");
    // The import moved the script to the recording's state and the document
    // ran.
    assert_eq!(
        start.current_state,
        recorded_state_index("restore"),
        "the recording's `state` line, through the script's own name table"
    );
    assert_eq!(
        start.plan.as_ref().map(|plan| plan.running),
        Some(recorded_running("restore")),
        "the recording's `running` line"
    );
    assert!(start.failure.is_none());
    // The readouts: the import posts no state_entry, the region-start
    // changed is owed and ran, and the start finished. The recording's
    // `state-entry` line is what these readouts answer — "none" is the
    // import's cleared pending events — and a regenerated recording
    // carrying another value reddens here before the boolean.
    assert_eq!(section_fact("restore", "state-entry"), "none");
    assert!(!start.start.queued_state_entry);
    assert!(start.start.queued_changed);
    assert!(!start.start.ran_state_entry);
    assert!(start.start.ran_changed);
    assert!(start.start.finished);
    // The changed handler's seven says, in the recording's order — the
    // composite lines in the engine's frozen capture (the documented
    // divergence in docs/found/Q247.md), every other line byte for byte
    // from the recording. The length and content comparison is also the
    // state_entry check: a restore that kept the pending events would say
    // "entry two" first and carry an eighth line (the recording's
    // `state-entry none`).
    let says: Vec<String> = start_says(&notes).iter().map(say_text).collect();
    let want: Vec<String> = recorded_says("restore")
        .iter()
        .map(|line| expected_say(line))
        .collect();
    assert_eq!(
        says, want,
        "the changed handler must say the recording's lines"
    );
    // The session stays held, as the pin's registered interpreter does.
    let held = thread.region_state(item).expect("the read").expect("held");
    assert!(held.finished && !held.paused);
}

/// A later drive of the held restore session reads the document's values,
/// not the staged main's defaults: the one-shot re-placement fired at the
/// open drive and cleared, and the continue path — `region_continue`
/// shares `drive_region_start`'s arm — leaves the placed globals standing.
/// The posted `changed` runs state two's handler a second time, and the
/// seven says are the recording's lines again; a session whose globals had
/// been reset by a resumed staged main would say the typed defaults
/// ("two gi 0" and friends) instead.
#[test]
fn a_later_drive_of_the_restore_session_reads_the_placed_globals() {
    let item = Uuid::parse_str(&section_fact("restore", "item")).expect("the recording's item");
    let asset = Uuid::parse_str(&section_fact("restore", "asset")).expect("the recording's asset");
    let thread = ScriptThread::start().expect("the script thread starts");
    let (sink, notes) = channel_sink();
    let start = thread
        .region_start_document(
            item,
            asset,
            SCRIPT.as_bytes(),
            DOCUMENT.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the restore starts");
    assert_eq!(
        start.current_state,
        recorded_state_index("restore"),
        "the recording's `state` line, through the script's own name table"
    );
    let want: Vec<String> = recorded_says("restore")
        .iter()
        .map(|line| expected_say(line))
        .collect();
    let first: Vec<String> = start_says(&notes).iter().map(say_text).collect();
    assert_eq!(first, want, "the restore says the recording's lines");
    // The later drive: a posted `changed` — the event the pin's scene
    // raises for the same handler — through the session's held continue
    // path, which the open drive's main already ran and cleared.
    thread
        .region_post(item, RegionEvent::Changed(0))
        .expect("the post is admitted");
    let second: Vec<String> = start_says(&notes).iter().map(say_text).collect();
    assert_eq!(
        second, want,
        "the later drive reads the placed globals, not the defaults"
    );
}

/// The unparsable UUID end to end: the zero the failed parse answered
/// places through the engine into the script's key slot, so the restore says
/// the recording's lines with gk's at the canonical zero — the script reads
/// the key, where a reader that dropped the entry would leave the slot at
/// main's initialized value and say an empty key.
#[test]
fn an_unparsable_uuid_reaches_the_scripts_key_slot_as_the_zero() {
    let item = Uuid::parse_str(&section_fact("restore", "item")).expect("the recording's item");
    let asset = Uuid::parse_str(&section_fact("restore", "asset")).expect("the recording's asset");
    let broken = DOCUMENT.replace(RECORDED_GK_UUID, "not-a-uuid");
    assert_ne!(
        broken, DOCUMENT,
        "the recording's gk entry carries the UUID"
    );
    let thread = ScriptThread::start().expect("the script thread starts");
    let (sink, notes) = channel_sink();
    let start = thread
        .region_start_document(
            item,
            asset,
            SCRIPT.as_bytes(),
            broken.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the restore starts");
    // The document still places: the failed parse answers the zero, which
    // routes like any other string, so the import runs and the script moves.
    assert!(
        start.failure.is_none(),
        "the zero fallback places the entry"
    );
    assert_eq!(
        start.current_state,
        recorded_state_index("restore"),
        "the recording's `state` line, through the script's own name table"
    );
    // The seven says, the recording's lines with gk's at the zero.
    let says: Vec<String> = start_says(&notes).iter().map(say_text).collect();
    let want: Vec<String> = recorded_says("restore")
        .iter()
        .map(|line| expected_say(&line.replace(RECORDED_GK_UUID, ZERO_UUID)))
        .collect();
    assert_eq!(
        says, want,
        "the script reads the zero key, not the empty default"
    );
}

/// The stopped section end to end: the import still moves the script and
/// places the globals, but the pin posts no changed event to a stopped
/// script (`XMRInstCtor.cs` 394: the post is gated on `m_Running`), so
/// nothing is said and the session holds paused — the recording's
/// `said-count 0`.
#[test]
fn the_stopped_section_holds_paused_without_a_say() {
    let item = Uuid::parse_str(&section_fact("stopped", "item")).expect("the recording's item");
    let asset = Uuid::parse_str(&section_fact("stopped", "asset")).expect("the recording's asset");
    let thread = ScriptThread::start().expect("the script thread starts");
    let (sink, notes) = channel_sink();
    let start = thread
        .region_start_document(
            item,
            asset,
            SCRIPT.as_bytes(),
            STOPPED.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the stopped start runs");
    // The import moved the script to the recording's state; nothing ran.
    assert_eq!(
        start.current_state,
        recorded_state_index("stopped"),
        "the recording's stopped `state` line, through the script's name table"
    );
    assert_eq!(
        start.plan.as_ref().map(|plan| plan.running),
        Some(recorded_running("stopped")),
        "the recording's stopped `running` line"
    );
    assert!(start.failure.is_none());
    assert!(!start.start.queued_changed);
    assert!(!start.start.ran_changed);
    assert!(!start.start.finished);
    let says = start_says(&notes);
    assert!(
        says.is_empty(),
        "the stopped section says nothing: {says:?}"
    );
    let held = thread.region_state(item).expect("the read").expect("held");
    assert!(held.paused, "the stopped script holds paused");
}

/// A refused document does not refuse the start: the pin's reader fails the
/// whole document and the instance re-runs the fresh default state
/// (`XMRInstCtor.cs` 376-440, `ResetToDefaultStateAfterLoadFailure`), so
/// the record carries the failure and the script starts as if there were
/// no document — state_entry says "entry", and the changed handler
/// reports the default state's own, unimported globals.
#[test]
fn a_refused_document_falls_back_to_the_fresh_default_start() {
    let item = Uuid::parse_str(&section_fact("restore", "item")).expect("the recording's item");
    let asset = Uuid::parse_str(&section_fact("restore", "asset")).expect("the recording's asset");
    let thread = ScriptThread::start().expect("the script thread starts");
    let (sink, notes) = channel_sink();
    // The form gate: SetXMLState would not have written this file.
    let no_engine = DOCUMENT.replace(" Engine=\"XEngine\"", "");
    let start = thread
        .region_start_document(
            item,
            asset,
            SCRIPT.as_bytes(),
            no_engine.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the refused document still starts");
    // The failure rides the record; nothing was imported.
    assert!(start.plan.is_none());
    assert!(
        matches!(&start.failure, Some(DocumentError::Form(_))),
        "{:?}",
        start.failure
    );
    assert_eq!(start.current_state, 0);
    // The fresh start posts and runs state_entry — the line the document
    // path never says — then the default state's changed.
    assert!(start.start.queued_state_entry);
    assert!(start.start.ran_state_entry);
    let says: Vec<String> = start_says(&notes).iter().map(say_text).collect();
    assert!(says.iter().any(|s| s == "entry"), "{says:?}");
    assert!(
        says.iter().any(|s| s.starts_with("default gi ")),
        "{says:?}"
    );
    assert!(
        !says
            .iter()
            .any(|s| s == "entry two" || s.starts_with("two ")),
        "the fallback must not import state two: {says:?}"
    );
}

/// The refusal readouts of one limit id, counted from the diag metrics — the
/// same reader `tests/snapshot_globals.rs` uses.
fn refuse_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// A document past its bound is not copied at all: the admission wrapper
/// hands the worker the observed length, the worker answers the reader's own
/// bound refusal (`script.document-bytes`, the `docs/LIMITS.md` row), and the
/// start runs fresh — the same record shape a refused document's is, and the
/// 8 MiB copy the bound exists to keep out of the queue never happens. The
/// type makes the copy impossible: `DocumentBody::Oversize` carries the
/// length, not the bytes.
#[test]
fn an_oversize_document_falls_back_without_being_copied() {
    let item = Uuid::parse_str(&section_fact("restore", "item")).expect("the recording's item");
    let asset = Uuid::parse_str(&section_fact("restore", "asset")).expect("the recording's asset");
    let thread = ScriptThread::start().expect("the script thread starts");
    let (sink, notes) = channel_sink();
    // One byte past the exported bound: the bound refuses on the length
    // before a byte is read, so the content is all filler — and the test
    // builds the document from the constant, so it tracks a changed bound.
    let oversize = vec![b'x'; usize::try_from(DOCUMENT_BYTES + 1).expect("the bound fits")];
    let before = refuse_hits(ferroan_diag::SCRIPT_DOCUMENT_BYTES);
    let start = thread
        .region_start_document(
            item,
            asset,
            SCRIPT.as_bytes(),
            &oversize,
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the oversize document still starts");
    // The bound failure rides the record; nothing was imported.
    assert!(start.plan.is_none());
    match &start.failure {
        Some(DocumentError::Bound { id }) => {
            assert_eq!(*id, ferroan_diag::SCRIPT_DOCUMENT_BYTES);
        }
        other => panic!("the bound failure should ride the record, got {other:?}"),
    }
    assert_eq!(start.current_state, 0);
    // The readout fired exactly once — the worker's marker answer, not a
    // second refusal from a reader the bytes never reached.
    assert_eq!(
        refuse_hits(ferroan_diag::SCRIPT_DOCUMENT_BYTES),
        before + 1,
        "the refusal leaves the script.document-bytes readout once"
    );
    // The fresh start posts and runs state_entry, as the refused document's.
    assert!(start.start.queued_state_entry);
    assert!(start.start.ran_state_entry);
    let says: Vec<String> = start_says(&notes).iter().map(say_text).collect();
    assert!(says.iter().any(|s| s == "entry"), "{says:?}");
    assert!(
        !says.iter().any(|s| s.starts_with("two ")),
        "the fallback must not import state two: {says:?}"
    );
}

/// A test item's UUID: the recording's items and assets carry the same
/// zero-padded shape, and every start in a test needs its own item — a
/// second start of a held item is refused as already held.
fn test_id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// A document start folds its first drive into the session's decaying
/// execution time only when its drive ran (Q772's fold at the document
/// arm, the region start's fourth drive site): the pin posts the start
/// events after the state import returns when `m_Running`
/// (`XMRInstCtor.cs` 393-422 — the return at 626 is inside
/// `LoadScriptState`), and the scheduler charges every non-terminated
/// slice at its end (`PhloxExecutionScheduler.cs` 1467-1471). A script
/// that starts from the document and then idles therefore answers a
/// positive `time_s`, the figure the same source answers from a fresh
/// start; the parcel-paused document start and the stopped section's
/// cleared Running flag — the pin posting no events to a stopped script
/// (`XMRInstCtor.cs` 394) — ran no slice and fold nothing, and the
/// running sibling is the control that makes those zeros the guard's
/// and not a reading nobody takes, exactly as
/// `a_parcel_paused_start_folds_no_execution_time` does for the
/// ordinary arm.
#[test]
fn a_document_start_folds_only_when_its_drive_runs() {
    let thread = ScriptThread::start().expect("the script thread starts");
    let runtime = thread.shared_runtime();
    // The parcel-paused document start: compiled and queued, nothing ran.
    let paused = test_id(24701);
    let (sink, _notes) = channel_sink();
    let paused_start = thread
        .region_start_document(
            paused,
            paused,
            SCRIPT.as_bytes(),
            DOCUMENT.as_bytes(),
            CHANGED_REGION_START,
            false,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the paused document start is admitted");
    assert!(
        paused_start.start.paused,
        "the parcel pause holds the start paused"
    );
    assert!(
        !paused_start.start.ran_changed,
        "and runs no handler, so no slice ran"
    );
    let held_paused = runtime.script_totals(&[paused]);
    assert_eq!(held_paused.running, 1, "the paused item holds its mark");
    assert_eq!(
        held_paused.time_s, 0.0,
        "a parcel-paused document start ran no slice, so it folds no execution time"
    );
    // The stopped section's document: the import places, but the pin
    // posts no events to a script whose Running flag is cleared, so no
    // slice ran and nothing folds.
    let stopped = test_id(24702);
    let (sink, _notes) = channel_sink();
    let stopped_start = thread
        .region_start_document(
            stopped,
            stopped,
            SCRIPT.as_bytes(),
            STOPPED.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the stopped document start is admitted");
    assert!(
        !stopped_start.start.ran_changed,
        "the cleared Running flag posts no changed handler"
    );
    let held_stopped = runtime.script_totals(&[stopped]);
    assert_eq!(held_stopped.running, 1, "the stopped item holds its mark");
    assert_eq!(
        held_stopped.time_s, 0.0,
        "the cleared Running flag posts no events, so the start folds nothing"
    );
    // The control: the same document running folds its completed drive.
    let running = test_id(24703);
    let (sink, notes) = channel_sink();
    let start = thread
        .region_start_document(
            running,
            running,
            SCRIPT.as_bytes(),
            DOCUMENT.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the restore starts");
    assert!(start.start.ran_changed, "the control's drive ran");
    let ran = runtime.script_totals(&[running]);
    assert_eq!(ran.running, 1, "the control item holds its mark too");
    assert!(
        ran.time_s > 0.0,
        "the control: a drive that ran folds its wall-clock elapsed, so the \
         zeros above are the guard's and not a fold nobody takes"
    );
    let says = start_says(&notes);
    assert!(
        !says.is_empty(),
        "the control's changed handler said its lines"
    );
}

/// A refused document's fresh fallback folds like the ordinary fresh
/// start: the pin's reader failure deletes the state file and re-runs
/// the default state (`XMRInstCtor.cs` 376-440), and that fresh start's
/// slice is charged like any other — the guard's `None` plan arm. The
/// document is the one the form gate refuses, the shape
/// `a_refused_document_falls_back_to_the_fresh_default_start` uses.
#[test]
fn a_refused_document_fresh_start_folds_its_first_drive() {
    let thread = ScriptThread::start().expect("the script thread starts");
    // The form gate: SetXMLState would not have written this file.
    let no_engine = DOCUMENT.replace(" Engine=\"XEngine\"", "");
    let refused = test_id(24704);
    let (sink, notes) = channel_sink();
    let start = thread
        .region_start_document(
            refused,
            refused,
            SCRIPT.as_bytes(),
            no_engine.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the refused document still starts");
    assert!(start.plan.is_none(), "the document was refused");
    assert!(
        start.start.ran_state_entry,
        "the fresh start ran state_entry, the drive the fold measures"
    );
    let totals = thread.shared_runtime().script_totals(&[refused]);
    assert_eq!(totals.running, 1, "the fresh start holds its mark");
    assert!(
        totals.time_s > 0.0,
        "the fresh fallback's completed drive folds, as the ordinary start's does"
    );
    let says = start_says(&notes);
    assert!(says.iter().any(|s| say_text(s) == "entry"), "{says:?}");
}

/// The decode arms the recording does not carry, each at the pin's own throw
/// shape. `a_document_the_pin_fails_is_refused_whole` feeds the routed list's
/// null item; the three unknown-type items beside it are the other shapes
/// `list.Size` throws on (`LSL_Types.cs` 818-861: the UUID the document's
/// `OpenMetaverse.UUID` item reads to, the boxed `long` and the boxed `bool`
/// the allow-listed CLR names convert to — TB295's chain, every one of them
/// failing the whole document for a routed list and dropping uncharged for an
/// unrouted one). The trailing-separator composites are the shapes TB326
/// records for the same constructors: the third component's scan (`Vector3`,
/// `LSL_Types.cs` 152-160) and the fourth's (`Quaternion`, 573-581) run off
/// the string's end and the slice C# takes throws
/// `ArgumentOutOfRangeException`, which the bare catch turns into the
/// `Xstate fail decode` the whole-document failure carries (`XMRInstCtor.cs`
/// 1087-1090). Deleting any arm reddens here: the wrong item type or a
/// component that answers the zero vector instead leaves the document
/// planned, and a wrong message reddens the text comparison.
#[test]
fn the_list_size_arms_and_past_end_components_fail_the_document_whole() {
    let (globals, names) = tables();
    let string_item =
        "<Item type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLString\">two</Item>";
    // The routed list's UUID item: Size's switch has no arm for it.
    let uuid_item = DOCUMENT.replace(
        string_item,
        "<Item type=\"OpenMetaverse.UUID\">00000000-0000-0000-0000-000000003333</Item>",
    );
    assert_ne!(uuid_item, DOCUMENT, "the UUID substitution must land");
    let error = plan_document(uuid_item.as_bytes(), &globals, &names)
        .expect_err("the routed list's UUID item must fail the document");
    assert!(
        matches!(
            &error,
            DocumentError::Decode(text)
                if text == "Unknown type in List.Size: OpenMetaverse.UUID"
        ),
        "{error}"
    );
    // The routed list's boxed-long item: the allow-listed CLR name converts,
    // and Size throws on the boxed `long`.
    let long_item = DOCUMENT.replace(string_item, "<Item type=\"System.Int64\">5</Item>");
    assert_ne!(long_item, DOCUMENT, "the Int64 substitution must land");
    let error = plan_document(long_item.as_bytes(), &globals, &names)
        .expect_err("the routed list's Int64 item must fail the document");
    assert!(
        matches!(
            &error,
            DocumentError::Decode(text) if text == "Unknown type in List.Size: System.Int64"
        ),
        "{error}"
    );
    // The routed list's boxed-bool item: the same throw on the boxed `bool`.
    let bool_item = DOCUMENT.replace(string_item, "<Item type=\"System.Boolean\">true</Item>");
    assert_ne!(bool_item, DOCUMENT, "the Boolean substitution must land");
    let error = plan_document(bool_item.as_bytes(), &globals, &names)
        .expect_err("the routed list's Boolean item must fail the document");
    assert!(
        matches!(
            &error,
            DocumentError::Decode(text) if text == "Unknown type in List.Size: System.Boolean"
        ),
        "{error}"
    );
    // The vector whose final component's scan runs off the end: the string
    // ends at the second separator, the closing-'>' scan leaves the slice
    // past the string, and the document fails.
    let trailing_vector = DOCUMENT.replace("&lt;1.5, 2.5, 3.5&gt;", "1,23,");
    assert_ne!(
        trailing_vector, DOCUMENT,
        "the vector substitution must land"
    );
    let error = plan_document(trailing_vector.as_bytes(), &globals, &names)
        .expect_err("the trailing-separator vector must fail the document");
    assert!(
        matches!(&error, DocumentError::Decode(text) if text == "Xstate fail decode"),
        "{error}"
    );
    // The quaternion's fourth component: the same unguarded scan, one
    // component later.
    let trailing_rotation = DOCUMENT.replace("&lt;0, 0, 0.707107, 0.707107&gt;", "0,0,0.7,");
    assert_ne!(
        trailing_rotation, DOCUMENT,
        "the quaternion substitution must land"
    );
    let error = plan_document(trailing_rotation.as_bytes(), &globals, &names)
        .expect_err("the trailing-separator quaternion must fail the document");
    assert!(
        matches!(&error, DocumentError::Decode(text) if text == "Xstate fail decode"),
        "{error}"
    );
}

/// The integer arm's `-1`: `LSLInteger(ReadOnlySpan<char>)` accumulates every
/// digit `checked` (`LSL_Types.cs` 2574-2659), and the `OverflowException` the
/// catch answers is `-1` — the entry places, the document does not fail. The
/// three texts are the three overflow shapes the pin's walk reaches: a digit
/// run past `i32`, the sign-before-digits mis-scan the constructor's own walk
/// overflows (`-2147483648` accumulates the positive magnitude and overflows
/// before the negation ever runs), and the hex arm's `u32` accumulation past
/// eight `F`s. A reader that answered the saturating or wrapping figure, or
/// that failed the document instead, reddens here.
///
/// The recording's shape beside it: the engine holds the `-1` the placed slot
/// carries, and the held `-1` is not the asked text, so the oracle's
/// `RecordGlobals` records the entry `type-not-accepted` (`Variables.cs`
/// 421-445, the held comparison `outcome_kind` mirrors) — the placement
/// stands either way; the recording's document never reaches this
/// held-mismatch refusal, and these entries turn it red.
#[test]
fn an_overflowing_integer_entry_places_minus_one() {
    let (globals, names) = tables();
    let integer_entry = "<Variable name=\"gi\" type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">7</Variable>";
    for text in ["99999999999", "-2147483648", "0xFFFFFFFFFFFF"] {
        let document = DOCUMENT.replace(
            integer_entry,
            &format!(
                "<Variable name=\"gi\" type=\"OpenSim.Region.ScriptEngine.Shared.LSL_Types+LSLInteger\">{text}</Variable>"
            ),
        );
        assert_ne!(document, DOCUMENT, "the {text} substitution must land");
        let plan = plan_document(document.as_bytes(), &globals, &names)
            .unwrap_or_else(|e| panic!("the {text} entry must not fail the document: {e}"));
        // The engine holds -1: the blob's first entry is gi's slot, kind 1,
        // the integer -1 — the same shape `the_blob_carries_the_seven_placed_globals`
        // reads of the recording's 7.
        assert_eq!(
            u32::from_le_bytes(plan.blob[0..4].try_into().unwrap()),
            7,
            "the {text} entry still places seven globals"
        );
        let rest = &plan.blob[4..];
        let name_len = u16::from_le_bytes(rest[0..2].try_into().unwrap()) as usize;
        assert_eq!(name_len, b"_ggi".len());
        assert_eq!(&rest[2..2 + name_len], b"_ggi");
        assert_eq!(rest[2 + name_len], 1, "the {text} entry places an integer");
        assert_eq!(
            i32::from_le_bytes(rest[3 + name_len..7 + name_len].try_into().unwrap()),
            -1,
            "the {text} entry places the -1 the pin's catch answers"
        );
        // And the recording's shape: the held -1 is not the asked text, so
        // the entry records type-not-accepted — the first outcome is the
        // document's first entry, the overflowed gi.
        assert_eq!(plan.outcomes.first().map(|o| o.name.as_str()), Some("gi"));
        assert_eq!(
            plan.outcomes.first().map(|o| &o.kind),
            Some(&OutcomeKind::Refused {
                why: EntryRefusal::TypeNotAccepted
            }),
            "the {text} entry's held -1 against its asked text records type-not-accepted"
        );
    }
}

/// The state name the script's table lacks. The pin's search (`XMRInstCtor.cs`
/// 1092-1101: `stateCode` initialised to 0, set only on a match) answers the
/// default index, so an unknown name is no refusal and no fresh start — the
/// document imports into `default` and its `changed` says the placed globals'
/// lines. The recording cannot carry the arm: both its documents name `two`,
/// and the oracle's own run asserts the restored state, so the pin's answer
/// is recorded from the source in `docs/found/Q247.md` and the mirror is held
/// here at both levels. The plan half pins the name verbatim and the index 0,
/// with the recording's `two` document the positive control at index 1, so a
/// search that never matches or falls back elsewhere reddens; the engine half
/// holds the import's observables — the plan rides, the state register lands
/// on 0, no `state_entry` is queued or run, and the says carry the placed
/// `gi`, which the fresh fallback's zero-initialised global would answer
/// `default gi 0`. A reader that refused the unknown name, or a start that
/// answered the fallback instead of the import, reddens here.
#[test]
fn an_unknown_state_name_drives_the_script_into_default() {
    let (globals, names) = tables();
    let unknown = DOCUMENT.replace("<State>two</State>", "<State>nonexistent</State>");
    assert_ne!(unknown, DOCUMENT, "the state substitution must land");
    let plan = plan_document(unknown.as_bytes(), &globals, &names)
        .expect("a state the table lacks is no refusal: the pin's search answers 0");
    assert_eq!(
        plan.state_name, "nonexistent",
        "the document's text rides verbatim"
    );
    assert_eq!(
        plan.state_index, 0,
        "the pin's search answers the default index"
    );
    let two =
        plan_document(DOCUMENT.as_bytes(), &globals, &names).expect("the recording's document");
    assert_eq!(
        two.state_index, 1,
        "the search answers the match's position"
    );
    // The engine half: the document drives, and the import lands on default.
    let thread = ScriptThread::start().expect("the script thread starts");
    let item = test_id(24705);
    let (sink, notes) = channel_sink();
    let start = thread
        .region_start_document(
            item,
            item,
            SCRIPT.as_bytes(),
            unknown.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
            None,
        )
        .expect("the unknown-state document start is admitted");
    assert!(start.plan.is_some(), "the document is planned, not refused");
    assert_eq!(
        start.current_state, 0,
        "the import lands on the default state"
    );
    assert!(
        !start.start.queued_state_entry,
        "the import queues no state_entry, as the planned document's never does"
    );
    assert!(
        start.start.ran_changed,
        "the restored default's changed runs"
    );
    let says: Vec<String> = start_says(&notes).iter().map(say_text).collect();
    assert!(
        says.iter().any(|s| s == "default gi 7"),
        "the import's placed gi rides the default changed's line: {says:?}"
    );
    assert!(
        !says.iter().any(|s| s == "entry" || s.starts_with("two ")),
        "the import runs no state_entry and never enters state two: {says:?}"
    );
}

/// The two whole-document refusals the recording carries no shape of.
/// `<Running>` is read by `bool.Parse` (`XMRInstCtor.cs` 884-885) inside the
/// reader's try, so text the CLR will not answer as a word throws into the
/// bare catch and fails the document like any other read failure
/// (1087-1090) — and the parse trims and ignores case, so a cased, padded
/// word is the control that keeps the refusal specific to the text. The
/// allow-listed CLR names convert through `Convert.ChangeType` (1213-1226),
/// and a conversion the text refuses — a non-numeric `System.Int32`, a
/// `System.Single` past the single's range, a `System.Boolean` that is not
/// the word — throws the same way, even on the document's unrouted second
/// `gi`: the conversion runs before routing ever sees the answer. Deleting
/// any refusal reddens here: a reader that answered `false` for a bad
/// `<Running>` text, or that let a refused conversion pass as no value,
/// would plan the document.
#[test]
fn the_running_text_and_clr_conversion_refusals_fail_the_document_whole() {
    let (globals, names) = tables();
    // The <Running> text bool.Parse will not answer.
    let bad_running = DOCUMENT.replace("<Running>true</Running>", "<Running>maybe</Running>");
    assert_ne!(bad_running, DOCUMENT, "the Running substitution must land");
    let error = plan_document(bad_running.as_bytes(), &globals, &names)
        .expect_err("the refused <Running> text must fail the document");
    assert!(
        matches!(&error, DocumentError::Decode(text) if text == "Xstate fail decode"),
        "{error}"
    );
    // The control: the pin's bool.Parse trims and ignores case.
    let cased = DOCUMENT.replace("<Running>true</Running>", "<Running> True </Running>");
    assert_ne!(cased, DOCUMENT, "the cased substitution must land");
    let plan = plan_document(cased.as_bytes(), &globals, &names)
        .expect("the trimmed, cased word is the pin's true");
    assert!(plan.running, "the cased word still sets Running");
    // The CLR conversions the text refuses, on the unrouted second gi.
    for (type_attr, text) in [
        ("System.Int32", "abc"),
        ("System.Single", "1e39"),
        ("System.Boolean", "maybe"),
    ] {
        let document = DOCUMENT.replace(
            "<Variable name=\"gi\" type=\"System.Int32\">99</Variable>",
            &format!("<Variable name=\"gi\" type=\"{type_attr}\">{text}</Variable>"),
        );
        assert_ne!(document, DOCUMENT, "the {type_attr} substitution must land");
        let error = plan_document(document.as_bytes(), &globals, &names)
            .expect_err("the refused conversion must fail the document");
        assert!(
            matches!(&error, DocumentError::Decode(msg) if msg == "Xstate fail decode"),
            "{error}"
        );
    }
}

/// The composites' zero arms — the other face of the trailing-separator
/// throw: a component `double.TryParse` will not answer fails the
/// constructor's guarded walk to its failure answer, and every failure arm
/// answers the zero vector (`LSL_Types.cs` 95-165) or the identity
/// (490-587), so the entry places and the document does not fail. The
/// recording's shape beside it: the held zero or identity text is not the
/// asked text, so `RecordGlobals` records the entry `type-not-accepted`
/// (`Variables.cs` 421-445, the held comparison `outcome_kind` mirrors),
/// while the placement stands. The blob carries what the constructor
/// answered — kind 4's three zero floats and kind 5's three zeros and the
/// single's `1.0` — and the document's other entries stay planned. A reader
/// that failed the document on an unparsable component reddens on the plan,
/// and one that placed a partial vector or the asked text reddens on the
/// blob's bytes.
#[test]
fn a_component_that_will_not_parse_places_the_zero_and_refuses_the_line() {
    let (globals, names) = tables();
    // The vector's second component: the guarded walk answers the zero.
    let zero_vector = DOCUMENT.replace("&lt;1.5, 2.5, 3.5&gt;", "&lt;1.5, abc, 3.5&gt;");
    assert_ne!(zero_vector, DOCUMENT, "the vector substitution must land");
    let plan = plan_document(zero_vector.as_bytes(), &globals, &names)
        .expect("the unparsable component answers the zero vector, not a refusal");
    let gv = plan
        .outcomes
        .iter()
        .find(|o| o.name == "gv")
        .expect("the gv outcome");
    assert_eq!(
        gv.kind,
        OutcomeKind::Refused {
            why: EntryRefusal::TypeNotAccepted
        },
        "the held zero text against the asked text records type-not-accepted"
    );
    let gi = plan
        .outcomes
        .iter()
        .find(|o| o.name == "gi")
        .expect("the gi outcome");
    assert!(
        matches!(
            gi.kind,
            OutcomeKind::Global {
                array: "iarIntegers",
                ..
            }
        ),
        "the document's other entries stay planned: {gi:?}"
    );
    let (payload, kind) = blob_payload(&plan.blob, b"_ggv").expect("the gv entry");
    assert_eq!(kind, 4, "the vector's kind");
    assert_eq!(payload, &[0u8; 12], "the zero vector's three f32 zeros");
    // The quaternion's third component: the same walk, the identity answer.
    let identity = DOCUMENT.replace(
        "&lt;0, 0, 0.707107, 0.707107&gt;",
        "&lt;0, 0, abc, 0.707107&gt;",
    );
    assert_ne!(identity, DOCUMENT, "the quaternion substitution must land");
    let plan = plan_document(identity.as_bytes(), &globals, &names)
        .expect("the unparsable component answers the identity, not a refusal");
    let gr = plan
        .outcomes
        .iter()
        .find(|o| o.name == "gr")
        .expect("the gr outcome");
    assert_eq!(
        gr.kind,
        OutcomeKind::Refused {
            why: EntryRefusal::TypeNotAccepted
        },
        "the held identity text against the asked text records type-not-accepted"
    );
    let (payload, kind) = blob_payload(&plan.blob, b"_ggr").expect("the gr entry");
    assert_eq!(kind, 5, "the rotation's kind");
    assert_eq!(
        &payload[..12],
        &[0u8; 12],
        "the identity's three zero floats"
    );
    assert_eq!(
        f32::from_bits(u32::from_le_bytes(payload[12..16].try_into().unwrap())),
        1.0,
        "the identity's w"
    );
}
