// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetEnvironment (Q462, P4.G7.10 "Get, set and replace the environment"):
// one vector argument, one list argument, an integer answer. The pin's body
// is `LSLSystemAPI.cs` 20897-20955 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a. It asks
// `World?.RequestModuleInterface<IEnvironmentModule>()` and answers -1 with
// no module (20900-20901), then gates on `World.Permissions.CanEditParcel
// Properties(m_host.OwnerID, World.LandChannel.GetLandObject(m_host.
// AbsolutePosition.X, m_host.AbsolutePosition.Y), 0, false)` (20903-20904),
// shouting "llSetEnvironment: insufficient permissions" and answering -1 on
// a refusal (20906-20907) — note the position the gate reads is the **host's**
// absolute position and not the `pos` argument, which the body never reads.
// It then takes `envModule.GetRegionEnvironment()` and answers -1 on null
// (20910-20911), walks the list two elements at a time while
// `i < paramList.Length - 1` (20914), so an odd trailing element is never
// read, and writes only `ENV_DAY_LENGTH` (200) and `ENV_DAY_OFFSET` (201),
// the two `private const` at `LSLSystemAPI.cs` 20804-20805 and not in
// `SlConst.cs`: the day length inside `dayLen >= 14400 && dayLen <=
// 604800` (20926-20930) and the day offset unconditionally (20937-20939),
// each conversion inside its own `try`/`catch { }` (20923-20932, 20935-20941)
// and the key inside another (20917-20918). Every other parameter shouts
// "llSetEnvironment: parameter " + param + " not yet supported for setting"
// (20943-20945) and changes nothing. A change stores the environment and
// refreshes the light share (20949-20953); the answer is `ENV_OK`, 1, on
// every path that reached the end (20954, `SlConst.cs` 80).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_list, scene_arena_new, scene_arena_free, scene_arena_drain,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler. The arena is this trampoline's and for this argument only.

// ferroan-binding id=46201 name=SET_ENVIRONMENT args=vl result=int lsl=SetEnvironment cfn=ll_set_environment tables=ll scene=write

int ll_set_environment(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_vector(L, 1, args, 0);
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_SET_ENVIRONMENT, args);
    scene_arena_free(arena);
    return result;
}