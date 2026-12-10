// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// One entry for two LSL functions (P4.F1.12, Q346). `osStringLastIndexOf`
// imports `ossl.osStringLastIndexOf` (the compiler strips `os`, D167) and the
// builtins file declares both forms: three arguments are
// `osStringLastIndexOf(src, value, ignorecase)` and five are
// `osStringLastIndexOf(src, value, offset, count, ignorecase)`. The arity
// tells them apart, the way `llSubStringIndex`'s two and four arguments do,
// and a call with another count is not a call to either function.
//
// Both markers name one trampoline, one `lsl` name and one table, and
// build.rs registers the entry once; the two ids carry the two bodies. Id
// 34604's three-argument form answers
// crate::functions::os_string_last_index_of, an integer. Id 34605's
// five-argument form answers crate::functions::os_string_last_index_of_range_entry,
// an `Outcome` that carries the pin's window throw, and this is the row's
// kill (TB167): the pin's `String.LastIndexOf(value, offset, count)` throws
// `ArgumentOutOfRangeException` when the clamped backward window would start
// before the string, and the scheduler stops the script with the message. So
// the trampoline asks `pure_invoke` to mark the fault with the text the body
// wrote before it raises, the way `ll_modpow` marks its zero modulus, and
// `handler_killed` reads it back. `result=outcome` lets the body carry that
// text; no other marker of this row needs it.
//
// The name is gated: the pin's `OsslCheck()` is the function's first
// statement, so the trampoline makes the master-switch stop before it reads
// an argument (executor.cpp's `ossl_gate_stop`, Q418) — after the arity
// check, which is not a call to either function and so never reaches the
// gate.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_int, pure_invoke
// and ossl_gate_stop are already declared and the FERROAN_PURE_* enum sits
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the markers below, so no shared
// file lists this binding. The row that adds one edits no shared listing on
// that side; its Rust bodies still go into the `mod` declaration and the
// `pub(crate) use` list of src/functions/mod.rs, the one shared file a row
// edits.

// ferroan-binding id=34604 name=OS_STRING_LAST_INDEX_OF rust=os_string_last_index_of args=ssi result=int lsl=osStringLastIndexOf cfn=ll_os_string_last_index_of tables=ossl
// ferroan-binding id=34605 name=OS_STRING_LAST_INDEX_OF_RANGE rust=os_string_last_index_of_range_entry args=ssiii result=outcome lsl=osStringLastIndexOf cfn=ll_os_string_last_index_of tables=ossl

int ll_os_string_last_index_of(lua_State *L) {
    int n = lua_gettop(L);
    if (n != 3 && n != 5) {
        luaL_error(L, "osStringLastIndexOf takes three or five arguments");
        return 0;
    }
    ossl_gate_stop(L);
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    size_t value_len = 0;
    args.str[1] = pure_string(L, 2, &value_len);
    args.str_len[1] = value_len;
    args.str_count = 2;
    if (n == 5) {
        args.ints[0] = pure_int(L, 3);
        args.ints[1] = pure_int(L, 4);
        args.ints[2] = pure_int(L, 5);
        args.int_count = 3;
        // The five-argument form's window throw is the kill (TB167): the Rust
        // body answers `Outcome::Throw` with the exact .NET message, and the
        // fault is marked at the raise so `handler_killed` reads it back and
        // the region path speaks the pin's shout.
        return pure_invoke(L, FERROAN_PURE_OS_STRING_LAST_INDEX_OF_RANGE, args,
                           /* kill_on_throw = */ true);
    }
    args.ints[0] = pure_int(L, 3);
    args.int_count = 1;
    return pure_invoke(L, FERROAN_PURE_OS_STRING_LAST_INDEX_OF, args);
}