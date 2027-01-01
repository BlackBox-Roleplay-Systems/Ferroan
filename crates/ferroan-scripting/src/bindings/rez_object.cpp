// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRezObject and llRezAtRoot (Q450f, P4.G6.4 part (b)): the two rez calls of
// the plan's four, split from part (e) — `llRezObjectWithParams`'s parameter
// list, which is Q450g's. Five operands each and no answer. The pin's bodies
// are `public void llRezObject(string inventory, Vector3 pos, Vector3 vel,
// Quaternion rot, int param)` (`LSLSystemAPI.cs` 6403-6404 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a) and `llRezAtRoot` with the same
// five parameters (6406-6407); both delegate to `RezObjectInternal` (6409) and
// differ in nothing but the `atRoot` flag, and the flag moves the position only
// for a group of more than one prim (`Scene.Inventory.cs` 3376-3420), which the
// scene cannot add after startup.
//
// Both shims pop the five operands **last argument first** — `ConvToInt`,
// `ConvToQuat`, `ConvToVector`, `ConvToVector`, `ConvToString`
// (`SyscallShim.cs` 2198-2204 for `Shim_llRezObject`, 3869-3875 for
// `Shim_llRezAtRoot`) — and then hand the body to `RunAsync` (2207-2211 and
// 3878-3882, defined 1086-1104), so the call leaves the script thread and its
// body runs on the .NET thread pool. `svvri` is that wire order for both: the
// same five kinds, in the same order, and the two markers below differ in
// nothing but the id, the name and the LSL name. Neither shim returns anything
// to the script — `Shim_llRezObject`'s delegate is `void` and calls
// `self._systemAPI.llRezObject(...)`, whose own return the `public void`
// declaration drops (6403) — so both answer `result=void` whatever `RezChecked`
// decided. The key `RezObjectInternal` keeps (6439-6445) reaches the script only
// through `iwRezObject`'s `SysReturn` (6510-6515), and that is the `iw` family,
// not these two.
//
// A lane marker carries no trampoline and so no C code: the lane's one C entry
// `ferroan_lane_call` serves every deferred call, reading the arguments off the
// stack the call's own operands give it and carrying the LSL name across as the
// closure's upvalue. build.rs scans this directory and generates the ids, the
// two `register_lane` entries and the lane's table entries from the markers
// below, so no shared file lists either binding, and
// `tests/bindings_generated.rs`'s `the_generated_artifacts_match_the_binding_files`
// holds the generated text against this scan.
//
// The bodies are the region frame's, not this file's, and they are registered
// per session by the factory the frame installs on the script thread at startup
// (`crates/ferroan-scene/src/frame/scene_rez_object.rs`) — the seam `llDamage`,
// `llSetHealth` and `llTransferOwnership` sit behind, and for the reason
// `crates/ferroan-scene/src/script_rez.rs`'s header gives: a scene-call handler
// running on the frame thread must not block on an answer the frame thread is
// what produces, and the pin's body blocks in `World.RezObject` (6485), which
// fetches the item's asset through the region's worker. Two things the body
// carries out of the frame's `ScriptRezAnswer` are the pin's own:
// `sleep_ms` as `LaneOutcome::delay_ms`, which is `ScriptSleep(100)` at 6476 and
// 6496 and nothing on the four refusals between them, and the refusal's
// `ShoutError` text (658-662), which the frame speaks on DEBUG_CHANNEL because
// `HostSimChat` is `Scene.SimChat` and the frame owns the scene (D39).

// ferroan-binding id=45000 name=REZ_OBJECT args=svvri result=void lsl=RezObject tables=ll,llcompat lane=async
// ferroan-binding id=45001 name=REZ_AT_ROOT args=svvri result=void lsl=RezAtRoot tables=ll,llcompat lane=async