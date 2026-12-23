// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetFontSize (P4.G16.2, Q523): the pin's body is
// `drawList + "FontSize " + fontSize + "; "` — the draw list's font size
// command, the integer riding as itself, the pin validating nothing
// (LSLSystemAPI.cs 13912 at Pin10 7dbaf74dd6, declared ISystemAPI.cs 697,
// upstream YEngine OSSL_Api.cs 1368-1373). The entry lives on the `ossl`
// table under its full name (D167's OSSL routing,
// slua-patch/ossl-builtins.txt 359), id 52304 from this item's block. The
// Rust body crate::functions::os_set_font_size runs the pin's own
// `OsslCheck()` line through ossl_pure_gate_check, a denial answering as the
// pin's throw stop.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_int and
// pure_invoke are already defined and the FERROAN_PURE_* enum sits above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the marker below, so no shared file lists this
// binding. The row that adds one edits no shared listing on that side; its
// Rust body still goes into the `mod` declaration and the
// `pub(crate) use` list of src/functions/mod.rs, the one shared file a row
// edits.

// ferroan-binding id=52304 name=OSSL_SET_FONT_SIZE rust=os_set_font_size args=si result=outcome lsl=osSetFontSize cfn=os_set_font_size tables=ossl

int os_set_font_size(lua_State *L) {
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return pure_invoke(L, FERROAN_PURE_OSSL_SET_FONT_SIZE, args);
}