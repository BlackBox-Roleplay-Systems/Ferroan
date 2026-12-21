// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetLinkTexture (Q500, the P4.G12.6 Textures row): a link, a texture named
// by name or key and a face, no answer. The engine declares it
// `void llSetLinkTexture( integer link, string texture, integer face )`
// (builtins.txt 437 at the pinned SLua) and the pin's body is
// `LSLSystemAPI.cs` 9640-9645 at Pin10 7dbaf74dd6: `SetTexture(part, texture,
// face)` (7213-7251) over every part of `GetLinkParts(link)` (7050-7080), then
// `ScriptSleep(200)`. `KeyOrName` resolves the texture against the script's own
// prim — the pin reads `m_host.TaskInventory`, not the target part's — so every
// selected part takes the asset id the script's prim names. The marker's `isi`
// is the LSL argument order, the texture a text slot as in `llSetTexture`. The
// frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs walks the selection, runs the entry write
// per part and leaves the pin's pause.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, pure_int, pure_string, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50009 name=SET_LINK_TEXTURE args=isi result=void lsl=SetLinkTexture cfn=ll_set_link_texture tables=ll scene=write

int ll_set_link_texture(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.text[0] = pure_string(L, 2, &args.text_len[0]);
    args.text_count = 1;
    args.ints[1] = pure_int(L, 3);
    args.int_count = 2;
    int result = scene_invoke(L, FERROAN_SCENE_SET_LINK_TEXTURE, args);
    return result;
}