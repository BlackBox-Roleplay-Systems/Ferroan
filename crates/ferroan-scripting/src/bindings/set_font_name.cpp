// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetFontName (P4.G16.2, Q523): the pin's body is
// `drawList + "FontName " + fontName + "; "` — the draw list's font name
// command, the name riding as itself, spaces and all, the pin validating
// nothing (LSLSystemAPI.cs 13914 at Pin10 7dbaf74dd6, declared
// ISystemAPI.cs 698, upstream YEngine OSSL_Api.cs 1376-1381). The entry
// lives on the `ossl` table under its full name (D167's OSSL routing,
// slua-patch/ossl-builtins.txt 360), id 52305 from this item's block. The
// Rust body crate::functions::os_set_font_name runs the pin's own
// `OsslCheck()` line through ossl_pure_gate_check, a denial answering as the
// pin's throw stop.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string and pure_invoke are
// already defined and the FERROAN_PURE_* enum sits above. build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding. The
// row that adds one edits no shared listing on that side; its Rust body
// still goes into the `mod` declaration and the `pub(crate) use` list of
// src/functions/mod.rs, the one shared file a row edits.

// ferroan-binding id=52305 name=OSSL_SET_FONT_NAME rust=os_set_font_name args=ss result=outcome lsl=osSetFontName cfn=os_set_font_name tables=ossl

int os_set_font_name(lua_State *L) {
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    args.str[1] = pure_string(L, 2, &len);
    args.str_len[1] = len;
    args.str_count = 2;
    return pure_invoke(L, FERROAN_PURE_OSSL_SET_FONT_NAME, args);
}