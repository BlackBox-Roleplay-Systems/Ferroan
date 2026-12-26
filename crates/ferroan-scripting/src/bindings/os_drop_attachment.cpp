// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osDropAttachment (Q512, P4.G14.2): no arguments and no answer. The pin
// declares it at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 636 and runs the
// body at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13369-13377 at Pin10
// 7dbaf74dd6:
//
//     OsslCheck(TlModerate, "osDropAttachment");
//     if (((OsslItem?.PermsMask ?? 0) & PERMISSION_ATTACH) == 0)
//     { ShoutError("Cannot drop attachment. Permissions not granted."); return; }
//     if (m_host?.ParentGroup == null || !m_host.ParentGroup.IsAttachment) return;
//     IAttachmentsModule attachMod = World?.RequestModuleInterface<IAttachmentsModule>();
//     ScenePresence sp = World?.GetScenePresence(m_host.ParentGroup.OwnerID);
//     if (attachMod != null && sp != null)
//         attachMod.DetachSingleAttachmentToGround(sp, m_host.ParentGroup.LocalId);
//
// This is one of the two of the row's nine that reads a permission. The other
// seven never do: `osForceDropAttachment` is this body with the check cut, and
// the mask the check reads is `OsslItem.PermsMask`, the calling script item's
// own grant, with the pin's `?? 0` making a null item answer no permission and
// hear the shout. So the check runs before the `IsAttachment` test and before
// any presence is read, and a rezzed drive whose row carries no attach bit
// hears it whether or not the object is worn.
//
// The shout is the plain `ShoutError` (658-663), so it goes on DEBUG_CHANNEL
// under the `Script error: ` prefix and pauses the script nothing: the 15 ms
// the `ScriptShoutError` wrappers add (269-273) is not this body's. The
// handler answers it as a delayed answer carrying the shout and a zero sleep,
// the shape Q478's attach forms use for their own plain shout, and the script
// goes on.
//
// Past the check the body is `osForceDropAttachment`'s exactly: the wearer is
// the part's owner and not the caller, an owner who has left the region answers
// the pin's silence, and an object worn by someone else reaches the door's
// `so.AttachedAvatar != sp.UUID` refusal (`AttachmentsModule.cs` 839). It
// lands 2.5 metres along the wearer's own +X axis from where the wearer
// stands, unrotated, by the no-position form's arithmetic (818-824). The
// handler rides Q571d's `detach_single_attachment_to_ground` door and writes
// no second way to detach.
//
// The marker takes the generated master-switch test in front, as every `ossl`
// scene marker does; the `Moderate` threat test and the shipped
// `Allow_osDropAttachment` estate-token refusal ride with the handler, and the
// permission check above rides after both.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=51204 name=DROP_ATTACHMENT args= result=void lsl=osDropAttachment cfn=os_drop_attachment tables=ossl scene=write

int os_drop_attachment(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_DROP_ATTACHMENT, args);
}