// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llLinksetDataReset (Q440, the G4.1 write/read/count/reset row): no
// arguments, no answer. The pin's body is `LSLSystemAPI.cs` 17244-17255 at
// Pin10 7dbaf74dd6: a null store returns without posting and without
// changing the group; else `changed` is the store's own `Count()`
// (`LinksetData.cs` 52-58) above 0, the store reference is nulled (the
// group keeps no store until the next non-empty write recreates it), and a
// store that held keys posts `linkset_data` RESET (action 0,
// `LSL_Constants.cs` 1147) with the empty name and value and sets
// `HasGroupChanged`. An empty store's reset is silent.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_linkset_data_write_read.rs retires
// the calling part's linkset store over the stored scene and fans the RESET
// event out the way the write's UPDATE and DELETE fan out.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file for its answer: the answer is the frame's
// handler.

// ferroan-binding id=44004 name=LINKSETDATA_RESET args= result=void lsl=LinksetDataReset cfn=ll_linksetdata_reset tables=ll scene=write

int ll_linksetdata_reset(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_LINKSETDATA_RESET, args);
}