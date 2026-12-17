// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetPos (Q497, the G12 Position and rotation row's write): one vector
// argument, no answer. The pin's body (LSLSystemAPI.cs 1988-1993 at Pin10
// 7dbaf74dd6) returns on the null host, runs SetPrimLocalPos (7583-7600) and
// then ScriptSleep(200). SetPrimLocalPos is the helper PRIM_POSITION uses: an
// unattached root takes a region position, capped to 10 m from where it is;
// an attachment's root its offset from the attach point, capped to 3.5 m; a
// child its offset from the root, capped to 256 m (54 m on an attachment); a
// longer move stops at the cap along the same line. The root moves the object
// (UpdateGroupPosition, whose AbsolutePosition setter crosses an object whose
// position leaves the region); a child takes the vector as its offset
// (UpdateOffSet). The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs those rules through the
// stored scene's own change path, and the move reaches the viewers with the
// frame's next offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=49706 name=SET_POS args=v result=void lsl=SetPos cfn=ll_set_pos tables=ll scene=write

int ll_set_pos(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_POS, args);
}