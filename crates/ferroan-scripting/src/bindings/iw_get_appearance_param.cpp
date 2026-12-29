// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwGetAppearanceParam (Q562, P4.G27.6 Agent queries): a key and an index, an
// integer. The pin's body is `LSLSystemAPI.cs` 5037-5047 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a ("Faithful port from Halcyon"): a
// `who` that does not parse as a `UUID` answers -1 (5040), a presence the
// region does not hold or whose `Appearance` is null answers -1 (5041-5042),
// `which == -1` answers the appearance's `VisualParams.Length` (5043-5044), an
// index below 0 or past the length answers -1 (5045) and otherwise the
// appearance answers its byte at that index, widened to the int the body
// returns (5046). `VisualParams` is `byte[]` (`AvatarAppearance.cs` 83), which
// is what makes Ferroan's `AvatarLook.visual_params: Vec<u8>`
// (crates/ferroan-scene/src/avatars.rs 106) the same array and not a
// differently typed one. The shim is inline (`SyscallShim.cs` 5706-5714): the
// index pops first and the key second, both through `ConvToInt` and
// `ConvToString`. `Defaults.cs` 3395 declares
// `integer iwGetAppearanceParam( key avatarKey, integer whichParam )` with
// `TableIndex = 481`, the number `SyscallShim.cs` 570's own comment carries.
//
// The key crosses as its text under `script.scene-key-bytes`
// (`docs/LIMITS.md`), a compressed key rendered to the canonical 36-character
// form the handler's parse reads. The index is a plain int and crosses whole,
// so the handler runs the pin's one parse (5040) and both its index tests.
//
// The frame thread answers this call (D39): the handler is the `impl Scene`
// method in crates/ferroan-scene/src/frame/scene_agent_queries.rs, reading the
// same `presence_look` chain Q483's `llGetVisualParams` reads
// (crates/ferroan-scene/src/frame/scene_agent_information.rs 418-457). That
// handler answers one entry per index and has no `which == -1` length arm;
// this one answers the length, which is the pin's own special case at 5043 and
// the only difference between the two bodies.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, SceneArena, scene_arena_drain,
// scene_arena_new, scene_arena_free, pure_int, scene_key and scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=56203 name=GET_APPEARANCE_PARAM args=ki result=int lsl=iwGetAppearanceParam cfn=iw_get_appearance_param tables=iw scene=read

int iw_get_appearance_param(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    int result = scene_invoke(L, FERROAN_SCENE_GET_APPEARANCE_PARAM, args);
    scene_arena_free(arena);
    return result;
}