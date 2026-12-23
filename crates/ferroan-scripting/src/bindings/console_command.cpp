// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osConsoleCommand (Q545, P4.G22.2 simulator version, memory, stats and
// console): one string argument, an integer answer. The pin's body is
// `LSLSystemAPI.cs` 13133-13139 at Pin10 7dbaf74dd6: `OsslCheck` at the
// Severe level, then `World?.Permissions == null ||
// !World.Permissions.CanRunConsoleCommand(m_host.OwnerID)` answers 0, else
// `MainConsole.Instance?.RunCommand(command)` and 1. The declaration is
// `ISystemAPI.cs` 615 (`ReturnType = VarType.Integer` over one
// `VarType.String` named `command`, at `Defaults.cs` 5760-5766).
//
// Neither read reaches a counterpart: the scene keeps no Permissions
// module, so the pin's no-handler rule — `CanRunConsoleCommand` returns
// true with no handler subscribed (`Scene.Permissions.cs` 850-862), and the
// harness subscribes none — answers true here as it answers there, and the
// console the pin's harness runs the command on is the no-op test fake
// `SceneHelpers.SetupScene` installs for every scene (`SceneHelpers.cs` 144,
// `MockConsole.cs`), while Ferroan holds no console at all (the recorded
// position at `crates/ferroan-services/src/account/commands.rs` 6): the
// gate-passing call answers 1 and runs nothing on either side. That is the
// stage-2 plan's section 1 rule for a module the region does not register,
// and `docs/found/Q545.md` records the stances. The command text crosses the
// boundary as the pin's argument does and is not read: there is no console
// to run it on.
//
// A pure binding (Q432b's shape): the Rust body in
// `crates/ferroan-scripting/src/functions/ossl_simulator.rs` runs the pin's
// own `OsslCheck` line — the full test against the session's held facts
// (`ossl_check`) — and answers the integer. The shipped ini's line for this
// function is `false` (`osslDefaultEnable.ini` 223), so on a region running
// the shipped configuration the call never reaches the body; the recording
// holds both the shipped-stance and the `Allow_`-line refusals and the
// allowed answer.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure site
// in executor.cpp, where FerroanPureArgs, pure_string, pure_invoke and the
// FERROAN_PURE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding. The row's Rust body goes into the `mod`
// declaration and the `pub(crate) use` list of src/functions/mod.rs, the one
// shared file a row edits.

// ferroan-binding id=54504 name=CONSOLE_COMMAND args=s result=outcome rust=os_console_command lsl=osConsoleCommand cfn=os_console_command tables=ossl

int os_console_command(lua_State *L) {
    FerroanPureArgs args{};
    size_t len = 0;
    args.str[0] = pure_string(L, 1, &len);
    args.str_len[0] = len;
    args.str_count = 1;
    return pure_invoke(L, FERROAN_PURE_CONSOLE_COMMAND, args);
}