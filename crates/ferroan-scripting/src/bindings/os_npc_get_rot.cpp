// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osNpcGetRot (Q528, P4.G17.3): a key and a rotation, the NPC's world
// rotation. The pin's body is `Quaternion osNpcGetRot(string npc)`
// (`ISystemAPI.cs` 547 at Pin10 7dbaf74dd6) over `LSLSystemAPI.cs`
// 14445-14450: the same `OsslCheck(ThreatLevel.High, "osNpcGetRot")` gate, the
// same `NpcMgr()`, `NpcKey` and `mgr.CheckPermission(id, m_host.OwnerID)`
// chain as `osNpcGetPos`, any of them false answering `Quaternion.Identity`;
// otherwise the body reads
// `World.GetScenePresence(id)?.GetWorldRotation() ?? Quaternion.Identity`.
//
// `GetWorldRotation` (`ScenePresence.cs` 1062-1073) is the presence's own
// rotation except while it is seated on a part, where it is the part's world
// rotation times the local one. The read is the pose's rotation on both sides
// of that split: the frame stores the seat's world rotation in the pose
// (`frame.rs`'s `Presence.rotation`, the field the viewer's agent update
// carries as its body rotation, `ScenePresence.cs` 5227), and a seated NPC's
// pose is written by the sit door as the world rotation (Q629, P5.42).
//
// The compiler table declares the parameter `key` (`ossl-builtins.txt` 218)
// and the result `rotation`, so the key crosses as `osNpcGetPos`'s does and
// the answer is the frame's four floats. The frame thread answers this call
// (D39): the handler in
// crates/ferroan-scene/src/frame/scene_npc_movement.rs runs those rules.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=52803 name=NPC_GET_ROT args=k result=rotation lsl=osNpcGetRot cfn=os_npc_get_rot tables=ossl scene=read

int os_npc_get_rot(lua_State *L) {
    FerroanSceneArgs args{};
    size_t npc_len = 0;
    char npc_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &npc_len, npc_text, sizeof(npc_text));
    args.text_len[0] = npc_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_NPC_GET_ROT, args);
}
