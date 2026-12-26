// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetParcelMusicURL (Q491, the P4.G10.5 parcel media and music row): no
// argument, a string answer. The pin's body is
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 10896-10902 at Pin10
// 7dbaf74dd6 — `GetLandObject(m_host.AbsolutePosition.X,
// m_host.AbsolutePosition.Y)`, `if (land == null) return string.Empty`, then
// `return land.LandData.MusicURL ?? string.Empty`. It reads the stored field
// and runs **no permission gate and no sleep**, which is the whole of its
// behaviour and the reason the row's recording can read a parcel the script's
// owner does not own back through it.
//
// YEngine's copy (`Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs`
// 11866-11875) answers `LSL_String.Empty` when the land's owner is not the
// part's; Phlox is the reference for script results (D124), so that gate is
// not ported and docs/found/Q491.md records the difference.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_parcel_media_music.rs resolves the
// parcel under the calling part.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs and scene_invoke sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file for its answer.

// ferroan-binding id=49101 name=GET_PARCEL_MUSIC_URL args= result=text lsl=GetParcelMusicURL cfn=ll_get_parcel_music_url tables=ll scene=read

int ll_get_parcel_music_url(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_PARCEL_MUSIC_URL, args);
}