// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetParcelMusicURL (Q491, the P4.G10.5 parcel media and music row): a
// string argument, no answer. The pin's body is
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 10886-10894 at Pin10
// 7dbaf74dd6 — the land under the part's absolute position, the
// `HasParcelPowers(m_host.OwnerID, landObject, GroupPowers.ChangeMedia)`
// gate at 10890 (11149-11164), `LandData.MusicURL = url ?? string.Empty` at
// 10891, `TriggerLandObjectUpdated` at 10892 and `ScriptSleep(2000)` at
// 10893. The gate's refusal answers nothing and runs no sleep, so the pause
// the call carries is the frame's answer, not this trampoline's.
//
// YEngine's copy (`Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs`
// 11853-11864) gates on `land.LandData.OwnerID != m_host.OwnerID` instead and
// writes through `LandObject.SetMusicUrl` (2047-2066), which validates the URL
// with `new Uri(url, UriKind.Absolute)`; Phlox is the reference for script
// results (D124), so neither is ported and docs/found/Q491.md records both.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_parcel_media_music.rs resolves the
// parcel, runs the gate and writes the stored field.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_text and scene_invoke sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its answer.

// ferroan-binding id=49100 name=SET_PARCEL_MUSIC_URL args=s result=void lsl=SetParcelMusicURL cfn=ll_set_parcel_music_url tables=ll scene=write

int ll_set_parcel_music_url(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_PARCEL_MUSIC_URL, args);
}