// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedKey (Q493, the P4.G11.1 detected identity row): one integer
// argument, a key answer. The pin's body is `LSLSystemAPI.cs` 5215 at Pin10
// 7dbaf74dd6, `public string llDetectedKey(int n) => GetDetect(n).Key ??
// UUID.Zero.ToString();`, and `GetDetect` (5196-5199) reads
// `m_thisScript?.ScriptState?.RunningEvent?.DetectVars` and answers
// `InvalidDetect()` (5207-5214) for an index outside `0 <= n < len`.
//
// The record's field is `key`, the canonical UUID text `ConvertDetectParams`
// stores from `DetectParams.Key` (`PhloxEngine.cs` 2486). The row's two cases
// fill it by different routes: a touch carries the touching client's agent id,
// which `BuildTouchDetectParams` puts in the record before `Populate` runs
// (`PhloxEngine.cs` 1171) and not the touched prim's, while a collision
// carries the collider's own key, which `FilteredColliders` sets from
// physics' `DetectedObject.keyUUID` (`PhloxEngine.cs` 1266) and `Populate`'s
// object branch copies on (`Helpers.cs` 291). An out-of-range read answers
// the nil key: `InvalidDetect` names no key, so `DetectVariables.Key` stays
// the null a `string` field with no initializer holds (`DetectVariables.cs`
// 50) and the body's `??` renders it `UUID.Zero.ToString()`, which the
// compiler's constant table names `NULL_KEY` (`DefaultConstants.cs` 22).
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
// (`src/runtime.rs` and `src/thread.rs`) and the frame's handler
// (`crates/ferroan-scene/src/frame.rs`); the answer is theirs and not this
// file's.

// ferroan-binding id=49301 name=DETECTED_KEY args=i result=key lsl=DetectedKey cfn=ll_detected_key tables=ll scene=read

int ll_detected_key(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_KEY, args);
}
