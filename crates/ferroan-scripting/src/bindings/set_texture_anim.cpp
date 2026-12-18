// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetTextureAnim (Q500, the P4.G12.6 Textures row): the animation mode, face
// and two sizes and the three timing floats, no answer. The engine declares it
// `void llSetTextureAnim( integer mode, integer face, integer sizex, integer
// sizey, float start, float length, float rate )` (builtins.txt 464 at the
// pinned SLua) and the pin's body is `LSLSystemAPI.cs` 9653-9656 at Pin10
// 7dbaf74dd6: `SetPrimTextureAnim(m_host, mode, face, sizex, sizey, start,
// length, rate)` (7532-7548) over the script's own prim — no link selection and
// no sleep, the sibling `llSetLinkTextureAnim` (Q432d's worked example, id
// 43202) runs over a selection. The marker's four integers and three floats are
// the LSL argument order; the three floats are the scene block's cap Q432d
// widened it to. The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs builds the pin's
// `AddTextureAnimation` bytes (`SceneObjectPart.cs` 2186-2207) for the part and
// stores them through its own `TextureAnimation` column.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, pure_int, scene_float, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50008 name=SET_TEXTURE_ANIM args=iiiifff result=void lsl=SetTextureAnim cfn=ll_set_texture_anim tables=ll scene=write

int ll_set_texture_anim(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.ints[2] = pure_int(L, 3);
    args.ints[3] = pure_int(L, 4);
    args.int_count = 4;
    args.floats[0] = scene_float(L, 5);
    args.floats[1] = scene_float(L, 6);
    args.floats[2] = scene_float(L, 7);
    args.float_count = 3;
    int result = scene_invoke(L, FERROAN_SCENE_SET_TEXTURE_ANIM, args);
    return result;
}