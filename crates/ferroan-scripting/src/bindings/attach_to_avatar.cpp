// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llAttachToAvatar (Q478, P4.G9.4): one integer attachment point, no answer.
// The pin's body is `llAttachToAvatar(int attach_point)`
// (LSLSystemAPI.cs 3912-3933 at Pin10 7dbaf74dd6): a null part answers, then
// `GetInventorySelf` (527-555, the calling part's own task inventory, the one
// item of type LSLText) answers null, then the item's PERMISSION_ATTACH mask
// bit (SlConst.PERMISSION_ATTACH, 32) gates with a ShoutError, then a granter
// that is not the part's owner answers silently (3922-3923, the YEngine rule
// the pin's comment carries: only the object's owner can be attached to), then
// an already-attached group answers silently (3924-3925, the SL wiki's "If the
// object is already attached the function fails silently"), then the
// attachment module and the wearer — `World.GetScenePresence(item.PermsGranter)`,
// null or a child agent answering (3926-3929) — and the call ends at
// `AttachObject(sp, m_host.ParentGroup, (uint)attach_point, false, true, true,
// GetScriptExperienceId())` (3932), whose answer the pin ignores: silent
// false, addToInventory true, append true (3930-3931: a point can hold more
// than one attachment, and nothing already worn there is knocked off).
//
// The attach door is Q571c's and this row adds no second one: the frame
// handler in crates/ferroan-scene/src/frame/scene_script_attach.rs resolves
// the wearer and the group root and calls `Scene::attach_object`
// (scene_attachments.rs), the door the client's own attach packet rides, whose
// `attach_object_internal` fires the pin's `TriggerOnAttach`
// (AttachmentsModule.cs 743) on success — the `attach` event
// PhloxEngine.OnAttach (PhloxEngine.cs 1315-1323) posts to the worn group's
// scripts with the wearer's key, which is this row's attach event channel. The
// frame thread answers this call (D39): the handler runs the pin's gates in
// the pin's order and the attachment module's door runs the seat.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47800 name=ATTACH_TO_AVATAR args=i result=void lsl=AttachToAvatar cfn=ll_attach_to_avatar tables=ll scene=write

int ll_attach_to_avatar(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_ATTACH_TO_AVATAR, args);
}
