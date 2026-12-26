// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAgentRot (Q482, P4.G9.8): no argument, a rotation answer. The pin's
// body is `llGetAgentRot()` (LSLSystemAPI.cs 22314-22325 at Pin10
// 7dbaf74dd6): the granter is the script's own item's `PermsGranter`, never
// the calling agent, and every refusal — a null item, a zero granter, an
// absent presence and a child presence — answers `Quaternion.Identity`; the
// answer is the presence's `Rotation` exactly as the setter stored it, with
// no normalization and no permission bit read. The name is declared in the
// pin's compiler table (ISystemAPI.cs 1103, Defaults.cs 4688-4694,
// TableIndex 663, `ReturnType = VarType.Rotation`) and not in the pinned
// engine's builtins.txt, so this row appends the declaration to
// slua-patch/ll-builtins.txt under D167's mechanism; the answer crosses back
// as the engine's quaternion userdata, whose four components are floats.
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_agent_rot.rs reads the granter's pose.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=48201 name=GET_AGENT_ROT args= result=rotation lsl=GetAgentRot cfn=ll_get_agent_rot tables=ll scene=read

int ll_get_agent_rot(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_AGENT_ROT, args);
}