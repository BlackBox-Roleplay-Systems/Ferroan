// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwGetLinkInventoryKey (P4.G16.1's worked example for Q557, via Q432d
// need 4): the caller's own item id rides the scene call's owner and item
// (the pin's `m_host` and `m_itemID`), and the answer is the asset key
// text — a zero key when the selection has no match, silently. The pin
// declares the call at two layers that disagree: its grammar names
// `key` (`grammar/funcs.txt` 373 at Pin10), its RawMethods table names
// `VarType.String` (`Types/Defaults.cs` 2611-2617 at Pin10) — the table
// being the signature a script sees and the one Ferroan's generated
// builtins keep (`slua-patch/ossl-builtins.txt` 17). The marker therefore
// names the `text` answer that signature requires: the engine's uuid
// values do not concatenate with strings (`VM/src/ldebug.cpp` 321), so a
// `key` push would fault the pin's own recording's bare concatenation on
// Ferroan's engine, and a key-typed use of the answer crosses the
// desugared `(key)` cast like any string. The pin's body
// (LSLSystemAPI.cs 6016-6026 at Pin10 7dbaf74dd6) walks
// `GetLinkParts(linknumber)` and each part's task inventory for the first
// item named `name`: `IsMyScript` (5443-5445 — this prim, an LSLText item,
// the caller's own item id) answers the asset id whatever its permissions
// carry, every other match answers `AssetKeyIfFullPerm` (7207-7209) and a
// miss answers `UUID.Zero` with no shout. The frame reads the stored
// part's items and answers (D39); the handler in
// crates/ferroan-scene/src/frame.rs runs the pin's rule.
//
// The entry lives on the `iw` table under both the cut name and the full
// name the patched compiler imports (D167's routing for the `iw*` names,
// `slua-patch/ossl-builtins.txt` 17) — `register_iw` carries the pair as
// `scene_set` lines, the table the scene markers' `tables` field names
// (`ll`) getting the generated registration's copy beside them. The id
// carries Q432d's block, 43211.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene
// site in executor.cpp, where FerroanSceneArgs, pure_int, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=43211 name=IW_GET_LINK_INVENTORY_KEY args=is result=text lsl=GetLinkInventoryKey cfn=iw_get_link_inventory_key tables=ll scene=read

int iw_get_link_inventory_key(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    args.text[0] = pure_string(L, 2, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_IW_GET_LINK_INVENTORY_KEY, args);
}