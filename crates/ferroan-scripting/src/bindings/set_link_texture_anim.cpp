// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetLinkTextureAnim (Q432d need 1's worked example, Q500's texture-
// animation row): a link, the animation mode and face, the two sizes and
// the three timing floats — eight arguments, five of them integers, the
// shape that overflowed the four-integer scene grammar before Q432d widened
// it. The pin's body is `LSLSystemAPI.cs` 9647-9652 at Pin10 7dbaf74dd6:
// `SetPrimTextureAnim` (7532-7548) over `GetLinkParts(link)` — the mode and
// face become the pin's `Primitive.TextureAnimation`, `ALL_SIDES` a 255
// face, the sizes unsigned, and `AddTextureAnimation`
// (`SceneObjectPart.cs` 2186-2207) writes the 16 bytes: the flag, face and
// two size bytes, then Start, Length and Rate as little-endian floats, or
// the empty bytes when the mode is `ANIM_OFF`. The part takes a full update
// and the group a `HasGroupChanged` per prim written. The frame thread
// answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs builds the pin's bytes per part of the
// selection and stores them through the part's own `TextureAnimation`
// column.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, pure_int, scene_float and
// scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=43202 name=SET_LINK_TEXTURE_ANIM args=iiiiifff result=void lsl=SetLinkTextureAnim cfn=ll_set_link_texture_anim tables=ll scene=write

int ll_set_link_texture_anim(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.ints[2] = pure_int(L, 3);
    args.ints[3] = pure_int(L, 4);
    args.ints[4] = pure_int(L, 5);
    args.int_count = 5;
    args.floats[0] = scene_float(L, 6);
    args.floats[1] = scene_float(L, 7);
    args.floats[2] = scene_float(L, 8);
    args.float_count = 3;
    int result = scene_invoke(L, FERROAN_SCENE_SET_LINK_TEXTURE_ANIM, args);
    return result;
}