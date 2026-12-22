// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llStartObjectAnimation (Q477, the G9.3 Object animation row's write):
// one string argument, no answer. The pin's Phlox body is
// `LSLSystemAPI.cs` 17000-17008 at Pin10 7dbaf74dd6 (YEngine's is
// `LSL_Api.cs` 4669-4677, which adds the comment "Do NOT try to parse UUID,
// animations cannot be triggered by ID"): the null host returns; the name is
// an inventory item of the prim holding this script, resolved by ordinal
// name at the Animation asset type (`ScriptUtils.GetAssetIdFromItemName`,
// `ScriptUtils.cs` 45-53, over `GetInventoryItem(name, type)`,
// `SceneObjectPartInventory.cs` 1174-1188); a miss falls back to the default
// avatar animation table (`DefaultAvatarAnimations.GetDefaultAnimation`,
// `DefaultAvatarAnimations.cs` 93-112, whose data is the pin's
// `data/avataranimations.xml`); a resolved id goes to `AddAnimation`
// (`SceneObjectPart.cs` 6000-6019), which refuses a zero id, an empty name,
// a deleted or in-transit group and a duplicate id, assigns the next
// animation sequence number and schedules the part's `Animations` update
// (`ScheduleUpdate`, 3471-3500). Ferroan does not carry the default-avatar
// table — its source is viewer-derived data the port may not copy
// (AGENTS.md section 3) — so a name the inventory does not resolve starts
// nothing; docs/found/Q477.md records the divergence and its boundary.
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs resolves the owner against the stored
// scene, runs those rules, and offers the update the pin's ScheduleUpdate
// schedules — the `Animations` bit alone for an open viewer, the full-update
// bit forced for a group the pin treats as an attachment
// (`LLClientView.cs` 5196-5203 and 5239-5244: an animations-only word is
// masked to None, so no entity update rides it).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47701 name=START_OBJECT_ANIMATION args=s result=void lsl=StartObjectAnimation cfn=ll_start_object_animation tables=ll scene=write

int ll_start_object_animation(lua_State *L) {
    FerroanSceneArgs args{};
    size_t anim_len = 0;
    args.text[0] = pure_string(L, 1, &anim_len);
    args.text_len[0] = anim_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_START_OBJECT_ANIMATION, args);
}