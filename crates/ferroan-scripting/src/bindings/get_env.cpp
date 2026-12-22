// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetEnv (Q460, P4.G7.8): one text name, a text answer — the environment
// string the key names, and "" for every key the table does not carry. The
// pin's body is `LSLSystemAPI.cs` 16912-16954 at Pin10 7dbaf74dd6: the name
// in any letter case (`name.ToLowerInvariant()` over the key table), the
// engine's own answers where the region state runs out — "Phlox" for
// `script_engine` (Q435's answer 4: Ferroan runs one engine and names the
// pin's Phlox answer), Ferroan's own version texts in the pin's layout for
// `sim_version`, `long_version` and `short_version` (Q435's answer 5), the
// fixed strings the body hardcodes ("disabled", "1", "0", "OpenSim", 4096
// for `region_size_z`), the region's live settings and estate for the six
// state keys, the scene's frame counter and start instant for
// `frame_number`, `region_start_time` and `region_up_time`, the `[Chat]`
// distances and the `[GridInfoService]` and grid-name strings the body reads
// from the config, and "" where `World` or `RegionInfo` is null or an unknown
// key is asked.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs the table against the stored scene,
// the config the frame resolved at open, and its own clock and frame count.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=46000 name=GET_ENV args=s result=text lsl=GetEnv cfn=ll_get_env tables=ll scene=read

int ll_get_env(lua_State *L) {
    FerroanSceneArgs args{};
    size_t name_len = 0;
    args.text[0] = pure_string(L, 1, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_ENV, args);
}