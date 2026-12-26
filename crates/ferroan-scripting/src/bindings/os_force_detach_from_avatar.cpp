// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceDetachFromAvatar (Q512, P4.G14.2): no arguments and no answer. The
// pin declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 605 and runs
// the body at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13016-13024 at Pin10
// 7dbaf74dd6, whose own comment names it "llDetachFromAvatar without
// PERMISSION_ATTACH":
//
//     OsslCheck(TlHigh, "osForceDetachFromAvatar");
//     if (m_host?.ParentGroup == null || !m_host.ParentGroup.IsAttachment) return;
//     IAttachmentsModule attachMod = World?.RequestModuleInterface<IAttachmentsModule>();
//     ScenePresence sp = World?.GetScenePresence(m_host.ParentGroup.AttachedAvatar);
//     if (attachMod == null || sp == null) return;
//     attachMod.DetachSingleAttachmentToInv(sp, m_host.ParentGroup);
//
// Two things set it apart from the `llDetachFromAvatar` Q478 bound. It reads no
// permission, so a rezzed drive with no grant detaches where Q478's shout. And
// the presence it hands the door is the group's `AttachedAvatar` — the wearer —
// and not the part's owner or the caller, which is the difference between this
// and the two `osForceDropAttachment` forms below, and the reason the object
// goes back to the wearer's inventory rather than to the ground.
//
// Ferroan's group side carries no `AttachedAvatar` field (Q571a recorded the
// absence), so the handler reads the wearer off the presence-side attachment
// lists through the `wearer_of` stand-in Q478's detach leg already uses: a
// group no presence holds answers none, which is the pin's null presence and
// its silent return, and the pin's own `AttachedAvatar` naming a presence that
// has left answers the same. `IsAttachment` is the group-side registry test.
//
// The detach is Q571h's `DetachSingleAttachmentToInv` door
// (`AttachmentsModule.cs` 915-978), and the row writes no second way to
// detach. That door runs the wearer refusal and its warning of its own, and it
// takes the temp-attachment branch a group with a zero `FromItemID` answers:
// the scene object is deleted and nothing is written to the wearer's
// inventory, because a temp attachment did not come from it.
//
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `High` threat test and the shipped
// `Allow_osForceDetachFromAvatar = false` refusal ride with the handler. That
// line is one of the shipped configuration's two outright refusals, so under
// the shipped gate every caller hears
// "osForceDetachFromAvatar disabled in region configuration" and the script
// stops with it on the debug channel; the allowed sections of the recording
// carry the detach itself.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=51201 name=FORCE_DETACH_FROM_AVATAR args= result=void lsl=osForceDetachFromAvatar cfn=os_force_detach_from_avatar tables=ossl scene=write

int os_force_detach_from_avatar(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_FORCE_DETACH_FROM_AVATAR, args);
}