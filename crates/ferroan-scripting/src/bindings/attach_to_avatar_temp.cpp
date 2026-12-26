// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llAttachToAvatarTemp (Q478, P4.G9.4): one integer attachment point, no
// answer. The pin's body is `llAttachToAvatarTemp(int attachPoint)`
// (LSLSystemAPI.cs 3945-3969 at Pin10 7dbaf74dd6): a null part or parent group
// answers, then `GetInventorySelf` (527-555) answers null, then the item's
// PERMISSION_ATTACH mask bit gates with a ShoutError (3950-3954), then a
// deleted or already-attached group answers silently (3955-3956), then the
// attachment module and the wearer — `World.GetScenePresence(item.PermsGranter)`,
// null or a child agent answering (3957-3960) — and then the temp wearer's own
// leg (3962-3966): a wearer who is not the group's owner needs
// `GiveToTempWearer(grp, sp, item)` (3977-4010), and without it the call
// ScriptShoutErrors "llAttachToAvatarTemp: No permission to transfer" and
// answers. `GiveToTempWearer` hands the live object to its temp wearer the way
// the scene sells an object "Original": the transfer right on the effective
// owner perms gates it (3979), `SetOwner` moves the group (3981), the contents
// follow with next-owner perms and CHANGED_OWNER per part (3982-4000), the
// grant is reset (3992-3997 and `PermsChange`'s 4002) and the sale type and
// price reset (4004-4005), the click action left. Ferroan carries the method
// as `StoredScene::give_to_temp_wearer`
// (crates/ferroan-scene/src/stored_scene.rs): the handler reads the transfer
// right off the effective owner perms the way the buy path does, refuses with
// the pin's shout when the bit is missing, and on the success path commits
// the transfer, posts `Changed.OWNER` per part, offers the root's properties
// and full update, and falls through to the door. The call ends at
// `AttachObject(sp, grp, (uint)attachPoint, false, false, true,
// GetScriptExperienceId())` (3968), the answer ignored and addToInventory
// **false** — 3967's comment: not added to inventory, because AttachmentsModule
// deletes an attachment with no FromItemID on detach.
//
// The attach door is Q571c's and this row adds no second one: the frame
// handler in crates/ferroan-scene/src/frame/scene_script_attach.rs calls
// `Scene::attach_object` (scene_attachments.rs) with addToInventory false, and
// the worn group's scripts take the `attach` event through the same
// `TriggerOnAttach` (AttachmentsModule.cs 743) the owner's attach fires. The
// frame thread answers this call (D39).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47801 name=ATTACH_TO_AVATAR_TEMP args=i result=void lsl=AttachToAvatarTemp cfn=ll_attach_to_avatar_temp tables=ll scene=write

int ll_attach_to_avatar_temp(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_ATTACH_TO_AVATAR_TEMP, args);
}
