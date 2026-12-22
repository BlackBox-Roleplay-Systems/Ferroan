// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llPassCollisions (Q469, P4.G8.6): one integer argument, no answer. The
// pin's body is one line (`LSLSystemAPI.cs` 11354-11358 at Pin10
// 7dbaf74dd6): `m_host.PassCollisions = pass != 0`, with no null-host test -
// the property is the part's own (`SceneObjectPart.cs` 737, default false at
// 380, and the setter marks the group changed on a real change). What it
// answers is the collision door's: `SendCollisionEvent` (2937-2961) notifies
// the target prim and returns unless the target passes its collisions on, and
// only then notifies the root through the root's own filter. The records that
// event carries are stamped with the notifying part's link number and not the
// root's: `SendCollisionEvent` calls `CreateColliderArgs(root, colliders)` on
// itself, and `CreateDetObject`'s `linkNumber = LinkNum` (2860) reads that
// receiver's, so a child's door posts a root event whose records say 2 as well
// as the child's own (2903-2931). `docs/found/Q469.md`'s finding (2) is that
// finding and the recording's thirteen `record` lines all carry 2. The frame
// thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs stores the flag on the part.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=46903 name=PASS_COLLISIONS args=i result=void lsl=PassCollisions cfn=ll_pass_collisions tables=ll scene=write

int ll_pass_collisions(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_PASS_COLLISIONS, args);
}