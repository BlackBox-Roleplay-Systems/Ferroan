// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetRemoteScriptAccessPin (Q452, the P4.G6.6 Remote script load row's
// pin write): one integer argument, no answer. The pin's whole body
// (LSLSystemAPI.cs 2961-2964 at Pin10 7dbaf74dd6) is the one statement
// `m_host.ScriptAccessPin = pin` — the plain property the part holds
// (SceneObjectPart.cs 813-816: a field set, no update scheduled and no
// viewer offer), the signature the Phlox table declares `VarType.Void` over
// one `VarType.Integer` (Defaults.cs 1777-1783) and the engine's builtins
// declare the same (builtins.txt 453, grammar funcs.txt 252). The script
// sets the pin its own part answers to `llRemoteLoadScriptPin`, so the write
// lands on the part the calling script belongs to and nowhere else.
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs writes the part's stored pin and answers
// void, and a part gone under the running script answers the no-write the
// other scene writes answer — the pin's body has no null-host check of its
// own (a null `m_host` there is the exception its caller catches), and the
// recording cannot reach the case. The pin schedules nothing on this path,
// so nothing is offered to a viewer either.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above — the integer reader
// is the pure path's own, the same refusal shape (executor.cpp's scene
// readers' comment). build.rs scans this directory and generates the enum,
// the registration and the Rust dispatch from the marker below, so no shared
// file lists this binding, and a scene binding's row edits no shared Rust
// file at all: the answer is the frame's handler.

// ferroan-binding id=45200 name=SET_REMOTE_SCRIPT_ACCESS_PIN args=i result=void lsl=SetRemoteScriptAccessPin cfn=ll_set_remote_script_access_pin tables=ll scene=write

int ll_set_remote_script_access_pin(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_REMOTE_SCRIPT_ACCESS_PIN, args);
}