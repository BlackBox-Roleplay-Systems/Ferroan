// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAccel (Q465b, the P4.G8.2b body acceleration readout, taken up by Q934):
// no arguments, a vector answer in metres per second squared. The pin's body is
// `llGetAccel()` (LSLSystemAPI.cs 2128-2133 at Pin10 7dbaf74dd6):
// `m_host?.ParentGroup`, and a null group, an attachment or a part that is not
// its group's root all answer Vector3.Zero (2130-2131, the child gate the SL
// wiki line above it names), and otherwise `m_host.Acceleration`
// (SceneObjectPart.cs 1123-1149) — the actor's drained value while its actor is
// physical, and the part's own cached one otherwise.
//
// Unlike its two siblings this binding has **no** wearer branch and **no**
// redirect: `llGetVel` answers a worn group's wearer (Q465a) and `llGetOmega`
// reads the root while the script may sit in a child, and `llGetAccel` does
// neither — the attachment and the child are the two gates that answer zero.
// The id is the family's own: 46501 of the 46500-46509 block Q465 took nine ids
// from, the one it left free for this row (docs/found/Q465.md 3 and 24).
//
// The handler is this row's own module,
// crates/ferroan-scene/src/frame/scene_acceleration.rs, on the frame thread
// (D39: it owns the scene state). The value it reads is not a body read: Jolt
// keeps no acceleration, so `ScenePrimState::acceleration` is what
// `RegionScene::drain_accelerations` stored at the last heartbeat
// (crates/ferroan-physics/src/native.rs), and Q934's third finding is that the
// drain samples the whole heartbeat and not its last step.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46501 name=GET_ACCEL args= result=vector lsl=GetAccel cfn=ll_get_accel tables=ll scene=read

int ll_get_accel(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_ACCEL, args);
}