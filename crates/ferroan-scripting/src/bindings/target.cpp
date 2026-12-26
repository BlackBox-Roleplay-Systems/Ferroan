// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llTarget (Q466, the P4.G8.3 targets row): a vector and a float, and the
// integer handle the registration answers. The pin's body
// (`LSLSystemAPI.cs` 11176-11182 at Pin10 `7dbaf74dd6`) answers -1 on the null
// host and otherwise runs `WhileOurs` over
// `SceneObjectGroup.RegisterTargetWaypoint` (6315-6347): the handle comes from
// `SceneBase.AllocateIntId` (`SceneBase.cs` 295-298, the counter's declared
// 720000 at 104, so the first handle a region answers is 720001), the
// tolerance is stored **squared** (6322, `tolerance * tolerance`) while the
// rotation kind stores its own raw (6270), the script's handle list holds at
// most eight entries shared between the two kinds and the oldest is evicted
// silently at the ninth (6327-6334), and the group joins the scene's
// `m_groupsWithTargets` walk (6336, `Scene.cs` 2048-2052).
//
// The frame thread answers and applies this call (D39): the handler in
// `crates/ferroan-scene/src/frame.rs` runs those rules over the stored
// scene's own registries, and the four events the check raises
// (`at_target` and `not_at_target`, the engine's `LSLEvent` 20 and 21) are
// posted from the frame's per-frame walk, the counterpart of
// `Scene.Update`'s `CheckAtTargets()` (`Scene.cs` 1832, 2060-2082).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated `ferroan_bindings.inc` includes it at the `register_pure` and
// `register_scene` site in `executor.cpp`, where `FerroanSceneArgs`,
// `scene_vector`, `scene_float` and `scene_invoke` sit above. `build.rs`
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46600 name=TARGET args=vf result=int lsl=Target cfn=ll_target tables=ll scene=write

int ll_target(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_TARGET, args);
}