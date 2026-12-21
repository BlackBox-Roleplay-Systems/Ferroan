// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osDrawLine (P4.G16.1's worked example, Q522, via Q432d need 2): one entry
// for both LSL forms, the arity telling them apart — five arguments are
// `osDrawLine(drawList, startX, startY, endX, endY)` (LSLSystemAPI.cs
// 13886 at Pin10 7dbaf74dd6, the move and the line as one command), three
// are `osDrawLine(drawList, endX, endY)` (13888, the line to the pen's
// current point). The ossl-builtins file declares both signatures (291-292)
// and the patched compiler picks the form by argument count, as it does for
// the other overloads. The five-argument form is the widened pure integer
// cap's first consumer: four integer slots behind the draw list, where the
// Q432c grammar held two.
//
// The entry lives on the `ossl` table under its full name: the patched
// compiler imports `ossl.osDrawLine` (D167's OSSL routing). The two ids
// carry one trampoline and one registration, so this file holds two markers
// on the `SubStringIndex` arity-dispatch pattern (id 7 and 11): id 43203 for
// the five-argument body crate::functions::os_draw_line and id 43204 for the
// three-argument body crate::functions::os_draw_line_to. Both markers name
// the same `cfn`, `lsl` and tables, and build.rs registers the entry once.
// Both bodies are the pin's string builds, gated by the pin's own `OsslCheck()`
// line, which the Rust bodies run (Q432d's need 2 bodies open with it).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_int and
// pure_invoke are already defined and the FERROAN_PURE_* enum sits above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the markers below, so no shared file lists this
// binding. The row that adds one edits no shared listing on that side; its
// Rust body still goes into the `mod` declaration and the
// `pub(crate) use` list of src/functions/mod.rs, the one shared file a row
// edits.

// ferroan-binding id=43203 name=ODRAW_LINE rust=os_draw_line args=siiii result=outcome lsl=osDrawLine cfn=os_draw_line tables=ossl
// ferroan-binding id=43204 name=ODRAW_LINE_TO rust=os_draw_line_to args=sii result=outcome lsl=osDrawLine cfn=os_draw_line tables=ossl

int os_draw_line(lua_State *L) {
    int n = lua_gettop(L);
    if (n == 5 || n == 3) {
        FerroanPureArgs args{};
        size_t len = 0;
        args.str[0] = pure_string(L, 1, &len);
        args.str_len[0] = len;
        args.str_count = 1;
        args.ints[0] = pure_int(L, 2);
        args.ints[1] = pure_int(L, 3);
        args.int_count = 2;
        if (n == 5) {
            args.ints[2] = pure_int(L, 4);
            args.ints[3] = pure_int(L, 5);
            args.int_count = 4;
            return pure_invoke(L, FERROAN_PURE_ODRAW_LINE, args);
        }
        return pure_invoke(L, FERROAN_PURE_ODRAW_LINE_TO, args);
    }
    luaL_error(L, "osDrawLine takes three or five arguments");
    return 0;
}