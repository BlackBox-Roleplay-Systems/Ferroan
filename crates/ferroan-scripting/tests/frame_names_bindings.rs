// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q484a (P4.G9.10a): the three names the frame can answer resolve in every
//! environment site that installs the tables, which is what keeps the generated
//! `register_scene` calls falsifiable for this row. Three sites install them —
//! `populate_say` for the default script's run, `populate_start` for the
//! region's start and `populate_print` for the two entries `begin_script` and
//! `run_quanta` build — and each of the three calls `register_scene(L, "ll")`,
//! the one table all three markers carry (`executor.cpp` 9950, 11718
//! and 16934 at the tip this row was written on). The region-start site
//! is already covered by the recording's own replay
//! (`crates/ferroan-scene/src/frame/tests/frame_names_replay.rs`), which calls
//! all three through a region start, so a registration dropped from
//! `populate_start` fails that replay; the other two were not, and these two
//! tests are what reads them.
//!
//! What each name answers in these environments is not the pin's answer: a
//! scene call needs the bridge the region frame installed, and a script the
//! region did not start on a part runs without one, so `ferroan_scene_call`
//! refuses it with "scene call without a host: the script is not a region
//! script" rather than answering from nowhere (`executor.rs` 7465). The refusal
//! is the observable this test reads. It is also proof that the trampoline
//! overrode the engine's own static builtin for the name, because the builtin
//! answers differently: all three names are declared in the engine's
//! `builtins.txt` (113, 227 and 254 at secondlife/slua
//! a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1), and a site that leaves one out
//! does not leave it nil.
//!
//! This is the shape `notecard_bindings.rs` carries for Q375's six readers and
//! the same gap, and the same measurement is what makes it worth writing: a
//! name a site forgot is not a nil there, it is the engine's builtin, which for
//! a text answer returns the builtin's own text and leaves the script running —
//! so the test asserts the refusal and not the absence.
//!
//! The Luau runs wrap each call in a `pcall` and strip the
//! `lua_script:<line>: ` prefix the error carries, so the four lines are the
//! name, the flag and the text and the script runs to its end rather than
//! faulting at the first reader; the default run's LSL source has no such
//! wrapper, so each of its three names takes a run of its own and the fault
//! text is `HostScriptRun`'s.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;

/// The refusal a scene call gets from a session the region did not start on a
/// part. Every one of the three names reaches it once the name resolves.
const REFUSAL: &str = "scene call without a host: the script is not a region script";

/// The three names in id order, 48400 through 48402: the Luau qualified name
/// the `populate_print` entries call and the bare name the pin's LSL compiler
/// imports. Both take the pin's own parameter list — `string llKey2Name( key id )`
/// at `LSLSystemAPI.cs` 4305, `string llGetUsername( key id )` at 4894 and
/// `string llGetDisplayName( key id )` at 4880, all three at Pin10
/// 7dbaf74dd6 — and both pass [`ZERO_KEY`], which is one of the recording's own
/// degenerate cases and needs no scene state to reach the refusal.
const NAMES: [(&str, &str); 3] = [
    ("ll.Key2Name", "llKey2Name"),
    ("ll.GetUsername", "llGetUsername"),
    ("ll.GetDisplayName", "llGetDisplayName"),
];

/// The zero key, as text. The two forms are not the same and the difference is
/// the trap this test fell into on its first run: LSL needs the `(key)` cast,
/// and Luau has no cast, so `(key)"…"` there parses as a **call** of the global
/// `key` with the text as its argument. `key` is nil in that environment, the
/// call faults, and `pcall` below hands back "attempt to call a nil value" —
/// a message that reads exactly like a name a site forgot to install and sends
/// the reader looking at `register_scene` when the argument is the whole of it.
/// Luau therefore passes the bare string, which `scene_key`'s own key reader
/// takes as text.
const ZERO_KEY: &str = "00000000-0000-0000-0000-000000000000";

/// The Luau source for the two `populate_print` entries: each name called with
/// the pin's argument under a `pcall` that records the flag and the text, the
/// engine's `lua_script:<line>: ` prefix stripped so the four lines are stable,
/// and one line at the end proving the script ran to its close.
fn luau_source() -> Vec<u8> {
    let mut out = String::from(
        "local function asked(what, f)\n  local ok, err = pcall(f)\n  print(what .. \"|\" .. \
         tostring(ok) .. \"|\" .. tostring(err):gsub(\"^lua_script:%d+: \", \"\"))\nend\n",
    );
    for (luau, _) in &NAMES {
        out.push_str("asked(\"");
        out.push_str(luau);
        out.push_str("\", function() return ");
        out.push_str(luau);
        out.push_str("(\"");
        out.push_str(ZERO_KEY);
        out.push_str("\") end)\n");
    }
    out.push_str("print(\"end of script\")\n");
    out.into_bytes()
}

/// The LSL source the default run compiles for one name. The pin's LSL compiler
/// imports the bare name, so the call carries no table, and the answer is a
/// string the way all three bodies answer.
fn lsl_source(lsl_name: &str) -> Vec<u8> {
    format!(
        "default\n{{\n    state_entry()\n    {{\n        string q = {lsl_name}((key)\"{ZERO_KEY}\");\n      \
         llSay(0, \"asked \" + q);\n    }}\n}}\n"
    )
    .into_bytes()
}

/// The two `populate_print` entries resolve all three names. The scheduled
/// session and the one-shot quanta run are both filled from that one install,
/// so the same source runs through both and the same four lines come back.
#[test]
fn the_scheduled_and_quanta_runs_resolve_the_three_names() {
    let source = luau_source();
    let mut want: Vec<String> = NAMES
        .iter()
        .map(|(luau, _)| format!("{luau}|false|{REFUSAL}"))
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

/// The `populate_say` site resolves the same three names, one run per name
/// because the refusal faults the handler and the run keeps only what came
/// before it. A name this site did not install does not answer the refusal: it
/// either fails to compile or faults with a nil-call text, and both fail these
/// asserts.
#[test]
fn the_default_run_resolves_the_three_names() {
    let mut worker = ScriptThread::start().unwrap();
    for (luau, lsl_name) in &NAMES {
        let source = lsl_source(lsl_name);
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
