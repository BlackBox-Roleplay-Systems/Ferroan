// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osLoadedCreationDate (Q546, the P4.G23.1 Creation stamps row): no
// arguments, a text answer. The pin's body is
//     OsslCheck(TlLow, "osLoadedCreationDate");
//     return World?.RegionInfo?.RegionSettings?.LoadedCreationDate ?? string.Empty;
// (LSLSystemAPI.cs 11936-11940 at Pin10 7dbaf74dd6), and the property it
// reads formats the stored stamp: RegionSettings.cs 432-440 builds
// `new DateTime(1970, 1, 1) + new TimeSpan(0, 0, LoadedCreationDateTime)` —
// the three-int TimeSpan constructor that binds takes hours, minutes and
// seconds, so the field is Unix seconds — and answers
// `stamp.ToLongDateString()` under the server's culture. The
// region's own settings answer this call, not the part's: D39 gives the frame
// the region state, and the handler in crates/ferroan-scene/src/frame.rs runs
// that rule against the stored row the region loaded. The gate is the pin's
// own and the frame runs it before the read, so a region whose
// `[OSSL]` configuration refuses a Low-threat call stops the script with the
// pin's text rather than answering a date.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=54600 name=LOADED_CREATION_DATE args= result=text lsl=osLoadedCreationDate cfn=os_loaded_creation_date tables=ossl scene=read

int os_loaded_creation_date(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_LOADED_CREATION_DATE, args);
}
