// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llListenControl (Q366, P4.F3.3): the handle and the switch, and no answer.
// The pin's whole body is one line (LSLSystemAPI.cs 5355 at Pin10
// 7dbaf74dd6): `m_ScriptEngine.ListenManager?.SetActive(m_itemID, number,
// active != 0)`. A null manager is a no-op, and so is a handle the script does
// not hold — `SetActive` looks the pair up and writes nothing when it is not
// there (PhloxListenManager.cs 378-390) — and the pin also keeps the script's
// saved record in step (`entry.Saved.Inactive = !active`), which Ferroan has
// no store for until P4.13c (Q249). `active` is read as `!= 0`, so every value
// but zero switches on.
//
// Ferroan's frame thread answers the call (D39) and its handler owns the
// region's `ListenManager`. The handle is an integer argument, so this is the
// one of the four that carries no text and no key.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding. Q366's id block is 36600-36699.

// ferroan-binding id=36601 name=LISTEN_CONTROL args=ii result=void lsl=ListenControl cfn=ll_listen_control tables=ll scene=write

int ll_listen_control(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    return scene_invoke(L, FERROAN_SCENE_LISTEN_CONTROL, args);
}