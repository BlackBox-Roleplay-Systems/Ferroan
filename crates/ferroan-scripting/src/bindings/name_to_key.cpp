// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llName2Key (Q484b): one text, a key answer. The pin's body is
// `LSLSystemAPI.cs` 5169-5192 at Pin10 7dbaf74dd6: a name that is null or
// whitespace answers the zero key with no lookup at all (5172); every other
// name is trimmed and split on `' '` and `'.'` into at most two parts with
// empty ones dropped, the first part the first name and the second the last, a
// name with no second part answering `"Resident"` as its last (5173-5175); the
// region's non-child presences are then scanned for the pair under
// `StringComparison.InvariantCultureIgnoreCase` and the first match answers
// (5177-5186); and only then does the account service get asked,
// `GetUserAccount(scopeID, firstName, lastName)` for its `PrincipalID`, or the
// zero key for a null account (5188-5191).
//
// A name that is not whitespace and whose characters are all separators splits to
// an empty array at the pin and 5174's `parts[0]` raises
// `IndexOutOfRangeException` on it. A name that is only whitespace never reaches
// the split: 5172 answers it the zero key, and the frame's handler carries that
// guard too. The probe is in `docs/found/Q484b.md` and the bug is recorded under
// `docs/tranquillity-bugs/`. Ferroan refuses the call, which stops the script
// as the pin's exception stops it.
//
// The text crosses through `scene_text`, whose reader carries the chunk cap the
// pure path uses (executor.cpp 2668-2677), so the name is bounded before the
// frame is asked. The engine declares
// `key llName2Key( string name )` at `builtins.txt` 321 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread answers this call
// (D39).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// pure_string, scene_text, scene_key, scene_arena_drain, scene_arena_new,
// scene_arena_free, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its
// answer: the answer is the frame's handler in
// crates/ferroan-scene/src/frame/scene_name_requests.rs (D39: the frame owns
// the scene state, and the script thread blocks for the answer).

// ferroan-binding id=48405 name=NAME2KEY args=s result=key lsl=Name2Key cfn=ll_name2_key tables=ll scene=read

int ll_name2_key(lua_State *L) {
    FerroanSceneArgs args{};
    // `ConvToString(p0)`: the name the body trims, splits and scans.
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_NAME2KEY, args);
}