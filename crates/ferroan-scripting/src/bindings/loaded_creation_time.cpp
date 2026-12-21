// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osLoadedCreationTime (Q546, the P4.G23.1 Creation stamps row): no
// arguments, a text answer. The pin's body is
//     OsslCheck(TlLow, "osLoadedCreationTime");
//     return World?.RegionInfo?.RegionSettings?.LoadedCreationTime ?? string.Empty;
// (LSLSystemAPI.cs 11943-11947 at Pin10 7dbaf74dd6), and the property it
// reads formats the same stored stamp as osLoadedCreationDate does, with the
// clock instead of the calendar day: RegionSettings.cs 442-450 builds
// `new DateTime(1970, 1, 1) + new TimeSpan(0, 0, LoadedCreationDateTime)` —
// Unix seconds, the unit the field's TimeSpan constructor takes — and answers
// `stamp.ToLongTimeString()` under the server's culture. The frame answers
// this call from the stored row the region loaded (D39), and runs the pin's
// gate before the read.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=54601 name=LOADED_CREATION_TIME args= result=text lsl=osLoadedCreationTime cfn=os_loaded_creation_time tables=ossl scene=read

int os_loaded_creation_time(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_LOADED_CREATION_TIME, args);
}
