// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osVolumeDetect (Q531, P4.G18.2): one integer argument, no answer. The
// pin's body (LSLSystemAPI.cs 12696-12701 at Pin10 7dbaf74dd6; the same body
// at Pin9) makes the bare `OsslCheck()` — the gate's master switch only
// (OsslGate.cs 115-119), which throws and stops the script with the gate's
// text when the switch is off — returns on a null, deleted or attachment
// host group, and otherwise runs
// `m_host.ScriptSetVolumeDetect(detect != 0)`
// (`SceneObjectPart.cs` 5957-5978: the root's call goes to the group's
// `UpdateFlags` over every part, a child's to its own `UpdatePrimFlags`
// under the group's flags, and neither records the flag in the script's
// state, unlike `llVolumeDetect`). The frame thread answers and applies this
// call (D39): the handler in crates/ferroan-scene/src/frame.rs runs those
// rules through the stored scene's own flag-edit path, and the change
// reaches the viewers with the frame's next offer, in frame order. The entry
// lives on the `ossl` table under its full name (D167's OSSL routing,
// `slua-patch/ossl-builtins.txt` 183), registered like its siblings.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above — the integer reader
// is the pure path's own, the same refusal shape (executor.cpp's scene
// readers' comment). build.rs scans this directory and generates the enum,
// the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=53103 name=VOLUME_DETECT args=i result=void lsl=osVolumeDetect cfn=os_volume_detect tables=ossl scene=write

int os_volume_detect(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_VOLUME_DETECT, args);
}
