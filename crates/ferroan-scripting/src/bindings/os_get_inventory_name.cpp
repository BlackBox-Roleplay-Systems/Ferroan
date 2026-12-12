// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetInventoryName (Q535, the P4.G19.1 inventory names and keys row): one
// key argument, a text answer. The pin's body is
// `UUID.TryParse(itemId, out id) ? m_host?.Inventory.GetInventoryItem(id) :
// null` answered with `item?.Name ?? string.Empty` (LSLSystemAPI.cs
// 14242-14246 at Pin10 7dbaf74dd6). Unlike the two `itemNameorid` getters this
// one does not fall back to a name: a string that does not parse as a key
// answers the empty text, and one that parses is read as a key alone. The
// argument is the LSL `key` the signature table declares
// (Defaults.cs 6598-6602, `ParamTypes = { VarType.Key }`; the compiled form is
// slua-patch/ossl-builtins.txt 342), while the pin's glue crosses it as the
// text a script's `(string)k` gives (`SyscallShim.cs` 9108-9113 pops the
// argument through `ConvToString`, 53-58), so the shim renders the engine's
// key to that text and the frame parses it with the pin's own `UUID.TryParse`
// (`ferroan_scripting::parse_openmetaverse_uuid`, the port `ossl_gate.rs`
// 768-809 carries and tests). The task inventory is the script's own prim's
// (P2.4a2). The frame thread answers this call (D39).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key_arg
// and scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=53502 name=OS_GET_INVENTORY_NAME args=k result=text lsl=osGetInventoryName cfn=os_get_inventory_name tables=ossl scene=read

int os_get_inventory_name(lua_State *L) {
    FerroanSceneArgs args{};
    // The rendered key text lives in this frame, which outlives the call
    // below, and the block points into it. A key argument is the one kind
    // that needs bytes of its own: a text argument's pointer is the VM's
    // interned string, but a key's rendering is a string the shim made.
    char key_text[FERROAN_SCENE_KEY_BYTES + 1];
    scene_key_arg(L, 1, args, 0, key_text);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_INVENTORY_NAME, args);
}