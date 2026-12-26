// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwActiveGroup (Q562, P4.G27.6 Agent queries): two keys and an integer. The
// pin's body is `LSLSystemAPI.cs` 5068-5079 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a: a target that does not parse
// answers 0 (5070), a group that does not parse answers 0 (5071), a presence
// the region holds and that is not a child agent answers whether its
// `ControllingClient.ActiveGroupId` equals the group (5072-5074), else a part
// the region holds answers whether its `GroupID` equals the group (5075-5077),
// and anything else answers 0 (5078). The shim is inline
// (`SyscallShim.cs` 4853-4861): both arguments pop as text through
// `ConvToString`, the group's first and the target's second, so both cross as
// their key's text and the frame's handler runs the two `UUID.TryParse` calls.
// The engine declares `integer iwActiveGroup( key agentId, key groupId )` at
// `Defaults.cs` 2702, whose `TableIndex` is 382 and whose shim's own comment
// at `SyscallShim.cs` 471 carries the same number.
//
// The two keys share the argument block's text slots, a key crossing as its
// text bounded by `script.scene-key-bytes` (`docs/LIMITS.md`); a compressed
// key is rendered to the canonical 36-character form the handler's parse
// reads, as Q485's `llRequestAgentData` key does.
//
// The frame thread answers this call (D39): the handler is the `impl Scene`
// method in crates/ferroan-scene/src/frame/scene_agent_queries.rs. Ferroan's
// frame tracks no presence active group, so the presence leg compares against
// the zero id the pin's own default is; `docs/found/Q562.md` records that and
// the part leg's `group_id`, which the frame does hold.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, SceneArena, scene_arena_drain,
// scene_arena_new, scene_arena_free, scene_key and scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=56200 name=ACTIVE_GROUP args=kk result=int lsl=iwActiveGroup cfn=iw_active_group tables=iw scene=read

int iw_active_group(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    scene_key(L, 2, args, 1, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_ACTIVE_GROUP, args);
    scene_arena_free(arena);
    return result;
}