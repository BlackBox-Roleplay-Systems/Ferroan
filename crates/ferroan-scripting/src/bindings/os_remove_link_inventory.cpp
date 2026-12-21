// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osRemoveLinkInventory (Q536, the G19.2 Link inventory row's write): one
// integer and one string argument, no answer. The pin's body
// (LSLSystemAPI.cs 12177-12185 at Pin10 7dbaf74dd6) runs the gate's master
// switch first (OsslCheck, 11747: OsslGate.Check throws with the pin's text
// when AllowOSFunctions is false, OsslGate.cs 115-119), resolves the link
// number through OsslSingleLinkPart (12599-12605), takes the first item
// whose name equals the argument and removes it by its own key; a gone part
// or a missing name removes nothing. The frame thread answers and applies
// this call (D39): the handler in crates/ferroan-scene/src/frame/
// scene_link_inventory.rs runs the removal against the stored scene, so the
// getters after it read the list without the item.
//
// The region's [OSSL] switch is the one the script thread's gate holds, the
// region's own read at its startup (PhloxEngine.Initialise, PhloxEngine.cs
// 248-251), and the generated arm's master-switch test reads it before the
// call crosses to the frame at all.
//
// The marker carries no `gate` key, so the generated arm runs the pin's own
// first line for this call: `osRemoveLinkInventory` opens with `OsslCheck()`
// (12179 at Pin10, the bare master switch over `OsslGate.cs` 115-119 and
// `LSLSystemAPI.cs` 11747 — no threat level and no function name), and a
// denied call dies with the pin's thrown text before the block is decoded or
// the frame is asked (Q530's shape). The `FERROAN_SCENE_KILL` arm of
// `scene_invoke` marks the fault and the text, so the drive stops the script
// with the pin's words and reports the kill code. This row's handler reads no
// gate of its own: the round that wrote it ran the same test in the handler
// and answered `SceneAnswer::Failed`, and the merge onto origin/main
// `a8ecfe6b7a` moved it to the arm where every other `ossl` scene marker's
// master switch lives.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// scene_int, scene_text and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the
// Rust dispatch from the marker below, so no shared file lists this binding;
// the answer is the frame's handler, and the `ossl` table's scene
// registration is the call-site tie the generated test holds.

// ferroan-binding id=53607 name=OS_REMOVE_LINK_INVENTORY args=is result=void lsl=osRemoveLinkInventory cfn=os_remove_link_inventory tables=ossl scene=write

int os_remove_link_inventory(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_text(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_REMOVE_LINK_INVENTORY, args);
}
