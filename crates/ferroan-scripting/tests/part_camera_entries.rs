// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q480d's four part-camera write bindings install in every script
//! environment, and this is the runtime half of that proof.
//!
//! The four markers (`set_camera_eye_offset.cpp`, `set_camera_at_offset.cpp`,
//! `set_link_camera.cpp` and `force_mouselook.cpp`, ids 48008 to 48011) each
//! name the `ll` table, and the generated `register_scene` fills an entry for
//! every table a marker lists. The shim calls `register_scene(L, "ll")` in the
//! three environments it makes — the default-script run (`populate_say`), the
//! region start (`populate_start`) and the quanta sessions (`populate_print`)
//! — and `bindings_generated.rs`'s
//! `the_scene_tables_are_the_tables_the_call_sites_fill` ties those call sites
//! to the markers' own tables per site, so a setup that stops calling
//! `register_scene` fails there. What that test cannot see is whether the four
//! *names* this row adds resolve once the generated registration has run, so
//! this test resolves them at run time in the two environments it can drive
//! from this crate.
//!
//! The third is `populate_start`, the region start, and `part_camera_replay.rs`
//! in `ferroan-scene` drives it: its six sections run one script each through
//! `TerrainFrame::start_region_script`, the entry the production region start
//! runs, and every write lands.
//!
//! The scripts are Lua and not LSL on purpose. The LSL front end compiles a
//! call against the builtin table the engine declares, so an LSL source cannot
//! ask whether a name is registered — it either compiles or it does not — while
//! Lua resolves `ll.SetCameraEyeOffset` on the table at run time and answers
//! `nil` for a name no registration filled, which is the failure the past
//! reviews keep re-finding (`ll.JsonValueType` registered only in
//! `populate_say`).
//!
//! Each environment is proved with a negative control beside it, because a
//! probe that cannot fail proves nothing: the control resolves a name no
//! marker, hand-written table or lane registration fills and must report it
//! missing, so an environment that stopped resolving would fail the control
//! rather than pass the probe. The two environments report through their own
//! channel — `ll.Say` for the default-script run, which the engine requires to
//! say at all (`state_entry did not say`, in `run_compiled` in `executor.cpp`),
//! and `print` for the quanta session, the record `list_search.rs` and
//! `format_strings.rs` read.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scripting::ScriptThread;

/// The four LSL names the row's markers register on the `ll` table, in the
/// markers' own order (ids 48008 to 48011).
const NAMES: [&str; 4] = [
    "SetCameraEyeOffset",
    "SetCameraAtOffset",
    "SetLinkCamera",
    "ForceMouselook",
];

/// A name no marker, hand-written table or lane registration fills. The
/// controls resolve it and must report it missing.
const CONTROL: &str = "NoSuchBindingQ480d";

/// The Lua that counts how many of `names` the `ll` table does not carry and
/// says or prints the verdict.
///
/// `report` wraps the verdict expression in the environment's own channel. The
/// success verdict is a fixed string and only the failure one concatenates the
/// count, so a number's Lua spelling cannot turn a pass into a failure.
fn probe(names: &[&str], report: impl Fn(&str) -> String) -> String {
    let mut out = String::from("local missing = 0\n");
    for name in names {
        out.push_str(&format!(
            "if ll.{name} == nil then missing = missing + 1 end\n"
        ));
    }
    out.push_str("local verdict = \"all present\"\n");
    out.push_str("if missing > 0 then verdict = \"missing \" .. missing end\n");
    out.push_str(&report("verdict"));
    out
}

/// The default-script environment's report: the engine's `llSay`, which the
/// Lua run carries under the LSL name and whose channel the run answers with.
fn say(verdict: &str) -> String {
    format!("ll.Say(0, {verdict})")
}

/// The default-script environment (`populate_say`): the four names resolve on
/// the `ll` table the run was populated with, and a name the table does not
/// carry is counted missing and said.
#[test]
fn the_default_script_environment_carries_the_four_names() {
    let source = probe(&NAMES, say);
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(source.as_bytes(), false)
        .unwrap_or_else(|error| panic!("the default-script run refused: {error}"));
    let message = String::from_utf8(said.message).unwrap();
    worker.stop().unwrap();
    assert_eq!(
        message, "all present",
        "the default-script environment is missing bindings"
    );

    // The control: the same chunk over a name no registration fills, which must
    // report it missing.
    let control = probe(&[CONTROL], say);
    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(control.as_bytes(), false)
        .unwrap_or_else(|error| panic!("the control run refused: {error}"));
    let message = String::from_utf8(said.message).unwrap();
    worker.stop().unwrap();
    assert_eq!(
        message, "missing 1",
        "the control resolved a name nothing registers, so this environment does not report a missing binding"
    );
}

/// The quanta-session environment (`populate_print`): the same four resolve
/// where `begin_script` and `resume_script` build the environment, and the
/// session's own print record carries the verdict.
#[test]
fn the_quanta_environment_carries_the_four_names() {
    let printed = run_quanta(&probe(&NAMES, |verdict| format!("print({verdict})\n")));
    assert_eq!(printed, "all present");

    let control = run_quanta(&probe(&[CONTROL], |verdict| format!("print({verdict})\n")));
    assert_eq!(
        control, "missing 1",
        "the control printed {control:?}, so this environment does not report a missing name"
    );
}

/// One chunk through the quanta entry, driven to its end, with what it printed.
fn run_quanta(source: &str) -> String {
    let mut worker = ScriptThread::start().unwrap();
    let mut slice = worker
        .begin_script(1, source.as_bytes(), 0.001, 1.0)
        .unwrap();
    let mut steps = 0;
    while slice.status == 1 && steps < 64 {
        slice = worker.resume_script(1).unwrap();
        steps += 1;
    }
    assert_eq!(
        slice.status, 0,
        "the probe did not finish: {}",
        slice.printed
    );
    worker.stop().unwrap();
    slice.printed.trim().to_string()
}
