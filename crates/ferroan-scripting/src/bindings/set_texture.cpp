// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetTexture (Q500, the P4.G12.6 Textures row): a texture named by name or
// key and a face, no answer. The engine declares it `void llSetTexture( string
// texture, integer face )` (builtins.txt 463 at the pinned SLua) and the pin's
// body is `LSLSystemAPI.cs` 9522-9526 at Pin10 7dbaf74dd6: `SetTexture(m_host,
// texture, face)` (7213-7251) over `KeyOrName` (7132-7146), which resolves the
// texture against the script's own prim's inventory — a name match first, then
// a key — and writes the asset id to the face or every face `ALL_SIDES` names,
// a nil id returning without a write; then `ScriptSleep(200)`. The marker's
// `si` is the LSL argument order, the texture a text slot (the pin's parameter
// type is String, not Key, so `s` is the honest kind) and the face the first
// integer. The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs resolves the owner against the stored
// scene, runs `KeyOrName` and the entry write, and leaves the pin's pause.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, pure_int, pure_string, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50000 name=SET_TEXTURE args=si result=void lsl=SetTexture cfn=ll_set_texture tables=ll scene=write

int ll_set_texture(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    int result = scene_invoke(L, FERROAN_SCENE_SET_TEXTURE, args);
    return result;
}