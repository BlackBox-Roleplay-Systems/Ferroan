// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llPushObject (Q468, P4.G8.5): a key, two vectors and an integer, no
// answer. The pin's body (`LSLSystemAPI.cs` 6588-6695 at Pin10
// 7dbaf74dd6) refuses a null host, an id that does not parse
// (`UUID.TryParse`) or a zero id, resolves the target as an avatar
// (`World.GetScenePresence`) or a prim (`World.GetSceneObjectPart`), and
// applies the who-may-push rules the SL wiki's LlPushObject page describes:
// an object pushes its owner — an attachment pushing its wearer — wherever
// pushing is allowed, and on no-push land (the parcel's
// RestrictPushObject flag or the region's RestrictPushing setting) only its
// owner, the land's owner or an estate manager or owner may push; a prim
// target is allowed at once (6620). The impulse is attenuated past 17 m
// (6663-6674), turned by the target's own rotation when `local` is set
// (6685-6686 on the avatar, 2234-2235 of `SceneObjectPart.ApplyImpulse` on
// the prim), and delivered as `PhysicsActor.AddForce(applied, true)` on an
// avatar — `JoltCharacter.AddForce` (`JoltCharacter.cs` 477-482) divides it
// by the avatar's mass — or `ApplyImpulse(applied, local != 0)` on a prim.
// The third argument, `ang_impulse`, is never read in the body: Second Life
// ignores the angular part on an avatar and its attachments (the pin's
// `AddAngularForce`, `JoltCharacter.cs` 483, stays inert, and the prim path
// carries the linear impulse alone), so it crosses here as the marker's
// second vector and the frame's handler leaves it unread, as the pin's does.
// The id crosses as its text through the key reader that answers a script's
// own text for a string and the engine's hyphenated form for a compact key —
// the form `UUID.ToString()` writes, which is what the pin parses back.
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_push.rs runs those rules through the
// stored scene's own state and the frame's parcel and region records, and
// the push reaches the physics worker in the same call.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_vector, scene_int, scene_invoke, FERROAN_SCENE_KEY_BYTES and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding, and a scene binding's row edits no
// shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46800 name=PUSH_OBJECT args=kvvi result=void lsl=PushObject cfn=ll_push_object tables=ll scene=write

int ll_push_object(lua_State *L) {
    // The id is the engine's `key` parameter: the trampoline's own buffer
    // holds the compact form's rendered text, alive through the call, and the
    // cap stops a text past it before the bridge copies it.
    char key_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t key_len = 0;
    FerroanSceneArgs args{};
    const uint8_t *key = scene_key(L, 1, &key_len, key_text, sizeof(key_text));
    args.text[0] = key;
    args.text_len[0] = key_len;
    args.text_count = 1;
    // The pin's shim pops in reverse (`SyscallShim.cs` 2748-2757): the first
    // vector is the impulse and the second the `ang_impulse` the pin's body
    // never reads.
    scene_vector(L, 2, args, 0);
    scene_vector(L, 3, args, 1);
    scene_int(L, 4, args, 0);
    return scene_invoke(L, FERROAN_SCENE_PUSH_OBJECT, args);
}