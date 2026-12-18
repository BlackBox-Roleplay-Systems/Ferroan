// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osDrawPolygon (P4.G16.1's worked example, Q522, via Q432d need 2): the
// draw list and the two point lists — the pure path's first list-carrying
// binding, and with it `pure_list`'s first runtime caller. The pin's body
// (LSLSystemAPI.cs 13900-13910 at Pin10 7dbaf74dd6) is `OsslPolygon` with
// the "Polygon" keyword: mismatched lengths or fewer than three points
// answer the empty string with no draw list, else the pairs, each element
// through `GetLSLStringItem`. The Rust body is
// crate::functions::os_draw_polygon; the entry lives on the `ossl` table
// under its full name (D167's OSSL routing, `slua-patch/ossl-builtins.txt`
// 299), and the id carries Q432d's block, 43206.
//
// The list rides the per-call arena registry Q505 settled (D181's Notes,
// and the walk Q432d's grammar admits on the pure path): each list argument
// owns a registered `SceneArena` — drained before every raise the shim
// controls and cleared at this entry, freed on the success path below — and
// `pure_invoke` drains both before its raises, the pure path's half of the
// guard. One arena per list is the two-list shape the scene path already
// carries (set_keyframed_motion's frames and options): a walk appends only
// to its own arena, so the segment the block's pointer marks is exactly the
// list it names. The walk is the scene walk whole: the same charging under
// script.scene-list-bytes and script.scene-list-depth, the same refusals
// naming the path they fired on.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_list, SceneArena,
// scene_arena_new, scene_arena_drain, scene_arena_free and pure_invoke are
// already defined and the FERROAN_PURE_* enum sits above. build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding. The
// row that adds one edits no shared listing on that side; its Rust body still
// goes into the `mod` declaration and the `pub(crate) use` list of
// src/functions/mod.rs, the one shared file a row edits.

// ferroan-binding id=43206 name=OSSL_DRAW_POLYGON rust=os_draw_polygon args=sll result=outcome lsl=osDrawPolygon cfn=os_draw_polygon tables=ossl

int os_draw_polygon(lua_State *L) {
    // The registry's per-call clear (D181's Notes): a previous list call's
    // engine-reader raise may have left arenas for this entry to free.
    scene_arena_drain();
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    SceneArena *xs = scene_arena_new();
    SceneArena *ys = scene_arena_new();
    pure_list(L, 2, args, 0, *xs);
    pure_list(L, 3, args, 1, *ys);
    int status = pure_invoke(L, FERROAN_PURE_OSSL_DRAW_POLYGON, args);
    // The success path: the Rust side has read the block, so the arenas go
    // now, and the count reads back to its baseline.
    scene_arena_free(xs);
    scene_arena_free(ys);
    return status;
}