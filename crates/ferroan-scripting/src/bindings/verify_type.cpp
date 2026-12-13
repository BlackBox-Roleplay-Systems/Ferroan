// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwVerifyType (P4.F1.11, Q345): a string and an integer (the type number),
// an integer result — the pin's type switch at LSLSystemAPI.cs 18350-18377,
// whose five named arms are `int.TryParse`, `float.TryParse`, `UUID.TryParse`,
// `Vector3.TryParse` and `Quaternion.TryParse`, with the numbers at
// SlConst.cs 409-415. The Rust body is crate::functions::verify_type; the
// pin's lines are cited there.
//
// The entry also goes on the SLua `iw` table through `register_iw` in
// executor.cpp, which creates that table (D124) and stays hand-written, under
// the two keys the convention gives an `iw` name: the cut name a scheduled
// SLua script calls (`iw.VerifyType`) and the full name the patched LSL
// compiler imports (`iw.iwVerifyType`, D167). The symbolic name carries the
// `IW_` prefix because that prefix is the one field that says an entry
// belongs on the second namespace, and tests/bindings_generated.rs ties
// `register_iw`'s hand-written list to the markers that carry it.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_int and
// pure_invoke are already defined and the FERROAN_PURE_* enum sits above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the marker below, so no shared file lists this
// binding. The row that adds one edits no shared listing on that side; its
// Rust body still goes into the `mod` declaration and the `pub(crate) use`
// list of src/functions/mod.rs, the one shared file a row edits.

// ferroan-binding id=34501 name=IW_VERIFY_TYPE rust=verify_type args=si result=int lsl=VerifyType cfn=iw_verify_type tables=ll

int iw_verify_type(lua_State *L) {
    size_t len = 0;
    FerroanPureArgs args{};
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return pure_invoke(L, FERROAN_PURE_IW_VERIFY_TYPE, args);
}