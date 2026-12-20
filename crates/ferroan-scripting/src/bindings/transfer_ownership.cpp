// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llTransferOwnership (Q451, the P4.G6.5 row): both forms, in the one
// trampoline the arity tells apart — `llTransferOwnership(key agent, integer
// flags, list options)` (integer, the pin's `LSLSystemAPI.cs` 10615-10652 at
// Pin10 7dbaf74dd6) and `llTransferOwnership(string destination)` (integer,
// 21668-21706). The three-argument body refuses in the pin's order: no host
// or group (-6), an attachment (-7), non-empty options and unknown or
// combined flags (-1, 10621-10623), an unparseable or zero agent and an
// absent or child agent (-2, 10624-10626), the owner or the effective
// transfer right (-6, 10628-10629), a COPY flag without the copy right (-6,
// 10630), then flags 0 hands the calling object to the present wearer the
// way the scene sells an object "Original" (`GiveToTempWearer` 3977-4010 —
// the owner change, the propagate loop, the script item's grant reset, the
// `Changed.OWNER` event at 3999, the sale reset and the full update) and
// TAKE or COPY runs the region's inventory module over the object, with the
// object leaving the scene only once the agent has it (10642-10651). The
// one-argument body has no presence test at all: the raw `OwnerMask` transfer
// bit (21679), the owner test (21688), then the owner, last owner and
// inventory owner moved per part and the group's full update scheduled
// (21691-21699) — no `Changed.OWNER` event and no copy, and the answer is 1
// for a present or an absent agent alike.
//
// The declarations are the pin's compiler table (`Defaults.cs` 4624-4630,
// TableIndex 654, `llTransferOwnership__3` at 6986-6992, TableIndex 983);
// the pinned engine's `builtins.txt` carries only the three-argument form
// (its line 510), and `slua-patch/ll-builtins.txt` restores the one-argument
// form the way Q367's `llMapBeacon` does — the arity resolves the two. The
// engine's key parameter is why the agent rides the scene key reader here and
// the handler runs the pin's `UUID.TryParse` on the text it answers — the
// split `llReturnObjectsByOwner`'s trampoline takes for the same reason
// (Q456) — while the one-argument body takes a `string` and parses it itself,
// so its destination crosses as text whole.
//
// The frame thread answers this call (D39): the row's handlers, designed to
// live in crates/ferroan-scene/src/frame/scene_derez_transfer_ownership.rs,
// run the pin's chain against the stored scene. The flags-0 leg rides the
// frame's own buy path's owner change — the door Q711's `buy_original`
// commits through, which is the owner-write mechanism the pin's `SetOwner`
// and propagate loop need — and the TAKE and COPY legs ride the frame's
// derez-copy door, the one Q456's return and Q657's parcel return use. The
// pin's TAKE leg then deletes the object, and the pin's delete takes the
// group's script instances with it (Scene.cs 2938-2939) — Ferroan's
// deletion paths have no counterpart to that leg, which is what the
// recording's parked-script silence carries; docs/found/Q451.md records the
// gap.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_key, pure_string, pure_int,
// scene_list, the scene arena and scene_invoke and the FERROAN_SCENE_* enum
// sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the markers below, so no shared
// file lists this binding, and a scene binding's row edits no shared Rust
// file at all: the answer is the frame's handler. The two markers share one
// trampoline, one `lsl` name and one table and build.rs registers the entry
// once, as `osStringSubString`'s two do; the ids carry the two bodies.

// ferroan-binding id=45102 name=TRANSFER_OWNERSHIP args=kil result=int lsl=TransferOwnership cfn=ll_transfer_ownership tables=ll scene=write
// ferroan-binding id=45103 name=TRANSFER_OWNERSHIP_DEST args=s result=int lsl=TransferOwnership cfn=ll_transfer_ownership tables=ll scene=write

int ll_transfer_ownership(lua_State *L) {
    int n = lua_gettop(L);
    if (n == 1) {
        // The one-argument form: `llTransferOwnership(string destination)`,
        // the pin's body parsing the text itself (21676), so it crosses whole
        // — the shape `llInstantMessage`'s trampoline takes for the same
        // split, as Q456's owner note records.
        FerroanSceneArgs args{};
        size_t len = 0;
        const uint8_t *dest = pure_string(L, 1, &len);
        args.text[0] = dest;
        args.text_len[0] = len;
        args.text_count = 1;
        return scene_invoke(L, FERROAN_SCENE_TRANSFER_OWNERSHIP_DEST, args);
    }
    if (n == 3) {
        // The three-argument form: (key agent, integer flags, list options).
        // The registry's per-call clear (D181's Notes): a previous list call's
        // engine-reader raise may have left an arena for this entry to free.
        // The options' walk charges every element against
        // `script.scene-list-bytes` and its nesting against
        // `script.scene-list-depth` before the block is copied, so a script's
        // own list size is bounded here and not in the handler
        // (docs/LIMITS.md). The pin's body reads the options' length and no
        // element (10621), and the flags ride the integer slot.
        scene_arena_drain();
        FerroanSceneArgs args{};
        SceneArena *arena = scene_arena_new();
        size_t len = 0;
        char agent_text[FERROAN_SCENE_KEY_BYTES + 1];
        const uint8_t *agent = scene_key(L, 1, &len, agent_text, sizeof(agent_text));
        args.text[0] = agent;
        args.text_len[0] = len;
        args.text_count = 1;
        args.ints[0] = pure_int(L, 2);
        args.int_count = 1;
        scene_list(L, 3, args, 0, *arena);
        int result = scene_invoke(L, FERROAN_SCENE_TRANSFER_OWNERSHIP, args);
        // The success path: the frame has answered and the Rust side has read
        // the block, so the arena goes now, and the count reads back to its
        // baseline.
        scene_arena_free(arena);
        return result;
    }
    luaL_error(L, "llTransferOwnership takes one or three arguments");
    return 0;
}