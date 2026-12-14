// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetSimulatorHostname (Q459, the P4.G7.7 region identity and flags row's
// read): no arguments, a text answer. The pin's body is one expression,
// `World?.RegionInfo?.ExternalHostName ?? string.Empty` (LSLSystemAPI.cs 1882
// at Pin10 7dbaf74dd6), with the pin's own note that this is what Halcyon's
// `Scene.GetEnv "simulator_hostname"` answers. `ExternalHostName` is the
// region ini's `ExternalHostName` key (RegionInfo.cs 374-379), the host name
// without a scheme or port — not `ServerURI`, which the pin builds from it.
// The frame thread answers this call (D39: it owns the scene state): the
// handler in crates/ferroan-scene/src/frame.rs reads the name the region
// installed from its `RegionConfig.external_host`, and the empty-text answer
// for a region that installed none is the frame's, not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=45903 name=GET_SIMULATOR_HOSTNAME args= result=text lsl=GetSimulatorHostname cfn=ll_get_simulator_hostname tables=ll scene=read

int ll_get_simulator_hostname(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_SIMULATOR_HOSTNAME, args);
}