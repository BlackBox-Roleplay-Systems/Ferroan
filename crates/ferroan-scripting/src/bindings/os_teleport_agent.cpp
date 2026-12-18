// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// `osTeleportAgent` (Q511, P4.G14.1): the three forms of the one name. The
// pin declares them at `Source/InWorldz.Phlox/Types/Defaults.cs` 4753-4759,
// 4775-4781 and 4784-4790 at Pin10 7dbaf74dd6 — table indexes 672, 674 and
// 675 — and the glue overloads at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs`
// 418, 421 and 424. Every one takes its agent as `VarType.String` and not as
// a key, which is what the `s` slot below carries; the region name is a
// `VarType.String` too.
//
// Three arities, so one trampoline that reads the argument count off the
// stack and answers with the matching id — the `osOwnerSaveAppearance` pair's
// shape (`os_owner_save_appearance.cpp`), and the shape the registration
// requires: two markers that share a table, an LSL name and a trampoline
// register that name once, while two trampolines on one name would silently
// replace each other, which `bindings_gen.rs` 678-679 refuses.
//
// The bodies are `LSLSystemAPI.cs` 4515-4519 with 4522-4542 (the region-name
// form, `OsslCheck(TlSevere, "osTeleportAgent")`), 4544-4546 with 4547-4570
// (the position form, ungated upstream — "ungated upstream" is the pin's own
// comment at 4543, and its marker carries `gate=none` so the generated arm
// runs no master-switch test the body never runs), and 4573-4577 with
// 4580-4590 (the grid-coordinate form, `OsslCheck(TlSevere,
// "osTeleportAgent")`). The gate test, the two sleeps, the target and land
// rules, the handle arithmetic and the door call are the frame handler's;
// this file only decodes the block and names the id.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// the scene readers and the FERROAN_SCENE_* enum sit above. build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the markers below, so no shared file lists this binding.

// ferroan-binding id=51100 name=TELEPORT_AGENT_REGION args=ssvv result=void lsl=osTeleportAgent cfn=os_teleport_agent tables=ossl scene=write
// ferroan-binding id=51101 name=TELEPORT_AGENT_POS args=svv result=void lsl=osTeleportAgent cfn=os_teleport_agent tables=ossl scene=write gate=none
// ferroan-binding id=51102 name=TELEPORT_AGENT_GRID args=siivv result=void lsl=osTeleportAgent cfn=os_teleport_agent tables=ossl scene=write

// `osTeleportAgent`: four arguments is the region-name form, three the
// position form and five the grid-coordinate form (`Defaults.cs`
// 4753-4790's three `ParamTypes` arrays and nothing else).
int os_teleport_agent(lua_State *L) {
    int count = lua_gettop(L);
    FerroanSceneArgs args{};
    switch (count) {
        case 4:
            // (string agent, string region, Vector3 pos, Vector3 lookAt)
            scene_text(L, 1, args, 0);
            scene_text(L, 2, args, 1);
            scene_vector(L, 3, args, 0);
            scene_vector(L, 4, args, 1);
            return scene_invoke(L, FERROAN_SCENE_TELEPORT_AGENT_REGION, args);
        case 3:
            // (string agent, Vector3 pos, Vector3 lookAt)
            scene_text(L, 1, args, 0);
            scene_vector(L, 2, args, 0);
            scene_vector(L, 3, args, 1);
            return scene_invoke(L, FERROAN_SCENE_TELEPORT_AGENT_POS, args);
        case 5:
            // (string agent, int regionGridX, int regionGridY, Vector3 pos,
            //  Vector3 lookAt)
            scene_text(L, 1, args, 0);
            scene_int(L, 2, args, 0);
            scene_int(L, 3, args, 1);
            scene_vector(L, 4, args, 0);
            scene_vector(L, 5, args, 1);
            return scene_invoke(L, FERROAN_SCENE_TELEPORT_AGENT_GRID, args);
        default:
            luaL_error(L, "osTeleportAgent takes three, four or five arguments");
            return 0;
    }
}