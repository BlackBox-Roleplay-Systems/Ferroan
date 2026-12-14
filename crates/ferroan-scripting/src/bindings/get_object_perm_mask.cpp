// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetObjectPermMask (Q496, the G12.2 object-details row's read): an
// integer mask index, an integer answer. The pin's body is
// `LSLSystemAPI.cs` 11618-11631 at Pin10 7dbaf74dd6: the null host answers
// 0, index 0..4 answers the *calling part's* BaseMask, OwnerMask, GroupMask,
// EveryoneMask and NextOwnerMask as an int, and any other index answers 0.
// Those are the part's own five fields (`SceneObjectPart.cs`, the same five
// `object_properties.rs` folds for the wire, which sends the root's), not an
// aggregate — a child part answers the child's. The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame.rs reads
// the stored part the script belongs to.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=49602 name=GET_OBJECT_PERM_MASK args=i result=int lsl=GetObjectPermMask cfn=ll_get_object_perm_mask tables=ll scene=read

int ll_get_object_perm_mask(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_OBJECT_PERM_MASK, args);
}