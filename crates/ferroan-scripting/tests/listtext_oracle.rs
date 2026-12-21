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
/// kept — then the four nil answers. The pin's own bodies give them:
/// `llList2CSV` and `llDumpList2String` answer `""` for a null list
/// (`src == null || src.Length == 0`, 16142 and 16446), `llCSV2List` answers
/// an empty list for a null or empty source (`string.IsNullOrEmpty`, 16153),
/// and the shared `ParseString2List` answers an empty list for a null source
/// (19492) with nil separator and spacer lists as no list at all
/// (19497-19498). The 13 December 2026 first-pass review found the four nil
/// branches unexercised — the recording's LSL script uses literals
/// throughout and every SLua case in this file passed non-nil arguments — and
/// these cases are that round's fix (docs/found/Q359.md). Each nil call
/// rides `pcall` so a regression to an error answers the bad line naming
/// which call raised, and the two list answers are checked by type as well
/// as length, because `#` of `""` is 0 too. The nil dump goes through `ll`,
/// as the review named it: `register_list_text` puts the same five C
/// functions on both tables, and the nil-separator test below already proves
/// the `ll` route. The joined texts are string elements only: an SLua
/// script's number literals are stored as doubles, so the engine's element
/// cast writes `{7}` as `7.000000` in this mode, and the six-digit form of a
/// script number belongs to the LSL recording's cases instead. The verdicts
/// are computed in the script, so no float text is compared here; the
/// element order is 1-based as an SLua list is.
#[test]
fn the_slua_mode_functions_answer_the_same_values() {
    const SLUA: &[u8] = b"local csv = ll.List2CSV({\"a\", \"b\"})\n\
        local dump = llcompat.DumpList2String({\"a\", \"b\"}, \"|\")\n\
        local c2 = ll.CSV2List(\"a, b\")\n\
        local p = ll.ParseString2List(\"a,,b\", {\",\"}, {})\n\
        local k = llcompat.ParseStringKeepNulls(\"a,,b\", {\",\"}, {})\n\
        local a1, n1 = pcall(ll.List2CSV, nil)\n\
        local a2, n2 = pcall(ll.DumpList2String, nil, \"|\")\n\
        local a3, n3 = pcall(ll.CSV2List, nil)\n\
        local a4, n4 = pcall(ll.ParseString2List, nil, nil, nil)\n\
        local ok = csv == \"a, b\" and dump == \"a|b\"\n\
            and #c2 == 2 and c2[1] == \"a\" and c2[2] == \"b\"\n\
            and #p == 2 and p[1] == \"a\" and p[2] == \"b\"\n\
            and #k == 3 and k[1] == \"a\" and k[2] == \"\" and k[3] == \"b\"\n\
            and a1 and a2 and a3 and a4\n\
            and n1 == \"\" and n2 == \"\"\n\
            and type(n3) == \"table\" and #n3 == 0\n\
            and type(n4) == \"table\" and #n4 == 0\n\
        if ok then\n\
            ll.Say(0, \"slua-ok\")\n\
        else\n\
            ll.Say(0, \"slua-bad \" .. tostring(csv) .. \" \" .. tostring(dump) .. \" \" .. tostring(#c2) .. \" \" .. tostring(#p) .. \" \" .. tostring(#k) .. \" \" .. tostring(a1) .. \" \" .. tostring(a2) .. \" \" .. tostring(a3) .. \" \" .. tostring(a4) .. \" \" .. tostring(n1) .. \" \" .. tostring(n2) .. \" \" .. type(n3) .. \" \" .. type(n4))\n\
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
        message, "nil-sep-ok",
        "the nil separator did not take the pin's empty-string rule"
    );
    worker.stop().unwrap();
}

/// A list element with no string form stops the two joins before any result
/// exists: the pin throws `NullReferenceException` when `GetLSLStringItem`
/// calls `ToString` on the null member (`LSLList.cs` 437-463, recorded in
/// docs/found/Q359.md), and the shim refuses with its own wording in a first
/// pass over the elements, before the result buffer exists. The 13 December
/// 2026 self-review found the refusal unexercised — every list this file
/// joins holds string elements — and this case is that round's fix. The
/// shape is SLua-only, and the pinned engine's source fixes why: the
/// engine's own "No nil or lists allowed in lists" guard on `LOP_SETTABLE`
/// and `LOP_SETTABLEN` (lvmexecute.cpp 876-879, 943-946) is gated on
/// `LUAU_IS_LSL_VM`, so an LSL script cannot store nil into a list, while
/// the SLua VM stores it unconditionally — the environment sets
/// `LUA_SL_IDENTIFIER` for `is_lsl = 0` (Executor/src/Executor.cpp 83) —
/// and `lua_objlen` still counts the hole, because `luaH_getn` returns the
/// array size when the last slot is non-nil and no hash part exists
/// (ltable.cpp 1502-1503 and 1529-1534, reached through lapi.cpp 637-638).
/// `lua_rawgeti` then hands the joins the nil TValue (lapi.cpp 940-948,
/// ltable.cpp 1252-1253), which the engine's classifier reads as `LST_NULL`
/// (llsl.cpp 229) and the shim's element pass refuses. The error-typed half
/// of the rule (a lightuserdata) stays unreachable from a script and is
/// recorded as such in docs/found/Q359.md. The wording of both refusals is
/// asserted, so the regression this test names — a nil element joined as an
/// empty text, or no refusal at all — answers the bad line, the bad line
/// naming the length the joins walked and which call raised.
#[test]
fn the_null_element_stops_the_two_joins() {
    const SLUA: &[u8] = b"local t = {\"a\", \"b\", \"c\"}\n\
        t[2] = nil\n\
        local r1, e1 = pcall(ll.List2CSV, t)\n\
        local r2, e2 = pcall(llcompat.DumpList2String, t, \"|\")\n\
        local ok = not r1 and not r2\n\
            and tostring(e1):find(\"llList2CSV: a list element has no string form\", 1, true)\n\
            and tostring(e2):find(\"llDumpList2String: a list element has no string form\", 1, true)\n\
        if ok then\n\
            ll.Say(0, \"null-elem-ok\")\n\
        else\n\
            ll.Say(0, \"null-elem-bad \" .. tostring(#t) .. \" \" .. tostring(r1) .. \" \" .. tostring(e1) .. \" \" .. tostring(r2) .. \" \" .. tostring(e2))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the null-element script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, "null-elem-ok",
        "a null list element did not stop the two joins"
    );
    worker.stop().unwrap();
}

