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
// this call (D39): the handler in crates/ferroan-scene/src/frame.rs runs the
// master switch and then the removal against the stored scene, so the
// getters after it read the list without the item.
//
// The gate is the frame's because the call is a scene call: the script
// thread crosses to the frame's request loop and the answer comes back on
// its own wait, and a refusal stops the script with the pin's text the way
// the gate's throw stops it at the pin (SceneAnswer::Failed becomes the
// shim's throw). The region's [OSSL] switch is the one the frame read at
// its startup (PhloxEngine.Initialise, PhloxEngine.cs 248-251).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// pure_int, pure_string and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the
// Rust dispatch from the marker below, so no shared file lists this binding;
// the answer is the frame's handler, and the `ossl` table's scene
// registration is the call-site tie the generated test holds.

// ferroan-binding id=53607 name=OS_REMOVE_LINK_INVENTORY args=is result=void lsl=osRemoveLinkInventory cfn=os_remove_link_inventory tables=ossl scene=write

int os_remove_link_inventory(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    size_t name_len = 0;
    args.text[0] = pure_string(L, 2, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_OS_REMOVE_LINK_INVENTORY, args);
}
