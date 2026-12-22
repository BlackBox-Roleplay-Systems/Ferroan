// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetPenColor (P4.G16.2's worked example, Q523, via Q432d need 3): the
// pin's three overloads — the colour-name form (LSLSystemAPI.cs 13918,
// `Defaults.cs` 6323-6341's `osSetPenColor`), the vector form (13920,
// `osSetPenColor__2`) and the vector plus alpha form (13923-13928,
// `osSetPenColor__3`) — at Pin10 7dbaf74dd6. The compiler picks the form by
// argument count and type and imports the one name; this trampoline makes
// the same reading at run time — arity two with a string second argument is
// the name form, arity two with a vector is the vector form, arity three
// with a vector and a number is the alpha form, and anything else raises.
// The three markers are the shared-entry case Q432c's grammar admits
// (`SubStringIndex`'s two ids ahead of it): one file, one trampoline, one
// registration at the smallest id, three generated dispatch arms.
//
// The ids carry Q432d's block — 43207 the name form, 43208 the vector form
// and 43209 the alpha form — and the entries live on the `ossl` table under
// the full name (D167's OSSL routing, `slua-patch/ossl-builtins.txt` 303,
// 304 and 355). The vector form's bodies delegate in Rust to the alpha
// form with 1.0, as the pin's does, so the gate runs once per call in the
// body the delegation lands on. The pure path's float and vector readers
// cross here for the first time: `pure_float`'s number check and
// `luaL_checkvector`'s type check, as the scene readers' do, and the block's
// slots the markers cap.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_float,
// pure_vector, LUA_TVECTOR and pure_invoke are already defined and the
// FERROAN_PURE_* enum sits above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the
// markers below, so no shared file lists this binding. The row that adds
// one edits no shared listing on that side; its Rust body still goes into
// the `mod` declaration and the `pub(crate) use` list of
// src/functions/mod.rs, the one shared file a row edits.

// ferroan-binding id=43207 name=OSSL_SET_PEN_COLOR rust=os_set_pen_color_name args=ss result=outcome lsl=osSetPenColor cfn=os_set_pen_color tables=ossl
// ferroan-binding id=43208 name=OSSL_SET_PEN_COLOR_VECTOR rust=os_set_pen_color_vector args=sv result=outcome lsl=osSetPenColor cfn=os_set_pen_color tables=ossl
// ferroan-binding id=43209 name=OSSL_SET_PEN_COLOR_ALPHA rust=os_set_pen_color_alpha args=svf result=outcome lsl=osSetPenColor cfn=os_set_pen_color tables=ossl

int os_set_pen_color(lua_State *L) {
    int top = lua_gettop(L);
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    if (top == 2 && lua_type(L, 2) == LUA_TSTRING) {
        // The colour-name form: the colour rides as itself, the pin's body
        // validating nothing.
        args.str[1] = pure_string(L, 2, &len);
        args.str_len[1] = len;
        args.str_count = 2;
        return pure_invoke(L, FERROAN_PURE_OSSL_SET_PEN_COLOR, args);
    }
    if (lua_isvector(L, 2)) {
        // The vector form and its alpha twin, told apart by the third
        // argument's presence.
        pure_vector(L, 2, args, 0);
        if (top == 2) {
            return pure_invoke(L, FERROAN_PURE_OSSL_SET_PEN_COLOR_VECTOR, args);
        }
        if (top == 3) {
            args.floats[0] = pure_float(L, 3);
            args.float_count = 1;
            return pure_invoke(L, FERROAN_PURE_OSSL_SET_PEN_COLOR_ALPHA, args);
        }
    }
    luaL_error(L, "osSetPenColor takes a colour name or a vector, with an optional alpha");
    return 0;
}