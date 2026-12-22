// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llLinksetDataRead (Q440, the G4.1 write/read/count/reset row): one text
// argument, one text answer. The pin's body is `LSLSystemAPI.cs`
// 17126-17131 at Pin10 7dbaf74dd6: a null host or a null/empty name answers
// `string.Empty`, and a live store answers the Phlox `Get` extension
// (`LinksetDataPhloxExtensions.cs` 37-38) over the store's own
// `ReadLinksetData` (`LinksetData.cs` 364-378), which answers
// `string.Empty` for an empty store and for a key it does not hold, so a
// missing key reads back as the empty string either way.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_linkset_data_write_read.rs reads the
// calling part's linkset store over the stored scene.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44002 name=LINKSETDATA_READ args=s result=text lsl=LinksetDataRead cfn=ll_linksetdata_read tables=ll scene=read

int ll_linksetdata_read(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_LINKSETDATA_READ, args);
}