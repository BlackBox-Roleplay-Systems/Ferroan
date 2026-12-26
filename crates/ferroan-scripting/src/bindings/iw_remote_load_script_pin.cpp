// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwRemoteLoadScriptPin (Q561, P4.G27.5): the `iw` form of the remote
// script load, the pin's own signature the one that answers — an integer,
// not the `ll` form's void. The pin declares it `VarType.Integer` over
// `VarType.Key`, `VarType.String` and three `VarType.Integer`s (Defaults.cs
// 3654-3661 at Pin10 7dbaf74dd6, table index 518; ISystemAPI.cs 915 — the
// interface's `string target` and the table's `VarType.Key` are the same
// argument read two ways, and the engine's builtins carry the key form,
// ossl-builtins.txt 139), its shim runs the body inline and pushes the
// result (`Shim_iwRemoteLoadScriptPin`, SyscallShim.cs 6091-6102), and the
// body (`LSLSystemAPI.cs` 2969-2972) hands all five arguments to the shared
// `RemoteLoadScriptPin` (2979-3074) with `doShout` false — the flag that
// suppresses the two `Script update denied` shouts and nothing else. The
// shared implementation runs the same refusals in the same order as the
// `ll` form (Q452's row): a zero pin, an unparseable target, a target the
// scene does not resolve, a target owned by someone else, the script's own
// part, a missing script item in the source's task inventory (`Type == 10`),
// a destination without Modify, a destination with no pin set and a
// destination whose pin differs — every early refusal shouting or saying its
// own text unconditionally, the `llRemoteLoadScriptPin: ` prefix and all,
// and only the two pin gates' denials gated by `doShout`: the `iw` form
// answers `-2` for no pin set and `-1` for a mismatch in silence where the
// `ll` form shouts (the pin's own test reads exactly that split,
// RemoteLoadPinTests.cs 43-58). The passing path returns `1`, a refusal `0`,
// and every path — the refusals included — ends in `ScriptSleep(3000)`
// (3073, and 2984, 2991, 3000, 3006, 3012 and 3035 for the early refusals'
// own), the engine's `NextWakeup` overwritten by the last sleep, so the 15
// ms a throttled say or shout leaves under it is subsumed (docs/found/Q452.md
// records the arithmetic; the pin's own rig reads 3015).
//
// The frame thread answers this call (D39), and the answer is the same core
// the `ll` form runs: the handler in
// crates/ferroan-scene/src/frame/scene_notecard_remote_script.rs delegates
// to Q452's `scene_remote_load_script_pin`, which runs the refusal chain
// against the stored scene in the pin's order and answers the outcome code
// (0 the passing path, 1 to 9 the pin's nine refusals, 10 and 11 Ferroan's
// own — the start queue full and the part's task inventory at its cap,
// reported on their limit ids, docs/found/Q452.md). This trampoline turns
// the code into the pin's own return and the pin's own chat: the code the
// marker's `int` answer carries is popped here, the two pin-gate codes ride
// to the script as `-2` and `-1` with no shout at all — the `doShout` false
// of the pin's call — the early refusals speak the `ll` form's texts
// verbatim on the pin's own channels (the `llSay` texts with the raw argument
// as the script wrote it, the not-found's target in the pin's
// `destId.ToString()` spelling, `canonical_uuid_text` mirroring the pin's
// `UUID.TryParse` acceptance), the passing path answers `1`, and Ferroan's
// two own codes answer `0` behind the same texts the `ll` form speaks, the
// pin's `catch` (3065-3070) having no synchronous counterpart to hear
// instead (docs/found/Q561.md records the mapping). The sleep is the
// trampoline's, written through the engine's own sleep the way the `ll`
// form's binding writes it: the drive reads it at the slice boundary and
// parks the session for the three seconds, accumulating as Q443's and Q452's
// trampolines do — the pin's overwrite divergence the Q452 sleep bullet
// records, cited there.
//
// The entry goes on the `iw` table under both keys the table carries (D124):
// the full name the patched LSL compiler imports, bound by the generated
// `register_scene(L, "iw")`, and the cut name SLua scripts call, bound beside
// the other `iw` entries in `register_iw`. The function carries no gate: the
// plan's table names no `Allow_` line and the pin's body runs no `OsslCheck`.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler and the mapping this file carries.

// ferroan-binding id=56101 name=REMOTE_LOAD_SCRIPT_PIN_IW args=ksiii result=int lsl=iwRemoteLoadScriptPin cfn=iw_remote_load_script_pin tables=iw scene=write

// `host_shout` and `host_say` are defined below this include site
// (executor.cpp); `canonical_uuid_text` above it. The signatures are their
// own, and the definitions follow these declarations in the same
// translation unit.
void host_shout(lua_State *L, const std::string &detail);
void host_say(lua_State *L, int32_t channel, const std::string &text);
bool canonical_uuid_text(const char *text, size_t len, char *out);

