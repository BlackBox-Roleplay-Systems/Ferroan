// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llReleaseCamera (Q480, the P4.G9.6 Camera row's second bindable call): no
// answer, and the pin's body is `Deprecated("llReleaseCamera")`
// (LSLSystemAPI.cs 3625 at Pin10 7dbaf74dd6) — the same `Deprecated` (279)
// through `ScriptShoutError` (269-273) and `ShoutError` (658-662) route as
// its twin, the pin's own test expecting exactly that line
// (HalcyonChecksTests.cs 213). The engine declares the signature
// `void llReleaseCamera(key avatar)` (builtins.txt 348) while Phlox's table
// declares it `string` (ISystemAPI.cs 155); the body reads no argument, so
// this binding marshals none, as Q492's argument-ignoring bodies do. The call
// reads and writes no scene state, so it is not a scene call (D181): the
// shout rides this environment's own `ll.Say`, and the 15 ms chat pause
// ScriptShoutError adds is not modelled, as the say throttle is not.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_invoke and the
// FERROAN_PURE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=48001 name=RELEASE_CAMERA rust=release_camera args= result=outcome lsl=ReleaseCamera cfn=ll_release_camera tables=ll

int ll_release_camera(lua_State *L) {
    FerroanPureArgs args{};
    return pure_invoke(L, FERROAN_PURE_RELEASE_CAMERA, args);
}