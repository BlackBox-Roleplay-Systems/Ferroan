// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceAttachToAvatar (Q512, P4.G14.2): an integer attach point and no
// answer. The pin declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs`
// 601 (`void osForceAttachToAvatar(int attachmentPoint)`) and runs the body at
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 12954-12963 at Pin10
// 7dbaf74dd6, whose own comment names it "llAttachToAvatar without
// PERMISSION_ATTACH, onto the owner":
//
//     OsslCheck(TlHigh, "osForceAttachToAvatar");
//     if (m_host?.ParentGroup == null) return;
//     IAttachmentsModule attachMod = World?.RequestModuleInterface<IAttachmentsModule>();
//     ScenePresence sp = World?.GetScenePresence(m_host.OwnerID);
//     if (attachMod == null || sp == null || sp.IsChildAgent) return;
//     if (m_host.ParentGroup.IsAttachment) return;   // as llAttachToAvatar: already attached fails silently
//     attachMod.AttachObject(sp, m_host.ParentGroup, (uint)attachmentPoint,
//         false, true, true, GetScriptExperienceId());   // appends
//
// Four things set it apart from the `llAttachToAvatar` Q478 bound, and the
// handler keeps all four apart. It reads no permission: the script item's mask
// is never consulted, so a rezzed drive with no grant attaches where Q478's
// shout. The wearer is `m_host.OwnerID`, the part's owner, and not the caller —
// a script in someone else's prim wears the owner, which is the "onto the
// owner" its comment states. The order runs the wearer's presence and the
// child-agent test before the `IsAttachment` test, the reverse of Q478's, so a
// child agent wearing an object that is already worn answers at the child
// test. And `GetScriptExperienceId()` rides the last argument; the group side
// carries no experience id to read, as `docs/found/Q478.md` records, so the
// door takes none and the pin's argument has no counterpart.
//
// The attach itself is Q571c's `AttachmentsModule.AttachObject` door
// (`AttachmentsModule.cs` 594-601) with this call site's three constants —
// `silent` false, `addToInventory` true and `append` true — and the row writes
// no second way to attach. The point crosses through `scene_int` into the
// block's first integer slot, inside the block's five-slot cap that the
// marker's single `i` is well within, and narrows into the door's `u8` where
// the pin casts to `uint`: the door's own `&= 0x7f` keeps the low seven bits
// ahead of the last-valid-point bound, and a `u8` truncation preserves bits
// 0-7, so 257 wears at Chest in both and 632 — 120 after the mask, past the
// bound as -1's 127 is — is refused in both.
//
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test and the shipped
// `Allow_osForceAttachToAvatar` estate-token refusal ride with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=51200 name=FORCE_ATTACH_TO_AVATAR args=i result=void lsl=osForceAttachToAvatar cfn=os_force_attach_to_avatar tables=ossl scene=write

int os_force_attach_to_avatar(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_FORCE_ATTACH_TO_AVATAR, args);
}