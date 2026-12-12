// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.F2.5 (Q359), the list text, against the Phlox recording in
//! fixtures/script-oracle/listtext.txt. The recording is a real Phlox run at
//! the pin in docs/REFERENCES.md: the verdict script listtext.lsl says the
//! eleven deterministic lines in one llSay on channel 0 — the llList2CSV and
//! llDumpList2String lines are the joined element texts (an int as its
//! decimal text, the float and the vector at the six digits GetLSLStringItem
//! writes), and the list results are shown as the length and then each
//! element as its entry type and its text, so the element types stay strings
//! and the order is exact. This test runs the same source on the Ferroan
//! engine and compares every line byte for byte.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/listtext.txt");
const LSL: &str = include_str!("../../../fixtures/script-oracle/listtext.lsl");

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

struct Recording {
    script: String,
    verdicts: Vec<String>,
}

fn parse(text: &str) -> Recording {
    let mut rec = Recording {
        script: String::new(),
        verdicts: Vec::new(),
    };
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") | Some("engine") => {}
            Some("script") => rec.script = words.next().unwrap_or("").to_owned(),
            Some("verdict") => rec.verdicts.push(line["verdict ".len()..].to_owned()),
            _ => panic!("unknown line in listtext.txt: {line}"),
        }
    }
    rec
}

/// The eleven recorded lines, replayed on the Ferroan engine from the same
/// source: every line must match the recording exactly, in order. The two
/// empty-list lines end at the space after the label, the empty string the
/// pin's body returns (16137 and 16446).
#[test]
fn the_list_text_matches_the_phlox_recording() {
    let rec = parse(RECORDING);
    assert_eq!(rec.script, sha256(LSL.as_bytes()), "listtext.lsl drifted");
    assert_eq!(
        rec.verdicts.len(),
        11,
        "the recording holds eleven verdicts"
    );

    // The digest is this set's own (`listtext.sha256`, written by the oracle
    // beside the recording), so no other set's files are joined here.
    let digest = include_str!("../../../fixtures/script-oracle/listtext.sha256");
    assert_eq!(
        sha256(RECORDING.as_bytes()),
        digest.trim(),
        "listtext.sha256 does not cover the recording"
    );

    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(LSL.as_bytes(), true)
        .expect("the list text script ran");
    assert_eq!(
        said.channel, 0,
        "the list text script did not say on channel 0"
    );
    let message = String::from_utf8(said.message).unwrap();
    let lines: Vec<&str> = message.split('\n').collect();
    assert_eq!(
        lines.len(),
        rec.verdicts.len(),
        "the script said a different number of lines"
    );
    for (got, want) in lines.iter().zip(&rec.verdicts) {
        assert_eq!(
            *got,
            want.as_str(),
            "a verdict line differs from the recording"
        );
    }
    worker.stop().unwrap();
}

/// The same five functions in SLua mode, on the `ll` and `llcompat` tables:
/// a joined-text pair, a trimmed CSV split, and the empty token dropped or
/// kept. The joined texts are string elements only: an SLua script's number
/// literals are stored as doubles, so the engine's element cast writes
/// `{7}` as `7.000000` in this mode, and the six-digit form of a script
/// number belongs to the LSL recording's cases instead. The verdicts are
/// computed in the script, so no float text is compared here; the element
/// order is 1-based as an SLua list is.
#[test]
fn the_slua_mode_functions_answer_the_same_values() {
    const SLUA: &[u8] = b"local csv = ll.List2CSV({\"a\", \"b\"})\n\
        local dump = llcompat.DumpList2String({\"a\", \"b\"}, \"|\")\n\
        local c2 = ll.CSV2List(\"a, b\")\n\
        local p = ll.ParseString2List(\"a,,b\", {\",\"}, {})\n\
        local k = llcompat.ParseStringKeepNulls(\"a,,b\", {\",\"}, {})\n\
        local ok = csv == \"a, b\" and dump == \"a|b\"\n\
            and #c2 == 2 and c2[1] == \"a\" and c2[2] == \"b\"\n\
            and #p == 2 and p[1] == \"a\" and p[2] == \"b\"\n\
            and #k == 3 and k[1] == \"a\" and k[2] == \"\" and k[3] == \"b\"\n\
        if ok then\n\
            ll.Say(0, \"slua-ok\")\n\
        else\n\
            ll.Say(0, \"slua-bad \" .. tostring(csv) .. \" \" .. tostring(dump) .. \" \" .. tostring(#c2) .. \" \" .. tostring(#p) .. \" \" .. tostring(#k))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker.run_script(SLUA, false).expect("the SLua script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, "slua-ok", "the SLua-mode answers differ");
    worker.stop().unwrap();
}

/// The one call shape that proves the `DumpList2String` registration wins:
/// the pin's body takes a null separator as `""` (`separator ??
/// string.Empty`, 16439-16447) and the shim's replacement applies that
/// rule, while the engine's own binding refuses the nil separator at its
/// `luaL_checktype` on the second argument (lll.cpp 391-402). On a non-nil
/// string separator the two bodies join the same element casts
/// (docs/found/Q359.md records the reading), so without the registration
/// this pcall fails and the script says the error line; with it, the join
/// is the pin's empty separator's. The recording carries no nil-separator
/// case — the LSL script's argument is a string literal throughout — so
/// this SLua-mode test is the proof, not the fixture.
#[test]
fn the_replacement_answers_what_the_engine_raises_on() {
    const SLUA: &[u8] = b"local ok, r = pcall(ll.DumpList2String, {\"a\", \"b\"}, nil)\n\
        if ok and r == \"ab\" then\n\
            ll.Say(0, \"nil-sep-ok\")\n\
        else\n\
            ll.Say(0, \"nil-sep-bad \" .. tostring(r))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the nil-separator script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message,
        "nil-sep-ok",
        "the nil separator did not take the pin's empty-string rule"
    );
    worker.stop().unwrap();
}
