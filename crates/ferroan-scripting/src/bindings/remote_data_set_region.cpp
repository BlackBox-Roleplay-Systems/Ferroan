// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRemoteDataSetRegion (Q443, the P4.G5.1 remote-data row's deprecated
// command): no arguments, no LSL answer (the Phlox table declares it
// `VarType.Void` with no parameters, Defaults.cs 6944-6950 at Pin10
// 7dbaf74dd6; the name appears in no grammar file — it is a table entry
// with no LSL tip text). The pin's whole body (LSLSystemAPI.cs
// 10527-10530) is one shout: `ShoutError("llRemoteDataSetRegion: Command
// deprecated - Use llOpenRemoteDataChannel instead")` (658-663), which
// caps "Script error: " plus the text and speaks it on DEBUG_CHANNEL as
// Say chat. It sleeps nothing and kills nothing, and it checks no module:
// the shout runs with the module absent exactly as with it present.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads no state and writes none — the
// scene state is not what the call touches — and answers void, which keeps
// the row's entries on the one bridge and holds a context-less run to the
// convention Q432c set (a scene call without a host stops the script with
// its own text). The shout itself is the host's, not the scene's: the
// trampoline below runs it through `host_shout` — the pin's ShoutError
// through this environment's chat path, defined below the include site and
// forward-declared here — so a region session carries it on the drive's
// outbox and a default-script run captures it as its first say, and the
// script keeps running either way, as the pin's does.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=44304 name=REMOTE_DATA_SET_REGION args= result=void lsl=RemoteDataSetRegion cfn=ll_remote_data_set_region tables=ll scene=read

// `host_shout` is defined below this include site (executor.cpp); the
// signature is its own, and the definition follows this declaration in the
// same translation unit.
void host_shout(lua_State *L, const std::string &detail);

int ll_remote_data_set_region(lua_State *L) {
    FerroanSceneArgs args{};
    scene_invoke(L, FERROAN_SCENE_REMOTE_DATA_SET_REGION, args);
    // The pin's one statement (LSLSystemAPI.cs 10529): the deprecation
    // shout on DEBUG_CHANNEL, "Script error: " and all — `host_shout`
    // prepends the prefix and caps the text the way ShoutError's
    // `CapChatBytes` does (1563, 1570). No sleep follows: the pin sleeps
    // nothing here.
    host_shout(L, "llRemoteDataSetRegion: Command deprecated - Use llOpenRemoteDataChannel instead");
    return 0;
}