// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llReturnObjectsByID (Q456, the P4.G7.4 row's by-id return): one list of
// keys, answering the pin's `int` — the number of objects handed to the
// return, or one of the `ERR_*` codes. The pin's body is
// `LSLSystemAPI.cs` 14818-14874 at Pin10 7dbaf74dd6, over the same eight
// helpers `llReturnObjectsByOwner` shares (14612-14734), and it reads every
// element through `LSLList.GetLSLStringItem` (`Types/LSLList.cs` 437-462)
// before `UUID.TryParse` (14833), so one element that is not a key refuses
// the whole call with `ERR_MALFORMED_PARAMS` and nothing moves. A link
// child's key answers the child's own group once, as
// `World.GetSceneObjectPart(targetId).ParentGroup` does (14843-14844), and a
// linkset rides once however many of its keys the list names (14846). The
// declaration is `ISystemAPI.cs` 920 (`int llReturnObjectsByID(LSLList
// objects)`); the pinned engine's own table declares the same one list
// parameter (builtins.txt 378). The pin's own test for both functions is
// `Tests/InWorldz.Phlox.Tests/ReturnObjectsTests.cs`.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_return_objects.rs runs the pin's
// chain against the stored scene and the return rides the frame's own
// derez-copy door, the one Q657's parcel return and the autoreturn sweep
// use. The `AddReturn` record between the pin's throttle charge and its
// `DeRezObjects` has no Ferroan owner yet (docs/found/Q657.md), and the
// frame batches one job for every admitted root where the pin calls
// `DeRezObjects` once per object; docs/found/Q456.md records both.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=45601 name=RETURN_OBJECTS_BY_ID args=l result=int lsl=ReturnObjectsByID cfn=ll_return_objects_by_id tables=ll scene=write

int ll_return_objects_by_id(lua_State *L) {
    // The registry's per-call clear (D181's Notes): a previous list call's
    // engine-reader raise may have left an arena for this entry to free. The
    // list's walk charges every element against `script.scene-list-bytes`
    // and its nesting against `script.scene-list-depth` before the block is
    // copied, so a script's own list size is bounded here and not in the
    // handler (docs/LIMITS.md).
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_list(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_RETURN_OBJECTS_BY_ID, args);
    // The success path: the frame has answered and the Rust side has read the
    // block, so the arena goes now, and the count reads back to its baseline.
    scene_arena_free(arena);
    return result;
}