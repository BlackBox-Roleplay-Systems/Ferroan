// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q484b's environment-site proof (P4.G9.10b): the three names
//! `llRequestUsername`, `llRequestDisplayName` and `llName2Key` resolve in
//! every environment site that installs the tables, which is what keeps the
//! generated `register_scene` calls falsifiable for this row.
//!
//! Three sites install them — `populate_say` for the default script's run,
//! `populate_start` for the region's start and `populate_print` for the two
//! entries `begin_script` and `run_quanta` — at `executor.cpp` 10510, 12431
//! and 17799 at the tip this row hands back, and each is a
//! `register_scene(L, "ll")` over the same generated table, so a name missing
//! from one is missing from the generated marker and not from a hand-written
//! list. The region-start site is the one the `name-requests` recording replays
//! through; the other two were not, and these two tests are what closes that.
//!
//! A scene marker reaches all three sites automatically, and that is the claim
//! under test: Q273's two placeholder
//! `register_lane(L, "ll", "llRequestUsername", "RequestUsername")` lines were
//! removed in this row, because a lane entry and a generated scene entry for one
//! name fight over the table and the lane entry is the one pushed over, so
//! leaving them would have faulted every call rather than installing the name.
//!
//! The argument is not the point of either test and is chosen to reach the
//! refusal without scene state. A name this site did not install does not answer
//! the no-host refusal: in the Luau runs it fails to resolve at all and the
//! `pcall` records a nil-call text, and in the default run it either fails to
//! compile or faults with that text, so both asserts fail on a site that forgot
//! a name. A name a site *did* install reaches `scene_invoke` and is refused by
//! the session, because a test script is not a region script.
//!
//! The two requests take a key and `llName2Key` takes text
//! (`key …( key id )`, `key …( key id )` and `key …( string name )` at
//! `builtins.txt` 371, 363 and 321 at secondlife/slua
//! `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1`; `LSLSystemAPI.cs` 4900, 4889 and
//! 5169 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), so the third name
//! passes a bare string and the first two pass the zero key. The Luau runs pass
//! bare strings for all three: Luau has no `(key)` cast, and `(key)"…"` there
//! parses as a **call** of the global `key`, which is nil, and the `pcall` hands
//! back "attempt to call a nil value" — a message that reads exactly like a name
//! a site forgot to install and sends the reader looking at `register_scene` when
//! the argument is the whole of it. `frame_names_bindings.rs` records that trap
//! and this file inherits its shape for the same reason.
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

/// The zero key, as text. One of the recording's own degenerate cases: 4902's
/// parse refusal answers it, and the body never tests `UUID.Zero` the way 4896
/// and 4307 do, so a zero key draws a query and reaches the presence leg.
const ZERO_KEY: &str = "00000000-0000-0000-0000-000000000000";

/// A name with a first and a last part, which is what the recording's scan
/// matches. `llName2Key` takes text, so this is its argument and the two
/// requests' arguments are keys.
const LOOKUP_NAME: &str = "Nora Present";

/// The three names in id order, 48403 through 48405: the Luau qualified name
/// the `populate_print` entries call, the bare name the pin's LSL compiler
/// imports, and the argument each takes as LSL source. The generated
/// `scene_set(L, "RequestUsername", …)` lines in `ferroan_bindings.inc` are
/// where the Luau names come from, and they are read off the generated table
/// and not guessed.
const NAMES: [(&str, &str, bool); 3] = [
    ("ll.RequestUsername", "llRequestUsername", true),
    ("ll.RequestDisplayName", "llRequestDisplayName", true),
    ("ll.Name2Key", "llName2Key", false),
];

/// The argument one name takes, as LSL source. The two requests take a key and
/// need the cast; `llName2Key` takes text and must not have one.
fn lsl_arg(is_key: bool) -> String {
    if is_key {
        format!("(key)\"{ZERO_KEY}\"")
    } else {
        format!("\"{LOOKUP_NAME}\"")
    }
}

/// The argument one name takes, as Luau source. Luau has no `(key)` cast, so
/// both take a bare string — see the header.
fn luau_arg(is_key: bool) -> &'static str {
    if is_key {
        ZERO_KEY
    } else {
        LOOKUP_NAME
    }
}

/// The Luau source for the two `populate_print` entries: each name called with
/// its argument under a `pcall` that records the flag and the text, the
/// engine's `lua_script:<line>: ` prefix stripped so the lines are stable, and
/// one line at the end proving the script ran to its close. Luau has no `(key)`
/// cast, so every argument goes in as a bare string — see the header.
fn luau_source() -> Vec<u8> {
    let mut out = String::from(
        "local function asked(what, f)\n  local ok, err = pcall(f)\n  print(what .. \"|\" .. \
         tostring(ok) .. \"|\" .. tostring(err):gsub(\"^lua_script:%d+: \", \"\"))\nend\n",
    );
    for (luau, _, is_key) in &NAMES {
        out.push_str("asked(\"");
        out.push_str(luau);
        out.push_str("\", function() return ");
        out.push_str(luau);
        out.push_str("(\"");
        out.push_str(luau_arg(*is_key));
        out.push_str("\") end)\n");
    }
    out.push_str("print(\"end of script\")\n");
    out.into_bytes()
}

/// The LSL source the default run compiles for one name. The pin's LSL compiler
/// imports the bare name, so the call carries no table, and all three answer a
/// key — the two requests with the query the frame draws and `llName2Key` with
/// the key its scan found — which the say casts to text the way LSL needs.
fn lsl_source(lsl_name: &str, is_key: bool) -> Vec<u8> {
    let arg = lsl_arg(is_key);
    format!(
        "default\n{{\n    state_entry()\n    {{\n        key q = {lsl_name}({arg});\n        \
         llSay(0, \"asked \" + (string)q);\n    }}\n}}\n"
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

/// The `populate_say` site resolves the same three names, one run per name
/// because the refusal faults the handler and the run keeps only what came
/// before it. A name this site did not install does not answer the refusal: it
/// either fails to compile or faults with a nil-call text, and both fail these
/// asserts.
#[test]
fn the_default_run_resolves_the_three_names() {
    let mut worker = ScriptThread::start().unwrap();
    for (luau, lsl_name, is_key) in &NAMES {
        let source = lsl_source(lsl_name, *is_key);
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