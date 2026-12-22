// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetGroundTexture (Q458, the P4.G7.6 ground textures and terrain edits
// row's texture read): an integer corner, the corner's ground texture as
// text. The pin's body is `LSLSystemAPI.cs` 22327-22343 at Pin10
// 7dbaf74dd6 — Phlox only at this pin: the corner clamped to 0..3 and the
// matching `RegionSettings.TerrainTexture1..4` returned as its string, the
// zero GUID's text when the region holds no world. No gate and no host
// check: the body reads neither `m_host` nor the caller, so a gone part
// answers the setting like a live one. The frame thread answers this call
// (D39: it owns the scene state): the handler in
// crates/ferroan-scene/src/frame/scene_ground_textures_modify_land.rs reads
// the frame's own terrain settings, the half the two viewer terrain writes
// move (Q621) and `llSetGroundTexture` writes.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=45802 name=GET_GROUND_TEXTURE args=i result=text lsl=GetGroundTexture cfn=ll_get_ground_texture tables=ll scene=read

int ll_get_ground_texture(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_GROUND_TEXTURE, args);
}