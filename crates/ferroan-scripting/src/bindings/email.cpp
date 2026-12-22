// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llEmail (Q370, P4.F3.6): three strings, no answer, and a 20-second wake on
// every path. The pin's body is `LSLSystemAPI.cs` 15432-15450 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a: `World?.RequestModuleInterface<
// IEmailModule>()` null returns (15438-15439), the send is charged to
// `m_host.OwnerID` (15440), a caught exception is logged and not re-raised
// (15442-15445), and `ScriptSleep(20000)` is in the `finally` (15446-15449), so
// the twenty seconds are on every path the body survives including no module.
// No address is rewritten and no event is posted.
//
// The shim routes it through `RunAsync` (`SyscallShim.cs` 2331-2343, defined
// 1086-1104), the async lane: no deadline, and the failure value is never used.
// Ferroan registers the call as a lane call, so the sleep travels with the
// answer as `LaneOutcome::delay_ms` and the engine's own sleep is not written
// here — a lane call suspends the handler mid-`state_entry` and the scheduler
// parks the session on the answer's delay, as the pin's `AddDelay` does for a
// deferred call.
//
// The facts the send resolves are not this file's and not the frame's scene
// bridge's: the pin reads them *inside* `EmailModule.SendEmail` from `m_Scenes`
// (`findPrim`, `resolveNamePositionRegionName`, `EmailModule.cs` 316-360,
// 424-425) and Ferroan's port takes them as inputs
// (`crates/ferroan-region/src/email.rs` 187-206), so the body asks the frame
// for them over a part-facts request on the Q460 pattern before it sends.
// `docs/decisions/D-Q370-service-lane-prim-facts-request.md` records the
// amendment to D240 that route replaces, and the two routes it refuses.
//
// The region holds no production email module until Q370b
// (`docs/found/Q273a.md` records the supply gap), so a shipped region runs the
// pin's missing-module return on every call and the sleep is the only
// observable — which is what this row ships, as P4.F3.5's `llInstantMessage`
// did (#772). The recording's module sections run over the pin suite's own
// stand-in (`tools/script-oracle/Sets/ServiceEmail.cs`).
//
// A lane marker carries no trampoline and so no C code: the lane's one C entry
// `ferroan_lane_call` serves every deferred call, reading the arguments off the
// stack the declared signature gives them and carrying the LSL name across as
// the closure's upvalue. build.rs scans this directory and generates the id,
// the registration and the lane's table entry from the marker below, so no
// shared file lists this binding. `args` is the scene alphabet's and `sss` is
// the pin's `string address, string subject, string msg` (`builtins.txt` 75);
// nothing generated reads it, so `tests/bindings_generated.rs` holds it against
// the signature it names.

// ferroan-binding id=37000 name=EMAIL args=sss result=void lsl=Email tables=ll,llcompat lane=async
