// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q510's Time row at the entries that are not a region drive: the one-shot
//! quanta run, the scheduled open, and the eval chunk. The three measured
//! answers are not one answer, and the file exists because nothing pinned this
//! row's answer at any of them.
//!
//! The quanta and scheduled entries carry the binding and refuse. The three
//! calls of `drive_context` in `thread.rs` — the held drive (1417), the region
//! start (3357) and the rez entry (3817) — are every place a scene context is
//! installed, so a script driven by `Command::Quanta` or `Command::Begin`
//! reaches `ferroan_scene_call` with the thread-local empty and is refused at
//! `executor.rs` 4062-4069 with Q432c's text rather than answered from
//! nowhere. The comment above that refusal names these drives already: "A
//! script the region did not start on a part — an eval, a quanta session, or
//! a restore outside a region (Q802 wires a region restart's routing) — runs
//! without one".
//!
//! `Command::Resume` is the fourth context-less command and is not pinned
//! here: a resume needs a script that outlives its first window, and the
//! chunk below finishes in one. It is the same route by the same argument —
//! those three `drive_context` calls are the whole of the install — and not by
//! a measurement this file takes.
//!
//! The eval entry carries no binding at all, and so answers the engine.
//! `ferroan_executor_open` populates with `populate_memory` (`executor.cpp`
//! 300-324), and `register_scene` is called by `populate_say` (3987),
//! `populate_start` (5187) and `populate_print` (8302) alone — so `ll.GetDate`
//! is nil in an eval environment and `ll.GetTime` is Phlox's own native
//! (`lll.cpp` 833-844, registered on `lllib` at 865), reading the VM state's
//! `clockProvider`. This row did not choose that: `ferroan_executor_open` is
//! untouched here, and the native answered an eval chunk before the binding
//! existed too. What the row did change is the quanta and scheduled entries,
//! which the binding now reaches and refuses where the native used to answer —
//! and the README sentence it wrote claimed all three behaved alike.
//!
//! The pin has no such drive either way. Its `llGetTime` is
//! `m_thisScript?.ScriptState?.TotalRuntime ?? 0f` (`LSLSystemAPI.cs` 1932 at
//! Pin10 `7dbaf74dd6`), so every script in the engine answers a run time and
//! zero is the worst case, `TotalRuntime` itself being
//! `OtherRuntime + ((Clock.GetLongTickCount() - StartTimeOnSimulator) /
//! 1000.0f)` (`RuntimeState.cs` 284-302). A quanta script reading `llGetTime`
//! therefore dies where the engine would have handed it a number, and an eval
//! chunk reads a clock the contract does not own. Both are recorded in
//! [docs/found/Q510.md](../../../docs/found/Q510.md) as deviations, the second
//! beside the first round's note that only `GetTime` of the eight is an engine
//! native.
//!
//! `the_kill_error_reaches_the_worker_entries` in `int_conv.rs` pins the same
//! refusal for the default-script entry, and Q505's
//! `the_refused_list_stops_the_script_and_the_next_call_rebuilds_the_walk` in
//! `scene_refusal.rs` already pins it at the quanta entry for a different
//! binding. The finding's premise that no test reaches that entry is therefore
//! not quite right, and the correction is recorded in `docs/found/Q510.md`
//! rather than left here to stand. What nothing pinned is this row's half: that
//! `GetTime` and `GetAndResetTime` refuse there as the other twenty-one scene
//! bindings do, and that the eval entry answers the engine instead of refusing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::{ExecError, ScheduleError, ScriptThread};

/// Q432c's refusal of a scene call with no host installed
/// (`executor.rs` 4062-4069).
const NO_HOST: &str = "scene call without a host: the script is not a region script";

/// The pcall'd pair: the row's read and its reset-and-read, refused into the
/// script's own hands so the text can be compared, with a line after them so
/// a run that lives on is distinguishable from one that stopped.
const PCALL_REFUSAL: &[u8] = b"local ok, err = pcall(ll.GetTime)\nprint(\"gettime=\" .. tostring(ok) .. \"|\" .. tostring(err))\nlocal ok2, err2 = pcall(ll.GetAndResetTime)\nprint(\"reset=\" .. tostring(ok2) .. \"|\" .. tostring(err2))\nprint(\"lived\")";

