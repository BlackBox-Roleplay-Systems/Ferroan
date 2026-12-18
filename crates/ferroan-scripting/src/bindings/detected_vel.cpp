// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedVel (Q494, the P4.G11.2 detected pose and touch geometry row): one
// integer argument, a vector answer. The pin's body is
// `LSLSystemAPI.cs` 5219 at Pin10 7dbaf74dd6,
// `public Vector3 DetectedVel(int n) => GetDetect(n).Vel;`, and `GetDetect`
// (5196-5199) reads `m_thisScript?.ScriptState?.RunningEvent?.DetectVars`
// and answers `InvalidDetect()` (5207-5214) for an index outside
// `0 <= n < len`.
//
// The record's field is `vel`, stored from `DetectParams.Velocity`
// (`PhloxEngine.cs` 2494): the avatar's velocity for a touch on a
// presence (`Helpers.cs` 205), the part's for a detected object
// (`Helpers.cs` 252). An out-of-range read answers zero
// (`DetectVariables.cs` 293). The pin also folds the velocity into
// the `Type` flags — `ACTIVE` while it is not zero, `Populate`
// 211-212 — which is Q493's row and not this one's.
//
// The record is the detect array the running event carries, published by the
// script thread through `SharedRuntime` where a drive hands an object
// event's head to its handler (`crates/ferroan-scripting/src/runtime.rs`,
// `publish_detect`), and the frame thread answers this call from it
// (D39, and Q510's Time row, the first scene row whose answers are not the
// scene's): the handler in crates/ferroan-scene/src/frame.rs reads the
// session's published array and the index the script asked for. A session
// that published none answers the pin's invalid record and not a refusal,
// because the pin's `RunningEvent == null` reads as `InvalidDetect()` and
// not as an error.
//
// The read rule itself is `DetectVars`' in
// crates/ferroan-scripting/src/detect.rs, which cites `GetDetect` and the
// record's fields; this file carries no rule of its own.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared listing names this binding. The row's
// other files are the record (`src/detect.rs`), the publication
// (`src/runtime.rs` and `src/thread.rs`) and the frame's handlers
// (`crates/ferroan-scene/src/frame.rs`); the answer is theirs and not this
// file's.

// ferroan-binding id=49401 name=DETECTED_VEL args=i result=vector lsl=DetectedVel cfn=ll_detected_vel tables=ll scene=read

int ll_detected_vel(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_VEL, args);
}
