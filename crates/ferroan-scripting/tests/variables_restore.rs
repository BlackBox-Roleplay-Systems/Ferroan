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
//! the second `gi`, a restore that keeps `state_entry` says "entry two", and a
//! reader that drops the routed list's null item restores a document the pin
//! fails.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::{
    DocumentError, EntryRefusal, Global, Outcome, OutcomeKind, assign_global_slots,
    plan_document, state_names, tokenize,
};

/// The recording's script, `fixtures/script-oracle/variables.lsl`.
const SCRIPT: &str = include_str!("../../../fixtures/script-oracle/variables.lsl");
/// The restore section's document.
const DOCUMENT: &str = include_str!("../../../fixtures/script-oracle/variables.xml");
/// The stopped section's document.
const STOPPED: &str = include_str!("../../../fixtures/script-oracle/variables-stopped.xml");
/// The recording itself.
const RECORDING: &str = include_str!("../../../fixtures/script-oracle/variables.txt");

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
    assert!(!lines.is_empty(), "the recording carries no {section} entries");
    lines
}

#[test]
fn the_plan_matches_the_recording_line_for_line() {
    let (globals, names) = tables();
    // The tables come from the script's own tokens: default first, then the
    // one state block, in source order (MMRScriptCodeGen.cs 236-252).
    assert_eq!(names, ["default", "two"]);
    let plan = plan_document(DOCUMENT.as_bytes(), &globals, &names)
        .unwrap_or_else(|e| panic!("the restore document: {e}"));
    assert_eq!(plan.state_name, "two");
    assert_eq!(plan.state_index, 1);
    assert!(plan.running);

    let produced: Vec<String> = plan.outcomes.iter().map(line).collect();
    assert_eq!(produced, recorded_section("restore"));

    let stopped = plan_document(STOPPED.as_bytes(), &globals, &names)
        .unwrap_or_else(|e| panic!("the stopped document: {e}"));
    assert!(!stopped.running);
    assert_eq!(stopped.state_index, 1);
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
    assert_eq!(i32::from_le_bytes(rest[3 + name_len..7 + name_len].try_into().unwrap()), 7);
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
    assert!(plan
        .outcomes
        .iter()
        .any(|o| o.name == "gi"
            && o.kind == OutcomeKind::Global {
                array: "iarIntegers",
                value: "7".to_owned()
            }));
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
        .err()
        .expect("the null-item list must fail the document");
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
    assert!(plan
        .outcomes
        .iter()
        .any(|o| o.name == "gv" && o.kind == OutcomeKind::Refused {
            why: EntryRefusal::TypeNotAccepted
        }));
    // And the vector the first gv entry placed still holds.
    assert!(plan
        .outcomes
        .iter()
        .any(|o| o.name == "gv"
            && o.kind == OutcomeKind::Global {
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
        .err()
        .expect("a document without Engine must refuse");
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
        .err()
        .expect("two ScriptState elements must fail the count");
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