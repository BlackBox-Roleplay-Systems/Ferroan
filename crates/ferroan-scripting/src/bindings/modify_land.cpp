// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llModifyLand (Q458, the P4.G7.6 ground textures and terrain edits row's
// terrain edit): an integer action and an integer brush size, no answer.
// The pin's bodies are `LSLSystemAPI.cs` 6717-6733 (Phlox) and
// `LSL_Api.cs` 5735-5739 (YEngine) at Pin10 7dbaf74dd6, and both are one
// call: `ITerrainModule.ModifyTerrain(m_host.OwnerID,
// m_host.AbsolutePosition, (byte)brush, (byte)action)` — the object's owner
// and the object's absolute position, the two integers truncated to bytes,
// and nothing back. The frame thread answers this call (D39: it owns the
// scene state): the handler in
// crates/ferroan-scene/src/frame/scene_ground_textures_modify_land.rs runs
// the pin's `TerrainModule.ModifyTerrain` mapping (TerrainModule.cs
// 522-555) into the point brush the Q624 row already proved against the
// pin's own 43 recorded cases, and the brush rides the frame's map with the
// loop's own cooldown, lock, permission fold and estate limits.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=45800 name=MODIFY_LAND args=ii result=void lsl=ModifyLand cfn=ll_modify_land tables=ll scene=write

int ll_modify_land(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    return scene_invoke(L, FERROAN_SCENE_MODIFY_LAND, args);
}