// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceDropAttachment (Q512, P4.G14.2): no arguments and no answer. The pin
// declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 606 and runs the
// body at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13027-13034 at Pin10
// 7dbaf74dd6:
//
//     OsslCheck(TlHigh, "osForceDropAttachment");
//     if (m_host?.ParentGroup == null || !m_host.ParentGroup.IsAttachment) return;
//     IAttachmentsModule attachMod = World?.RequestModuleInterface<IAttachmentsModule>();
//     ScenePresence sp = World?.GetScenePresence(m_host.ParentGroup.OwnerID);
//     if (attachMod != null && sp != null)
//         attachMod.DetachSingleAttachmentToGround(sp, m_host.ParentGroup.LocalId);
//
// It reads no permission, unlike the `osDropAttachment` form below, and the
// presence it hands the door is `m_host.ParentGroup.OwnerID` — the part's
// owner — and not the wearer. That is the shape of the whole family and the
// handler keeps it: an object whose owner has left the region does not drop,
// and an object worn by someone other than its owner reaches the door with the
// owner's presence, where the door's own `so.AttachedAvatar != sp.UUID`
// refusal (`AttachmentsModule.cs` 839) stops it. Both answer here with the
// pin's silence and change nothing.
//
// Where the object lands is the no-position form's own arithmetic
// (`AttachmentsModule.cs` 818-824): `new Vector3(2.5f, 0f, 0f)` scaled by the
// presence's rotation and added to its absolute position, handed to the
// positioned form with `Quaternion.Identity`. So it lands 2.5 metres along the
// wearer's own +X axis from where the wearer stands, and unrotated. The
// handler rides Q571d's `detach_single_attachment_to_ground` door, which runs
// that offset from the presence's pose itself, and writes no second way to
// detach. The positioned form's own refusals — the null group, the wearer
// mismatch and the temp attachment's zero `FromItemID` — are the door's, and
// the tail's writes (`LastAttachPoint`, the appearance detach, the save queue,
// the position and rotation, the script-permission removal, the follow-camera
// clear, the inventory deletes and the `on_attach` trigger with a zero wearer)
// are the door's too.
//
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test and the shipped
// `Allow_osForceDropAttachment` estate-token refusal ride with the handler.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=51202 name=FORCE_DROP_ATTACHMENT args= result=void lsl=osForceDropAttachment cfn=os_force_drop_attachment tables=ossl scene=write

int os_force_drop_attachment(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_FORCE_DROP_ATTACHMENT, args);
}