// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osNpcSetRot (Q528, P4.G17.3): a key and a rotation, no answer. The pin's
// body is `void osNpcSetRot(string npc, Quaternion rotation)`
// (`ISystemAPI.cs` 548 at Pin10 7dbaf74dd6) over `LSLSystemAPI.cs`
// 14453-14458: the `OsslCheck(ThreatLevel.High, "osNpcSetRot")` gate, then
// `NpcMgr()` and `NpcKey(npc, out id)` (14324) — this body runs **no**
// `CheckPermission` of its own, unlike the two pose getters — and then
//
//     mgr.SetBotRotation(id, rotation, m_host.OwnerID);
//
// `SetBotRotation` (`BotManager.cs` 1397-1404) runs the gate the body omits:
// `GetBotWithPermission` (276-282), then `GetBotSP` (317-321, 1402) and
// `sp.Rotation = rotation` (1404). The presence's setter (`ScenePresence.cs`
// 958-982) assigns `m_bodyRot` at 968 before any physics write and keeps the
// previous rotation for a value that is not finite or too short to be a
// rotation (`IsUsableRotation`, 987-991 — all components finite and a squared
// length of at least 1e-6), silently. The rotation crosses through
// `scene_rotation` into the block's first rotation slot, inside the block's
// two-slot cap.
//
// The write is visible to `osNpcGetRot` inside the same script run:
// `GetWorldRotation` (`ScenePresence.cs` 1062-1073) returns `Rotation`
// verbatim while the presence is not seated, and no tick runs between the two
// calls. The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_npc_movement.rs runs those rules, and
// the stored rotation is the one the viewer's agent update carries. The marker
// takes the generated master-switch test in front, as every `ossl` scene
// marker does; the `High` threat test rides with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_rotation, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding.

// ferroan-binding id=52804 name=NPC_SET_ROT args=kr result=void lsl=osNpcSetRot cfn=os_npc_set_rot tables=ossl scene=write

int os_npc_set_rot(lua_State *L) {
    FerroanSceneArgs args{};
    size_t npc_len = 0;
    char npc_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &npc_len, npc_text, sizeof(npc_text));
    args.text_len[0] = npc_len;
    args.text_count = 1;
    scene_rotation(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_NPC_SET_ROT, args);
}
