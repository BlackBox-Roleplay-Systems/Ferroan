// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osIsUUID (P4.F1.11, Q345): one string argument, an integer result — the
// pin's `UUID.TryParse(text, out _) ? 1 : 0` (LSLSystemAPI.cs 12340-12343).
// The Rust body is crate::functions::is_uuid; the pin's line is cited there.
//
// The entry belongs to the `ossl` table, the one the patched compiler
// imports every `os*` call from (D167, Q418), and `register_numeric` in
// executor.cpp binds it there before `register_ossl` runs its placeholder
// pass. The generated `register_pure` fills `ll`, the one table this marker
// names, which is where Q341's fifteen bindings sit; the marker carries no
// other table because the scan's cross-check ties every marker's tables to
// the tables the `register_pure` call sites pass, and those are `ll` alone
// (tests/bindings_generated.rs).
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

// ferroan-binding id=34500 name=OS_IS_UUID rust=is_uuid args=s result=int lsl=osIsUUID cfn=os_is_uuid tables=ll

int os_is_uuid(lua_State *L) {
    size_t len = 0;
    FerroanPureArgs args{};
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    return pure_invoke(L, FERROAN_PURE_OS_IS_UUID, args);
}