// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedTouchFace (Q494, the P4.G11.2 detected pose and touch geometry row): one
// integer argument, a int answer. The pin's body is
// `LSLSystemAPI.cs` 5249 at Pin10 7dbaf74dd6,
// `public int DetectedTouchFace(int n) => GetDetect(n).TouchFace;`, and `GetDetect`
// (5196-5199) reads `m_thisScript?.ScriptState?.RunningEvent?.DetectVars`
// and answers `InvalidDetect()` (5207-5214) for an index outside
// `0 <= n < len`.
//
// The record's field is `touch_face`, `SurfaceTouchEventArgs`'s
// `FaceIndex` (`Helpers.cs` 186), stored by `ConvertDetectParams`
// (`PhloxEngine.cs` 2497). A touch with no surface data leaves it
// `TOUCH_INVALID_FACE`, -1 (`initializeSurfaceTouch`,
// `Helpers.cs` 163), which is also what an out-of-range read
// answers: `InvalidDetect` names -1 (5207-5214), so
// `DetectVariables.TouchFace`'s own default of 0
// (`DetectVariables.cs` 150) is never what a script reads. This is
// the row's one `integer` answer; the other nine are vectors and
// rotations, which is why all ten ride the scene lane and not the
// pure one (D181, Q432b).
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

// ferroan-binding id=49405 name=DETECTED_TOUCH_FACE args=i result=int lsl=DetectedTouchFace cfn=ll_detected_touch_face tables=ll scene=read

int ll_detected_touch_face(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_TOUCH_FACE, args);
}
