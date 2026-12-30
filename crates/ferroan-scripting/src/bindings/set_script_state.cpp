// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetScriptState (Q509a, P4.G12.12b): the script's name and the state to put
// it in, and no answer. The pin's body is `LSLSystemAPI.cs` 2941-2960 at
// Pin10 7dbaf74dd6: a null host returns, the name is looked up through
// `FindInventoryItem(name, (int)AssetType.LSLText)` (19519-19527), a miss
// shouts `llSetScriptState: script '<name>' not found` through
// `ScriptShoutError` (269-273) and returns, a start of a script the engine
// ended returns too — the SL wiki's caveat, "Cannot be used to restart a
// script that has encountered a run-time error", which the pin's own
// `StoppedScriptResetTests.cs` 261-283 holds — and a hit raises
// `World.EventManager.TriggerStartScript` or `TriggerStopScript` (2954-2957)
// and then `m_ScriptEngine.SetItemRunningFlag(m_host.LocalId, item.ItemID, run
// != 0)` (2959), the stored `ScriptRunning` write at PhloxEngine.cs
// 1000-1008. The engine declares
// `void llSetScriptState( string script, integer running )` at
// `builtins.txt` 457 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1 and the grammar carries the same
// (`funcs.txt` 149, `Defaults.cs` 1063-1069, `VarType.Void` over
// `VarType.String` and `VarType.Integer`).
//
// The two halves of a hit are the frame's and the script thread's. The trigger
// is `PhloxEngine.OnStartScript`/`OnStopScript` (1010-1021) —
// `ChangeEnabledStatus` and the attachments note — which Q846's viewer packet
// already reaches through `Scene::script_started`/`script_stopped` and its
// queued door, and this call takes the same two routes (`LSLSystemAPI.cs`
// 2954-2957 raises the same triggers for the item's own id). `SetItemRunningFlag`
// is the frame's: it writes the stored item's `ScriptRunning` and stamps the
// persistence, which is Q509a's door and the one `objects.rs` 362-390 records
// as the pin's own copy-only bool — Q878 (P4.G12.12a1) has since added three
// writers of it — and the frame thread answers this call (D39).
// The handler is in
// crates/ferroan-scene/src/frame/scene_script_state.rs.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file for its answer.

// ferroan-binding id=50902 name=SET_SCRIPT_STATE args=si result=void lsl=SetScriptState cfn=ll_set_script_state tables=ll scene=write

int ll_set_script_state(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    const uint8_t *name = pure_string(L, 1, &len);
    args.text[0] = name;
    args.text_len[0] = len;
    args.text_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    // The miss answers void with the pin's shout and its 15 ms chat throttle
    // riding the answer (LSLSystemAPI.cs 2947-2950 at Pin10), which the
    // generated shim speaks before it pushes the value, and nothing on a hit:
    // the pin's body returns void there too.
    return scene_invoke(L, FERROAN_SCENE_SET_SCRIPT_STATE, args);
}