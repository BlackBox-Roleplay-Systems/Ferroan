// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetParcelSIPAddress (Q521, the P4.G15.5 parcel media, music and SIP row):
// a string argument, no answer. The pin's body is
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13743-13754 at Pin10
// 7dbaf74dd6 — `OsslCheck(TlVeryLow, "osSetParcelSIPAddress")`, then
// `if (m_host == null) return;`, then the land under the part's absolute
// position with `if (land?.LandData == null) return;`, then
// `if (land.LandData.OwnerID != m_host.OwnerID)` shouting
// `"osSetParcelSIPAddress: Sorry, you need to own the land to use this
// function"`, then `World.RequestModuleInterface<IVoiceModule>()` answering
// null with `"osSetParcelSIPAddress: No voice module enabled for this land"`,
// and only then `voice.setLandSIPAddress(SIPAddress, land.LandData.GlobalID)`.
// No `ScriptSleep` and no `Uri` validation on any arm, so the address is
// carried as written and the call carries no pause. Both refusals are
// `ShoutError` (658-663): DEBUG_CHANNEL 2147483647, the text cut to the chat's
// 1024 bytes behind the pin's own `"Script error: "` prefix.
//
// Ferroan installs no `IVoiceModule`, so the second refusal is the whole of
// what the call can do once the owner test passes and `setLandSIPAddress` is
// unreachable; docs/found/Q521.md records the gap. The marker is `write`
// because the pin's body is a setter over the parcel's SIP address and this
// arm is the frame's write path for it, even though the write is unreachable
// here and no stored field moves.
//
// The gate is the pin's own `OsslCheck` and not the body's ownership test: the
// generated arm's bare master-switch test and the handler's
// `Scene::scene_ossl_check` both run it, as Q532's six health calls run theirs,
// and the owner test at 13750 is the pin's own second door, which answers a
// shout and not a throw. The shipped `[OSSL]` configuration admits this name to
// `ESTATE_MANAGER,ESTATE_OWNER` (`osslDefaultEnable.ini` 107-109), a role pair
// Ferroan's `NoWorld` gate never grants (docs/found/Q521.md).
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

// ferroan-binding id=52102 name=OS_SET_PARCEL_SIP_ADDRESS args=s result=void lsl=osSetParcelSIPAddress cfn=os_set_parcel_sip_address tables=ossl scene=write

int os_set_parcel_sip_address(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_SET_PARCEL_SIP_ADDRESS, args);
}