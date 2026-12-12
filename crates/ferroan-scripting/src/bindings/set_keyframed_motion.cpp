// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetKeyframedMotion (Q470, the P4.G8.7 Keyframed motion row): two list
// arguments — the frame list and the option list — and no answer. The pin's
// body is LSLSystemAPI.cs 2680-2782 at Pin10 7dbaf74dd6: it returns on the
// null host, shouts "Must be used in the root object!" on DEBUG_CHANNEL and
// returns when the part is not its group's root, stops and clears the motion
// when both lists are empty, acts on the motion already on the part and
// returns when the first option is KFM_COMMAND, and otherwise reads KFM_MODE
// and KFM_DATA in pairs, builds the frames at the stride the data kind gives
// (three with both kinds, two with one), normalizes every rotation, truncates
// every time to milliseconds, stops the motion it replaces and starts the new
// one. A bare catch answers every exception with a log line and no motion
// (2778-2781). The frame thread answers and applies this call (D39, D181):
// the handler in crates/ferroan-scene/src/frame.rs runs those rules on the
// stored scene's own part state, and the recorded motion is what the pin's
// KeyframeMotion holds.
//
// This is the first scene binding that carries a list argument (D181: the
// list marshalling's shim half shipped ahead of its first runtime test), so
// both lists cross through `scene_list`, which walks the engine's flat
// preorder into the block's slots and bounds it by `script.scene-list-bytes`
// and `script.scene-list-depth` before the boundary copies any of it. The two
// slot vectors are the trampoline's own and outlive the `scene_invoke` that
// reads the pointers into them.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, FerroanSceneElement,
// scene_list, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=47000 name=SET_KEYFRAMED_MOTION args=ll result=void lsl=SetKeyframedMotion cfn=ll_set_keyframed_motion tables=ll scene=write

int ll_set_keyframed_motion(lua_State *L) {
    FerroanSceneArgs args{};
    std::vector<FerroanSceneElement> frames;
    std::vector<FerroanSceneElement> options;
    scene_list(L, 1, args, 0, frames);
    scene_list(L, 2, args, 1, options);
    return scene_invoke(L, FERROAN_SCENE_SET_KEYFRAMED_MOTION, args);
}