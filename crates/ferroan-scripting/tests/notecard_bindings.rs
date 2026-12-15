// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q375 (P4.F3.11): the six notecard readers' names resolve in the two
//! environment sites no other test reached, which is what keeps the generated
//! `register_scene` calls falsifiable. Three sites install the tables —
//! `populate_say` for the default script's run, `populate_start` for the
//! region's start and `populate_print` for the two entries `begin_script` and
//! `run_quanta` build — and each of the three calls `register_scene(L, "ll")`
//! and then `register_scene(L, "iw")`, after `register_iw` has made the `iw`
//! table. The third is already covered: the region frame's replay calls all
//! six through a region start (`crates/ferroan-scene/src/frame/tests/
//! notecard_replay.rs` 76-214, the `ll` pair at 76 and 89 and the four `iw`
//! at 138 through 214), so a registration dropped from
//! `populate_start` fails that replay. The other two were not, and these two
//! tests are what reads them. The `iw` call is this row's alone: the four `iw`
//! notecard readers
//! (`LSLSystemAPI.cs` 5830, 6324, 6342 and 6361 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a) are the only `tables=iw scene=`
//! bindings in the tree, so nothing else rides on it and deleting the call
//! from a site would leave the suite green. The two `ll` readers
//! (`llGetNotecardLine` 5814, `llGetNumberOfNotecardLines` 5792) share
//! `register_scene(L, "ll")` with the tree's other scene bindings, so their
//! names are read here for their own sakes.
//!
//! What each name answers in these environments is not the pin's answer: a
//! scene call needs the bridge the region frame installed, and a script the
//! region did not start on a part runs without one, so `ferroan_scene_call`
//! refuses it with "scene call without a host: the script is not a region
//! script" rather than answering from nowhere (`executor.rs`'s host-context
//! comment and its `None` arm). The refusal is the observable this test
//! reads. It is also proof that the trampoline overrode the engine's own
//! static builtin for the name, because the builtin answers differently: all
//! six names are declared in the engine's `builtins.txt`, and a site that
//! leaves one out does not leave it nil.
//!
//! Measured, by commenting each `register_scene` call out of one site and
//! rebuilding. Dropping `register_scene(L, "iw")` from `populate_print` leaves
//! the four `iw` names to the builtin, which answers `true` with NULL_KEY
//! `00000000-0000-0000-0000-000000000000` — the test's line 3 then reads
//! `iw.iwGetNotecardSegment|true|00000000-…` where it expects the refusal.
//! Dropping the same call from `populate_say` leaves the LSL run's
//! `iwGetNotecardSegment` to the builtin, which shouts `Script error: Command
//! not implemented: iwGetNotecardSegment` on DEBUG_CHANNEL and answers NULL_KEY
//! with no fault at all. Dropping `register_scene(L, "ll")` from
//! `populate_print` is the one case that does answer nil — `attempt to call a
//! nil value` for both `ll` names, the qualified keys having no builtin behind
//! them. All three mutations fail this file, each on the test for the site it
//! removed and each leaving the other test green, and `executor.cpp` is
//! restored from a pristine copy after every one.
//!
//! The Luau runs wrap each call in a `pcall` and strip the
//! `lua_script:<line>: ` prefix the error carries, so the six lines are the
//! name, the flag and the text and the script runs to its end rather than
//! faulting at the first reader; the default run's LSL source has no such
//! wrapper, so each of its six names takes a run of its own and the fault
//! text is `HostScriptRun`'s.
//!
//! This is the shape `prim_url.rs`'s six-calls test and the scheduled-entry
//! tests in `hashes.rs`, `int_conv.rs` and `list_edit.rs` carry for the same
//! gap, and it extends the one sentence the crate's README closes its Q375
//! bindings paragraph with — that the compiler's import from the table lets
//! the trampolines override the engine's static builtins, proved there for the
//! region start by `tests/notecard_answer.rs` — to the other two sites.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;

/// The refusal a scene call gets from a session the region did not start on a
/// part. Every one of the six names reaches it once the name resolves.
const REFUSAL: &str = "scene call without a host: the script is not a region script";

/// The six readers in id order, 37500 through 37505: the name a Luau script
/// calls, the bare name the pin's LSL compiler imports, and the argument list
/// both forms pass. The arguments are the pin's own parameter lists in order —
/// `llGetNotecardLine(string name, int line)` at 5814, `llGetNumberOfNotecard
/// Lines(string name)` at 5792, `iwGetNotecardSegment(string name, int line,
/// int startOffset, int maxLength)` at 5830, `iwGetLinkNumberOfNotecardLines
/// (int linknumber, string name)` at 6324, `iwGetLinkNotecardLine(int
/// linknumber, string name, int line)` at 6342 and `iwGetLinkNotecardSegment
/// (int linknumber, string name, int line, int startOffset, int maxLength)`
/// at 6361 — and the values are the ones the script-oracle fixture
/// `notecard.lsl` passes where it passes any, with the link number 1 because
/// no part is under the script here and no call reaches the link walk.
const READERS: [(&str, &str, &str); 6] = [
    (
        "ll.GetNotecardLine",
        "llGetNotecardLine",
        "\"card\", 0",
    ),
    (
        "ll.GetNumberOfNotecardLines",
        "llGetNumberOfNotecardLines",
        "\"card\"",
    ),
    (
        "iw.iwGetNotecardSegment",
        "iwGetNotecardSegment",
        "\"card\", 0, 0, 3",
    ),
    (
        "iw.iwGetLinkNumberOfNotecardLines",
        "iwGetLinkNumberOfNotecardLines",
        "1, \"card\"",
    ),
    (
        "iw.iwGetLinkNotecardLine",
        "iwGetLinkNotecardLine",
        "1, \"card\", 0",
    ),
    (
        "iw.iwGetLinkNotecardSegment",
        "iwGetLinkNotecardSegment",
        "1, \"card\", 0, 0, 3",
    ),
];

