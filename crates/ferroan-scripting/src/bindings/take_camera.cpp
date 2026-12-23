// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llTakeCamera (Q480, the P4.G9.6 Camera row's first bindable call): no
// answer, and the pin's body is `Deprecated("llTakeCamera")`
// (LSLSystemAPI.cs 3623 at Pin10 7dbaf74dd6) — `Deprecated` (279) through
// `ScriptShoutError` (269-273) and `ShoutError` (658-662), which prefixes
// "Script error: " and speaks the text on DEBUG_CHANNEL (SlConst.cs 77). The
// pin's own test expects exactly that line (HalcyonChecksTests.cs 212). The
// body reads none of the call's arguments — the engine declares the signature
// `void llTakeCamera(key avatar)` (builtins.txt 496) while Phlox's table
// declares it `string` (ISystemAPI.cs 154), and LSL's coercion carries either
// form to a call whose text is the command's name alone — so this binding
// marshals none, as Q492's argument-ignoring bodies do (make_fountain.cpp).
// The call reads and writes no scene state, so it is not a scene call (D181):
// the shout rides this environment's own `ll.Say`, and the 15 ms chat pause
// ScriptShoutError adds is not modelled, as the say throttle is not
// (executor.cpp's say_on_debug_channel, the Q492 reading). YEngine's copy
// deprecates with a different text and sleep; Phlox is the reference (D124).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_invoke and the
// FERROAN_PURE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=48000 name=TAKE_CAMERA rust=take_camera args= result=outcome lsl=TakeCamera cfn=ll_take_camera tables=ll

int ll_take_camera(lua_State *L) {
    FerroanPureArgs args{};
    return pure_invoke(L, FERROAN_PURE_TAKE_CAMERA, args);
}