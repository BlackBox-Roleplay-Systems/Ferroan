// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedRezzer (Q493, the P4.G11.1 detected identity row): one integer
// argument, a key answer. The pin's body is `LSLSystemAPI.cs` 5265-5275 at
// Pin10 7dbaf74dd6 (`ISystemAPI.cs` 935), and it is the row's one getter that
// reads the scene and not the record alone: it takes the record's key,
// answers the nil key when that key is null, unparseable or zero, then looks
// the part up — `World?.GetSceneObjectPart(detKey)` (5271) — and answers its
// group's `RezzerID`, which is the root part's (`SceneObjectGroup.cs`
// 2055-2059, `get { return m_rootPart.RezzerID; }`), and the nil key when the
// scene holds no such part or the part has no group.
//
// The record's half is `DetectVariables.Key`, stored from `DetectParams.Key`
// (`PhloxEngine.cs` 2486). For a touch on a presence that is the toucher's
// agent id, and no part carries an agent's key, so the lookup finds nothing
// and the answer is the nil key; for a collision with an object it is the
// collider's own part key, and the answer is the rezzer of the linkset that
// part belongs to. The two cases therefore differ through the scene and not
// through the record, which is why this getter is here and not only in
// `src/detect.rs`.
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
// The scene half is this row's own: `scene_detected_rezzer` in
// crates/ferroan-scene/src/frame.rs walks the part the record's key names and
// answers its linkset's root part's rezzer, as the pin's `ParentGroup` does.
// The record half is `DetectVars::get`'s in
// crates/ferroan-scripting/src/detect.rs, which bounds the index the script
// supplied before anything reads it.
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

// ferroan-binding id=49306 name=DETECTED_REZZER args=i result=key lsl=DetectedRezzer cfn=ll_detected_rezzer tables=ll scene=read

int ll_detected_rezzer(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_REZZER, args);
}
