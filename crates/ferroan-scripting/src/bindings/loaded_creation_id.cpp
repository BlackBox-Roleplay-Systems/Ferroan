// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osLoadedCreationID (Q546, the P4.G23.1 Creation stamps row): no arguments,
// a text answer. The pin's body is
//     OsslCheck(TlLow, "osLoadedCreationID");
//     return World?.RegionInfo?.RegionSettings?.LoadedCreationID ?? string.Empty;
// (LSLSystemAPI.cs 11950-11954 at Pin10 7dbaf74dd6). Unlike the other two
// stamps this one formats nothing: RegionSettings.cs 452-457 hands back the
// stored string, and a fresh RegionSettings holds null, which the pin's
// null-conditional turns into the empty string. A stored row carries the
// archive's original region id (ArchiveReadRequest.cs 1248 writes
// `GetOriginalRegionID(...).ToString()`), and MySQL and PostgreSQL keep it in
// `loaded_creation_id` while the SQLite table has no column, so a SQLite load
// keeps the empty string (crates/ferroan-scene/src/settings.rs records that
// boundary). The frame answers this call from the stored row the region
// loaded (D39), and runs the pin's gate before the read.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=54602 name=LOADED_CREATION_ID args= result=text lsl=osLoadedCreationID cfn=os_loaded_creation_id tables=ossl scene=read

int os_loaded_creation_id(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_LOADED_CREATION_ID, args);
}
