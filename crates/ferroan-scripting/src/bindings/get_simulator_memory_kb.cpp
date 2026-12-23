// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetSimulatorMemoryKB (Q545, P4.G22.2 simulator version, memory, stats
// and console): no arguments, an integer answer. The pin's body is
// `LSLSystemAPI.cs` 11855-11862 at Pin10 7dbaf74dd6: `OsslCheck` at the
// Moderate level, then the same `Util.GetPhysicalMemUse()` reading
// (`Util.cs` 3669-3673) rounded up to the next kibibyte before the shift —
// `if ((pws & 0x3FFL) != 0) pws += 0x400L; pws >>= 10;` — and clamped to
// `int.MaxValue`. The declaration is `ISystemAPI.cs` 441
// (`ReturnType = VarType.Integer`, no parameters at `Defaults.cs`
// 4966-4972).
//
// As `osGetSimulatorMemory` is: the process's own working set, not scene
// state, so a pure binding (Q432b's shape) whose Rust body in
// `crates/ferroan-scripting/src/functions/ossl_simulator.rs` runs the pin's
// own `OsslCheck` line and the same bounded Linux reader, the two answers
// sharing one reading's arithmetic in tested helpers.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_invoke and the FERROAN_PURE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared
// file lists this binding. The row's Rust body goes into the `mod`
// declaration and the `pub(crate) use` list of src/functions/mod.rs, the one
// shared file a row edits.

// ferroan-binding id=54503 name=GET_SIMULATOR_MEMORY_KB args= result=outcome rust=os_get_simulator_memory_kb lsl=osGetSimulatorMemoryKB cfn=os_get_simulator_memory_kb tables=ossl

int os_get_simulator_memory_kb(lua_State *L) {
    FerroanPureArgs args{};
    return pure_invoke(L, FERROAN_PURE_GET_SIMULATOR_MEMORY_KB, args);
}