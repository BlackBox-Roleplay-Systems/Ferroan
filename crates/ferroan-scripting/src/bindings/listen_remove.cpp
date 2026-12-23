// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llListenRemove (Q366, P4.F3.3): the handle, and no answer. The pin's body
// (LSLSystemAPI.cs 5356-5360 at Pin10 7dbaf74dd6) drops the registration from
// the engine's listen manager and the record from the script state:
// `m_ScriptEngine.ListenManager?.Remove(m_itemID, number)` then
// `m_thisScript?.ScriptState?.RemoveListen(number)`. A null manager is a
// no-op, and so is a handle the script does not hold
// (PhloxListenManager.cs 402-413). The saved record is P4.13c (Q249): Ferroan
// holds no `RuntimeState.ActiveListens` store yet, so the manager's own state
// is the whole of what a removal drops here, and the plan puts the saved
// handles across a persist on that row
// (docs/plans/PHASE4-FUNCTIONS-COMMS.md 124).
//
// A removal also frees the handle for the script's next registration: `Add`
// hands out the lowest integer at least 1 the script does not hold
// (PhloxListenManager.cs 272-276), so a removed handle is reused. The pin's
// rate record outlives the removal — only `Forget` frees it, with the script's
// unload — and so does this one, until P4.11 (Q245) wires the reset and the
// unload.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding. Q366's id block is 36600-36699.

// ferroan-binding id=36602 name=LISTEN_REMOVE args=i result=void lsl=ListenRemove cfn=ll_listen_remove tables=ll scene=write

int ll_listen_remove(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_LISTEN_REMOVE, args);
}