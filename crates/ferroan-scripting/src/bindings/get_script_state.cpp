// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetScriptState (Q509a, P4.G12.12b): one string argument — the name of a
// script in the calling script's own prim — and the integer answer the SL
// wiki's crash monitor reads. The pin's body is `LSLSystemAPI.cs`
// 2922-2939 at Pin10 7dbaf74dd6: a null host answers 0, the name is looked up
// through `FindInventoryItem(name, (int)AssetType.LSLText)` (19519-19527), a
// miss shouts `llGetScriptState: script '<name>' not found` through
// `ScriptShoutError` (269-273) and answers 0, and a hit answers the engine's
// reading of the item — `m_ScriptEngine.HasScript(item.ItemID, out running)`
// (PhloxEngine.cs 2185-2192) over `GetScriptRunning`
// (PhloxExecutionScheduler.cs 924-939, a start or stop asked for and not yet
// applied answering first), and with no engine holding the item the stored
// `item.ScriptRunning`. The engine declares
// `integer llGetScriptState( string script )` at `builtins.txt` 207 of
// secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1 and the grammar
// carries the same (`funcs.txt` 251, `Defaults.cs` 1770-1776,
// `VarType.Integer` over `VarType.String`).
//
// The name is the frame's to resolve and the engine's reading is the script
// thread's, and the thread is blocked inside this call: the frame answers it
// (D39) from what the thread published into `SharedRuntime` (D181), the same
// route Q510's run-time marks and Q494's detect arrays take, and falls back to
// the stored `ScriptRunning` bool for an item the thread holds no session for,
// as the pin's `EngineOtherThanThisRunning` false does with one engine loaded.
// The handler is in
// crates/ferroan-scene/src/frame/scene_script_state.rs.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer.

// ferroan-binding id=50901 name=GET_SCRIPT_STATE args=s result=int lsl=GetScriptState cfn=ll_get_script_state tables=ll scene=read

int ll_get_script_state(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    const uint8_t *name = pure_string(L, 1, &len);
    args.text[0] = name;
    args.text_len[0] = len;
    args.text_count = 1;
    // The miss answers 0 with the pin's shout and its 15 ms chat throttle
    // riding the answer (LSLSystemAPI.cs 2929-2933 at Pin10), which the
    // generated shim speaks before it pushes the value.
    return scene_invoke(L, FERROAN_SCENE_GET_SCRIPT_STATE, args);
}