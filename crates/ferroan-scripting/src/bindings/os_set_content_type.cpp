// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetContentType (Q844b, P4.33b): the os* form of the content-type store.
// The declaration is `osSetContentType(key id, string type)` (ScriptSyntax.xml
// 9208-9215 at Pin10 7dbaf74dd6; the function is not in funcs.txt, which
// carries the LSL names only) and the body is `LSLSystemAPI.osSetContentType`
// (LSLSystemAPI.cs 12681-12686): `OsslCheck(ThreatLevel.Severe,
// "osSetContentType")` first, then an id that does not parse as a UUID
// returns, and the rest hands `type` to `UrlModule.HttpContentType` (UrlModule.cs
// 378-391) **as given** — no mime map, and no zero-UUID test, which is the one
// thing `llSetContentType` (LSLSystemAPI.cs 15354-15374) does that this does
// not. `OSSL_Api.osSetContentType` (OSSL_Api.cs 4561-4565) is the same shape.
// The shim is inline (`SyscallShim.Shim_osSetContentType`, 8045-8050).
//
// `tables=ossl` and no `gate=` key: the body opens with a gate test, so the
// generator puts the master-switch test in front of this arm as it does every
// other gated `ossl`-table scene marker (Q530's shape, Q253), and the
// handler runs the per-function half at the pin's `Severe` threat level. The
// pin's own shipped configuration carries `Allow_osSetContentType = false`
// (`config-include/osslDefaultEnable.ini` 230), so on a stock region the gate
// refuses and the script stops before the module is reached. The recording now
// holds that refusal three times over, in the three gate sections that follow
// its run of sixteen requests: the shipped `false`, which stops the script with
// `osSetContentType disabled in region configuration`; the calling part's own
// owner key, which the gate accepts and the script runs on; and a stranger's
// key, which stops it with `osSetContentType permission denied`. The sixteen
// requests are all under the line set true, where the mime string is stored as
// given, and not one of them is refused.
//
// `scene=write` because the call changes the module's stored request. The
// trampoline is a fragment of the shim's one translation unit, included by the
// generated ferroan_bindings.inc at the register_scene site in executor.cpp,
// where FerroanSceneArgs, scene_key, scene_text and scene_invoke sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding.

// ferroan-binding id=84403 name=OS_SET_CONTENT_TYPE args=ks result=void lsl=osSetContentType cfn=os_set_content_type tables=ossl scene=write

int os_set_content_type(lua_State *L) {
    FerroanSceneArgs args{};
    char id_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t id_len = 0;
    args.text[0] = scene_key(L, 1, &id_len, id_text, sizeof(id_text));
    args.text_len[0] = id_len;
    args.text_count = 1;
    scene_text(L, 2, args, 1);
    return scene_invoke(L, FERROAN_SCENE_OS_SET_CONTENT_TYPE, args);
}