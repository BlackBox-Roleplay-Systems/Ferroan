// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osDrawResetTransform (P4.G16.2, Q523): the pin's body is the one
// expression `drawList + "ResetTransf;"` — the draw list's transform reset,
// and the one command of the twelve whose answer carries no trailing space
// after its semicolon (LSLSystemAPI.cs 13876 at Pin10 7dbaf74dd6, declared
// ISystemAPI.cs 683, upstream YEngine OSSL_Api.cs 1238-1243). The entry
// lives on the `ossl` table under its full name (D167's OSSL routing,
// slua-patch/ossl-builtins.txt 345), id 52300 from this item's block, and
// the Rust body crate::functions::os_draw_reset_transform runs the pin's own
// `OsslCheck()` line — the master switch alone — through
// ossl_pure_gate_check, a denial answering as the pin's throw stop.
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

// ferroan-binding id=52300 name=ODRAW_RESET_TRANSFORM rust=os_draw_reset_transform args=s result=outcome lsl=osDrawResetTransform cfn=os_draw_reset_transform tables=ossl

int os_draw_reset_transform(lua_State *L) {
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    return pure_invoke(L, FERROAN_PURE_ODRAW_RESET_TRANSFORM, args);
}