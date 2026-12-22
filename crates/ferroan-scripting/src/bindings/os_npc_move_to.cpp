// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osNpcMoveTo (Q528, P4.G17.3): a key and a vector, no answer. The pin's body
// is `void osNpcMoveTo(string npc, Vector3 pos)` (`ISystemAPI.cs` 545 at Pin10
// 7dbaf74dd6) over `LSLSystemAPI.cs` 14431-14435: the
// `OsslCheck(ThreatLevel.High, "osNpcMoveTo")` gate, then
// `NpcMove(npc, pos, TravelMode.Fly)` with the comment "upstream: noFly false,
// land at target". `NpcMove` (14355-14359) is the one navigation door this
// row's two move calls share: `NpcMgr()`, then `NpcKey` (14324), then
//
//     mgr.SetBotNavigationPoints(id, new List<Vector3> { target },
//         new List<TravelMode> { mode }, new Dictionary<int, object>(),
//         m_host.OwnerID);
//
// — a one-point path, an empty options dictionary and the calling part's owner.
// `SetBotNavigationPoints` (`BotManager.cs` 620-647) runs its own gate,
// `GetBotWithPermission` (276-282), which is `GetBot` over the session's map
// and then `m_npcModule.CheckPermissions`; a record the session does not hold,
// an NPC the module does not hold and a caller the predicate refuses all answer
// here, and the pin's method records nothing for any of them. An admitted set
// stops all movement, stores the list and the mode, resets the index, resolves
// the two options at their defaults and sends the bot at its first node.
//
// This form takes no options, so its mode is always `Fly`: `noFly` false and
// `running` false at `MoveToNextNavPoint` (710-711, 730-740). The vector
// crosses through `scene_vector` into the block's first vector slot and is
// bounded by the block's own two-slot cap, which the marker's `v` is inside.
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_npc_movement.rs runs those rules, and
// the navigation set reaches the frame's own poll and move path from there.
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test rides with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_vector, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=52801 name=NPC_MOVE_TO args=kv result=void lsl=osNpcMoveTo cfn=os_npc_move_to tables=ossl scene=write

int os_npc_move_to(lua_State *L) {
    FerroanSceneArgs args{};
    size_t npc_len = 0;
    char npc_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &npc_len, npc_text, sizeof(npc_text));
    args.text_len[0] = npc_len;
    args.text_count = 1;
    scene_vector(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_NPC_MOVE_TO, args);
}
