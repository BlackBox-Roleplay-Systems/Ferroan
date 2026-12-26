// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetEnvironment (Q462, P4.G7.10 "Get, set and replace the environment"):
// one vector argument, one list argument, a list answer. The pin's body is
// `LSLSystemAPI.cs` 20807-20895 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a. It asks
// `World?.RequestModuleInterface<IEnvironmentModule>()` and answers an empty
// `LSLList` when the module is not there (20809-20810), computes
// `float altitude = pos.Z;` at 20813 and never reads it again, then walks
// `paramList` (20818) and switches on each element (20824) converted with
// `Convert.ToInt32` inside a `try`/`catch` that `continue`s on a failure
// (20820-20822). Nine `SlConst` parameters have an arm — `SKY_AMBIENT`,
// `SKY_CLOUDS`, `SKY_DOME`, `SKY_GAMMA`, `SKY_GLOW`, `SKY_MOON`,
// `SKY_STAR_BRIGHTNESS`, `SKY_SUN`, `SKY_TRACKS` (`SlConst.cs` 385-393) —
// and `ENV_DAY_LENGTH` (200) and `ENV_DAY_OFFSET` (201) reach the module's
// position forms `GetDayLength(pos)` and `GetDayOffset(pos)`
// (`EnvironmentModule.cs` 1099-1102, 1105-1108); the other seven answer
// literals the body carries itself, and `default` shouts
// "llGetEnvironment: unknown parameter " + param through `ShoutError`
// (`LSLSystemAPI.cs` 658, the debug-channel `HostSimChat`). The answer is
// the flat `LSLList` the arms fill. The frame thread answers and reads this
// call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_environment_calls.rs walks the
// parameters in the pin's order, reaches the module through Q803's door,
// `TerrainFrame::set_environment_module`, and holds no environment state of
// its own.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_list, scene_arena_new, scene_arena_free, scene_arena_drain,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler. The arena is this trampoline's and for this argument only: the
// list argument and the list answer are both built in it, as
// get_object_details.cpp's is for its `kl` pair.

// ferroan-binding id=46200 name=GET_ENVIRONMENT args=vl result=list lsl=GetEnvironment cfn=ll_get_environment tables=ll scene=read

int ll_get_environment(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_vector(L, 1, args, 0);
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_ENVIRONMENT, args);
    scene_arena_free(arena);
    return result;
}