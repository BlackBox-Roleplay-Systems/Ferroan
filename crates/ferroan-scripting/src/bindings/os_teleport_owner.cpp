// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// `osTeleportOwner` (Q511, P4.G14.1): the three forms of the one name. The
// pin declares them at `Source/InWorldz.Phlox/Types/Defaults.cs`
// 5768-5774, 5775-5781 and 5782-5788 at Pin10 7dbaf74dd6 — table indexes
// 811, 812 and 813 — and the glue overloads at
// `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 617, 618 and 619. None carries
// the agent: the pin reads `m_host.OwnerID`, so the frame resolves it off the
// call and no `s` slot names an avatar here.
//
// Three arities, so one trampoline that reads the argument count off the
// stack and answers with the matching id — the `osOwnerSaveAppearance` pair's
// shape, and the shape the registration requires (see
// `os_teleport_agent.cpp`'s header for the rule and where it is enforced).
//
// The bodies are `LSLSystemAPI.cs` 13147-13152, 13155-13160 and
// 13163-13168, each opening with `OsslCheck(TlNone, "osTeleportOwner")` and
// then `if (m_host == null) return;`. The region-name and grid-coordinate
// forms call `OsslTeleportAgent(m_host.OwnerID.ToString(), ...)` and the
// position form calls `osTeleportAgent(m_host.OwnerID.ToString(), ...)`
// directly, so each is one of Q511's three `osTeleportAgent` bodies with the
// owner as the agent — which is why the three share the frame's one handler
// and differ only in the gate level, the agent source and the arguments'
// order. The gate test, the sleeps, the target and land rules, the handle
// arithmetic and the door call are the frame handler's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// the scene readers and the FERROAN_SCENE_* enum sit above. build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the markers below, so no shared file lists this binding.

// ferroan-binding id=51103 name=TELEPORT_OWNER_REGION args=svv result=void lsl=osTeleportOwner cfn=os_teleport_owner tables=ossl scene=write
// ferroan-binding id=51104 name=TELEPORT_OWNER_GRID args=iivv result=void lsl=osTeleportOwner cfn=os_teleport_owner tables=ossl scene=write
// ferroan-binding id=51105 name=TELEPORT_OWNER_POS args=vv result=void lsl=osTeleportOwner cfn=os_teleport_owner tables=ossl scene=write

// `osTeleportOwner`: three arguments is the region-name form, four the
// grid-coordinate form and two the position form (`Defaults.cs`
// 5768-5788's three `ParamTypes` arrays).
int os_teleport_owner(lua_State *L) {
    int count = lua_gettop(L);
    FerroanSceneArgs args{};
    switch (count) {
        case 3:
            // (string regionName, Vector3 position, Vector3 lookat)
            scene_text(L, 1, args, 0);
            scene_vector(L, 2, args, 0);
            scene_vector(L, 3, args, 1);
            return scene_invoke(L, FERROAN_SCENE_TELEPORT_OWNER_REGION, args);
        case 4:
            // (int regionGridX, int regionGridY, Vector3 position,
            //  Vector3 lookat)
            scene_int(L, 1, args, 0);
            scene_int(L, 2, args, 1);
            scene_vector(L, 3, args, 0);
            scene_vector(L, 4, args, 1);
            return scene_invoke(L, FERROAN_SCENE_TELEPORT_OWNER_GRID, args);
        case 2:
            // (Vector3 position, Vector3 lookat)
            scene_vector(L, 1, args, 0);
            scene_vector(L, 2, args, 1);
            return scene_invoke(L, FERROAN_SCENE_TELEPORT_OWNER_POS, args);
        default:
            luaL_error(L, "osTeleportOwner takes two, three or four arguments");
            return 0;
    }
}