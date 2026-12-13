// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osUnixTimeToTimestamp (P4.F1.11, Q345): one integer argument, a string
// result — the pin's `Util.ToDateTime(time).ToString(
// "yyyy-MM-ddTHH:mm:ss.fffffffZ")` (LSLSystemAPI.cs 12568-12571, with
// Util.cs 185-186 and 1170-1172 for the conversion). The Rust body is
// crate::functions::unix_time_to_timestamp; the pin's lines are cited there.
// The answer is .NET's own formatting rule rather than arithmetic, which is
// why it crosses the pure boundary instead of living in the shim.
//
// The entry belongs to the `ossl` table, the one the patched compiler
// imports every `os*` call from (D167, Q418), and `register_numeric` in
// executor.cpp binds it there before `register_ossl` runs its placeholder
// pass. The generated `register_pure` fills `ll`, the one table this marker
// names, which is where Q341's fifteen bindings sit; the marker carries no
// other table because the scan's cross-check ties every marker's tables to
// the tables the `register_pure` call sites pass, and those are `ll` alone
// (tests/bindings_generated.rs).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_int and
// pure_invoke are already defined and the FERROAN_PURE_* enum sits above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the marker below, so no shared file lists this
// binding. The row that adds one edits no shared listing on that side; its
// Rust body still goes into the `mod` declaration and the `pub(crate) use`
// list of src/functions/mod.rs, the one shared file a row edits.

// ferroan-binding id=34502 name=OS_UNIX_TIME_TO_TIMESTAMP rust=unix_time_to_timestamp args=i result=str lsl=osUnixTimeToTimestamp cfn=os_unix_time_to_timestamp tables=ll

int os_unix_time_to_timestamp(lua_State *L) {
    FerroanPureArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return pure_invoke(L, FERROAN_PURE_OS_UNIX_TIME_TO_TIMESTAMP, args);
}