// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetPrimFloatOnWater (Q533, P4.G18.4): one integer, no answer. The pin's
// body is `osSetPrimFloatOnWater(int floatYN)` (LSLSystemAPI.cs
// 12689-12693 at Pin10 7dbaf74dd6): the `OsslCheck(TlVeryLow,
// "osSetPrimFloatOnWater")` threat gate (OsslGate.cs 121-128 — the VeryLow
// ceiling the shipped default carries, so a shipped region runs the body),
// then `m_host?.ParentGroup?.RootPart?.SetFloatOnWater(floatYN)`: the call
// always routes to the script's part's GROUP ROOT, a child's script included,
// and a null host, group or root runs nothing. The root's
// `SceneObjectPart.SetFloatOnWater` (SceneObjectPart.cs 3791-3797) reads its
// `PhysActor` and only a part that holds one takes
// `pa.FloatOnWater = (floatYN == 1)` — the strict `== 1`, so 2 and -1 are
// false there exactly as 0 is — and `PhysicsActor.FloatOnWater` is the
// set-only virtual that returns (PhysicsActor.cs 541): under Jolt, the only
// module Ferroan runs (D9), the flag is stored nowhere and every body stays
// bit-identical (P3.88, Q575; `fixtures/jolt-record/float-on-water.txt`),
// which is why this row's recording carries the call, the gate and the
// part's unchanged state rather than a stored flag. The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame.rs resolves
// the host's root and forwards `(root, floatYN == 1)` to the worker's
// `Physics::set_scene_prim_float_on_water` — the seam Q575 left for this row,
// which answers a placed and an unplaced part alike, the pin's two no-op
// branches — and a refusal the worker answers is logged as the water push and
// the inertia hand-off log theirs, never a stop the pin has no equivalent
// of.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int and
// scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler. The `ossl` table's arm
// runs the master-switch test the marker's table names (the pin's `OsslCheck`
// gate at the top of the body) before the block is decoded, as the generated
// dispatch does for every `ossl` scene marker; the VeryLow threat test rides
// with the handler, which carries the calling part's owner as the pin's
// `Test` reads `m_host.OwnerID`.

// ferroan-binding id=53302 name=SET_PRIM_FLOAT_ON_WATER args=i result=void lsl=osSetPrimFloatOnWater cfn=os_set_prim_float_on_water tables=ossl scene=write

int os_set_prim_float_on_water(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_PRIM_FLOAT_ON_WATER, args);
}