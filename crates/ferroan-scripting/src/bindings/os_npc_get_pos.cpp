// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osNpcGetPos (Q528, P4.G17.3): a key and a vector, the NPC's world position.
// The pin's body is `Vector3 osNpcGetPos(string npc)`
// (`ISystemAPI.cs` 544 at Pin10 7dbaf74dd6) over `LSLSystemAPI.cs`
// 14423-14428: the `OsslCheck(ThreatLevel.High, "osNpcGetPos")` threat gate,
// then `NpcMgr()` (`World?.RequestModuleInterface<IBotManager>()`, 14323),
// then `NpcKey(npc, out id)` — `UUID.TryParse(npc, out id) && id.IsNotZero()`
// (14324), so the all-zeros key and any text that is not a UUID both answer
// here — then `mgr.CheckPermission(id, m_host.OwnerID)`, which is
// `BotManager.CheckPermission` (`BotManager.cs` 596-599) over
// `NPCModule.CheckPermissions` (`NPCModule.cs` 451-467 and 482-486). Any of
// those four answering false gives `Vector3.Zero`; otherwise the body reads
// `World.GetScenePresence(id)?.AbsolutePosition ?? Vector3.Zero`, the
// presence's own world position (`ScenePresence.cs` 784-823).
//
// The compiler table declares the parameter `key`
// (`ossl-builtins.txt` 215, from the pin's `Defaults.cs`), so a canonical UUID
// text crosses compressed and any other text crosses raw, and the scene key
// reader answers both as the text the frame's `UUID.TryParse` port reads — the
// same crossing `osSetSpeed` rides (`os_set_speed.cpp` 38-52). The key is
// bounded by the reader's own cap before the block copies it
// (`script.scene-key-bytes`).
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_npc_movement.rs runs those rules and
// reads the seat's pose. The marker takes the generated master-switch test in
// front, as every `ossl` scene marker does; the `High` threat test rides with
// the handler, which carries the calling part's owner as the pin's
// `m_host.OwnerID` reads.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=52800 name=NPC_GET_POS args=k result=vector lsl=osNpcGetPos cfn=os_npc_get_pos tables=ossl scene=read

int os_npc_get_pos(lua_State *L) {
    FerroanSceneArgs args{};
    size_t npc_len = 0;
    // The key rides the scene key reader into this trampoline's own buffer,
    // alive through the call: a key object answers its text — the compact
    // bytes formatted as the engine's key-to-string cast writes them, a
    // string or LSL-mode key as they are.
    char npc_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &npc_len, npc_text, sizeof(npc_text));
    args.text_len[0] = npc_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_NPC_GET_POS, args);
}
