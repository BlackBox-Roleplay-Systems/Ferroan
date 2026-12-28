// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetParcelMediaURL (Q521, the P4.G15.5 parcel media, music and SIP row): a
// string argument, no answer. The pin's body is
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13735-13741 at Pin10
// 7dbaf74dd6 — `OsslCheck(TlVeryLow, "osSetParcelMediaURL")`, then
// `if (m_host == null) return;`, then
// `World?.LandChannel?.GetLandObject(m_host.AbsolutePosition)?.SetMediaUrl(url
// ?? string.Empty)`. No `ScriptSleep`, so the call carries no pause.
//
// `SetMediaUrl` (`Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs`
// 2022-2041) is `SetMusicUrl` (2047-2066) over `LandData.MediaURL`, and the
// three arms are the same three: whitespace-only text empties the field and
// still walks, text `new Uri(text, UriKind.Absolute)` throws on is left
// untouched and walks nothing, and accepted text is stored and walks. The walk
// is `SendLandUpdateToAvatarsOverMe` (1001-1026), a parcel properties update
// and not a `ParcelMediaUpdate` (420): the media *texture*, type, description
// and autoplay stay where the prim media and parcel media commands left them,
// and only the address moves. The gate is the pin's own `OsslCheck`, run by the
// generated arm's bare master-switch test and by the handler's
// `Scene::scene_ossl_check` as Q532's six health calls run theirs, and the
// shipped `[OSSL]` configuration admits this name to
// `ESTATE_MANAGER,ESTATE_OWNER` (`osslDefaultEnable.ini` 107-109) — a role pair
// Ferroan's `NoWorld` gate never grants, so those lines refuse here
// (docs/found/Q521.md).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_os_parcel_media_music_sip.rs.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_text and scene_invoke sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its answer.

// ferroan-binding id=52101 name=OS_SET_PARCEL_MEDIA_URL args=s result=void lsl=osSetParcelMediaURL cfn=os_set_parcel_media_url tables=ossl scene=write

int os_set_parcel_media_url(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_SET_PARCEL_MEDIA_URL, args);
}