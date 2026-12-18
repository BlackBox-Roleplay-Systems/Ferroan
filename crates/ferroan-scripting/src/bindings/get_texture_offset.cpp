// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetTextureOffset (Q500, the P4.G12.6 Textures row): a face, a vector
// answer. The engine declares it `vector llGetTextureOffset( integer face )`
// (builtins.txt 218 at the pinned SLua) and the pin's body is
// `LSLSystemAPI.cs` 9593-9603 at Pin10 7dbaf74dd6: a null host and a null
// texture entry answer `Vector3.Zero`, `ALL_SIDES` reads face zero and a face
// past the side count answers `Vector3.Zero`, else the face's OffsetU and
// OffsetV with a zero Z. The marker's `i` is the face. The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame.rs reads the
// stored entry's face through the same effective-face rule `llGetColor` uses.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, pure_int, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50005 name=GET_TEXTURE_OFFSET args=i result=vector lsl=GetTextureOffset cfn=ll_get_texture_offset tables=ll scene=read

int ll_get_texture_offset(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    int result = scene_invoke(L, FERROAN_SCENE_GET_TEXTURE_OFFSET, args);
    return result;
}