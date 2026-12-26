// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetGroundTexture (Q458, the P4.G7.6 ground textures and terrain edits
// row's texture write): a text texture and an integer corner, no answer.
// The pin's body is `LSLSystemAPI.cs` 21509-21542 at Pin10 7dbaf74dd6 —
// Phlox only at this pin, the function absent from the YEngine table: the
// estate gate `IsEstateManagerOrOwner(m_host.OwnerID)` (EstateSettings.cs
// 376-379) with a `ShoutError` on refusal, the texture resolved as a
// `UUID.TryParse` first and the prim's own task-inventory name under
// `AssetType.Texture` second (FindInventoryItem, 19519-19527), the corner
// clamped to 0..3 onto `RegionSettings.TerrainTexture1..4`, the row saved
// and the sun trigger fired — the trigger with no subscriber at the pin, so
// nothing reaches a viewer from it (docs/found/Q458.md). The frame thread
// answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_ground_textures_modify_land.rs runs
// those rules over the frame's own terrain settings, and the refusal rides
// the answer's shout, as the pin's `ShoutError` runs it inside the call.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the
// Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=45801 name=SET_GROUND_TEXTURE args=si result=void lsl=SetGroundTexture cfn=ll_set_ground_texture tables=ll scene=write

int ll_set_ground_texture(lua_State *L) {
    FerroanSceneArgs args{};
    size_t texture_len = 0;
    args.text[0] = pure_string(L, 1, &texture_len);
    args.text_len[0] = texture_len;
    args.text_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_GROUND_TEXTURE, args);
}