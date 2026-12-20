// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetRegionAgentCount (Q459, the P4.G7.7 region identity and flags row's
// read): no arguments, an integer answer. The pin's body is one expression,
// `World?.GetRootAgentCount() ?? 0` (LSLSystemAPI.cs 1862 at Pin10
// 7dbaf74dd6), which reads `SceneGraph.m_numRootAgents` (SceneGraph.cs
// 862-866) — the avatars seated on root prims, child agents excluded. The
// frame thread answers this call (D39: it owns the scene state): the handler
// in crates/ferroan-scene/src/frame.rs counts the same set off the presences
// it holds, the count `live_stats` reports as `GetRootAgentCount`, and the
// zero for a region with nobody in it is the frame's, not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=45905 name=GET_REGION_AGENT_COUNT args= result=int lsl=GetRegionAgentCount cfn=ll_get_region_agent_count tables=ll scene=read

int ll_get_region_agent_count(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_AGENT_COUNT, args);
}