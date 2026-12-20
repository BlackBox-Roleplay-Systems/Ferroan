// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llReleaseControls (Q475, P4.G9.1): no arguments and no answer. The pin's
// body is one line, `LSLSystemAPI.cs` 3449 at Pin10 7dbaf74dd6:
// `EndPermissions(SlConst.PERMISSION_TAKE_CONTROLS, releaseControls: true,
// forgetControls: true)` — the call revokes the take-controls bit it holds
// (the wiki's rule the pin's comment names: Halcyon's
// `ReleaseControlsInternal` with releasePerms) and lets go of the controls
// the registration holds, on whichever avatar here holds them
// (`ControlsHolder`, 3509-3527, over `UnRegisterControlEventsToScript`,
// `ScenePresence.cs` 6651-6677). The frame thread answers this call (D39):
// the handler in crates/ferroan-scene/src/frame.rs runs the pin's order —
// the holder's unregistration with its two `SendTakeControls` packets and
// the IgnoredControls recomputation, then the grant-bit end on the stored
// item (`PermsChange`'s write shape, 3201-3221: the mask loses the bit, the
// granter goes zero with the mask, the write persists and offers no viewer
// update, as the pin schedules none). The engine-side halves of EndPermissions
// — the Control record's removal in the script's state and the parcel check
// — have no counterpart in the bridge yet; docs/found/Q475.md records them
// with the permission-lifecycle row that carries them.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler. The
// id carries Q475's block, 47501.

// ferroan-binding id=47501 name=RELEASE_CONTROLS args= result=void lsl=ReleaseControls cfn=ll_release_controls tables=ll scene=write

int ll_release_controls(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_RELEASE_CONTROLS, args);
}