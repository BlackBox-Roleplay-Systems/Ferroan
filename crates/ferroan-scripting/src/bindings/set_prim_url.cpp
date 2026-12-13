// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetPrimURL (Q492, the G10.6 row's prim URL setter): no answer, and the
// pin's body is empty — `public void llSetPrimURL(string url) { /* Deprecated */ }`
// (LSLSystemAPI.cs 17497 at Pin10 7dbaf74dd6). It reads no scene state and
// speaks nothing, so this binding is silent too, and it is not a scene call
// (D181): the frame answers scene reads and writes, and this is neither.
//
// The pure lane has no void result (Q481's README, "Game control, floaters
// and point-at": an `Outcome` is "an integer, a string or a throw and never
// nothing"), so the body answers the integer 0 and the trampoline pushes it.
// That is observably the pin's silence: the call is declared void (builtins.txt
// 450, ISystemAPI.cs 345), the engine refuses a void call's value where
// one is needed at compile time and answers the engine's
// "May not cast none to string", the rendering of the diagnostic
// table's template "May not cast %s to %s" at logger.cc 209 — a
// message Q481's own test measures by asserting the refusal
// contains it (game_control.rs 369-374), against the pin's
// recording of the same three cases: refused to a cast and to an
// integer declaration, compiled to the statement form
// (gamecontrol.txt 19-21) — so a statement call is
// the only form a script can write, and the VM's C-call handling copies at
// most the call site's `nresults` and clears the rest (lvmexecute.cpp
// 1223-1252) — the pushed integer is never read. The body reads no argument:
// the pin's body ignores the url, as Q481's argument-ignoring bodies do
// (executor.cpp 3624-3632).
//
// YEngine's copy deprecates with a different text and a sleep (LSL_Api.cs
// 14481-14484, 16114); Phlox is the reference (D124), so that difference is
// recorded, not the pass rule.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_invoke and the
// FERROAN_PURE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=49204 name=SET_PRIM_URL rust=set_prim_url args= result=int lsl=SetPrimURL cfn=ll_set_prim_url tables=ll

int ll_set_prim_url(lua_State *L) {
    FerroanPureArgs args{};
    return pure_invoke(L, FERROAN_PURE_SET_PRIM_URL, args);
}