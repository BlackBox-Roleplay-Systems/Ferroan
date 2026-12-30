// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llResetOtherScript (Q509a, P4.G12.12b): one string argument — the name of a
// script in the calling script's own prim — and no answer. The pin's body is
// `LSLSystemAPI.cs` 2837-2853 at Pin10 7dbaf74dd6: a null host returns, the
// name is looked up through `FindInventoryItem(name, (int)AssetType.LSLText)`
// (19519-19527, the first task-inventory row whose `Name` matches and whose
// `Type` is 10, walked under a read lock), a miss shouts
// `llResetOtherScript: script '<name>' not found` through `ScriptShoutError`
// (269-273) and returns, and a hit whose `llGetScriptState` answers 0 and is
// not terminated returns too — the SL wiki's caveat, "If the script is not
// running, this call has no effect, even after the script is set running
// again", which the pin's own `StoppedScriptResetTests.cs` 181-206 holds —
// and only then does it run `ResetScriptOfAnyEngine(item.ItemID, api: true)`
// (2863-2887), the engine's `ApiResetScript` (PhloxEngine.cs 2401-2405) over
// the scheduler's `ResetNow` (PhloxExecutionScheduler.cs 841-903). The
// engine declares `void llResetOtherScript( string script )` at
// `builtins.txt` 375 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1 and the grammar carries the same
// (`funcs.txt` 250, `Defaults.cs` 1763-1769, `VarType.Void` over
// `VarType.String`).
//
// The name is the frame's to resolve and the reset is the script thread's to
// apply, and the call crosses both: the frame thread answers this call (D39),
// resolves the name against the stored part's task inventory and answers, and
// the reset rides the thread's queued door (`ScriptThread::queue_region_reset`)
// the way Q846's reset packet rides it, because a reset runs the engine's
// listen release and permission end back through this same bridge and a frame
// that waited for it would wait behind its own answer.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler in
// crates/ferroan-scene/src/frame/scene_script_state.rs.

// ferroan-binding id=50900 name=RESET_OTHER_SCRIPT args=s result=void lsl=ResetOtherScript cfn=ll_reset_other_script tables=ll scene=write

int ll_reset_other_script(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    const uint8_t *name = pure_string(L, 1, &len);
    args.text[0] = name;
    args.text_len[0] = len;
    args.text_count = 1;
    // The frame's answer carries the miss's shout and its chat throttle, and
    // the generated shim speaks the shout before it pushes the value, which
    // for this `void` signature is nothing at all — the pin's `ScriptShoutError`
    // runs inside the call and the call answers void either way
    // (LSLSystemAPI.cs 2843-2846 at Pin10).
    return scene_invoke(L, FERROAN_SCENE_RESET_OTHER_SCRIPT, args);
}