/// The same read bare: the run stops at the call, as the pin's kill stops a
/// script. The fault is the engine's generic stop text and not the refusal's
/// — measured here, where this file first assumed otherwise: a Lua runtime
/// fault keeps the engine's short string (`executor.cpp` 4472-4478, citing the
/// pin's `Script.cpp` 515-519), and the refusal's own words reach a script
/// only through a pcall, as the run above shows. What this pins is therefore
/// the death: a binding that answered a run time would have returned `Ok` with
/// "never" printed.
const BARE_REFUSAL: &[u8] = b"print(\"before\")\nll.GetTime()\nprint(\"never\")";

/// The eval chunk, which distinguishes the four outcomes an eval environment
/// could give it: -1 a scene binding is registered there, -2 the call was
/// refused, -3 the answer is not a number, and 0 the engine's native answered.
/// `ll.GetDate` is the probe for the first, because of the eight only `GetTime`
/// is an engine native, so a nil `GetDate` proves `register_scene` never ran.
const EVAL_CHUNK: &[u8] = b"if ll.GetDate ~= nil then return -1 end\nlocal ok, v = pcall(ll.GetTime)\nif not ok then return -2 end\nif type(v) ~= \"number\" then return -3 end\nreturn 0";

#[test]
fn the_time_row_at_the_entries_that_are_not_a_region_drive() {
    let mut worker = ScriptThread::start().expect("the script thread starts");

    // The one-shot quanta run: both bindings refused into the script, and the
    // script living past them.
    let refused = worker
        .run_quanta(PCALL_REFUSAL, 0.001, 1.0)
        .expect("the refused quanta run recorded");
    let lines: Vec<&str> = refused.printed.lines().collect();
    assert_eq!(
        lines.len(),
        3,
        "the pcall'd quanta run printed {:?}",
        refused.printed
    );
    for (line, name) in [(lines[0], "gettime"), (lines[1], "reset")] {
        assert!(
            line.contains(&format!("{name}=false")) && line.contains(NO_HOST),
            "the quanta entry's {name} refusal is not Q432c's no-host text: {line}"
        );
    }
    assert_eq!(
        lines[2], "lived",
        "the quanta script did not live past the refusal: {:?}",
        refused.printed
    );

    // The same read bare: the run dies at the call instead of printing the
    // line after it.
    match worker.run_quanta(BARE_REFUSAL, 0.001, 1.0) {
        Err(ScheduleError::Engine(message)) => assert_eq!(
            message, "runtime error",
            "the bare quanta run's fault is not the engine's generic stop text: {message}"
        ),
        Err(other) => panic!("the bare quanta run refused another way: {other}"),
        Ok(run) => panic!(
            "the bare quanta run answered a run time instead of dying: {:?}",
            run.printed
        ),
    }

    // The scheduled open, over the thread the kill above died on.
    let opened = worker
        .begin_script(1, PCALL_REFUSAL, 0.001, 1.0)
        .expect("the scheduled open recorded its refusals");
    let lines: Vec<&str> = opened.printed.lines().collect();
    assert_eq!(
        lines.len(),
        3,
        "the scheduled open printed {:?}",
        opened.printed
    );
    for (line, name) in [(lines[0], "gettime"), (lines[1], "reset")] {
        assert!(
            line.contains(&format!("{name}=false")) && line.contains(NO_HOST),
            "the scheduled entry's {name} refusal is not Q432c's no-host text: {line}"
        );
    }
    assert_eq!(
        lines[2], "lived",
        "the scheduled script did not live past the refusal: {:?}",
        opened.printed
    );

    // The eval chunk, whose answer is not the refusal's: no binding is
    // registered in that environment, so the engine's native speaks and the
    // chunk says so by code rather than by a value nobody can pin.
    match worker.eval(EVAL_CHUNK) {
        Ok(0) => {}
        Ok(other) => panic!(
            "the eval entry's llGetTime answered {other}: -1 a scene binding is \
             registered there, -2 the call was refused, -3 the answer is not a number"
        ),
        Err(ExecError::Engine(message)) => panic!(
            "the eval entry refused llGetTime with {message}, where the measured answer \
             is the engine's own native"
        ),
        Err(other) => panic!("the eval entry refused another way: {other}"),
    }

    worker.stop().expect("the thread stops");
}
