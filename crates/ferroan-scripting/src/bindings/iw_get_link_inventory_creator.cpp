// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwGetLinkInventoryCreator (P4.G16.1's worked example for Q558, via Q432d
// need 4): the answer that carries a shout. The pin's body (LSLSystemAPI.cs
// 6031-6042 at Pin10 7dbaf74dd6) lists `GetLinkParts(linknumber)` and
// answers empty silently when the selection holds no prim; else the first
// item named `item` answers its `CreatorID`, and a miss answers the empty
// text AND speaks Halcyon's `ScriptShoutError` — the `Script error: No item
// named '…'` text on DEBUG_CHANNEL, the script going on (the 15 ms pause it
// adds is the chat throttle's, which is not modelled here) — suffixed
// ` in link N` unless the selection is the single root part. The frame
// reads the stored part's items and answers (D39); the handler in
// crates/ferroan-scene/src/frame.rs runs the pin's rule, and Q432d's
// answer — the first consumer of `SceneAnswer::ValueDelayed`'s shout, the
// Q375 channel — carries the wording and the empty text together: the
// answer that speaks before its value. The pin's grammar names this
// call `key`-answering (`grammar/funcs.txt` 374) while its RawMethods
// table names `VarType.String` (`Types/Defaults.cs` 2618-2624), and the
// marker keeps the table's `text` answer for the reason the key binding's
// header records.
//
// The entry lives on the `iw` table under both the cut name and the full
// name the patched compiler imports (D167's routing for the `iw*` names,
// `slua-patch/ossl-builtins.txt` 18) — `register_iw` carries the pair as
// `scene_set` lines, the table the scene markers' `tables` field names
// (`ll`) getting the generated registration's copy beside them. The id
// carries Q432d's block, 43210.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene
// site in executor.cpp, where FerroanSceneArgs, pure_int, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=43210 name=IW_GET_LINK_INVENTORY_CREATOR args=is result=text lsl=GetLinkInventoryCreator cfn=iw_get_link_inventory_creator tables=ll scene=read

int iw_get_link_inventory_creator(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    args.text[0] = pure_string(L, 2, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_IW_GET_LINK_INVENTORY_CREATOR, args);
}