// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetObjectDetails (Q496, the G12.2 object-details row's read): a key and
// the parameter list, a list answer. The pin's body is `LSLSystemAPI.cs`
// 11418-11489 at Pin10 7dbaf74dd6, with the avatar's own at 11492-11542:
// an unparseable or zero key, or no parameters, answers the empty list; a
// key that is a presence answers the avatar's details, one that is a part
// answers its group's, and one that is neither answers the empty list. Each
// parameter becomes one answer in order, and a parameter .NET cannot convert
// to an Int32 is skipped without an answer (`continue`, 11440), so the list
// is not always as long as the parameters.
//
// The four script-accounting codes the row's split moved to Q772 — 9
// (`OBJECT_RUNNING_SCRIPT_COUNT`), 11 (`OBJECT_SCRIPT_MEMORY`), 12
// (`OBJECT_SCRIPT_TIME`) and 10001 (`IW_OBJECT_SCRIPT_MEMORY_USED`), all
// read through `ScriptTotal` (11389-11416) — are answered by the frame's
// handler from the per-item engine accounting Q772 publishes through the
// shared run-time state; docs/found/Q772.md records the engine's side and
// docs/found/Q496.md the split that moved the four here. The frame thread
// answers this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// resolves the key and walks the parameters.
//
// The key argument crosses through `scene_key` and the list argument through
// `scene_list`, both under the same arena (D181's registry, settled by Q505):
// the entry drain runs before the first arena is registered, so neither frees
// the other. This row carries a key argument, as Q443's remote-data row does,
// and takes it through the `scene_key` that stands below `render_uuid_text` in
// executor.cpp:
// `luaSL_checkuuid` answers a
// compressed key's 16 binary bytes and `strlen` truncates them at the first
// zero byte, so a nil or leading-zero key would have crossed as the empty text
// `(key)""` is. The reader now stores those as the canonical UUID text in its
// own `std::string` in the arena — the shape the Rust side reads as one run —
// as the walk's `LST_KEY` arm already did for an answer.
//
// The two readers' slots are counted per kind and not per argument:
// `scene_key` numbers the text and key slots and sets `text_count` to
// `slot + 1`, and `scene_list` numbers the list slots and sets `list_count`
// to `slot + 1`. A marker carrying a key and a list therefore gives the list
// slot 0 as well, and the generated dispatch — which compares the marker's
// six counts against what the readers left — would read a list at slot 1 as
// two lists and refuse the call before the frame ever saw it. The refusal
// surfaces as the engine's generic "runtime error", with no text naming the
// count, so the slot is the first thing to check when a marker with two kinds
// of argument faults.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_key,
// scene_list, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and
// a scene binding's row edits no shared Rust file for its answer: the answer
// is the frame's handler.

// ferroan-binding id=49604 name=GET_OBJECT_DETAILS args=kl result=list lsl=GetObjectDetails cfn=ll_get_object_details tables=ll scene=read

int ll_get_object_details(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_OBJECT_DETAILS, args);
    scene_arena_free(arena);
    return result;
}