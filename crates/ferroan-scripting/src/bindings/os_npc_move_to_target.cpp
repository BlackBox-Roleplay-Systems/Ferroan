// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osNpcMoveToTarget (Q528, P4.G17.3): a key, a vector and an integer, no
// answer. The pin's body is `void osNpcMoveToTarget(string npc, Vector3
// target, int options)` (`ISystemAPI.cs` 546 at Pin10 7dbaf74dd6) over
// `LSLSystemAPI.cs` 14438-14442: the
// `OsslCheck(ThreatLevel.High, "osNpcMoveToTarget")` gate, then the same
// `NpcMove` door `osNpcMoveTo` rides (14355-14359) with the mode the options
// integer picks —
//
//     NpcMove(npc, target, (options & OS_NPC_RUNNING) != 0 ? TravelMode.Run
//         : (options & OS_NPC_NO_FLY) != 0 ? TravelMode.Walk : TravelMode.Fly);
//
// The two flags are the Phlox layer's own constants at 14322,
// `OS_NPC_NO_FLY = 1` and `OS_NPC_RUNNING = 4`, which match
// `ScriptBaseClass.OS_NPC_NO_FLY` and `OS_NPC_RUNNING`
// (`LSL_Constants.cs` 924 and 926); the test order is running first, so an
// options integer carrying both bits runs. The mode then resolves at
// `MoveToNextNavPoint` (`BotManager.cs` 710-711) to `noFly` true and
// `running` true for `Run`, `noFly` true and `running` false for `Walk`, and
// both false for `Fly`.
//
// The YEngine sibling (`OSSL_Api.cs` 3157-3177) is not this row's reference:
// it calls `INPCModule.MoveToTarget` directly with the three flags and never
// reaches the navigation door, so its options carry no mode at all. D124 makes
// Phlox the reference for script results; docs/found/Q528.md records the
// divergence.
//
// The integer crosses through the block's first integer slot. The frame thread
// answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_npc_movement.rs runs those rules. The
// marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test rides with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_vector, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=52802 name=NPC_MOVE_TO_TARGET args=kvi result=void lsl=osNpcMoveToTarget cfn=os_npc_move_to_target tables=ossl scene=write

int os_npc_move_to_target(lua_State *L) {
    FerroanSceneArgs args{};
    size_t npc_len = 0;
    char npc_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &npc_len, npc_text, sizeof(npc_text));
    args.text_len[0] = npc_len;
    args.text_count = 1;
    scene_vector(L, 2, args, 0);
    scene_int(L, 3, args, 0);
    return scene_invoke(L, FERROAN_SCENE_NPC_MOVE_TO_TARGET, args);
}
