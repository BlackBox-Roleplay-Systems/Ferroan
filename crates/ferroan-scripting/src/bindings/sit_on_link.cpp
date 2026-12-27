// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSitOnLink (Q479, P4.G9.5): a key and a link number, an integer answer. The
// engine declares `integer llSitOnLink( key agent_id, integer link )` at
// builtins.txt 477 of secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1;
// the pin's body is `LSLSystemAPI.cs` 21196-21252 at Pin10 7dbaf74dd6. The
// codes in order: -1 for a null host or world or an id that does not parse; -3
// (`XP_ERROR_NOT_EXPERIENCE`) when `HasExperiencePermission` (21829-21844)
// refuses; -1 for a presence that is not there or is a child agent; -2 when the
// agent is already seated; -1 when no part answers the link; -2 when that part's
// sit target is occupied; else the two-step sit (`HandleAgentRequestSit` then
// `HandleAgentSit`) answers 0. The experience gate comes before the sit path and
// refuses a script no experience was ever bound to: `HasExperiencePermission`
// answers false at a zero agent (21831), a zero script experience (21833) and a
// null adapter (21836), and the second is what decides it —
// `GetScriptExperienceId` (21814-21823) reads the script's own inventory item's
// `ExperienceID` (`PhloxExperienceAdapter.cs` 230-237) and answers Zero when no
// experience was bound, so a region carrying the NGC experience module answers
// -3 all the same. What this script host registers is no adapter at all
// (`GetExperienceAdapter` 21799-21805), so the `ExperienceID` the inventory item
// stores is never read on this path and a parseable id answers -3. The YEngine
// side of the pin carries a second `llSitOnLink` (`LSL_Api.cs` 19214-19269) on
// SL's `SIT_*` codes, where the same script answers -1 and a region with no
// experience module answers 0; this row follows the Phlox body, the engine the
// script oracle runs. The
// key crosses through `scene_key`'s buffer form. The frame thread answers this
// call (D39): the handler in crates/ferroan-scene/src/frame/scene_sit_target.rs
// carries the gate and the codes; the sit path behind it is Q198/Q199a/Q199b's
// and is unreachable here.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file for its answer: the answer is
// the frame's handler.

// ferroan-binding id=47905 name=SIT_ON_LINK args=ki result=int lsl=SitOnLink cfn=ll_sit_on_link tables=ll scene=write

int ll_sit_on_link(lua_State *L) {
    FerroanSceneArgs args{};
    size_t agent_len = 0;
    char agent_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &agent_len, agent_text, sizeof(agent_text));
    args.text_len[0] = agent_len;
    args.text_count = 1;
    scene_int(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SIT_ON_LINK, args);
}