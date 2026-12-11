// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSendRemoteData (Q443, the P4.G5.1 remote-data row's outbound send): the
// key channel, the destination, the integer and the data text, in the LSL
// signature's order (`key llSendRemoteData(key channel, string dest,
// integer idata, string sdata)`, Defaults.cs 1798-1804 at Pin10
// 7dbaf74dd6; grammar/funcs.txt 255), and a key answer — the request id's
// text. The pin's body (LSLSystemAPI.cs 15511-15534) returns the all-zeros
// key text and sleeps three seconds when the module is absent (15517),
// returns the empty text without sleeping when its own outbound pre-check
// refuses the destination (15521-15522 — `OutboundAllowed` 15193-15202,
// which answers yes when no HTTP module is registered), and otherwise
// sleeps three seconds (15523) and returns the request id's text the module
// answered, the all-zeros text included when the module's own filter
// refused (`XMLRPCModule.cs` 385-389). An exception answers the sleep and
// the all-zeros text (15531-15532). Ferroan does not replicate the pre-check:
// the module's own filter applies, so the empty-text no-sleep refusal has no
// Ferroan path (docs/found/Q443.md records the divergence), and every answer
// this trampoline receives sleeps.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs the module's `send_remote_data`
// through the installed [`RemoteDataDoor`] — the send runs inline in the
// call, as the module's own contract states (docs/found/Q568.md) — and
// answers the request id's text, the all-zeros text on a filter refusal.
// The pin sleeps before the send and this sleeps after it; both park the
// script for the same three seconds around a send that completes inside the
// call, so the recording cannot tell them apart. The module's bound
// refusals (the 8,192-byte text cap and the outbound queue cap, under
// their own limit ids) answer the refusal, which stops the script: the pin
// bounds nothing here, and a refusal is Ferroan's own bound reporting
// through the frame's established shape.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// the scene readers and the FERROAN_SCENE_* enum sit above. build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and
// a scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=44301 name=SEND_REMOTE_DATA args=ksis result=key lsl=SendRemoteData cfn=ll_send_remote_data tables=ll scene=write

int ll_send_remote_data(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    // The key channel rides the scene key reader: the engine answers a key
    // object's or a string's own text, and the cap refuses a key past it.
    // The channel is the raw text on the wire — the method name when it is
    // not a UUID (`XMLRPCModule.cs` 706-711) — so any text is admissible.
    const uint8_t *channel = scene_key(L, 1, &len);
    args.text[0] = channel;
    args.text_len[0] = len;
    args.text_count = 1;
    const uint8_t *dest = pure_string(L, 2, &len);
    args.text[1] = dest;
    args.text_len[1] = len;
    args.text_count = 2;
    args.ints[0] = pure_int(L, 3);
    args.int_count = 1;
    const uint8_t *sdata = pure_string(L, 4, &len);
    args.text[2] = sdata;
    args.text_len[2] = len;
    args.text_count = 3;
    int pushed = scene_invoke(L, FERROAN_SCENE_SEND_REMOTE_DATA, args);
    // The pin's ScriptSleep(3000) (15517, 15523, 15531) through the engine's
    // own sleep the llSleep binding writes: the drive reads it at the slice
    // boundary and parks the session for the three seconds.
    Script *script = Script::fromLuaState(L);
    if (script != nullptr) {
        script->setSleep(script->getSleep() + 3.0f);
    }
    // The pushed key answer is the trampoline's return: the request id's
    // text, or the all-zeros text the module's filter refusal answered.
    return pushed;
}