// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llLinksetDataWrite (Q440, the G4.1 write/read/count/reset row): two texts
// (name, value), one integer answer, and the row's event post. The pin's
// body is `LSLSystemAPI.cs` 17156-17183 at Pin10 7dbaf74dd6:
//   - an empty name answers `LINKSETDATA_ENOKEY` (2, `LSL_Constants.cs`
//     1154) and touches nothing;
//   - an empty value is a delete: a null store answers `LINKSETDATA_NOTFOUND`
//     (4), else the Phlox `Remove` extension (`LinksetDataPhloxExtensions.cs`
//     55-66) maps the store's native delete {0, 1, -1} to SL {0, 3, 4}
//     (OK/EPROTECTED/NOTFOUND); a 0 posts `linkset_data` DELETE (action 2,
//     `LSL_Constants.cs` 1149) with the empty value and sets
//     `HasGroupChanged`;
//   - a non-empty value with a null `ParentGroup` answers
//     `LINKSETDATA_EMEMORY` (1); else the store is created lazily
//     (`??= new LinksetData()`) and the Phlox `AddOrUpdate` extension
//     (`LinksetDataPhloxExtensions.cs` 40-52) maps the store's native
//     {0, 1, 2, -1} to SL {0, 1, 5, 3} (OK/EMEMORY/NOUPDATE/EPROTECTED); a 0
//     posts `linkset_data` UPDATE (action 1, `LSL_Constants.cs` 1148) with
//     the written value and sets `HasGroupChanged`.
// The post fans out to every script of the linkset
// (`PostLinksetData` 17147-17154 → `PhloxEngine.cs` 2070-2088 → the prim
// lane drains to every LSLText item of every part of the group).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_linkset_data_write_read.rs applies
// those rules over the stored scene's linkset store, stamps the group
// changed on a success that posts, and walks the group's LSLText items to
// fan the event out.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44003 name=LINKSETDATA_WRITE args=ss result=int lsl=LinksetDataWrite cfn=ll_linksetdata_write tables=ll scene=write

int ll_linksetdata_write(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text[1] = pure_string(L, 2, &args.text_len[1]);
    args.text_count = 2;
    return scene_invoke(L, FERROAN_SCENE_LINKSETDATA_WRITE, args);
}