/// The Luau source for the two `populate_print` entries: each name called
/// with the pin's arguments under a `pcall` that records the flag and the
/// text, the engine's `lua_script:<line>: ` prefix stripped so the six lines
/// are stable, and one line at the end proving the script ran to its close.
fn luau_source() -> Vec<u8> {
    let mut out = String::from(
        "local function asked(what, f)\n  local ok, err = pcall(f)\n  print(what .. \"|\" .. \
         tostring(ok) .. \"|\" .. tostring(err):gsub(\"^lua_script:%d+: \", \"\"))\nend\n",
    );
    for (luau, _, args) in &READERS {
        out.push_str("asked(\"");
        out.push_str(luau);
        out.push_str("\", function() return ");
        out.push_str(luau);
        out.push('(');
        out.push_str(args);
        out.push_str(") end)\n");
    }
    out.push_str("print(\"end of script\")\n");
    out.into_bytes()
}

/// The LSL source the default run compiles for one name. The pin's LSL
/// compiler imports the bare name, so the call carries no table.
fn lsl_source(lsl_name: &str, args: &str) -> Vec<u8> {
    format!(
        "default\n{{\n    state_entry()\n    {{\n        key q = {lsl_name}({args});\n        \
         llSay(0, \"asked \" + (string)q);\n    }}\n}}\n"
    )
    .into_bytes()
}

/// The two `populate_print` entries resolve all six names. The scheduled
/// session and the one-shot quanta run are both filled from that one install,
/// so the same source runs through both and the same seven lines come back.
#[test]
fn the_scheduled_and_quanta_runs_resolve_the_six_notecard_names() {
    let source = luau_source();
    let mut want: Vec<String> = READERS
        .iter()
        .map(|(luau, _, _)| format!("{luau}|false|{REFUSAL}"))
        .collect();
    want.push("end of script".to_owned());

    let mut worker = ScriptThread::start().unwrap();

    // The scheduled entry, resumed until it finishes.
    let mut slice = worker.begin_script(1, &source, 0.001, 1.0).unwrap();
    let mut steps = 0;
    while slice.status == 1 && steps < 64 {
        slice = worker.resume_script(1).unwrap();
        steps += 1;
    }
    assert_eq!(
        slice.status, 0,
        "the scheduled session did not finish: {}",
        slice.printed
    );
    assert_printed(&slice.printed, &want, "the scheduled session");

    // The one-shot quanta entry, the same source.
    let run = worker.run_quanta(&source, 0.001, 1.0).unwrap();
    assert_eq!(
        run.first_status, 0,
        "the quanta run did not finish: {}",
        run.printed
    );
    assert_printed(&run.printed, &want, "the quanta run");

    worker.stop().unwrap();
}

/// The `populate_say` site resolves the same six names, one run per name
/// because the refusal faults the handler and the run keeps only what came
/// before it. A name this site did not install does not answer the refusal:
/// it either fails to compile or faults with a nil-call text, and both fail
/// these asserts.
#[test]
fn the_default_run_resolves_the_six_notecard_names() {
    let mut worker = ScriptThread::start().unwrap();
    for (luau, lsl_name, args) in &READERS {
        let source = lsl_source(lsl_name, args);
        let run = match worker.run_script_says(&source, true) {
            Ok(run) => run,
            Err(error) => panic!(
                "{luau} did not compile in the default run's environment, \
                 so this site does not install it: {error:?}"
            ),
        };
        assert_eq!(
            run.fault.as_deref(),
            Some(REFUSAL),
            "{luau} did not fault with the no-host refusal in the default run's \
             environment; its says: {:?}",
            run.says
        );
    }
    worker.stop().unwrap();
}

/// The printed record against the expected lines, the whole record quoted on
/// a mismatch so a name that answered something else is readable from the
/// failure alone.
fn assert_printed(printed: &str, want: &[String], what: &str) {
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(
        lines.len(),
        want.len(),
        "{what} printed {:?}, not {} lines",
        printed,
        want.len()
    );
    for (i, (got, expected)) in lines.iter().zip(want).enumerate() {
        assert_eq!(
            got,
            expected,
            "line {} of {what}'s prints: {:?}",
            i + 1,
            printed
        );
    }
}