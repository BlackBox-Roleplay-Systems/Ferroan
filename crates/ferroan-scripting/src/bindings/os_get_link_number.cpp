// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkNumber (Q541, P4.G21.2's counts half): one string, an integer
// answer. The pin declares it at `Types/Defaults.cs` 6408-6414 at Pin10
// 7dbaf74dd6 — table index 902, `ParamTypes { VarType.String }`,
// `ParamNames { "name" }`, `ReturnType VarType.Integer` — the glue overload at
// `Glue/ISystemAPI.cs` 715 and the inline shim at `Glue/SyscallShim.cs`
// 8954-8959, which pops the name with `ConvToString` and pushes the answer
// with `ConvToLSLType`; the engine declares `integer osGetLinkNumber( string
// name )` at `slua-patch/ossl-builtins.txt` 374 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1, so the argument is a string and
// not a key — the marker's one `s` slot carries it.
//
// The body is `LSLSystemAPI.cs` 14038-14044: the **bare** `OsslCheck()`, then
// `m_host?.ParentGroup`, `-1` for a null or deleted group, and otherwise
// `sog.GetLinkNumber(name)`. The pin's comment at 14037 says so — "master
// switch" — and there is no per-function line for it in the shipped
// `osslDefaultEnable.ini`, which is why this marker takes the generated
// master-switch test and the handler in
// crates/ferroan-scene/src/frame/scene_forced_link_counts.rs runs no second
// one. `GetLinkNumber` is `SceneObjectGroup.cs` 6877-6935 over the
// `m_partsNameToLinkMap` and its two-entry memo at 6873-6875: an empty name
// and the two default prim names answer -1, the map holds the **lowest** link
// number of every named part, and a name no part holds takes the sitting
// avatars' numbers, which start at `m_parts.Count + 1` in sit order.
// InvalidatePartsLinkMaps (6937-6946) clears the map and the memo together, so
// a link or an unlink re-answers from the parts.
//
// The read is scene state, so the call is a scene read (D39): the frame thread
// answers and the script thread blocks for it. The name crosses through
// `scene_text` into the block's own text slot, bounded by the engine's memory
// account and by the text reader's chunk cap; the handler compares it against
// the stored part names and the seated avatars' names and answers an integer,
// so nothing here sizes it further.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=54103 name=OS_GET_LINK_NUMBER args=s result=int lsl=osGetLinkNumber cfn=os_get_link_number tables=ossl scene=read

int os_get_link_number(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    int result = scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_NUMBER, args);
    return result;
}