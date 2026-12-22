// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llParcelMediaCommandList (Q491, the P4.G10.5 parcel media and music row):
// one list argument, no answer. The pin's body is
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 10904-11060 at Pin10
// 7dbaf74dd6: the `HasParcelPowers(m_host.OwnerID, landObject,
// GroupPowers.ChangeMedia)` gate at 10909 (11149-11164), the thirteen-arm
// command walk at 10925-11021, the receiver list at 11027-11034 (the named
// agent's one presence, or every presence stamped on the parcel's
// `GlobalID`), the seven stored writes and the `ParcelMediaUpdate` at
// 11036-11052, the `ParcelMediaCommand` at 11054-11058 and
// `ScriptSleep(2000)` at 11059.
//
// The list argument crosses through `scene_list` under the per-call arena, the
// shape `llParticleSystem` (Q506) and `llGetObjectDetails` (Q496) carry: the
// registry's drain first, the arena freed once the frame has answered and the
// Rust side has read the block. Its bytes and nesting are bounded by
// `script.scene-list-bytes` and `script.scene-list-depth`
// (crates/ferroan-scripting/src/scene.rs), which the walk charges as it reads.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_parcel_media_music.rs walks the
// commands, writes the parcel and queues the two packets Q661 built.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, SceneArena, scene_arena_drain,
// scene_arena_new, scene_arena_free, scene_list and scene_invoke sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its answer.

// ferroan-binding id=49102 name=PARCEL_MEDIA_COMMAND_LIST args=l result=void lsl=ParcelMediaCommandList cfn=ll_parcel_media_command_list tables=ll scene=write

int ll_parcel_media_command_list(lua_State *L) {
    // The registry's per-call clear (D181's Notes): a previous list call's
    // engine-reader raise may have left an arena for this entry to free.
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_list(L, 1, args, 0, *arena);
    int32_t status = scene_invoke(L, FERROAN_SCENE_PARCEL_MEDIA_COMMAND_LIST, args);
    // The success path: the frame has answered and the Rust side has read the
    // block, so the arena goes now, and the count reads back to its baseline.
    scene_arena_free(arena);
    return status;
}