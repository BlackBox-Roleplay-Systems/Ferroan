// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osListenRegex (Q366, P4.F3.3): an OSSL listen registration with two regex
// filters. The pin's body (LSLSystemAPI.cs 14056-14064 at Pin10
// 7dbaf74dd6) runs the gate, then four refusals, then the same registration
// `llListen` runs:
//
//   OsslCheck(TlLow, "osListenRegex");                                  14058
//   if (ListenManager == null || m_host == null) return -1;             14059
//   if (!UUID.TryParse(ID, out keyID)) return -1;                       14060
//   if (bitfield & 1) try Create(name).IsMatch("") catch                14061
//       { ShoutError("Name regex is invalid."); return -1; }
//   if (bitfield & 2) try Create(msg).IsMatch("") catch                 14062
//       { ShoutError("Message regex is invalid."); return -1; }
//   return AddSavedListen(m_host.UUID, channelID, name, ID, keyID, msg,
//                         regexBitfield, null);                         14063
//
// The order is the contract and the recording holds it: the gate runs first,
// so under `Allow_osListenRegex = false` the script stops with the
// disabled-in-configuration text and never reaches a pattern check
// (docs/plans/PHASE4-FUNCTIONS-COMMS.md 74, 136). A bad key, an empty string
// included, answers -1 with no shout (14060). Each pattern check is
// `ScriptRegex.Create(...).IsMatch("")` — the engine's own 250 ms and
// `RegexOptions.None` (ScriptRegex.cs 21-26) — and its catch is bare, so any
// throw answers the fixed sentence and -1; the sentences carry no engine
// message (D131, section 10 item 10). `Add` stores a pattern only when its bit
// is set and the filter is not empty (PhloxListenManager.cs 288-289), so an
// empty name with bit 1 is the wildcard after the pattern check.
//
// Ferroan's frame thread answers the call (D39) and its handler in
// crates/ferroan-scene/src/frame/scene_listen.rs owns the region's
// `ListenManager`. The marker carries no `gate` key, so the generated arm runs
// the master-switch test in front of the bridge and the handler runs the pin's
// full `OsslCheck(TlLow, ...)` — the threat test and the shipped
// `Allow_osListenRegex` line, threat Low and shipped `true`
// (config-include/osslDefaultEnable.ini 118) — as the three creation stamps do
// (Q546). The two shouts are the handler's: a body that shouts beside its
// answer answers `SceneAnswer::ValueDelayed` with the sleep the pin's plain
// `ShoutError` (658-663) leaves at zero, and the shim speaks the text inside
// the call before the result pushes, which is where the pin's `ShoutError`
// lands. The engine declares the call
// `integer osListenRegex( integer channelID, string name, key ID, string msg,
// integer regexBitfield )` (ossl-builtins.txt 317), so the key crosses as text
// and the handler parses it; a key that does not parse reaches the handler as
// text, as 14060 requires.
//
// The session's live listen count (Q245's `SessionState.listens`) is fed by
// the answer this binding got, as `llListen`'s is: a positive handle is one
// the script holds and the -1 a gate refusal, a null host, a key that does not
// parse, a pattern that does not compile or a cap answers counts for nothing.
// `scene_invoke` returns 1 only for the integer this marker names, so the read
// below is that status' value and nothing else. `ferroan_session_listen_armed`
// is defined below this include site in executor.cpp, after `StartRecord`, and
// the signature is its own.
void ferroan_session_listen_armed(lua_State *L);

// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding. Q366's id block is 36600-36699.

// ferroan-binding id=36603 name=OS_LISTEN_REGEX args=isksi result=int lsl=osListenRegex cfn=os_listen_regex tables=ossl scene=write

int os_listen_regex(lua_State *L) {
    FerroanSceneArgs args{};
    // The LSL order is channelID, name, ID, msg, regexBitfield: the two
    // integers take the integer slots in that order and the three text and key
    // arguments take the text slots in theirs, as the generated arm's count
    // check reads them.
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 5);
    args.int_count = 2;
    size_t len = 0;
    const uint8_t *name = pure_string(L, 2, &len);
    args.text[0] = name;
    args.text_len[0] = len;
    args.text_count = 1;
    char id_text[FERROAN_SCENE_KEY_BYTES + 1];
    const uint8_t *id = scene_key(L, 3, &len, id_text, sizeof(id_text));
    args.text[1] = id;
    args.text_len[1] = len;
    args.text_count = 2;
    const uint8_t *msg = pure_string(L, 4, &len);
    args.text[2] = msg;
    args.text_len[2] = len;
    args.text_count = 3;
    int pushed = scene_invoke(L, FERROAN_SCENE_OS_LISTEN_REGEX, args);
    if (pushed == 1 && lua_tonumberx(L, -1, nullptr) > 0.0) {
        ferroan_session_listen_armed(L);
    }
    return pushed;
}