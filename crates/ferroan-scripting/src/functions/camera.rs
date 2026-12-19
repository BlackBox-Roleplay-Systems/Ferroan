// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The four bindable host calls of Q480 (P4.G9.6, Camera): the two deprecated
//! take-and-release pair and the two constant getters.
//!
//! At the pin (Pin10 `7dbaf74dd6`, `LSLSystemAPI.cs` 3623 and 3625) the two
//! camera calls are `Deprecated` stubs — `llTakeCamera(string avatar)` and
//! `llReleaseCamera(string avatar)` each call `Deprecated("<name>")` (279),
//! which is `ScriptShoutError` (269-273) over `ShoutError` (658-662): the
//! text `Script error: Command deprecated: <name>` spoken on DEBUG_CHANNEL
//! (`SlConst.cs` 77), the script going on. The pin's own tests name both texts
//! (`HalcyonChecksTests.cs` 212-213, `Depr = "Script error: Command deprecated: "`).
//! Neither body reads its argument or any scene state, so the trampolines
//! marshal none — the engine declares the signatures (`builtins.txt` 496 and
//! 348, `key avatar`; Phlox's table declares them `string`,
//! `ISystemAPI.cs` 154-155) and the LSL compiler coerces, as Q492's
//! argument-ignoring bodies do. The 15 ms `ChatSleep` `ScriptShoutError` adds
//! is not modelled, as the say throttle is not (`executor.cpp`'s
//! `say_on_debug_channel` carries the shout and no pause, the Q492 reading).
//!
//! `llGetCameraAspect` answers `1.7778f` and `llGetCameraFOV` answers
//! `1.0472f` (`LSLSystemAPI.cs` 2187-2192 and 2193-2198), both with the
//! comment that the viewer never sends them to the server: the standard
//! widescreen 16:9 default and the Firestorm default vertical FOV in radians.
//! The two are compile-time constants at the pin, but a pure marker's result
//! is `int`, `str` or `outcome` only (`bindings_gen.rs`'s `parse_result`) and
//! `Outcome` carries no float variant, so the float answer exists only on a
//! scene marker — the two getters are `scene=read result=float` bindings the
//! frame relays from these bodies, the Q546 wallclock's shape: the bodies read
//! no scene state, so the frame's handler answers the constant over the
//! request channel (D181) and the grammar gap stays recorded rather than
//! worked around (`docs/found/Q480.md`).
//!
//! The other eight functions of the row need scene state the bridge does not
//! carry; `docs/found/Q480.md` names what each of them needs.
//!
//! The recording is `fixtures/script-oracle/camera.txt`, written by
//! `tools/script-oracle` on the real Phlox engine at the pin
//! (`cargo xtask script-oracle generate`), and
//! `crates/ferroan-scene/src/frame/tests/camera_replay.rs` replays the run
//! through the region start and compares every line.

use crate::executor::Outcome;

/// `llTakeCamera` (`LSLSystemAPI.cs` 3623): `Deprecated("llTakeCamera")` —
/// `Deprecated` (279) through `ScriptShoutError` (269-273) and `ShoutError`
/// (658-662), the text the pin's own test expects (`HalcyonChecksTests.cs`
/// 212).
pub(crate) fn take_camera() -> Outcome {
    Outcome::Shout("Script error: Command deprecated: llTakeCamera".into())
}

/// `llReleaseCamera` (`LSLSystemAPI.cs` 3625): `Deprecated("llReleaseCamera")`,
/// as above (`HalcyonChecksTests.cs` 213).
pub(crate) fn release_camera() -> Outcome {
    Outcome::Shout("Script error: Command deprecated: llReleaseCamera".into())
}

/// `llGetCameraAspect` (`LSLSystemAPI.cs` 2187-2192): `return 1.7778f;`, the
/// pin's standard widescreen 16:9 default. The body reads no host and no scene
/// state, so the frame's relay carries the constant without resolving the
/// owner and the answer is the same for a gone part — but only where a region
/// host is installed: the entries that install none
/// (`crates/ferroan-scripting/tests/camera_entries.rs`) are refused upstream
/// at Q432c's no-host check before the relay sees them.
pub fn camera_aspect() -> f32 {
    1.7778
}

/// `llGetCameraFOV` (`LSLSystemAPI.cs` 2193-2198): `return 1.0472f;`, the
/// pin's Firestorm-default vertical FOV in radians, as above.
///
/// The pin's literal is a rounded decimal: the f32 nearest `1.0472` differs
/// from `f32::consts::FRAC_PI_3`, and `fixtures/script-oracle/camera.txt`
/// pins the former's bits, so the lint's suggested constant would change the
/// observable answer — `ferroan-scene`'s `compress.rs` terrain literals,
/// written by the pin's C#, carry the same allow for the same reason.
#[allow(clippy::approx_constant)]
pub fn camera_fov() -> f32 {
    1.0472
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two shouts are the pin's full texts, the `Script error: ` prefix
    /// `ShoutError` adds included, each naming its own command — the pair
    /// `HalcyonChecksTests.cs` 212-213 expects.
    #[test]
    fn the_two_deprecated_bodies_shout_the_pins_own_texts() {
        assert!(
            matches!(&take_camera(), Outcome::Shout(text)
                if text == "Script error: Command deprecated: llTakeCamera"),
            "llTakeCamera shouted the wrong text"
        );
        assert!(
            matches!(&release_camera(), Outcome::Shout(text)
                if text == "Script error: Command deprecated: llReleaseCamera"),
            "llReleaseCamera shouted the wrong text"
        );
    }

    /// The two constants are the pin's exact bits: `1.7778f32` and
    /// `1.0472f32`, the nearest floats .NET's `1.7778f` and `1.0472f`
    /// literals name. A one-ulp drift or a swapped pair fails the bits. The
    /// FOV literal is the pin's rounded decimal and not `FRAC_PI_3`, whose
    /// bits differ, hence the allow.
    #[allow(clippy::approx_constant)]
    #[test]
    fn the_two_constants_are_the_pins_exact_bits() {
        assert_eq!(
            camera_aspect().to_bits(),
            1.7778f32.to_bits(),
            "the aspect is not the pin's 1.7778f"
        );
        assert_eq!(
            camera_fov().to_bits(),
            1.0472f32.to_bits(),
            "the FOV is not the pin's 1.0472f"
        );
        assert_ne!(
            camera_aspect().to_bits(),
            camera_fov().to_bits(),
            "the two constants collapsed into one value"
        );
    }
}
