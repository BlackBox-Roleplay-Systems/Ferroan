// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llTransferOwnership (Q451, the P4.G6.5 row): both forms, in the one
// trampoline the arity tells apart — `llTransferOwnership(key agent, integer
// flags, list options)` (integer, the pin's `LSLSystemAPI.cs` 10615-10652 at
// Pin10 7dbaf74dd6) and `llTransferOwnership(string destination)` (integer,
// 21668-21706). The two forms cross differently because the pin's two shims
// run them differently: the three-argument shim defers its body to the
// service lane (`Defer(self, "llTransferOwnership", args, body, -6, false)`,
// SyscallShim.cs 7547-7552, the deferral advisor's default arm deferring the
// name, LSLSystemAPI.cs 91-177), so this trampoline parks the call on the
// lane and the frame thread answers it late; the one-argument shim runs
// inline (SyscallShim.cs 7156-7160), so the one-argument branch stays a
// synchronous scene call the frame thread answers inside the call.
//
// The three-argument body refuses in the pin's order: no host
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
// The options argument is the one LSL type the lane's wire does not carry,
// and the pin's body reads the options' length and no element (10621), so
// the trampoline derives it into the integer the wire does carry: a list
// becomes 1 when it holds an element and 0 when it is empty, and nil becomes
// 0 the way the pin's `options != null` test lets null through the length
// gate. Any other type stays and the lane's argument readers refuse it with
// their own message; the compiler's declared `list` parameter is what keeps
// that from reaching a script.
//
// The declarations are the pin's compiler table (`Defaults.cs` 4624-4630,
// TableIndex 654, `llTransferOwnership__3` at 6986-6992, TableIndex 983);
// the pinned engine's `builtins.txt` carries only the three-argument form
// (its line 510), and `slua-patch/ll-builtins.txt` restores the one-argument
// form the way Q367's `llMapBeacon` does — the arity resolves the two. The
// engine's key parameter is why the agent rides the lane's key reader and
// the handler runs the pin's `UUID.TryParse` on the text it answers — the
// split `llReturnObjectsByOwner`'s trampoline takes for the same reason
// (Q456) — while the one-argument body takes a `string` and parses it itself,
// so its destination crosses as text whole.
//
// The frame thread answers both forms, in the row's module
// crates/ferroan-scene/src/frame/scene_derez_transfer_ownership.rs. The
// three-argument handler runs the pin's chain against the stored scene: the
// flags-0 leg rides the frame's give-to-temp-wearer door and the TAKE and
// COPY legs ride the frame's derez-copy door, the one Q456's return and
// Q657's parcel return use. The pin's TAKE leg then deletes the object, and
// the pin's delete takes the group's script instances with it (Scene.cs
// 2938-2939) — Ferroan's deletion door records the group's script ends the
// same way (Q841), so the parked call's session ends with the object and the
// answer lands on a session that is gone: the script never resumes, which is
// the recording's take-section silence and its `(no interpreter)` state.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, pure_string, scene_invoke and the
// FERROAN_SCENE_* enum sit above, along with the lane's park
// (`ferroan_lane_park`, forward-declared above the include). build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the marker below. The one-argument marker carries the scene
// call; the three-argument form has no marker of its own — it is no scene
// call — and `register_transfer_ownership` in executor.cpp registers the one
// trampoline over the generated entry with the lane's continuation, after
// `register_scene(L, "ll")` has run.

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
        // The three-argument form: (key agent, integer flags, list options),
        // parked on the service lane as the pin's shim defers it. The options
        // are the one argument the lane's wire does not carry, and the pin's
        // body reads their length and no element (10621): a list becomes the
        // integer the wire carries, 1 when it holds an element and 0 when it
        // is empty, and nil becomes 0 the way the pin's `options != null`
        // test lets null through the length gate. Any other type stays and
        // the lane's argument readers refuse it with their own message.
        // The derived integer rides the engine's own integer push, the push
        // `push_start_change` and the engine's LSL code use (llsl.cpp
        // 1374-1386): the VM tags a bare `lua_pushinteger` number as a
        // float, and the park's wire reader types each argument by
        // `luaSL_lsl_type`, which answers LST_FLOATINGPOINT for that tag and
        // LST_INTEGER only for the engine's — so a plain push would wire the
        // derived value as a float and the body's integer reader would refuse
        // it.
        if (lua_isnil(L, 3)) {
            luaSL_pushnativeinteger(L, 0);
            lua_replace(L, 3);
        } else if (lua_istable(L, 3)) {
            // An LSL list is a Lua table, the basis `stat_list_length` reads
            // on, and the raw length is the element count.
            luaSL_pushnativeinteger(L, lua_objlen(L, 3) > 0 ? 1 : 0);
            lua_replace(L, 3);
        }
        return ferroan_lane_park(L, "llTransferOwnership", std::strlen("llTransferOwnership"));
    }
    luaL_error(L, "llTransferOwnership takes one or three arguments");
    return 0;
}