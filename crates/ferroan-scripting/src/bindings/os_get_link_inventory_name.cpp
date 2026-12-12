// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkInventoryName (Q536, the G19.2 Link inventory row): one integer
// and one key argument, a text answer. The pin's body (LSLSystemAPI.cs
// 14268-14273 at Pin10 7dbaf74dd6) resolves the link number through
// OsslSingleLinkPart (12599-12605), parses the argument as a UUID and
// answers the found item's name — the empty string when the part is gone,
// the argument is not a UUID or no item carries the key. The frame thread
// answers this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// runs those rules against the stored scene, and the gone part's answers
// are the frame's, not this file's.
//
// The signature is `VarType.Integer, VarType.Key` named `linkNumber`,
// `itemId` (Defaults.cs 6625-6631, TableIndex 933), so the integer is the
// first argument and the key the second, and the key crosses as text: the
// pin's own glue pops it through `ConvToString` (SyscallShim.cs 9132-9138,
// the helper at 53-58), an `o.ToString()` on the UUID, so the C# body never
// sees the key object. The scene bridge's key reader renders the argument
// through the engine's own `__tostring` and bounds it at
// script.scene-key-bytes before the boundary copies it; the frame then
// parses the text with the pin's `UUID.TryParse`.
//
// The answer is text, not a key push: the pin's shim crosses the body's C#
// string unchanged (SyscallShim.cs 9132-9138, and ConvToLSLType of a string
// is the identity at SyscallShim.cs 79) and the Phlox VM holds no key
// runtime type, so the string the body answers is what a script compares and
// concatenates.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// pure_int, scene_key and the FERROAN_SCENE_* enum sit above. build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding; the
// answer is the frame's handler, and the `ossl` table's scene registration
// is the call-site tie the generated test holds.

// ferroan-binding id=53600 name=OS_GET_LINK_INVENTORY_NAME args=ik result=text lsl=osGetLinkInventoryName cfn=os_get_link_inventory_name tables=ossl scene=read

int os_get_link_inventory_name(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    // The rendered key text lives in this frame, which outlives the call
    // below, and the block points into it. A key argument is the one kind
    // that needs bytes of its own: a text argument's pointer is the VM's
    // interned string, but a key's rendering is a string the shim made and
    // pops before the call runs.
    char item_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t item_len = 0;
    scene_key(L, 2, item_text, &item_len);
    args.text[0] = reinterpret_cast<const uint8_t *>(item_text);
    args.text_len[0] = item_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_INVENTORY_NAME, args);
}
