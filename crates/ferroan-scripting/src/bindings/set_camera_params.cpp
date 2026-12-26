// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetCameraParams (Q480c, P4.G9.6c's first call): one list argument, no
// answer. The pin's body is `LSLSystemAPI.cs` 3637-3667 at Pin10
// 7dbaf74dd6. The gate is the script's own item's grant, and every refused
// leg returns with no shout: `GetInventorySelf` (527-555) answers the
// task-inventory row under `m_itemID` or null, a null item returns (3641),
// a mask without `PERMISSION_CONTROL_CAMERA` (2048, `SlConst.cs` 213)
// returns (3642), and the granter the scene does not hold or holds as a
// child agent returns (3643-3644). Only a granted call reaches the wire,
// and the whole of it after the gate is the parameter walk and one send
// (3646-3666): the flat `[type, value, ...]` list becomes a
// `SortedDictionary<int, float>` and the granter's viewer gets one
// `SetFollowCamProperties` for the object's root UUID. The walk keeps the
// pin's code-9 mix-up — 3654 treats 9 as a vector rule where 9 is
// `CAMERA_BEHINDNESS_LAG` (`DefaultConstants.cs` 648) and 1, the real
// `CAMERA_FOCUS_OFFSET` (640), is not one — which this row reproduces and
// records rather than repairs, the divergence being visible to a viewer.
//
// The frame thread answers and sends this call (D39: it owns the scene
// state, and the script thread blocks for the answer while the frame
// answers its own request loop): the handler in
// `crates/ferroan-scene/src/frame/scene_camera_params.rs` runs the gate,
// the walk and the bound, and the packet reaches the granter's own circuit
// through the frame's single-viewer send.
//
// The list rides the per-call arena registry Q505 settled (D181's Notes,
// and the walk Q432c shipped ahead of its first runtime test): the
// trampoline's arena is the registered heap `SceneArena` — drained before
// every raise the shim controls and cleared at this entry, freed on the
// success path below. The walk's own bounds (`script.scene-list-bytes`,
// `script.scene-list-depth`) are the boundary's, not this row's; the
// parameter count the walk builds is bounded in the handler.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_list,
// SceneArena, scene_arena_new, scene_arena_drain, scene_arena_free and
// scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding, and a scene binding's row edits no
// shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=48006 name=SET_CAMERA_PARAMS args=l result=void lsl=SetCameraParams cfn=ll_set_camera_params tables=ll scene=write

int ll_set_camera_params(lua_State *L) {
    // The registry's per-call clear (D181's Notes): a previous list call's
    // engine-reader raise may have left an arena for this entry to free.
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_list(L, 1, args, 0, *arena);
    int32_t status = scene_invoke(L, FERROAN_SCENE_SET_CAMERA_PARAMS, args);
    // The success path: the frame has answered and the Rust side has read the
    // block, so the arena goes now, and the count reads back to its baseline.
    scene_arena_free(arena);
    return status;
}
