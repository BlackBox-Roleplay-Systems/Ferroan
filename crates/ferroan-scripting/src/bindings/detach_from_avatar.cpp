// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetachFromAvatar (Q478, P4.G9.4): no arguments, no answer. The pin's body
// is `llDetachFromAvatar()` (LSLSystemAPI.cs 4012-4030 at Pin10
// 7dbaf74dd6): a null part answers, a group that is not an attachment answers
// silently (4015), then `GetInventorySelf` (527-555) answers null, then the
// item's PERMISSION_ATTACH mask bit gates with a ShoutError (4018-4022), then
// a granter that is not the part's owner answers silently (4023-4024, the SL
// and Halcyon rule the pin's comment carries: the permission must be the
// owner's), then the attachment module answers null, then the wearer —
// `World.GetScenePresence(m_host.ParentGroup.AttachedAvatar)`, and a null
// wearer answers (4027-4028) with **no child-agent test**, unlike the attach
// side's — and the call ends at
// `attachMod.DetachSingleAttachmentToInv(sp, m_host.ParentGroup)` (4029).
//
// That last call is lane X's Q571h, landed and brought in by this row's
// merge: the inventory form of the detach — the worn list's lift, the
// group-side mark, the ground rez and the inventory row move — and this row
// adds no second way to detach. The frame handler in
// crates/ferroan-scene/src/frame/scene_script_attach.rs runs the pin's gates
// in the pin's order, resolves the wearer through Q571a's stand-in for
// `AttachedAvatar` (the group side carries no wearer), and where the pin would
// have detached calls the landed form with the wearer and the group's root:
// the group leaves the wearer and the scene deletes it, and the answer stays
// the pin's void (docs/found/Q478.md). The frame thread answers this call
// (D39).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=47802 name=DETACH_FROM_AVATAR args= result=void lsl=DetachFromAvatar cfn=ll_detach_from_avatar tables=ll scene=write

int ll_detach_from_avatar(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_DETACH_FROM_AVATAR, args);
}
