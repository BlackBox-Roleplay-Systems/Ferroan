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
// slua-patch/ossl-builtins.txt 401), while the pin's glue crosses it as the
// text a script's `(string)k` gives (`SyscallShim.cs` 9108-9113 pops the
// argument through `ConvToString`, 53-58), so the shim renders the engine's
// key to that text and the frame parses it with the pin's own `UUID.TryParse`
// (`ferroan_scripting::parse_openmetaverse_uuid`, the port `ossl_gate.rs`
// 818-853 carries and tests). The task inventory is the script's own prim's
// (P2.4a2). The frame thread answers this call (D39).
//
// The marker carries `gate=none`: the body is ungated — it reaches neither
// the gate nor a helper that does, the pin's comment at 14227 marking the
// whole inventory family "ungated upstream" — so the generator must not put
// the bare master-switch test in front of this arm the way it does every
// other `ossl`-table scene marker (Q530's shape): under `AllowOSFunctions =
// false` the pin answers the name, and this row's recording is the pin's
// side of that stance.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=53502 name=OS_GET_INVENTORY_NAME args=k result=text lsl=osGetInventoryName cfn=os_get_inventory_name tables=ossl scene=read gate=none

int os_get_inventory_name(lua_State *L) {
    // The key argument crosses through the arena `scene_key` renders into:
    // a compressed key's 36 characters are the arena's own string, an
    // uncompressed key's text is the VM's own for the call, and the block
    // carries pointers only. The arena outlives `scene_invoke`, the only
    // reader of the slots, and is freed after it.
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_OS_GET_INVENTORY_NAME, args);
    scene_arena_free(arena);
    return result;
}