// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwMakeNotecard (Q561, P4.G27.5): the `iw` notecard, a different function
// from `osMakeNotecard` and sharing no code path with it at the pin
// (docs/found/Q537.md records the trap the name similarity is). The pin
// declares it `VarType.Void` over `VarType.String` and `VarType.List`
// (Defaults.cs 2540-2547 at Pin10 7dbaf74dd6, table index 359;
// ISystemAPI.cs 406), its shim converts the second argument with
// `ConvToLSLList` and the first with `ConvToString` and defers the call to
// the scheduler's async lane (`Shim_iwMakeNotecard`, SyscallShim.cs
// 4602-4614, the `RunAsync` the plan's table names), and the body
// (`LSLSystemAPI.cs` 5700-5768, the faithful Halcyon port) joins the list's
// items with a newline between them, refuses an empty name and a body past
// 65,536 UTF-16 units without a word, wraps the body in the Linden text
// version 2 document with the body's UTF-8 byte count on the length line and
// a closing brace and newline, stores the asset first — shouting `Notecard
// asset storage failed!` and making no inventory item when the store fails
// or answers empty — and only then adds the task item, whose description is
// the pin's `Script Generated Notecard` and whose base and current masks are
// `PermissionMask.All` without Export. A `ScriptSleep(5000)` rides the
// body's `finally`, so every path past the null-host return sleeps the five
// seconds; the null-host return itself (`m_host == null || World == null`,
// 5704) precedes the `try` and sleeps nothing.
//
// The write is scene state — the notecard lands in the script's prim's task
// inventory — so the call is a scene write (D39): the frame thread answers
// and applies it, the handler in
// crates/ferroan-scene/src/frame/scene_notecard_remote_script.rs runs the
// pin's refusal order, its null-host rule, the join and the cap, the
// document, the asset hand-off to the region's worker as the frame thread
// does no I/O (D6) and the item write, and the five seconds and the
// storage-failure shout ride the answer (`SceneAnswer::ValueDelayed`, the
// shape the pin's own `ScriptSleep` and `ShoutError` inside the call run).
// The pin's deferred store is the one piece the split cannot answer
// synchronously: the frame hands the asset to the worker and the item lands
// only when the hand-off was admitted, a refused or closed hand-off answering
// the pin's storage-failure outcome — the shout and no item — because the
// pin's own store failure makes no item; docs/found/Q561.md records the
// window that leaves.
//
// The entry goes on the `iw` table under both keys the table carries (D124):
// the full name the patched LSL compiler imports, bound by the generated
// `register_scene(L, "iw")`, and the cut name SLua scripts call, bound beside
// the other `iw` entries in `register_iw`. The function carries no gate: the
// plan's table names no `Allow_` line and the pin's body runs no `OsslCheck`
// (the `iw` table's generated arm carries no master-switch test either), and
// the list crosses the scene arena's charged walk the way every other list
// argument rides (Q432c), under the `script.scene-list-bytes` and
// `script.scene-list-depth` bounds the existing scene-list rows hold.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// the scene readers and the FERROAN_SCENE_* enum sit above. build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=56100 name=MAKE_NOTECARD_IW args=sl result=void lsl=iwMakeNotecard cfn=iw_make_notecard tables=iw scene=write

int iw_make_notecard(lua_State *L) {
    // The name is the pin's `ConvToString(p0)` argument of the shim: a
    // string, and a key or a number reads as the text the VM coerced it to.
    size_t name_len = 0;
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    // `Shim_iwMakeNotecard`'s `ConvToLSLList(p1)`: the list crosses through
    // the scene arena's charged walk, the same block every other list
    // argument rides (Q432c).
    scene_arena_drain();
    SceneArena *arena = scene_arena_new();
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_MAKE_NOTECARD_IW, args);
    scene_arena_free(arena);
    return result;
}