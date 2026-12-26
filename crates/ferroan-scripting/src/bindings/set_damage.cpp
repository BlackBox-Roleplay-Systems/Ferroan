// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetDamage (Q474, P4.G8.11): one float, no answer — the host's collision
// damage. The pin's body is `llSetDamage(float damage)` (LSLSystemAPI.cs
// 6696-6700 at Pin10 7dbaf74dd6): a null host returns with nothing run, then
// `PrimSetDamage` (6708-6714) clamps to [0, 100] and stores the product on
// the group's `Damage` — the root part's `m_damage` (`SceneObjectPart.cs`
// 359, default -1.0 for "none"), which the scene's collision damage reads and
// the serializer never writes, so the value lives for the session only. The
// floor of 0 is the clamp's, below which the scene keeps -1: the field cannot
// heal an object through this call. Both engines declare the float
// (`ISystemAPI.cs` 196, the pin's Phlox compiler table `Defaults.cs`
// 1126-1132 TableIndex 157, the pinned engine's `builtins.txt` 419), so the
// argument is the LSL float the scene's float reader narrows. The frame thread
// answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_damage_health.rs resolves the calling
// part to its group's root and clamps the value onto the stored part, the
// field Q572 left without a script-side writer.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_float,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47400 name=SET_DAMAGE args=f result=void lsl=SetDamage cfn=ll_set_damage tables=ll scene=write

int ll_set_damage(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_DAMAGE, args);
}