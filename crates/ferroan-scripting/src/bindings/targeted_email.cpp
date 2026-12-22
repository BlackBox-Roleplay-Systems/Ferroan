// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llTargetedEmail, both forms (Q370, P4.F3.6): no answer, and a wake the pin's
// own nesting doubles for one of them. The three-argument form is
// `LSLSystemAPI.cs` 21574-21612 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a and the four-argument one 21649-21665.
//
// The three-argument form runs the pin's order exactly: the null-host guard
// (21579), the 4096-unit subject-plus-message cap counted in .NET
// `string.Length`, so UTF-16 code units and not bytes (21580), the parent's null
// (21583), the recipient rule — target 2 is the object owner and a group-owned
// part returns before the send (21585-21588), target 1 is the root creator only
// when this script's own item was created by that creator (21590-21594), and any
// other target returns — the account lookup and its two refusals (21598-21599),
// the send charged to `parent.OwnerID` through `emailModule?.` (21602), and
// `ScriptSleep(20000)` in the `finally` on every path including the early
// returns (21608-21610).
//
// The four-argument form calls `llEmail` when the type is 2 and `Stub` — a
// warning log and nothing a script hears, 238-239 — for the other types, then
// `ScriptSleep(20000)` on every path (21664). On the service lane `llEmail`'s
// own `finally` has already added 20000, so type 2 carries 40000 ms and types 0
// and 1 carry 20000 and send nothing. That double add is TB173
// (`docs/plans/PHASE4-FUNCTIONS-COMMS.md` 324, question 3 at 336): the plan
// records it as proposed rather than reproduced, and without a service lane the
// second `ScriptSleep` would replace `NextWakeup` and the wake would be 20000
// for type 2 as well. Ferroan's lane accumulates the two, which is the shape the
// pin's own `AddDelay` produces for a call deferred inside a deferred call.
//
// The two shims are `Defer` with the trailing needs-service argument `true`
// (`Shim_llTargetedEmail3` `SyscallShim.cs` 6350-6356 and `Shim_llTargetedEmail`
// 7148-7155, `Defer` defined 1125-1146), so both forms run on the service lane
// and carry its deadline; the body the park carries is the API call itself.
//
// The engine declares only the three-argument form (`builtins.txt` 502), which
// is the wiki's signature, and the four-argument one is Phlox's own
// (`Defaults.cs` 4617-4622, table index 653, the comment at 4836-4838 naming it
// as Phlox's). `slua-patch/ll-builtins.txt` appends it the way Q481 appended
// `llCloseFloater`, so the region's compile surface matches the pin's and a
// script can call either form.
//
// The nine prim facts the recipient rules and the send read are not this file's:
// the pin resolves five inside `EmailModule.SendEmail` from `m_Scenes`
// (`EmailModule.cs` 316-360) and reads the other four off `m_host` and its
// parent, and Ferroan's port takes them as inputs, so the body asks the frame
// over a part-facts request on the Q460 pattern.
// `docs/decisions/D-Q370-service-lane-prim-facts-request.md` records the
// amendment to D240 that route replaces.
//
// A lane marker carries no trampoline and so no C code, as `email.cpp`'s does:
// the lane's one C entry `ferroan_lane_call` serves every deferred call, and one
// registration serves both overloads because the engine's one LSL name does —
// the compiler picks the form by the call's argument count (D167's overload
// rule) and the body reads the arity off the wire. build.rs scans this
// directory and generates the ids, the registration and the lane's table entry
// from the two markers below, so no shared file lists this binding.
//
// `args` is the scene alphabet's, `s` text and `i` integer, so the three-argument
// form's `iss` is the pin's `integer target, string subject, string msg`
// (`builtins.txt` 502) and the four-argument one's `isss` is Phlox's `integer
// target_type, string address, string subject, string message`
// (`Defaults.cs` 4617-4622). Nothing generated reads them — a lane call has no
// dispatch arm to check a count in — so they are documentation a test holds, and
// `tests/bindings_generated.rs` reads each shipped marker's against the signature
// it names rather than leaving it to be read as it was written.

// ferroan-binding id=37001 name=TARGETED_EMAIL args=iss result=void lsl=TargetedEmail tables=ll,llcompat lane=service
// ferroan-binding id=37002 name=TARGETED_EMAIL4 args=isss result=void lsl=TargetedEmail tables=ll,llcompat lane=service
