// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The six deprecated host calls of Q492 (P4.G10.6, "Prim URL and particle
//! bursts"): the four particle bursts `llMakeExplosion`, `llMakeFountain`,
//! `llMakeSmoke` and `llMakeFire`, and the prim URL pair `llSetPrimURL` and
//! `llRefreshPrimURL`.
//!
//! At the pin (Pin10 `7dbaf74dd6`, `LSLSystemAPI.cs` 10123-10126, 17497 and
//! 17499) all six are stubs: the four bursts call `Deprecated` (279), which
//! shouts `Script error: Command deprecated: <name>` on DEBUG_CHANNEL through
//! `ScriptShoutError` (269-273) and `ShoutError` (658-662); `llRefreshPrimURL`
//! shouts `Script error: llRefreshPrimURL - not yet supported` the same way;
//! and `llSetPrimURL`'s body is empty — it speaks nothing and reads no scene
//! state. The pin's own tests name the four bursts' texts
//! (`HalcyonChecksTests.cs` 208-211) and `llRefreshPrimURL`'s
//! (`StringListRowTests.cs` 217-220). None of the six writes a particle
//! system: the part's `ParticleSystem` property (`SceneObjectPart.cs` 826)
//! stays at its initial empty bytes (`SceneObjectPart.cs` 391), which the
//! recording's `particles` lines hold.
//!
//! The bodies take no argument: every pin body ignores its arguments, and the
//! engine declares the signatures (`builtins.txt` 309-312, 345, 450), so the
//! LSL compiler coerces them and the trampolines marshal none — Q481's
//! argument-ignoring bodies do the same (`executor.cpp` 3624-3632). The five
//! shouting bodies answer [`Outcome::Shout`] with the pin's full text, the
//! `Script error: ` prefix `ShoutError` adds included, as Q353's `osAES`
//! bodies do; [`set_prim_url`] answers the integer 0 because the pure lane
//! has no void result — the call is declared void, a statement call is the
//! only form a script can write, and the VM's C-call handling never reads the
//! pushed value (`lvmexecute.cpp` 1223-1252), so the observable is the pin's
//! silence. The 15 ms chat pause `ScriptShoutError` adds is not modelled, as
//! the say throttle is not (`executor.cpp` 3640-3642).
//!
//! The recording is `fixtures/script-oracle/primurl.txt`, written by
//! `tools/script-oracle` on the real Phlox engine at the pin
//! (`cargo xtask script-oracle generate`), and
//! `crates/ferroan-scripting/tests/prim_url.rs` replays the run through the
//! region start and compares every line.

use crate::executor::Outcome;

/// `llMakeExplosion` (`LSLSystemAPI.cs` 10123): `Deprecated("llMakeExplosion")`
/// — `Deprecated` (279) through `ScriptShoutError` (269-273) and `ShoutError`
/// (658-662), the text the pin's own test expects (`HalcyonChecksTests.cs`
/// 208).
pub(crate) fn make_explosion() -> Outcome {
    Outcome::Shout("Script error: Command deprecated: llMakeExplosion".into())
}

/// `llMakeFountain` (`LSLSystemAPI.cs` 10124): `Deprecated("llMakeFountain")`,
/// as above (`HalcyonChecksTests.cs` 209).
pub(crate) fn make_fountain() -> Outcome {
    Outcome::Shout("Script error: Command deprecated: llMakeFountain".into())
}

/// `llMakeSmoke` (`LSLSystemAPI.cs` 10125): `Deprecated("llMakeSmoke")`, as
/// above (`HalcyonChecksTests.cs` 210).
pub(crate) fn make_smoke() -> Outcome {
    Outcome::Shout("Script error: Command deprecated: llMakeSmoke".into())
}

/// `llMakeFire` (`LSLSystemAPI.cs` 10126): `Deprecated("llMakeFire")`, as
/// above (`HalcyonChecksTests.cs` 211).
pub(crate) fn make_fire() -> Outcome {
    Outcome::Shout("Script error: Command deprecated: llMakeFire".into())
}

/// `llSetPrimURL` (`LSLSystemAPI.cs` 17497): the pin's empty body. The call
/// is declared void (`builtins.txt` 450), so the integer this answers is never
/// read at a statement call — the module doc carries the reasoning.
pub(crate) fn set_prim_url() -> i32 {
    0
}

/// `llRefreshPrimURL` (`LSLSystemAPI.cs` 17499):
/// `ScriptShoutError("llRefreshPrimURL - not yet supported")` — the text the
/// pin's own test expects (`StringListRowTests.cs` 217-220).
pub(crate) fn refresh_prim_url() -> Outcome {
    Outcome::Shout("Script error: llRefreshPrimURL - not yet supported".into())
}
