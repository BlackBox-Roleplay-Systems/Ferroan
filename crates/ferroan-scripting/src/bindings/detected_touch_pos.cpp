// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedTouchPos (Q494, the P4.G11.2 detected pose and touch geometry row): one
// integer argument, a vector answer. The pin's body is
// `LSLSystemAPI.cs` 5251 at Pin10 7dbaf74dd6,
// `public Vector3 DetectedTouchPos(int n) => GetDetect(n).TouchPos;`, and `GetDetect`
// (5196-5199) reads `m_thisScript?.ScriptState?.RunningEvent?.DetectVars`
// and answers `InvalidDetect()` (5207-5214) for an index outside
// `0 <= n < len`.
//
// The record's field is `touch_pos`, copied from
// `SurfaceTouchEventArgs.Position` (`Helpers.cs` 185) and stored by
// `ConvertDetectParams` (`PhloxEngine.cs` 2499). It is the position
// on the surface the touch landed, and it is zero when the grab
// carried no surface data (`Helpers.cs` 161) — unlike the record's
// `pos`, which is the detected agent's or object's own position and
// is never zeroed by missing surface data. An out-of-range read
// answers zero (`DetectVariables.cs` 296).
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

// ferroan-binding id=49406 name=DETECTED_TOUCH_POS args=i result=vector lsl=DetectedTouchPos cfn=ll_detected_touch_pos tables=ll scene=read

int ll_detected_touch_pos(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_TOUCH_POS, args);
}
