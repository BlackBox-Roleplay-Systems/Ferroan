// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwStringCodec (P4.F1.14, Q349; hash arm P4.F1.14b, Q350): a string, the codec
// name, the operation and the extraParams list, a string result — Halcyon's
// alphabets and hash names over the pin's Codecs/HalcyonStringCodec.cs at Pin10
// 7dbaf74dd6, ported in crates/ferroan-scripting/src/halcyon.rs. The Rust body is
// crate::functions::string_codec_entry, which maps the port onto the outcome
// and answers the pin's two host effects; the pin's lines are cited there.
//
// The entry also goes on the SLua `iw` table through `register_iw` in
// executor.cpp, which creates that table (D124) and stays hand-written, under
// the two keys the convention gives an `iw` name: the cut name a scheduled
// SLua script calls (`iw.StringCodec`) and the full name the patched LSL
// compiler imports (`iw.iwStringCodec`, D167). The symbolic name carries the
// `IW_` prefix because that prefix is the one field that says an entry belongs
// on the second namespace, and tests/bindings_generated.rs ties
// `register_iw`'s hand-written list to the markers that carry it. The name the
// patched compiler declares is `slua-patch/ossl-builtins.txt` 110, so a bare
// LSL call reaches it and not register_ossl's placeholder.
//
// The list rides the per-call arena registry the way Q432d's polygon calls
// ride it: one registered `SceneArena` for the argument, drained before every
// raise the shim controls and cleared at this entry, freed on the success path
// below, and walked under `script.scene-list-bytes` and
// `script.scene-list-depth` — the walk's own charging, which is what bounds the
// entries before the codec's own `script.codec-list-entries` reads them.
//
// The sleep is this entry's other half. The pure path's contract carries a
// result, a shout and a kill and no sleep, so the milliseconds the codec wrote
// travel off a thread-local channel Rust owns and C++ reads: cleared before the
// call, so a call the generated arm refuses on its argument count cannot read
// the previous call's number, and taken after it and written onto the run's
// record exactly as `ll_xor_base64_strings` writes its 300. The record's `kind`
// tag is checked the same way there — the default-script and scheduled contexts
// take it, the region-start context keeps it out, and a null script or context
// records nothing. The wake itself is P4.23's table, so this records the number
// and does not park the script.
//
// Q350's hash arm added a killed call's other half: when the codec answers the
// null the VM refuses to push (a bad output codec, HalcyonStringCodec.cs
// 219-224 with Interpreter.Actions.cs 28-31), the arm's own shout parks on the
// thread-local channel beside the sleep's, and `pure_invoke`'s kill path in
// executor.cpp speaks it on DEBUG_CHANNEL before the stop — the pin's chat
// carries the shout line before the stop's line. This trampoline clears that
// channel before the call for the reason it clears the sleep's.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure site in
// executor.cpp, where FerroanPureArgs, pure_string, pure_int, pure_list,
// SceneArena, scene_arena_new, scene_arena_drain, scene_arena_free,
// pure_invoke, HostRecord and HostRecordKind are already defined and the
// FERROAN_PURE_* enum sits above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding. The row that adds one edits no shared listing
// on that side; its Rust body still goes into the `mod` declaration and the
// `pub(crate) use` list of src/functions/mod.rs, the one shared file a row
// edits.

// ferroan-binding id=34900 name=IW_STRING_CODEC rust=string_codec_entry args=ssil result=outcome lsl=StringCodec cfn=iw_string_codec tables=ll

int iw_string_codec(lua_State *L) {
    // A previous call's number must not survive into this one.
    ferroan_codec_sleep_clear();
    // Nor a previous killed call's parked shout (Q350): the kill path takes it,
    // and a call that never reaches the body must not leave one for a later
    // kill to speak.
    ferroan_codec_shout_clear();
    // The registry's per-call clear (D181's Notes): a previous list call's
    // engine-reader raise may have left arenas for this entry to free.
    scene_arena_drain();
    FerroanPureArgs args{};
    size_t len0 = 0;
    size_t len1 = 0;
    args.str[0] = pure_string(L, 1, &len0);
    args.str_len[0] = len0;
    args.str[1] = pure_string(L, 2, &len1);
    args.str_len[1] = len1;
    args.str_count = 2;
    args.ints[0] = pure_int(L, 3);
    args.int_count = 1;
    SceneArena *params = scene_arena_new();
    pure_list(L, 4, args, 0, *params);
    int status = pure_invoke(L, FERROAN_PURE_IW_STRING_CODEC, args);
    // The success path: the Rust side has read the block, so the arena goes now
    // and the count reads back to its baseline. A raise inside `pure_invoke`
    // drains it instead, and a killed script has no run to record a sleep on.
    scene_arena_free(params);
    const int32_t sleep_ms = ferroan_codec_sleep_take();
    if (sleep_ms > 0) {
        Script *script = Script::fromLuaState(L);
        if (script != nullptr) {
            void *context = script->getHostContext();
            if (context != nullptr) {
                auto *record = static_cast<HostRecord *>(context);
                if (record->kind == HostRecordKind::Say) {
                    record->sleep_ms = sleep_ms;
                }
            }
        }
    }
    return status;
}