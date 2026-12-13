// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llMakeFountain (Q492, the G10.6 row's second deprecated particle burst):
// no answer, and the pin's body is `Deprecated("llMakeFountain")`
// (LSLSystemAPI.cs 10124 at Pin10 7dbaf74dd6) — `Deprecated` (279) through
// `ScriptShoutError` (269-273) and `ShoutError` (658-662), which prefixes
// "Script error: " and speaks the text on DEBUG_CHANNEL (SlConst.cs 77). The
// pin's own test expects
// exactly that line (HalcyonChecksTests.cs 209). The body reads none of the
// nine arguments — the widest signature of the four, and past the scene
// marker grammar's two float slots besides — so this binding marshals none:
// the engine declares the signature (builtins.txt 311) and the LSL compiler
// coerces the arguments to it, as Q481's argument-ignoring bodies do
// (executor.cpp 3624-3632). The call reads and writes no scene state, so it
// is not a scene call (D181): the shout rides this environment's own
// `ll.Say`, and the 15 ms chat pause ScriptShoutError adds is not modelled,
// as the say throttle is not (executor.cpp 3640-3642). YEngine's copy
// deprecates with a different text and a 100 ms sleep (LSL_Api.cs
// 3423-3427, 16114); Phlox is the reference (D124), so that difference is
// recorded, not the pass rule.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_invoke and the
// FERROAN_PURE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=49201 name=MAKE_FOUNTAIN rust=make_fountain args= result=outcome lsl=MakeFountain cfn=ll_make_fountain tables=ll

int ll_make_fountain(lua_State *L) {
    FerroanPureArgs args{};
    return pure_invoke(L, FERROAN_PURE_MAKE_FOUNTAIN, args);
}