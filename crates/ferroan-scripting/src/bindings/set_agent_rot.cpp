// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetAgentRot (Q482, P4.G9.8): a rotation and a relative flag, no answer.
// The pin's body is `llSetAgentRot(Quaternion rot, int relative)`
// (LSLSystemAPI.cs 21144-21167 at Pin10 7dbaf74dd6): the script's own item
// gates the call on its `PERMISSION_TRIGGER_ANIMATION` bit (16, SlConst.cs
// 221) and shouts "llSetAgentRot: script does not have
// PERMISSION_TRIGGER_ANIMATION" on DEBUG_CHANNEL through `ShoutError` when
// the bit is missing; the agent is the item's `PermsGranter`, never the
// calling agent, and a zero granter, an absent presence and a child presence
// all return silently; `relative != 0` multiplies by `sp.Rotation * rot`
// (OpenMetaverse.Quaternion's `operator*`, whose identity short-circuit at
// `|W| > 0.999999f` and term order `crate::obb::quat_mul` reproduces bit for
// bit); the write is the presence's `Rotation` setter, whose
// `IsUsableRotation` (ScenePresence.cs 965 and 987-991) keeps the previous
// rotation for a product that is not finite or whose squared length is under
// 1e-6; and every call that reaches the granter ends with
// `SendTerseUpdateToAllClients` (ScenePresence.cs 4234-4245), which the pin
// runs even when the setter refused the value. The engine declares the name
// (builtins.txt 408, `void llSetAgentRot( rotation rot, integer flags )`),
// matching ISystemAPI.cs 1065 and the pin's compiler table Defaults.cs
// 4503-4509 (TableIndex 637). The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs that rule against the
// stored part and the presence. The pin's ShoutError does have a counterpart
// the bridge can carry - `SceneAnswer::ValueDelayed`'s shout field, which the
// notecard and inventory handlers fill - but the pin tests the mask before
// the granter while Ferroan's grant resolution collapses the null item and
// the zero granter ahead of the mask test, so the handler answers that
// refusal silently rather than half-way (docs/found/Q482.md records it).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_rotation, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=48200 name=SET_AGENT_ROT args=ri result=void lsl=SetAgentRot cfn=ll_set_agent_rot tables=ll scene=write

int ll_set_agent_rot(lua_State *L) {
    FerroanSceneArgs args{};
    scene_rotation(L, 1, args, 0);
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_AGENT_ROT, args);
}