// The frame's outcome codes are Q452's, the handler's mirror of the pin's
// paths (see remote_load_script_pin.cpp above for the chain); the pin's
// return values this trampoline answers are `1` for the passing path, `-1`
// for the mismatch and `-2` for the no-pin-set (the `doShout` false of the
// pin's call suppressing only those two codes' shouts) and `0` for every
// refusal.
int iw_remote_load_script_pin(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    // The target rides the scene key reader into this trampoline's own
    // buffer, alive through the call: a key object answers its text — the
    // compact bytes rendered as the engine's key-to-string cast writes them
    // — and a string or LSL-mode key answers as it is, which is the form the
    // pin's boundary carries (the scene readers' comment, executor.cpp).
    char target_text[FERROAN_SCENE_KEY_BYTES + 1];
    const uint8_t *target = scene_key(L, 1, &len, target_text, sizeof(target_text));
    args.text[0] = target;
    args.text_len[0] = len;
    args.text_count = 1;
    const uint8_t *name = pure_string(L, 2, &len);
    args.text[1] = name;
    args.text_len[1] = len;
    args.text_count = 2;
    args.ints[0] = pure_int(L, 3);
    args.ints[1] = pure_int(L, 4);
    args.ints[2] = pure_int(L, 5);
    args.int_count = 3;
    int pushed = scene_invoke(L, FERROAN_SCENE_REMOTE_LOAD_SCRIPT_PIN_IW, args);
    // The generated arm admitted the frame's answer as the marker's `int`:
    // the outcome code, popped here and answered as the pin's return value
    // the marker's `result=int` pushes.
    if (pushed == 1) {
        int32_t code = lua_tointegerx(L, -1, nullptr);
        lua_pop(L, 1);
        int32_t ret = 0;
        switch (code) {
        case 0:
            // The pin's passing path (its `ret = 1`, 3042).
            ret = 1;
            break;
        case 1:
            // LSLSystemAPI.cs 2983: the zero pin, shouted unconditionally.
            host_shout(L, "llRemoteLoadScriptPin: PIN cannot be zero.");
            break;
        case 2: {
            // 2990: the unparseable target, on llSay's channel with the raw
            // text as the script wrote it — the pin concatenates the target
            // it was handed, not a parsed id.
            std::string text = "Could not parse key ";
            text.append(reinterpret_cast<const char *>(args.text[0]), args.text_len[0]);
            host_say(L, 0, text);
            break;
        }
        case 3: {
            // 2999: the target the scene does not resolve, the pin's
            // `destId.ToString()` — the dashed lowercase spelling of the
            // parsed target, which `canonical_uuid_text` mirrors.
            std::string text = "llRemoteLoadScriptPin: Target prim [";
            char canonical[37];
            if (canonical_uuid_text(
                    reinterpret_cast<const char *>(args.text[0]), args.text_len[0], canonical)) {
                text.append(canonical);
            } else {
                // The frame answers this code only after its own parse of
                // the same text succeeded, and the mirror and that parse
                // agree on every input the frame can admit; a disagreement
                // is the mirror's bug, and the raw text answers it rather
                // than kill the script over one.
                text.append(reinterpret_cast<const char *>(args.text[0]), args.text_len[0]);
            }
            text.append("] not found.");
            host_shout(L, text);
            break;
        }
        case 4:
            // 3005: the target owned by someone else.
            host_shout(L, "llRemoteLoadScriptPin: Target prim ownership does not match.");
            break;
        case 5:
            // 3011: the script's own part.
            host_shout(L, "llRemoteLoadScriptPin: Target prim cannot be the source prim.");
            break;
        case 6: {
            // 3034: the name the source's task inventory does not hold, on
            // llSay's channel with the raw name.
            std::string text = "Could not find script ";
            text.append(reinterpret_cast<const char *>(args.text[1]), args.text_len[1]);
            host_say(L, 0, text);
            break;
        }
        case 7:
            // 3046: the destination without Modify. The pin's
            // `ScriptShoutError`, unconditional: `doShout` gates only the two
            // pin-gate denials (3049-3058), and the pin's own test reads this
            // one as the denial the `iw` form still says
            // (RemoteLoadPinTests.cs 50-56).
            host_shout(L, "llRemoteLoadScriptPin: Destination lacks Modify permission.");
            break;
        case 8:
            // 3051: the destination with no pin set — the pin's `ret = -2`,
            // its shout behind `doShout`, which the `iw` call passes false:
            // the code rides to the script in silence.
            ret = -2;
            break;
        case 9:
            // 3056: the destination whose pin differs — the pin's `ret = -1`,
            // the same gated shout, silent here.
            ret = -1;
            break;
        case 10:
            // Ferroan's own, where the pin's `catch` (3065-3070) has no
            // synchronous counterpart: the start queue is full, the copied
            // item stays and the call answers the pin's `0` behind the text
            // the `ll` form's case 10 speaks, on this row's limit id
            // (`region.remote-load-jobs`, docs/found/Q452.md).
            host_shout(L, "llRemoteLoadScriptPin: the remote-load start queue is full");
            break;
        case 11:
            // Ferroan's own, the task-inventory cap the pin does not have
            // (`object.task-items`): the part holds no room, nothing is
            // copied and nothing is posted, and the call answers the pin's
            // `0` behind the `ll` form's case-11 text.
            host_shout(L, "llRemoteLoadScriptPin: the part holds no room for another task item");
            break;
        default:
            // The handler answers no other code; an unknown one is the
            // internal mismatch the tests hold out, and the call answers the
            // pin's refusal `0` silently rather than die on a text neither
            // side wrote.
            break;
        }
        luaSL_pushnativeinteger(L, ret);
    }
    // The pin's ScriptSleep(3000) runs on every path (3073, and the early
    // refusals' own at 2984, 2991, 3000, 3006, 3012 and 3035), through the
    // engine's own sleep the `ll` form's trampoline writes: the drive reads
    // it at the slice boundary and parks the session for the three seconds.
    Script *script = Script::fromLuaState(L);
    if (script != nullptr) {
        script->setSleep(script->getSleep() + 3.0f);
        // The trampoline's sleep is one the host glue wrote for
        // the script: the drive marks it and serves it as the
        // script's park, and drops an unmarked sleep as the
        // engine's (Q630a).
        mark_host_sleep(script);
    }
    return pushed == 1 ? 1 : 0;
}