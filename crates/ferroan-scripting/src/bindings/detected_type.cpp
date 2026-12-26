// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedType (Q493, the P4.G11.1 detected identity row): one integer
// argument, an integer answer. The pin's body is `LSLSystemAPI.cs` 5217 at
// Pin10 7dbaf74dd6, `public int llDetectedType(int n) => GetDetect(n).Type;`,
// and `GetDetect` (5196-5199) reads
// `m_thisScript?.ScriptState?.RunningEvent?.DetectVars` and answers
// `InvalidDetect()` (5207-5214) for an index outside `0 <= n < len`.
//
// The record's field is `kind`, stored from `DetectParams.Type`
// (`PhloxEngine.cs` 2493), the sum of the five flags at `Helpers.cs` 97-101.
// It is a sum and not one flag, and the row's two cases build it by different
// routes. A touch types `AGENT` (1) where the toucher stands and
// `AGENT | ACTIVE` (3) where it moves, from `BuildTouchDetectParams`'s own
// line (`PhloxEngine.cs` 1181), which overwrites what `Populate`'s avatar
// branch computed (`Helpers.cs` 207-219, the NPC's 0x20 and a seated
// avatar's `PASSIVE` among them) for the reason the comment at 1180 gives: a
// touch comes from an avatar, a bot's too. A collision keeps the collider's
// own type, `obj.colliderType` (`Helpers.cs` 278 for an avatar or NPC,
// 298-301 for a part), or what physics saw for a collider that left the
// region (`FromDetectedObject`, `PhloxEngine.cs` 1287). An out-of-range read
// answers 0, `DetectVariables.Type`'s own default (`DetectVariables.cs` 104,
// an `int` field with no initializer) and not `InvalidDetect`'s, which names
// no type.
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

// ferroan-binding id=49303 name=DETECTED_TYPE args=i result=int lsl=DetectedType cfn=ll_detected_type tables=ll scene=read

int ll_detected_type(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_TYPE, args);
}
