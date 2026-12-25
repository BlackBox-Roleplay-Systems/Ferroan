// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llReplaceEnvironment (Q462, P4.G7.10 "Get, set and replace the
// environment"): one vector argument, one string argument and three integer
// arguments, an integer answer. The pin's body is `LSLSystemAPI.cs`
// 20957-21001 at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a. It asks
// `World?.RequestModuleInterface<IEnvironmentModule>()` and answers -1 with
// no module (20960-20961), then gates on the same call `llSetEnvironment`
// gates on — `CanEditParcelProperties(m_host.OwnerID,
// World.LandChannel.GetLandObject(m_host.AbsolutePosition.X,
// m_host.AbsolutePosition.Y), 0, false)` (20963-20964) — shouting
// "llReplaceEnvironment: insufficient permissions" and answering -1 on a
// refusal (20966-20967). It takes `envModule.GetRegionEnvironment()` and
// answers -1 on null (20970-20971), then applies two fields and nothing
// else: `if (day_length > 0) env.DayLength = Math.Clamp(day_length, 14400,
// 604800)` (20975-20979) and `if (day_offset != -1) env.DayOffset =
// day_offset` (20980-20984), either of which sets `changed`. A change stores
// the environment and refreshes the light share (20986-20990); a non-empty
// `environment` is logged and no further, "[PhloxAPI]: llReplaceEnvironment:
// EEP asset '{0}' load not yet implemented, day_length/offset applied"
// (20995-20998), under the comment at 20992-20994 that "Full asset loading
// is not implemented yet". The answer is `ENV_OK`, 1, on every path that
// reached the end (21000, `SlConst.cs` 80).
//
// Two of the five arguments are read by nothing: `pos` and `track` appear in
// no statement of the body, which is why the gate reads the host's absolute
// position and not `pos`. The row's oracle clause "an asset that is not a
// setting" has no arm here — the pin's asset test is `llReplaceAgentEnvironment`'s
// (`LSLSystemAPI.cs` 21087-21088, Q463's) and not this call's — and
// docs/found/Q462.md records that rather than an invented fetch.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_text, scene_int, scene_invoke and the FERROAN_SCENE_* enum sit
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared
// file lists this binding, and a scene binding's row edits no shared Rust
// file at all: the answer is the frame's handler. Slots are counted per kind
// and not per argument, as get_object_details.cpp records: the three integers
// take slots 0, 1 and 2 of the block's five.

// ferroan-binding id=46202 name=REPLACE_ENVIRONMENT args=vsiii result=int lsl=ReplaceEnvironment cfn=ll_replace_environment tables=ll scene=write

int ll_replace_environment(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    scene_text(L, 2, args, 0);
    scene_int(L, 3, args, 0);
    scene_int(L, 4, args, 1);
    scene_int(L, 5, args, 2);
    return scene_invoke(L, FERROAN_SCENE_REPLACE_ENVIRONMENT, args);
}