// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llScriptDanger (Q459, the P4.G7.7 region identity and flags row's read):
// one vector argument, an integer answer. The pin's body is
// LSLSystemAPI.cs 11099-11115 at Pin10 7dbaf74dd6: it asks the land channel
// for the parcel under `pos` and answers 0 when there is no parcel, 0 when
// the parcel's flags carry bit 0x4, 0 when they carry bit 0x8 and the parcel's
// group is the host's own non-zero group, 0 when the parcel's owner is the
// host's owner, and 1 otherwise. The two bits are the body's own literals —
// the comment at 11105 names them PARCEL_FLAG_ALLOW_OTHER_SCRIPTS and
// PARCEL_FLAG_ALLOW_GROUP_SCRIPTS, and the port follows the literals, not the
// comment, because the literals are what the body tests.
//
// The frame thread answers this call (D39: it owns the scene state): the
// handler in crates/ferroan-scene/src/frame.rs looks the position up in the
// installed parcel map and compares the parcel's flags, group and owner with
// the calling part's own, the part the bridge's owner names.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=45902 name=SCRIPT_DANGER args=v result=int lsl=ScriptDanger cfn=ll_script_danger tables=ll scene=read

int ll_script_danger(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SCRIPT_DANGER, args);
}