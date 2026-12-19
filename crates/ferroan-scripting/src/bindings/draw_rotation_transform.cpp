// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osDrawRotationTransform (P4.G16.2, Q523): the pin's body is
// `drawList + "RotTransf " + x + ";"`, the float's own `ToString()` text —
// .NET's shortest round-tripping spelling under the harness culture, so
// 90.0 answers `90` and not YEngine's `"{0:0.000000}"` fixed six
// (LSLSystemAPI.cs 13878 at Pin10 7dbaf74dd6, declared ISystemAPI.cs 684,
// upstream YEngine OSSL_Api.cs 1246-1251, whose LSL_Float argument formats
// at LSL_Types.cs 3180-3183). The answer carries no trailing space
// after its semicolon. The entry lives on the `ossl` table under its full
// name (D167's OSSL routing, slua-patch/ossl-builtins.txt 346), id 52301
// from this item's block, and the pure path's float reader crosses here:
// `pure_float`'s number check and its `narrow_to_float` range arm, as
// Q432d's pen-colour alpha carried the kind first. The Rust body
// crate::functions::os_draw_rotation_transform runs the pin's own
// `OsslCheck()` line through ossl_pure_gate_check, a denial answering as the
// pin's throw stop.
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

// ferroan-binding id=52301 name=ODRAW_ROTATION_TRANSFORM rust=os_draw_rotation_transform args=sf result=outcome lsl=osDrawRotationTransform cfn=os_draw_rotation_transform tables=ossl

int os_draw_rotation_transform(lua_State *L) {
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    args.floats[0] = pure_float(L, 2);
    args.float_count = 1;
    return pure_invoke(L, FERROAN_PURE_ODRAW_ROTATION_TRANSFORM, args);
}