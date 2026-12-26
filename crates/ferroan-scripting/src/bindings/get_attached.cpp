// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAttached (Q478, P4.G9.4): no arguments, one integer answer. The pin's
// body is `llGetAttached()` (LSLSystemAPI.cs 4032-4037 at Pin10
// 7dbaf74dd6): a null part or parent group answers 0, a group that is not an
// attachment answers 0, and a worn group answers
// `(int)m_host.ParentGroup.AttachmentPoint` — the seat the attachment registry
// holds, the viewer's `ATTACH_*` constant. Ferroan's counterpart is
// `StoredScene::objects.attachment_point` (stored_scene.rs), which reads the
// runtime attachment registry first and the shape's own byte after, a hidden
// point answering 0 as the pin's zero seat does. The frame thread answers this
// call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_script_attach.rs runs that read against
// the pin's two zero answers, and the read needs no wearer — the point rides
// the group, not the avatar.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=47803 name=GET_ATTACHED args= result=int lsl=GetAttached cfn=ll_get_attached tables=ll scene=read

int ll_get_attached(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_ATTACHED, args);
}
