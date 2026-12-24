// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q485's environment-site proof (P4.G9.11): the two names
//! `llRequestAgentData` and `llRequestUserKey` resolve in every environment
//! site that installs the tables, which is what keeps the generated
//! `register_scene` calls falsifiable for this row.
//!
//! Three sites install them — `populate_say` for the default script's run,
//! `populate_start` for the region's start and `populate_print` for the two
//! entries `begin_script` and `run_quanta` — at `executor.cpp` 10521, 12398
//! and 17831 at the tip this row hands back, and each is a
//! `register_scene(L, "ll")` over the same generated table, so a name missing
//! from one is missing from the generated marker and not from a hand-written
//! list. The generated rows read off
//! `out/ferroan_bindings.inc`'s `scene_set(L, "RequestAgentData", …)` and
//! `scene_set(L, "RequestUserKey", …)` lines and not guessed: the markers in
//! `src/bindings/request_agent_data.cpp` and `request_user_key.cpp` are where
//! the Luau names come from.
//!
//! A scene marker reaches all three sites automatically, and that is the claim
//! under test: both names' markers are `scene=read` over the `ll` table, the
//! same table Q484b's three names sit in, and the two requests were never
//! lane entries, so no hand-written list fights the generated one.
//!
//! The argument is not the point of either test and is chosen to reach the
//! refusal without scene state. A name this site did not install does not
//! answer the no-host refusal: in the Luau runs it fails to resolve at all and
//! the `pcall` records a nil-call text, and in the default run it either fails
//! to compile or faults with that text, so both asserts fail on a site that
//! forgot a name. A name a site *did* install reaches `scene_invoke` and is
//! refused by the session, because a test script is not a region script.
//!
//! The two signatures are the engine's own (`builtins.txt` 362 and 370 at
//! secondlife/slua `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1`, verified
//! against the patched tree the engine reads):
//! `key llRequestAgentData( key id, integer data )` and
//! `key llRequestUserKey( string username )`, so the first passes a key and an
//! integer and the second a bare string. The key is the zero key — one of the
//! recording's own degenerate cases, and the parse at 16770 answers it the
//! empty event — and the integer is `DATA_BORN` (3, `SlConst.cs` 67); neither
//! value is read, because the refusal comes from the session before the frame
//! sees a part. The Luau runs pass the key as a bare string: Luau has no
//! `(key)` cast, and `(key)"…"` there parses as a **call** of the global
//! `key`, which is nil, and the `pcall` hands back "attempt to call a nil
//! value" — a message that reads exactly like a name a site forgot to install
//! and sends the reader looking at `register_scene` when the argument is the
//! whole of it. `frame_names_bindings.rs` records that trap and Q484b's
//! `name_requests_bindings.rs` inherits it; this file does the same for the
//! same reason.
//!
//! The Luau runs wrap each call in a `pcall` and strip the
//! `lua_script:<line>: ` prefix the error carries, so the lines are the name,
//! the flag and the text and the script runs to its end rather than faulting
//! at the first reader; the default run's LSL source has no such wrapper, so
//! each of its two names takes a run of its own and the fault text is
//! `HostScriptRun`'s.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;

/// The refusal a scene call gets from a session the region did not start on a
/// part. Every one of the two names reaches it once the name resolves.
const REFUSAL: &str = "scene call without a host: the script is not a region script";

/// The zero key, as text: the one degenerate `llRequestAgentData`'s parse at
/// 16770 answers the empty event for, and the key Q484b's binding test passes
/// for the same reason.
const ZERO_KEY: &str = "00000000-0000-0000-0000-000000000000";

/// `DATA_BORN` (`SlConst.cs` 67 at Pin10), the integer both runs pass. Any
/// code answers the same refusal; the value is the pin's constant and not a
/// random one so a reader can check it against the constant's own file.
const DATA_CODE: i32 = 3;

/// The two names in id order, 48500 and 48501: the Luau qualified name the
/// `populate_print` entries call, the bare name the pin's LSL compiler
/// imports, and the argument each takes as LSL source.
const NAMES: [(&str, &str, &str); 2] = [
    (
        "ll.RequestAgentData",
        "llRequestAgentData",
        "(key)\"00000000-0000-0000-0000-000000000000\", 3",
    ),
    ("ll.RequestUserKey", "llRequestUserKey", "\"Nora Present\""),
];

/// The argument one name takes, as Luau source. Luau has no `(key)` cast, so
/// the key goes in as a bare string — see the header — and only the first
/// name's call carries the integer.
fn luau_arg(luau_name: &str) -> String {
    if luau_name == "ll.RequestAgentData" {
        format!("\"{ZERO_KEY}\", {DATA_CODE}")
    } else {
        "\"Nora Present\"".to_owned()
    }
}

/// The Luau source for the two `populate_print` entries: each name called with
/// its argument under a `pcall` that records the flag and the text, the
/// engine's `lua_script:<line>: ` prefix stripped so the lines are stable, and
/// one line at the end proving the script ran to its close.
fn luau_source() -> Vec<u8> {
    let mut out = String::from(
        "local function asked(what, f)\n  local ok, err = pcall(f)\n  print(what .. \"|\" .. \
         tostring(ok) .. \"|\" .. tostring(err):gsub(\"^lua_script:%d+: \", \"\"))\nend\n",
    );
    for (luau, _, _) in &NAMES {
        out.push_str("asked(\"");
        out.push_str(luau);
        out.push_str("\", function() return ");
        out.push_str(luau);
        out.push_str("(");
        out.push_str(&luau_arg(luau));
        out.push_str(") end)\n");
    }
    out.push_str("print(\"end of script\")\n");
    out.into_bytes()
}

/// The LSL source the default run compiles for one name. The pin's LSL compiler
/// imports the bare name, so the call carries no table, and both answer a key —
/// the query the frame would draw — which the say casts to text the way LSL
/// needs. The refusal faults the run before any of that happens, so the cast
/// only has to compile.
fn lsl_source(lsl_name: &str) -> Vec<u8> {
    let arg = if lsl_name == "llRequestAgentData" {
        format!("(key)\"{ZERO_KEY}\", {DATA_CODE}")
    } else {
        "\"Nora Present\"".to_owned()
    };
    format!(
        "default\n{{\n    state_entry()\n    {{\n        key q = {lsl_name}({arg});\n        \
         llSay(0, \"asked \" + (string)q);\n    }}\n}}\n"
    )
    .into_bytes()
}

/// The two `populate_print` entries resolve both names. The scheduled session
/// and the one-shot quanta run are both filled from that one install, so the
/// same source runs through both and the same three lines come back.
#[test]
fn the_scheduled_and_quanta_runs_resolve_the_two_names() {
    let source = luau_source();
    let mut want: Vec<String> = NAMES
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

/// The `populate_say` site resolves the same two names, one run per name
/// because the refusal faults the handler and the run keeps only what came
/// before it. A name this site did not install does not answer the refusal: it
/// either fails to compile or faults with a nil-call text, and both fail these
/// asserts.
#[test]
fn the_default_run_resolves_the_two_names() {
    let mut worker = ScriptThread::start().unwrap();
    for (luau, lsl_name, _) in &NAMES {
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
