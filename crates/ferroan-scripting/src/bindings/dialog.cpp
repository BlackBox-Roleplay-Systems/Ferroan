// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llDialog (Q367, P4.F3.4): a key, a string, a list and an integer, no
// answer. The pin's signature is `void llDialog(key avatar, string message,
// list buttons, integer chat_channel)` (InWorldz.Phlox/Types/Defaults.cs
// 1749-1755 at Pin10 7dbaf74dd6, TableIndex 246); the body is
// `LSLSystemAPI.cs` 1724-1776: a null host returns (1726), a key
// `UUID.TryParse` refuses shouts `LSL Runtime Error: First parameter to
// llDialog needs to be a key` and returns with no sleep (1730), more
// than 12 buttons shouts and returns (1731), a blank label or one over
// 24 characters shouts and returns (1739-1740), an empty list becomes one
// `OK` (1744), an absent or child avatar returns with no shout and no sleep
// (1746-1747), the owner name is the owner presence's `Name` split on a
// space or the account service's first and last (1749-1762), and the send
// carries texture `UUID.Zero` (1764-1773) with `ScriptSleep(1000)` after it
// (1775). The refusals run through `LSLError` -> `ScriptShoutError` (269,
// 277), the DEBUG_CHANNEL shout the pin's `ShoutError` speaks (658-663).
//
// The pin's shim defers this call (`Shim_llDialog`, Glue/SyscallShim.cs
// 3531-3538, `Defer` 1125-1149): the script parks in Syscall and the body
// runs on the service lane when `NeedsService` (LSLSystemAPI.cs 147-153)
// says the owner account is not cached — false for a bad key, an absent or
// child avatar, or an owner presence in the region. Ferroan holds no owner
// account cache and no account service, so the condition this waits for is
// a state Ferroan never reaches and the body runs here as a scene call; the
// park, the lane and the deadline are Q273's mechanism (lane.rs), which
// `llGetNextEmail` rides, and this row's divergence is recorded in
// docs/found/Q367.md. What the two shapes share is every observable the
// recording carries: the deferred body runs the same rules against the same
// scene state, its `ScriptSleep` travels with the call's return
// (`ScriptSleep` 241-250's `ctx.AddDelay` path) and leaves the same wake,
// and its send reaches the same avatar.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules — the parse, the
// 12-button and 24-character label checks, the owner-name reads, the
// button rendering — and hands the send to the installed
// [`DialogDoor`](ferroan_scene::dialog::DialogDoor), which is the region's
// dialog module and viewer sends once a row mounts one. Nothing installs
// one in this row: the viewer packets are P4.F3.4a (Q368), so a shipped
// region runs the pin's null-client case — the presence gate passes, no
// send leaves, and the second still rides — and the recording's present
// sections are that gate proved with a spy door.
//
// The buttons ride the per-call arena registry Q505 settled (D181's Notes,
// and the walk Q432c shipped ahead of its first runtime test): the
// trampoline's arena is the registered heap `SceneArena` — drained before
// every raise the shim controls and cleared at this entry, freed on the
// success path below — and the walk charges the list under
// `script.scene-list-bytes` and `script.scene-list-depth` as every list
// argument does. The key rides the scene key reader: the pin's body takes
// the argument as a `key` and parses it itself (1730), so the text crosses
// whole and the handler runs the parse; a key the engine would not have
// built still reaches the handler, which answers the pin's shout for it.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_list, pure_string, pure_int, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum,
// the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no
// shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=36700 name=DIALOG args=ksli result=void lsl=Dialog cfn=ll_dialog tables=ll scene=write

int ll_dialog(lua_State *L) {
    // The registry's per-call clear (D181's Notes): a previous list call's
    // engine-reader raise may have left an arena for this entry to free.
    scene_arena_drain();
    FerroanSceneArgs args{};
    size_t len = 0;
    // The avatar rides the scene key reader into this trampoline's own
    // buffer, alive through the call: a key object answers its text — the
    // compact bytes formatted as the engine's key-to-string cast writes
    // them, a string or LSL-mode key as it is.
    char avatar_text[FERROAN_SCENE_KEY_BYTES + 1];
    const uint8_t *avatar = scene_key(L, 1, &len, avatar_text, sizeof(avatar_text));
    args.text[0] = avatar;
    args.text_len[0] = len;
    args.text_count = 1;
    size_t message_len = 0;
    const uint8_t *message = pure_string(L, 2, &message_len);
    args.text[1] = message;
    args.text_len[1] = message_len;
    args.text_count = 2;
    // The buttons ride the scene list walk in their own arena, the
    // particle-system binding's shape.
    SceneArena *arena = scene_arena_new();
    scene_list(L, 3, args, 0, *arena);
    args.ints[0] = pure_int(L, 4);
    args.int_count = 1;
    int32_t status = scene_invoke(L, FERROAN_SCENE_DIALOG, args);
    // The success path: the frame has answered and the Rust side has read
    // the block, so the arena goes now, and the count reads back to its
    // baseline.
    scene_arena_free(arena);
    return status;
}