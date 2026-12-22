// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetTexture (Q500, the P4.G12.6 Textures row): a face, a text answer. The
// engine declares it `string llGetTexture( integer face )` (builtins.txt 217 at
// the pinned SLua) and the pin's body is `LSLSystemAPI.cs` 9528-9541 at Pin10
// 7dbaf74dd6: a null host and a null texture entry answer `UUID.Zero`,
// `ALL_SIDES` reads face zero and a face past the side count leaves the pin's
// `UUID.Zero`, then `ConditionalTextureNameOrUUID` (9552-9562) answers the
// asset's inventory name, its key on a full-perm object, or `NULL_KEY`. The
// parameter type is String on the pin's side too, so the answer is the `text`
// the signature carries and not a `key`: the name case is a bare string the
// engine's uuid values do not concatenate with. The marker's `i` is the face.
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored entry's face and runs the
// pin's name-or-key rule over the part's inventory and owner mask.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, pure_int, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50004 name=GET_TEXTURE args=i result=text lsl=GetTexture cfn=ll_get_texture tables=ll scene=read

int ll_get_texture(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    int result = scene_invoke(L, FERROAN_SCENE_GET_TEXTURE, args);
    return result;
}