/// The walk takes the result table's index from `lua_gettop`, not a literal
/// 4 (docs/found/Q359.md, the self-review's check 1): an SLua call may pass
/// more than three arguments and every one of them sits below the pushed
/// values, so a literal index would read the table or an extra as a needle
/// and write the tokens into the caller's argument. The pin's method takes
/// three parameters and the LSL compiler admits no more, so these answers
/// are the three-argument ones; the extras are the shim's own tolerance.
/// With the literal index the chunk returns the caller's fourth argument
/// instead — one joined token, length 1 — and mutates it, so the length
/// assertions go red.
#[test]
fn the_walk_ignores_arguments_beyond_the_third() {
    const SLUA: &[u8] = b"local p = ll.ParseString2List(\"a,,b\", {\",\"}, {}, {})\n\
        local k = llcompat.ParseStringKeepNulls(\"a,,b\", {\",\"}, {}, {1})\n\
        local ok = #p == 2 and p[1] == \"a\" and p[2] == \"b\"\n\
            and #k == 3 and k[1] == \"a\" and k[2] == \"\" and k[3] == \"b\"\n\
        if ok then\n\
            ll.Say(0, \"extra-args-ok\")\n\
        else\n\
            ll.Say(0, \"extra-args-bad \" .. tostring(#p) .. \" \" .. tostring(#k))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the extra-arguments script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, "extra-args-ok",
        "the walk did not ignore the arguments beyond the third"
    );
    worker.stop().unwrap();
}

/// The monotone cursor answers exactly what a rescan-from-pos answers, on
/// the shapes that separate the two (docs/found/Q359.md, the self-review's
/// check 2): an overlapping needle ("aaa" against "aa", whose second
/// occurrence starts before the walk position but ends after it), a needle
/// at the very end ("ab-" against "-"), a needle longer than the source, a
/// separator at position 0 and a trailing one (",a,b,"), and a separator
/// beside a spacer over "aXbXc" (against "b" and "X"), where each wins at a
/// different position, the losing needle's cursor re-scans and skips an
/// occurrence consumed before the walk position, and keepNulls keeps the two
/// consecutive empty tokens between the wins — six elements in all. Every
/// expected value is the pin's `ParseString2List` body at 19490-19515 traced
/// by hand: the empty forms skipped, the earliest match winning, the token
/// added before the spacer, and the final token added when nothing is found.
#[test]
fn the_cursor_walk_matches_the_rescan_on_edges() {
    const SLUA: &[u8] = b"local o1 = ll.ParseString2List(\"aaa\", {\"aa\"}, {})\n\
        local o2 = llcompat.ParseStringKeepNulls(\"aaa\", {\"aa\"}, {})\n\
        local e1 = ll.ParseString2List(\"ab-\", {\"-\"}, {})\n\
        local l1 = ll.ParseString2List(\"ab\", {\"xyz\"}, {})\n\
        local z1 = ll.ParseString2List(\",a,b,\", {\",\"}, {})\n\
        local s1 = llcompat.ParseStringKeepNulls(\"aXbXc\", {\"b\"}, {\"X\"})\n\
        local ok = #o1 == 1 and o1[1] == \"a\"\n\
            and #o2 == 2 and o2[1] == \"\" and o2[2] == \"a\"\n\
            and #e1 == 1 and e1[1] == \"ab\"\n\
            and #l1 == 1 and l1[1] == \"ab\"\n\
            and #z1 == 2 and z1[1] == \"a\" and z1[2] == \"b\"\n\
            and #s1 == 6 and s1[1] == \"a\" and s1[2] == \"X\" and s1[3] == \"\"\n\
            and s1[4] == \"\" and s1[5] == \"X\" and s1[6] == \"c\"\n\
        if ok then\n\
            ll.Say(0, \"cursor-edges-ok\")\n\
        else\n\
            ll.Say(0, \"cursor-edges-bad \" .. tostring(#o1) .. \" \" .. tostring(#o2) .. \" \" .. tostring(#e1) .. \" \" .. tostring(#l1) .. \" \" .. tostring(#z1) .. \" \" .. tostring(#s1))\n\
        end";
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(SLUA, false)
        .expect("the cursor-edge script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(
        message, "cursor-edges-ok",
        "the cursor walk diverged from the rescan on an edge shape"
    );
    worker.stop().unwrap();
}
