// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osNpcStopMoveToTarget (Q528, P4.G17.3): a key, no answer. The pin's body is
// `void osNpcStopMoveToTarget(string npc)` (`ISystemAPI.cs` 549 at Pin10
// 7dbaf74dd6) over `LSLSystemAPI.cs` 14461-14466: the
// `OsslCheck(ThreatLevel.High, "osNpcStopMoveToTarget")` gate, then `NpcMgr()`
// and `NpcKey(npc, out id)` (14324) — again no `CheckPermission` of the body's
// own — and then
//
//     mgr.StopMovement(id, m_host.OwnerID);
//
// `StopMovement` (`BotManager.cs` 1263-1268) is the permission gate over
// `StopAllMovement` (329-343): `GetBotWithPermission` (276-282), then the
// clears — the follow state, the waypoint list and its index, the in-flight and
// waiting flags, the follow-indefinitely flag and `IsWandering` — and the
// module's `StopMoveToTarget` (`NPCModule.cs` 274-292) under them, which
// zeroes the presence's velocity and runs `ResetMoveToTarget`
// (`ScenePresence.cs` 3311-3328). The pause flag is not among the clears, so a
// paused NPC stays paused (Q635). A seated NPC is not refused: the pin stops a
// seated NPC's move the same way.
//
// The name says "move to target" and the body stops the whole navigation, not
// only a move: the recording's stop section reads the waypoint list back to
// show the difference, and docs/found/Q528.md records it.
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_npc_movement.rs runs those rules. The
// marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test rides with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=52805 name=NPC_STOP_MOVE_TO_TARGET args=k result=void lsl=osNpcStopMoveToTarget cfn=os_npc_stop_move_to_target tables=ossl scene=write

int os_npc_stop_move_to_target(lua_State *L) {
    FerroanSceneArgs args{};
    size_t npc_len = 0;
    char npc_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &npc_len, npc_text, sizeof(npc_text));
    args.text_len[0] = npc_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_NPC_STOP_MOVE_TO_TARGET, args);
}
