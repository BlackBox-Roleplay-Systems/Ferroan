// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llStopObjectAnimation (Q477, the G9.3 Object animation row's write): one
// string argument, no answer. The pin's Phlox body is `LSLSystemAPI.cs`
// 17011-17014 at Pin10 7dbaf74dd6 — "by the same name it was started with"
// — over `RemoveAnimation(string)` (`SceneObjectPart.cs` 6042-6076;
// YEngine's is `LSL_Api.cs` 4679-4682, which drops the null-host operator
// because its engine never presents one): a null or whitespace argument, a
// deleted or in-transit group, or a part that plays nothing answers false
// and changes nothing; the argument parses as the pin's `UUID.TryParse`
// first — the libopenmetaverse grammar, probed at Q477 and recorded in
// docs/found/Q477.md — and a parsed id that the part does not play answers
// false without the name scan; a miss falls to a scan of the playing names,
// matched `StringComparison.InvariantCultureIgnoreCase`; a match removes the
// pair and schedules the part's `Animations` update (`ScheduleUpdate`,
// 3471-3500), whose animations-only word reaches the viewer as the
// `ObjectAnimation` packet alone (`LLClientView.cs` 5196-5203,
// 5239-5244 and 5684-5712).
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs resolves the owner against the stored
// scene and runs those rules, and the pin's answer for the gone part — the
// null host's nothing — is the frame's, not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47702 name=STOP_OBJECT_ANIMATION args=s result=void lsl=StopObjectAnimation cfn=ll_stop_object_animation tables=ll scene=write

int ll_stop_object_animation(lua_State *L) {
    FerroanSceneArgs args{};
    size_t anim_len = 0;
    args.text[0] = pure_string(L, 1, &anim_len);
    args.text_len[0] = anim_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_STOP_OBJECT_ANIMATION, args);
}