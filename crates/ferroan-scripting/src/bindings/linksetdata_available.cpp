// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llLinksetDataAvailable (Q440, the G4.1 write/read/count/reset row): no
// arguments, an integer answer. The pin's body is `LSLSystemAPI.cs`
// 17112-17117 at Pin10 7dbaf74dd6: a null host — `m_host?.ParentGroup?.
// LinksetData == null` — answers `LinksetDataLimit` (17110), which is
// `LinksetData.LINKSETDATA_MAX` (131072, `LinksetData.cs` 15), and a live
// store answers `LinksetData.Free()`, the Phlox extension over the store's
// `BytesFree` (`LinksetDataPhloxExtensions.cs` 35): the account's free
// figure, clamped at 0 by the store's own accounting
// (`LinksetDataAccountingDelta`, `LinksetData.cs` 385-392).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_linkset_data_write_read.rs reads the
// calling part's linkset store over the stored scene, and the null host
// answers the limit the way the pin's does.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file for its answer: the answer is the frame's
// handler.

// ferroan-binding id=44000 name=LINKSETDATA_AVAILABLE args= result=int lsl=LinksetDataAvailable cfn=ll_linksetdata_available tables=ll scene=read

int ll_linksetdata_available(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_LINKSETDATA_AVAILABLE, args);
}