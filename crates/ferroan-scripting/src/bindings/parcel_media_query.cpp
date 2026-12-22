// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llParcelMediaQuery (Q491, the P4.G10.5 parcel media and music row): one list
// argument of `PARCEL_MEDIA_COMMAND_*` codes, a list answer. The pin's body is
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 11062-11098 at Pin10
// 7dbaf74dd6: the `HasParcelPowers(m_host.OwnerID, landObject,
// GroupPowers.ChangeMedia)` gate at 11066-11067, which answers the empty list
// and runs **no sleep**, then one arm per code over the argument's elements at
// 11074-11093 and `ScriptSleep(2000)` at 11096.
//
// Two things the answer carries that this trampoline does not choose. The
// `PARCEL_MEDIA_COMMAND_SIZE` arm adds two **integers** (11085-11086), where
// YEngine's copy adds two strings (`LSL_Api.cs` 14313-14314); and an element
// the loop skips (`aList.Data[i] != null`, 11071) leaves no answer at all, so
// the list is not always as long as the argument. Both are the frame's, and
// docs/found/Q491.md records them.
//
// The list argument crosses through `scene_list` under the per-call arena, the
// shape `llParcelMediaCommandList` beside it carries, and the list answer
// comes back through `scene_invoke`'s encoded block under the same
// `script.scene-list-bytes` and `script.scene-list-depth` bounds
// (crates/ferroan-scripting/src/scene.rs).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_parcel_media_music.rs runs the gate and
// reads the stored fields.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, SceneArena, scene_arena_drain,
// scene_arena_new, scene_arena_free, scene_list and scene_invoke sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its answer.

// ferroan-binding id=49103 name=PARCEL_MEDIA_QUERY args=l result=list lsl=ParcelMediaQuery cfn=ll_parcel_media_query tables=ll scene=read

int ll_parcel_media_query(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_list(L, 1, args, 0, *arena);
    int32_t status = scene_invoke(L, FERROAN_SCENE_PARCEL_MEDIA_QUERY, args);
    scene_arena_free(arena);
    return status;
}