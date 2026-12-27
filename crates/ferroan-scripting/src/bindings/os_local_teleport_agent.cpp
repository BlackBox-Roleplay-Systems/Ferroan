// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// `osLocalTeleportAgent` (Q511c, P4.G14.1c): the seventh and last name of the
// P4.G14.1 row, and the only one whose destination is a presence move rather
// than a teleport request. The pin declares it at
// `Source/InWorldz.Phlox/Types/Defaults.cs` 5753-5759 at Pin10 `7dbaf74dd6` —
// table index 809, `ReturnType = VarType.Void`, and `ParamTypes` a key, three
// vectors and an integer — the glue overload at
// `Source/InWorldz.Phlox/Glue/ISystemAPI.cs` 614, the shim at
// `Source/InWorldz.Phlox/Glue/SyscallShim.cs` 8309-8317 and the body at
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13123-13130.
//
// The agent argument is declared `VarType.Key` and not `VarType.String` the way
// the six `osTeleportAgent` forms are (4753-4790), so it crosses through the
// key reader and not the text one: the shim reads it with `ConvToString` (8315)
// and the body then runs `UUID.TryParse` (13125), which is the pin's own
// two-step, and `scene_key` answers a script's own text for a string and the
// engine's canonical UUID text for a compact key — the shape `llUnSit`'s key
// (`un_sit.cpp`) and `llCollisionFilter`'s id (`collision_filter.cpp`) take for
// the same reason. An argument too long for the block raises here, before the
// bridge, which is the cap `script.scene-key-bytes` (docs/LIMITS.md) reports;
// a key that parses to nothing the body cannot use is the frame's silent
// refusal, not this file's.
//
// One arity, so one trampoline and no argument-count switch. The body carries no
// `OsslCheck` — the pin's own comment at 13121 says "ungated upstream" and
// `OSSL_Api.cs` 936-949 runs none either — so the marker reads `gate=none` and
// the generated arm runs no master-switch test the body never runs, exactly as
// the position form of `osTeleportAgent` does (51101). What the body does run
// before the move — the parse, the presence, the deleted and in-transit legs
// and `OsslAgentTeleportAllowed`, which reads the land under the target — is the
// frame handler's: `crates/ferroan-scene/src/frame/scene_local_teleport.rs`.
// This file only decodes the block and names the id.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_vector, scene_int, scene_invoke, FERROAN_SCENE_KEY_BYTES and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared Rust
// file at all: the answer is the frame's handler.

// ferroan-binding id=51106 name=LOCAL_TELEPORT_AGENT args=kvvvi result=void lsl=osLocalTeleportAgent cfn=os_local_teleport_agent tables=ossl scene=write gate=none

int os_local_teleport_agent(lua_State *L) {
    // (key agent, Vector3 position, Vector3 velocity, Vector3 lookat, int flags)
    size_t agent_len = 0;
    char agent_text[FERROAN_SCENE_KEY_BYTES + 1];
    FerroanSceneArgs args{};
    args.text[0] = scene_key(L, 1, &agent_len, agent_text, sizeof(agent_text));
    args.text_len[0] = agent_len;
    args.text_count = 1;
    scene_vector(L, 2, args, 0);
    scene_vector(L, 3, args, 1);
    scene_vector(L, 4, args, 2);
    scene_int(L, 5, args, 0);
    return scene_invoke(L, FERROAN_SCENE_LOCAL_TELEPORT_AGENT, args);
}