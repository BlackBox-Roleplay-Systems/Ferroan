// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetSimulatorMemory (Q545, P4.G22.2 simulator version, memory, stats and
// console): no arguments, an integer answer. The pin's body is
// `LSLSystemAPI.cs` 11846-11852 at Pin10 7dbaf74dd6: `OsslCheck` at the
// Moderate level, then `Util.GetPhysicalMemUse()` — the process's own
// `WorkingSet64` (`Util.cs` 3669-3673) — clamped to `int.MaxValue` and
// floored at 0. The declaration is `ISystemAPI.cs` 440
// (`ReturnType = VarType.Integer`, no parameters at `Defaults.cs` 4959-4965).
//
// The working set is the process's own, not the scene's, so this is a pure
// binding (Q432b's shape) and the Rust body in
// `crates/ferroan-scripting/src/functions/ossl_simulator.rs` answers it:
// the pin's own `OsslCheck` line runs in the body — the full
// master-switch-then-per-function test against the session's held facts
// (`ossl_check`, the regex calls' gate line), a denial mapping to
// `Outcome::Kill` as the pure `ossl` bodies map it — and the reader is a
// bounded `/proc/self/status` `VmRSS` read on Linux, the host Ferroan's
// regions run on. The generated pure arm runs no gate test of its own; the
// pin's line decides per body.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_invoke and the FERROAN_PURE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared
// file lists this binding. The row's Rust body goes into the `mod`
// declaration and the `pub(crate) use` list of src/functions/mod.rs, the one
// shared file a row edits.

// ferroan-binding id=54502 name=GET_SIMULATOR_MEMORY args= result=outcome rust=os_get_simulator_memory lsl=osGetSimulatorMemory cfn=os_get_simulator_memory tables=ossl

int os_get_simulator_memory(lua_State *L) {
    FerroanPureArgs args{};
    return pure_invoke(L, FERROAN_PURE_GET_SIMULATOR_MEMORY, args);
}