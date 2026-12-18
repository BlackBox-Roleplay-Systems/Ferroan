// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osDrawScaleTransform (P4.G16.2, Q523): the pin's body is
// `drawList + "ScaleTransf " + x + "," + y + ";"`, each float through its
// own `ToString()` — .NET's shortest round-tripping spelling under the
// harness culture (LSLSystemAPI.cs 13880 at Pin10 7dbaf74dd6, declared
// ISystemAPI.cs 685, upstream YEngine OSSL_Api.cs 1254-1259). The answer
// carries no trailing space after its semicolon. The entry lives on the
// `ossl` table under its full name (D167's OSSL routing,
// slua-patch/ossl-builtins.txt 347), id 52302 from this item's block, and
// the marker is the widened pure grammar's first two-float call — the two
// float slots `MAX_PURE_FLOAT_ARGS` holds, which Q523's transforms named.
// The Rust body crate::functions::os_draw_scale_transform runs the pin's
// own `OsslCheck()` line through ossl_pure_gate_check, a denial answering
// as the pin's throw stop.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_float and
// pure_invoke are already defined and the FERROAN_PURE_* enum sits above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the marker below, so no shared file lists this
// binding. The row that adds one edits no shared listing on that side; its
// Rust body still goes into the `mod` declaration and the
// `pub(crate) use` list of src/functions/mod.rs, the one shared file a row
// edits.

// ferroan-binding id=52302 name=ODRAW_SCALE_TRANSFORM rust=os_draw_scale_transform args=sff result=outcome lsl=osDrawScaleTransform cfn=os_draw_scale_transform tables=ossl

int os_draw_scale_transform(lua_State *L) {
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    args.floats[0] = pure_float(L, 2);
    args.floats[1] = pure_float(L, 3);
    args.float_count = 2;
    return pure_invoke(L, FERROAN_PURE_ODRAW_SCALE_TRANSFORM, args);
}