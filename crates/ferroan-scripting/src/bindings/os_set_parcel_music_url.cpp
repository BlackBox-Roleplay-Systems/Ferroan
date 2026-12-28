// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetParcelMusicURL (Q521, the P4.G15.5 parcel media, music and SIP row): a
// string argument, no answer. The pin's body is
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13727-13733 at Pin10
// 7dbaf74dd6 — `OsslCheck(TlVeryLow, "osSetParcelMusicURL")`, then
// `if (m_host == null) return;`, then
// `World?.LandChannel?.GetLandObject(m_host.AbsolutePosition)?.SetMusicUrl(url
// ?? string.Empty)`. No `ScriptSleep`, so the call carries no pause and the
// answer is the frame's alone.
//
// This is not `llSetParcelMusicURL` (Q491, id 49100), which assigns
// `LandData.MusicURL` itself at 10891 and validates nothing. `SetMusicUrl`
// (`Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs` 2047-2066)
// empties the field on whitespace-only text, stores it only where
// `new Uri(text, UriKind.Absolute)` returns, and then runs
// `UpdateLandObject` and `SendLandUpdateToAvatarsOverMe` (1001-1026) — a
// parcel properties update to every root avatar on the parcel, and no
// `ParcelMediaUpdate` (420). The gate is the pin's own `OsslCheck` and not
// Q491's `HasParcelPowers`, and two doors run it as Q532's six health calls
// run theirs. The marker carries no `gate` key, so the generated dispatch arm
// runs the pin's bare master-switch test in front of the call and answers a
// denial with the script's kill; `Scene::scene_ossl_check` in the handler then
// puts the per-function lists and the threat test first, in the order the pin's
// body runs them. The shipped `[OSSL]` configuration admits this name to
// `ESTATE_MANAGER,ESTATE_OWNER` (`osslDefaultEnable.ini` 107-109), a role pair
// Ferroan's `NoWorld` gate never grants, so those lines refuse all three names
// here where the pin admits an estate owner or a manager
// (docs/found/Q521.md), and the handler's door is where that refusal comes
// from: the generated one admits them.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_os_parcel_media_music_sip.rs resolves
// the parcel, runs the gate, runs the setter's three arms and walks the
// avatars over the parcel.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_text and scene_invoke sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its answer.

// ferroan-binding id=52100 name=OS_SET_PARCEL_MUSIC_URL args=s result=void lsl=osSetParcelMusicURL cfn=os_set_parcel_music_url tables=ossl scene=write

int os_set_parcel_music_url(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_SET_PARCEL_MUSIC_URL, args);
}