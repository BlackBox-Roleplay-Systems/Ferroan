// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRefreshPrimURL (Q492, the G10.6 row's prim URL refresh): no answer, and
// the pin's body is `ScriptShoutError("llRefreshPrimURL - not yet supported")`
// (LSLSystemAPI.cs 17499 at Pin10 7dbaf74dd6) — ShoutError (658-662), which
// prefixes "Script error: " and speaks the text on DEBUG_CHANNEL (SlConst.cs
// 77). The pin's own test expects exactly that line (StringListRowTests.cs
// 217-220). The call reads and writes no scene state, so it is not a scene
// call (D181): the shout rides this environment's own `ll.Say`, and the 15 ms
// chat pause ScriptShoutError adds is not modelled, as the say throttle is not
// (executor.cpp 3640-3642). It takes no argument, so there is nothing to
// marshal.
//
// YEngine's copy deprecates with a different text and a sleep (LSL_Api.cs
// 14487-14490, 16114); Phlox is the reference (D124), so that difference is
// recorded, not the pass rule.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_invoke and the
// FERROAN_PURE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=49205 name=REFRESH_PRIM_URL rust=refresh_prim_url args= result=outcome lsl=RefreshPrimURL cfn=ll_refresh_prim_url tables=ll

int ll_refresh_prim_url(lua_State *L) {
    FerroanPureArgs args{};
    return pure_invoke(L, FERROAN_PURE_REFRESH_PRIM_URL, args);
}