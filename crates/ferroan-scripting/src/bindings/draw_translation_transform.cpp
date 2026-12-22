// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osDrawTranslationTransform (P4.G16.2, Q523): the pin's body is
// `drawList + "TransTransf " + x + "," + y + ";"`, each float through its
// own `ToString()` — .NET's shortest round-tripping spelling under the
// harness culture (LSLSystemAPI.cs 13882 at Pin10 7dbaf74dd6, declared
// ISystemAPI.cs 686, upstream YEngine OSSL_Api.cs 1262-1267). The answer
// carries no trailing space after its semicolon. The entry lives on the
// `ossl` table under its full name (D167's OSSL routing,
// slua-patch/ossl-builtins.txt 348), id 52303 from this item's block, on
// the two float slots like osDrawScaleTransform's. The Rust body
// crate::functions::os_draw_translation_transform runs the pin's own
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

// ferroan-binding id=52303 name=ODRAW_TRANSLATION_TRANSFORM rust=os_draw_translation_transform args=sff result=outcome lsl=osDrawTranslationTransform cfn=os_draw_translation_transform tables=ossl

int os_draw_translation_transform(lua_State *L) {
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    args.floats[0] = pure_float(L, 2);
    args.floats[1] = pure_float(L, 3);
    args.float_count = 2;
    return pure_invoke(L, FERROAN_PURE_ODRAW_TRANSLATION_TRANSFORM, args);
}