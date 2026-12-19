// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetPenColour (P4.G16.2, Q523): the pin's body is
// `drawList + "PenColour " + colour + "; "` — the deprecated British
// spelling of the pen-colour command, the colour riding as itself and the
// renderer accepting `PenColour` (LSLSystemAPI.cs 13930 at Pin10
// 7dbaf74dd6, declared ISystemAPI.cs 704, upstream YEngine OSSL_Api.cs
// 1449-1455). The Phlox body — the reference (D124) — carries no shout:
// unlike YEngine's at 1452, it neither warns nor deprecates aloud, and the
// recording follows Phlox. The entry lives on the `ossl` table under its
// full name (D167's OSSL routing, slua-patch/ossl-builtins.txt 364), id
// 52307 from this item's block. The Rust body
// crate::functions::os_set_pen_colour runs the pin's own `OsslCheck()` line
// through ossl_pure_gate_check, a denial answering as the pin's throw stop.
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

// ferroan-binding id=52307 name=OSSL_SET_PEN_COLOUR rust=os_set_pen_colour args=ss result=outcome lsl=osSetPenColour cfn=os_set_pen_colour tables=ossl

int os_set_pen_colour(lua_State *L) {
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    args.str[1] = pure_string(L, 2, &len);
    args.str_len[1] = len;
    args.str_count = 2;
    return pure_invoke(L, FERROAN_PURE_OSSL_SET_PEN_COLOUR, args);
}