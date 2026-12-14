// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetObjectPermMask (Q496, the G12.2 object-details row's write): a mask
// index and a value, no answer. The pin's body is `LSLSystemAPI.cs`
// 11633-11651 at Pin10 7dbaf74dd6, a god function gated in that order: the
// null host returns, then `m_ScriptEngine == null ||
// !m_ScriptEngine.AllowGodFunctions`, then `World?.Permissions == null ||
// !World.Permissions.IsAdministrator(m_host.OwnerID)` — the *object's*
// owner, not the calling agent — and only then does the switch write the
// part's mask as `(uint)value`, finishing with
// `m_host.ParentGroup?.InvalidateDeepEffectivePerms()`. The flag's shipped
// default is false (`PhloxEngine.cs` 164-165, read at 294-298), so a stock
// region refuses everyone; D222 records the gate and Ferroan reads
// `AllowGodFunctions` as a region configuration key on that pattern. The
// invalidation counterpart is owed with the write and the frame's handler in
// crates/ferroan-scene/src/frame.rs runs both halves (D39).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=49603 name=SET_OBJECT_PERM_MASK args=ii result=void lsl=SetObjectPermMask cfn=ll_set_object_perm_mask tables=ll scene=write

int ll_set_object_perm_mask(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    return scene_invoke(L, FERROAN_SCENE_SET_OBJECT_PERM_MASK, args);
}