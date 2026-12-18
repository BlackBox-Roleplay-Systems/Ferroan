// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDetectedDamage (Q493, the P4.G11.1 detected identity row): one integer
// argument, a list answer — `[Damage, DamageType, OriginalDamage]`, the wiki's
// three (`ISystemAPI.cs` 1093, `LSLSystemAPI.cs` 21714-21725 at Pin10
// 7dbaf74dd6). The pin's body gates on the running event first and reads the
// record second: an event that is neither `ON_DAMAGE` nor `FINAL_DAMAGE`
// answers an empty list whatever the index is, an in-range index of a damage
// event answers the record's three fields, and an index outside the array
// answers the empty list (21717-21724).
//
// Ferroan posts neither damage event, so the gate reads false for every event
// it can post and this row's answer is the empty list — which is the pin's
// own answer inside a touch, inside a collision and at an index past the
// count, the three cases the row's recording names. The record's three fields
// are not carried: `ConvertDetectParams` copies them (`PhloxEngine.cs`
// 2502-2504) from `DamageDetectParams` (1914-1936, the fields at
// 1929-1931), which only the damage post builds, and `DetectRecord` holds no damage field for a record that can
// never carry one. docs/found/Q493.md carries the gap and what closing it
// needs: the two event kinds in the post vocabulary, the damage batch's three
// values on the record, and the gate's reading of the running event's kind.
// The gap is recorded as D-Q493-detected-damage-awaits-the-damage-events in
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
// The rule this row's own and the only one of the eight: `scene_detected_
// damage` in crates/ferroan-scene/src/frame.rs answers the pin's empty list,
// the gate's reading for an event Ferroan posts. The record half is
// `DetectVars`' in crates/ferroan-scripting/src/detect.rs, which bounds the
// index the script supplied before anything reads it.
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

// ferroan-binding id=49307 name=DETECTED_DAMAGE args=i result=list lsl=DetectedDamage cfn=ll_detected_damage tables=ll scene=read

int ll_detected_damage(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_DETECTED_DAMAGE, args);
}
