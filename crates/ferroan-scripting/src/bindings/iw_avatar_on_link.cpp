// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwAvatarOnLink (Q562, P4.G27.6 Agent queries): a link number and a key. The
// pin's body is `LSLSystemAPI.cs` 5080-5089 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a: it walks the parts
// `GetLinkParts` (7050-7080) yields for the number in that function's own
// order, asks each part for `GetSittingAvatars` (`SceneObjectPart.cs`
// 5921-5930, a copy of the part's `m_sittingAvatars` set and null when the set
// is null) and answers the first sitter's `UUID.ToString()`, or the zero
// key's text when no part in the walk holds one. The shim is inline
// (`SyscallShim.cs` 4863-4870): the number pops as an int and the answer
// crosses back through `ConvToLSLType`, which is the key the engine holds. The
// engine declares `key iwAvatarOnLink( integer linknumber )` at `Defaults.cs`
// 2709, whose `TableIndex` is 383 and whose shim's own comment at 472 carries
// the same number.
//
// The walk is the pin's `GetLinkParts` and not `GetLinkSitters`: the two differ
// in that this body takes the first sitter of the first part that holds one, in
// link order, where `GetLinkSitters` (7090-7112) answers every sitter a selector
// names, off the group's sit-ordered list (`SceneObjectGroup.cs` 6751-6755).
// This body reads the part's own set instead, and a `HashSet<ScenePresence>`'s
// enumeration order is the hash set's and not the sit order, so the handler
// sorts each part's sitters by agent id — the deterministic stand-in Q495's
// `identity_sitters` records for the group's list at
// crates/ferroan-scene/src/frame/scene_identity_getters.rs 710-743.
//
// The frame thread answers this call (D39): the handler is the `impl Scene`
// method in crates/ferroan-scene/src/frame/scene_agent_queries.rs, and the key
// answer crosses as the engine's own key. No argument crosses, so no arena is
// built and no text slot is filled; the marker's `args=i` is the block's only
// populated kind.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, pure_int and scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=56201 name=AVATAR_ON_LINK args=i result=key lsl=iwAvatarOnLink cfn=iw_avatar_on_link tables=iw scene=read

int iw_avatar_on_link(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_AVATAR_ON_LINK, args);
}