// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetPSTWallclock (Q546, the P4.G23.1 Creation stamps row): no arguments, a
// float answer. The pin's body is ungated — the plan's gate column reads "no
// `OsslCheck`", and LSLSystemAPI.cs 14144-14148 at Pin10 7dbaf74dd6 confirms
// it neither calls the gate nor reaches a helper that does:
//     if (OsslPstZone == null) return (float)DateTime.Now.TimeOfDay.TotalSeconds;
//     return (float)TimeZoneInfo.ConvertTime(DateTime.UtcNow, OsslPstZone).TimeOfDay.TotalSeconds;
// so seconds since midnight, Pacific time, and the host's own local reading
// when neither `Pacific Standard Time` nor `America/Los_Angeles` resolves on
// this host (LSLSystemAPI.cs 14135-14141's `FindPst`). A float answer has no
// pure-binding route — `Outcome` carries an integer or a text only — so this
// crosses to the frame like every other scene call (D181), and the frame's
// handler in crates/ferroan-scene/src/frame.rs runs the conversion. It reads
// no scene state, so the pin's null-host and gone-part rules do not apply to
// it; the host-context refusal does, for a script the region did not start on
// a part.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.
//
// The marker carries `gate=none` (Q546's review round): the pin's body runs
// no gate test, and the generator would otherwise put the bare master-switch
// test in front of this arm as it does every other `ossl`-table scene marker
// (Q530's shape), killing the script under `AllowOSFunctions = false` where
// the pin answers the reading. The recording's `switch-off-wallclock` section
// is the pin's side of that stance.

// ferroan-binding id=54603 name=GET_PST_WALLCLOCK args= result=float lsl=osGetPSTWallclock cfn=os_get_pst_wallclock tables=ossl scene=read gate=none

int os_get_pst_wallclock(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_PST_WALLCLOCK, args);
}
