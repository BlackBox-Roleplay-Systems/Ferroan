// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedGroup (Q493, the P4.G11.1 detected identity row): one integer
// argument, an integer answer — the pin returns 0 or 1 and not a key
// (`ISystemAPI.cs` 77, `LSLSystemAPI.cs` 5222-5246 at Pin10 7dbaf74dd6), which
// is the shape the engine's own declaration carries
// (`builtins.txt`: `integer llDetectedGroup( integer number )`).
//
// The body reads the record's captured group against the host prim's group
// and answers 1 when they are the same group, 0 when they are not, and 0 when
// the record's key is empty or does not parse (5226-5228). The group it
// compares is the one the event captured, as Halcyon and YEngine compare it
// and as the body's own comment says: it still answers after the toucher or
// the collider has left, and no group on either side does not count as the
// same group, as SL's `llSameGroup` counts it (5230-5233).
//
// The record's field is `group`, the canonical UUID text
// `ConvertDetectParams` stores from `DetectParams.Group` (`PhloxEngine.cs`
// 2487) — the touching presence's `ActiveGroupId` (`Helpers.cs` 221) or the
// detected part's `GroupID` (230). The host's group is the scene's and not
// the record's: `m_host.GroupID` (5228), which the frame reads from the part
// the calling session belongs to.
//
// The body's last three branches — the host's own zero group, the detected
// part's `GroupID` and the detected presence's `ActiveGroupId` (5235-5243) —
// are unreachable for every record the pin's post path builds, and this file
// does not carry them: `ConvertDetectParams` always stores
// `parms[i].Group.ToString()` (2487), a canonical 36-character UUID, so
// `string.IsNullOrEmpty(detect.Group)` is false and `UUID.TryParse` succeeds
// and the body returns at 5234. The one state that reaches the fallbacks is
// an invalid record, whose `Group` is null and whose `Key` is null with it,
// and that state answers 0 at the body's first branch (5225). docs/found/
// Q493.md carries the measurement. The drop and the no-host answer are
// recorded as D-Q493-detected-group-drops-the-unreachable-fallbacks in
// docs/decisions/.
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
// The rule this row's own, and it is the frame's alone: `scene_detected_group`
// in crates/ferroan-scene/src/frame.rs reads the record's group text off the
// one `DetectVars::get` result the pin's body reads both fields of, and the
// host's group is the frame's own, the pin's `m_host.GroupID`. `src/detect.rs`
// carries the record and the index rule and no group getter, because the
// comparison is the handler's and not the record's.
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

// ferroan-binding id=49304 name=DETECTED_GROUP args=i result=int lsl=DetectedGroup cfn=ll_detected_group tables=ll scene=read

int ll_detected_group(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_GROUP, args);
}
