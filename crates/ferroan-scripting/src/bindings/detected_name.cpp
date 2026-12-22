// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedName (Q493, the P4.G11.1 detected identity row): one integer
// argument, a string answer. The pin's body is `LSLSystemAPI.cs` 5214 at
// Pin10 7dbaf74dd6,
// `public string llDetectedName(int n) => GetDetect(n).Name ?? string.Empty;`,
// and `GetDetect` (5196-5199) reads
// `m_thisScript?.ScriptState?.RunningEvent?.DetectVars` and answers
// `InvalidDetect()` (5207-5214) for an index outside `0 <= n < len`.
//
// The record's field is `name`, stored from `DetectParams.Name`
// (`PhloxEngine.cs` 2489). A touch on a presence carries the grabbing
// avatar's first and last name with one space between them (`Helpers.cs`
// 200, `Populate`), and a collision carries the collider's own, `obj.nameStr`
// (`Helpers.cs` 290, `Populate`'s `DetectedObject` overload), so the two cases
// the row names answer different names and neither is a constant. An
// out-of-range read answers the empty string: `InvalidDetect` names no name,
// `DetectVariables.Name` is a `string` field with no initializer
// (`DetectVariables.cs` 56), and the body's `??` reads that null as empty.
//
// The recording writes this field hex-encoded and not as bare text, because
// the space inside an avatar's name would split a whitespace-separated line
// no reader could put back; Q494's residual gap (4) named the field as this
// row's to record and left it empty for want of a reader.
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
// The read rule itself is `DetectVars::name`' in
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

// ferroan-binding id=49300 name=DETECTED_NAME args=i result=text lsl=DetectedName cfn=ll_detected_name tables=ll scene=read

int ll_detected_name(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_NAME, args);
}