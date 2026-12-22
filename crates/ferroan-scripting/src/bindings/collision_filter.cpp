// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llCollisionFilter (Q469, P4.G8.6): a name, an id and an accept flag, no
// answer. The pin's body (`LSLSystemAPI.cs` 11338-11347 at Pin10
// 7dbaf74dd6) parses the id with `UUID.TryParse` - an id that does not parse
// leaves `UUID.Zero`, which the call then passes as the empty string - and
// lowercases the name with the invariant culture (`(name ?? "")
// .ToLower(CultureInfo.InvariantCulture)`), then hands the three to the host's
// `SetCollisionFilter` (`SceneObjectPart.cs` 2787-2815), which packs the pair
// into a type and a string: both empty is type 0 on accept and -1 on reject
// (the disable-all the engine's own drop answers), a name alone 11 or 1, an
// id alone 12 or 2, and both 13 or 3 with the stored string being the name
// and the id's canonical text concatenated. The id crosses here as its text,
// through the key reader that answers a script's own text for a string and
// the engine's hyphenated form for a compact key - the form
// `UUID.ToString()` writes, which is what the pin stores and compares
// (`CollisionFilteredOut`, 2823-2845, compares names case-insensitively).
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs stores the pair on the part, and the
// change reaches the viewers with the frame's next offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_key, scene_int, scene_invoke, FERROAN_SCENE_KEY_BYTES and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding, and a scene binding's row edits no
// shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46902 name=COLLISION_FILTER args=ski result=void lsl=CollisionFilter cfn=ll_collision_filter tables=ll scene=write

int ll_collision_filter(lua_State *L) {
    // The name is the pin's first argument: a string, and a key or a number
    // reads as the text the VM coerced it to.
    size_t name_len = 0;
    FerroanSceneArgs args{};
    const uint8_t *name = pure_string(L, 1, &name_len);
    args.text[0] = name;
    args.text_len[0] = name_len;
    args.text_count = 1;
    // The id is the engine's `key` parameter: the trampoline's own buffer
    // holds the compact form's rendered text, alive through the call, and the
    // cap stops a text past it before the bridge copies it.
    char id_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t id_len = 0;
    const uint8_t *id = scene_key(L, 2, &id_len, id_text, sizeof(id_text));
    args.text[1] = id;
    args.text_len[1] = id_len;
    args.text_count = 2;
    scene_int(L, 3, args, 0);
    return scene_invoke(L, FERROAN_SCENE_COLLISION_FILTER, args);
}