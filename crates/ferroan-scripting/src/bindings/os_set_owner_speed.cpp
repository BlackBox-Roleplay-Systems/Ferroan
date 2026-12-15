// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetOwnerSpeed (Q533, P4.G18.4): one float, no answer. The pin's body is
// `osSetOwnerSpeed(float SpeedModifier)` (LSLSystemAPI.cs 12672-12678 at
// Pin10 7dbaf74dd6): the `OsslCheck(TlModerate, "osSetOwnerSpeed")` threat
// gate (OsslGate.cs 121-128, the frame handler runs it and a denial stops the
// script with the pin's text), then the cap `if (SpeedModifier > 4)
// SpeedModifier = 4;` — a strict `>`, so 4 itself and every value below it,
// negative and zero included, pass through untouched, and the comparison is
// false for a NaN, which the field then stores as it is — then the presence
// `World.GetScenePresence(m_host.OwnerID)` finds, the script's own part's
// owner and not an argument, — none is also nothing — takes
// `avatar.SpeedModifier = SpeedModifier` (`ScenePresence.cs` 1149-1153, the
// same plain field `osSetSpeed` writes, capped here and uncapped there).
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules against the presence's
// `Motion::speed_modifier`, the field Q574 left without a writer and this row
// writes; the scaled walk and run intent is `AddNewMovement`'s product
// (ScenePresence.cs 4022), which the frame's motion port already scales.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_float
// and scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler. The `ossl` table's arm
// runs the master-switch test the marker's table names (the pin's `OsslCheck`
// gate at the top of the body) before the block is decoded, as the generated
// dispatch does for every `ossl` scene marker; the Moderate threat test rides
// with the handler, which carries the calling part's owner as the pin's
// `Test` reads `m_host.OwnerID`.

// ferroan-binding id=53301 name=SET_OWNER_SPEED args=f result=void lsl=osSetOwnerSpeed cfn=os_set_owner_speed tables=ossl scene=write

int os_set_owner_speed(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_OWNER_SPEED, args);
}