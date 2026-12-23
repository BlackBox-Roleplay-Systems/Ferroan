// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetLinkCamera (Q480d, the P4.G9.6d part-camera write row): a link number,
// an eye offset and an at offset, no answer. The pin's body is the loop over
// `GetLinkParts(link)` calling `part.SetCameraEyeOffset(eye)` and then
// `part.SetCameraAtOffset(at)` for each selected part
// (LSLSystemAPI.cs 3681-3689 at Pin10 7dbaf74dd6), and both setters assign
// their field and nothing else (`SceneObjectPart.cs` 5504-5512): no group
// mark, no `ScheduleFullUpdate`, no `TriggerScriptChangedEvent` and no
// packet. `GetLinkParts` (7050-7079) is the one link-number resolver: a null
// host selects nothing, LINK_SET takes every part in link order,
// LINK_ALL_OTHERS every part but the script's own, LINK_ALL_CHILDREN every
// part but the root, LINK_THIS the script's own part, 0 and LINK_ROOT the
// root, and a positive number the part whose LinkNum it is while it is at
// most the group's prim count — so a number past the count selects nothing
// and changes nothing, and an unknown negative number selects nothing. The
// frame thread answers and applies this call (D39); the handler in
// crates/ferroan-scene/src/frame/scene_part_camera.rs resolves the owner and
// the link number against the stored scene and writes each selected part's
// two fields with no stamp and no offer.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=48010 name=SET_LINK_CAMERA args=ivv result=void lsl=SetLinkCamera cfn=ll_set_link_camera tables=ll scene=write

int ll_set_link_camera(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    scene_vector(L, 2, args, 0);
    scene_vector(L, 3, args, 1);
    return scene_invoke(L, FERROAN_SCENE_SET_LINK_CAMERA, args);
}