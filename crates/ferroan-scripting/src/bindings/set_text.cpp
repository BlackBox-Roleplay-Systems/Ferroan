// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetText (Q506, the G12.9 row's text write): one text, one vector and one
// float argument, no answer. The pin's body is `PrimSetText(m_host, text,
// color, alpha)` (LSLSystemAPI.cs 9658-9661 at Pin10 7dbaf74dd6): the text
// rides as UTF-8 cut to SL's 254 bytes with a split multibyte character
// dropped whole, the colour and the alpha clamp into [0, 1], and the packed
// ARGB word the part keeps truncates each component's `value * 0xff` toward
// zero — the alpha's product in double, the colour components' in float, as
// the C# declares them (`LSLSystemAPI.cs` 7554-7575 and `SceneObjectPart.cs`
// `SetText(string, Vector3, double)` 4307-4338). The frame thread answers and
// applies this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// runs those rules through the stored scene's own state, and the write reaches
// the viewers with the frame's next offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_vector, scene_float, scene_arenas_drain and scene_invoke sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=50600 name=SET_TEXT args=svf result=void lsl=SetText cfn=ll_set_text tables=ll scene=write

int ll_set_text(lua_State *L) {
    FerroanSceneArgs args{};
    // The registry's per-call clear (D181's closing guard): a previous
    // call's engine-reader raise may have left an arena for this entry to
    // free.
    scene_arenas_drain();
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    scene_vector(L, 2, args, 0);
    args.floats[0] = scene_float(L, 3);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_TEXT, args);
}