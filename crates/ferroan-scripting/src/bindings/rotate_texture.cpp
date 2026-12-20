// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRotateTexture (Q500, the P4.G12.6 Textures row): a float and a face, no
// answer. The engine declares it `void llRotateTexture( float angle, integer
// face )` (builtins.txt 393 at the pinned SLua) and the pin's body is
// `LSLSystemAPI.cs` 9587-9591 at Pin10 7dbaf74dd6: `RotateTexture(m_host, rot,
// face)` (7506-7529), which writes the face's Rotation in radians in
// `ScaleTexture`'s shape, then `ScriptSleep(200)`. The marker's `fi` is the LSL
// argument order. The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs the entry write and leaves
// the pin's pause.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, pure_int, scene_float, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50003 name=ROTATE_TEXTURE args=fi result=void lsl=RotateTexture cfn=ll_rotate_texture tables=ll scene=write

int ll_rotate_texture(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.float_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    int result = scene_invoke(L, FERROAN_SCENE_ROTATE_TEXTURE, args);
    return result;
}