// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q547's two bodies' arithmetic — the seconds-into-the-day reading of
//! P4.G23.2 Apparent time and its clock rendering — behind the four scene
//! bindings `get_apparent_time.cpp`, `get_apparent_time_string.cpp`,
//! `get_apparent_region_time.cpp` and `get_apparent_region_time_string.cpp`
//! (ids 54700 to 54703, this item's block). The pin's bodies are
//! `LSLSystemAPI.cs` 14127, 14129, 14131 and 14133 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, over `OsslDayFraction` (14116)
//! and `OsslTimeToString` (14117-14123), with the legacy engine's counterparts
//! at `Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs` —
//! `osGetApparentTime` 1559-1568, `timeToString` 1570-1589,
//! `osGetApparentTimeString` 1591-1600, `osGetApparentRegionTime` 1602-1611 and
//! `osGetApparentRegionTimeString` 1613-1623. Those four gate on the same master
//! switch through `CheckThreatLevel()` (301-305) and not through `OsslCheck()`,
//! and answer the same two literals, so the gate is the switch alone in both
//! engines; the signatures are at `Source/InWorldz.Phlox/Glue/ISystemAPI.cs`
//! 722-725.
//!
//! None of the four reads scene state itself: each asks the region's installed
//! environment module for one number and renders it. The frame owns the read
//! (D39) and this crate owns the arithmetic, the split Q461's day-cycle row and
//! Q546's wall-clock row both use — the float answer has no pure-binding route
//! (`Outcome` carries an integer or a text only) and the scene bridge is the
//! one that carries a float (D181).
//!
//! # The two bodies, and the two pairs
//!
//! The pin's four bodies are two lines each, and there are two of them:
//!
//! ```csharp
//! public float osGetApparentTime() { OsslCheck(); float f = OsslDayFraction(); return f < 0 ? 0f : 86400f * f; }
//! public string osGetApparentTimeString(int format24) { OsslCheck(); float f = OsslDayFraction(); return f < 0 ? (format24 != 0 ? "00:00:00" : "0:00:00 AM") : OsslTimeToString(24f * f, format24 != 0); }
//! ```
//!
//! `osGetApparentRegionTime` (14131) and `osGetApparentRegionTimeString` (14133)
//! are those two lines character for character, and the pin's own doc comment
//! at 14130 says why: "The same value as osGetApparentTime under EEP (one
//! region day)." All four read `OsslDayFraction` (14116),
//! `World?.RequestModuleInterface<IEnvironmentModule>()?.GetRegionDayFractionTime() ?? -1f`,
//! and `GetRegionDayFractionTime` (`EnvironmentModule.cs` 1021-1024) reads
//! `GetRegionEnvironment` (1007-1010), `m_scene.RegionEnvironment ??
//! m_DefaultEnv`. So **neither pair reads the calling part's parcel**: a script
//! standing on a parcel that carries its own environment is answered from the
//! region's `DayLength` and `DayOffset`, and only the position forms
//! (`GetEnvironment(Vector3)` 987-994 and `GetEnvironment(x, y)` 997-1004)
//! answer that parcel. The word "Region" in two of the four names marks no
//! distinction the code makes, and Ferroan binds what the pin does rather than
//! what the name suggests.
//!
//! # The sentinel, and the gate
//!
//! `?? -1f` is the pin's no-module answer and the `f < 0` test that follows it
//! is how the body recognises it, so [`NO_ENVIRONMENT_DAY_FRACTION`] carries
//! the value and both bodies run the same test the pin runs. A day fraction
//! from the module is never negative — `GetDayFractionTime` (1013-1018) clamps
//! through `Utils.Clamp(dayfrac, 0, 1)` — so the test has one route to it, and
//! the clamp's own maximum is reachable: a zero `DayLength` makes `x % 0.0` NaN
//! in both languages and the clamp answers its maximum, so a region with a zero
//! day length reads fraction 1.0 and answers 86400 and `24:00:00`.
//!
//! The gate is the bare `OsslCheck()` (11747, `m_ScriptEngine.Ossl.Check()`),
//! the master switch alone and no threat level. That is the test the generated
//! arm runs in front of a gated `ossl` scene marker (Q530's shape), so the
//! markers carry no `gate=` key and the frame's handlers run no
//! `scene_gated` of their own; the two answers a refusal takes are the pin's
//! `0` and its two literals, below.
//!
//! # The rendering, at the C# types
//!
//! `OsslTimeToString` (14117-14123) is
//!
//! ```csharp
//! int h = (int)hours; hours -= h; hours *= 60; int m = (int)hours; hours -= m; hours *= 60; int s = (int)hours;
//! if (format24) return string.Format("{0:00}:{1:00}:{2:00}", h, m, s);
//! if (h > 12) return string.Format("{0}:{1:00}:{2:00} PM", h - 12, m, s);
//! if (h == 12) return string.Format("{0}:{1:00}:{2:00} PM", h, m, s);
//! return string.Format("{0}:{1:00}:{2:00} AM", h, m, s);
//! ```
//!
//! Three consequences carry into `ossl_time_to_string` and each is observable:
//!
//! - **Single precision throughout.** `hours` is a C# `float`, the argument is
//!   `24f * f` and not a double product, and every step subtracts and
//!   multiplies in `f32`. Carrying the chain in `f64` moves the rendered answer
//!   at a value close to a whole minute or a whole hour, where rounding in one
//!   precision and not the other lands a truncated field on a boundary, and the
//!   two part in both directions. **This row's recording carries no such
//!   instant**: its nine sections hold six distinct fractions across the seven
//!   that answer a rendered clock — `no-module` returns before the chain and
//!   `switch-off` is killed inside it — and the two chains render all seven
//!   alike. The divergence is on the number rather than on the text, and it is
//!   recorded and not witnessed: `clock-just-under-a-minute` records
//!   `43199.99609375`, the `f32` product `86400f * 0.49999997f`, where the same
//!   product in `f64` answers `43199.997425079345703125`, 1.3e-3 of a second
//!   later, and the replay compares the recorded bits against this crate's `f32`
//!   chain and against nothing in `f64`. The measurement behind both sentences,
//!   and the fractions the recording does carry, are in `docs/found/Q547.md`.
//! - **Truncation at every step, no rounding.** `(int)hours` in C# and `as i32`
//!   in Rust both truncate toward zero, so a field answers the whole part of
//!   what is left and never the nearest. `59.999…` answers `59` and not `60`,
//!   which is why a reading close to a minute boundary looks the way it does.
//! - **Hour 0 and hour 12 are not symmetric.** The 12-hour form's first arm
//!   tests `h > 12` and prints `h - 12`, the second tests `h == 12` and prints
//!   `h`, and the last prints `h` with `AM`. So midnight answers `0:mm:ss AM`
//!   and not `12:mm:ss AM`, noon answers `12:mm:ss PM`, and a full day — the
//!   clamp's maximum, `h == 24` — answers `12:00:00 PM` through the first arm.
//!   The 24-hour form zero-pads all three fields, so it answers `24:00:00` for
//!   the same instant where the 12-hour form answers `12:00:00 PM`.
//!
//! The `format24` argument is the pin's `int` and the body tests
//! `format24 != 0` and not `format24 > 0`, so **any** value but zero asks for
//! the 24-hour form and only zero asks for the 12-hour one — a negative value
//! included on the 24-hour side, which is the one place the test's `!= 0` and a
//! `> 0` reading part company. [`apparent_time_string`] takes the resolved
//! `bool` and the frame's handler does the pin's test, so the two arms stay one
//! comparison apart.
//!
//! The three literals carry plain ASCII spaces, which is what the pin's bytes
//! hold (checked at the pin, not assumed from .NET's `DateTime` rendering):
//! .NET puts U+202F before an AM/PM designator in a long-time format, and this
//! format string's space is a literal in the source, so Q546's
//! `dotnet_long_time` probe does not apply here.
//!
//! # What the cast does not reach
//!
//! `(int)hours` on a value outside `i32`'s range, or on NaN, is undefined in
//! C#'s unchecked context and answers `int.MinValue` on the x64 and ARM64 JITs,
//! where Rust's `as` saturates and answers `0` for NaN. The two differ. Neither
//! is reachable from this row: the fraction arrives clamped to `0..=1`, so
//! `24f * f` is in `0..=24` and `h`, `m` and `s` are in `0..=24`, `0..=59` and
//! `0..=59`. The divergence is recorded here rather than guarded against,
//! because a guard would answer a number the pin does not.

/// The pin's `?? -1f` (`LSLSystemAPI.cs` 14116): the value
/// `World?.RequestModuleInterface<IEnvironmentModule>()` leaves when the region
/// has no environment module installed, and the only negative a day fraction
/// takes on this row, since `GetDayFractionTime` clamps to `0..=1`
/// (`EnvironmentModule.cs` 1013-1018). Both bodies test `f < 0` and answer
/// their own no-module reading, so `None` is this value and not a separate
/// case: the frame hands `None` over for a region with no module and the two
/// functions below run the pin's test.
pub const NO_ENVIRONMENT_DAY_FRACTION: f32 = -1.0;

/// `osGetApparentTime` and `osGetApparentRegionTime`'s shared body
/// (`LSLSystemAPI.cs` 14127 and 14131): `f < 0 ? 0f : 86400f * f`.
///
/// The seconds into the region's day, in single precision from the fraction on:
/// `86400f` is exact in `f32` and the product rounds once, as the pin's rounds.
/// A negative fraction — the no-module sentinel, [`NO_ENVIRONMENT_DAY_FRACTION`]
/// — answers `0.0`, and so does a fraction of zero.
pub fn apparent_time_seconds(day_fraction: Option<f32>) -> f32 {
    let fraction = day_fraction.unwrap_or(NO_ENVIRONMENT_DAY_FRACTION);
    if fraction < 0.0 {
        0.0
    } else {
        86400.0f32 * fraction
    }
}

/// `osGetApparentTimeString` and `osGetApparentRegionTimeString`'s shared body
/// (`LSLSystemAPI.cs` 14129 and 14133): the no-module literals, or
/// `OsslTimeToString(24f * f, format24 != 0)`.
///
/// `format24` is the pin's `format24 != 0`, which the caller resolves: any
/// integer but zero asks for the 24-hour form and only zero asks for the
/// 12-hour one, a negative integer included on the 24-hour side.
pub fn apparent_time_string(day_fraction: Option<f32>, format24: bool) -> Vec<u8> {
    let fraction = day_fraction.unwrap_or(NO_ENVIRONMENT_DAY_FRACTION);
    if fraction < 0.0 {
        // The pin's two literals, ASCII spaces and all (14129, 14133).
        return if format24 {
            b"00:00:00".to_vec()
        } else {
            b"0:00:00 AM".to_vec()
        };
    }
    ossl_time_to_string(24.0f32 * fraction, format24)
}

/// `OsslTimeToString` (`LSLSystemAPI.cs` 14117-14123), at the C# types: the
/// three truncating steps in `f32` and the four format arms. See the module
/// note for what each step costs and why hours 0 and 12 are asymmetric.
fn ossl_time_to_string(mut hours: f32, format24: bool) -> Vec<u8> {
    // `int h = (int)hours; hours -= h; hours *= 60;` — the cast truncates
    // toward zero in both languages, and the subtraction and the multiplication
    // both happen in `f32`, so nothing here rounds and nothing widens.
    let h = hours as i32;
    hours -= h as f32;
    hours *= 60.0f32;
    let m = hours as i32;
    hours -= m as f32;
    hours *= 60.0f32;
    let s = hours as i32;

    if format24 {
        // `"{0:00}:{1:00}:{2:00}"`: every field padded to two digits, and a
        // full day's `h == 24` answers `24`, not `00`.
        return format!("{h:02}:{m:02}:{s:02}").into_bytes();
    }
    if h > 12 {
        // `"{0}:{1:00}:{2:00} PM"` with `h - 12`, unpadded: 13 answers `1`.
        return format!("{}:{m:02}:{s:02} PM", h - 12).into_bytes();
    }
    if h == 12 {
        // `"{0}:{1:00}:{2:00} PM"` with `h` itself, so noon answers `12`.
        return format!("{h}:{m:02}:{s:02} PM").into_bytes();
    }
    // `"{0}:{1:00}:{2:00} AM"`: midnight answers `0`, not `12`.
    format!("{h}:{m:02}:{s:02} AM").into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gate's two no-module answers, both formats (`LSLSystemAPI.cs`
    /// 14129 and 14133): `00:00:00` for the 24-hour form and `0:00:00 AM` for
    /// the 12-hour one, the literals the pin's ternary carries.
    #[test]
    fn a_missing_module_answers_the_pins_two_literals() {
        assert_eq!(apparent_time_seconds(None), 0.0);
        assert_eq!(apparent_time_string(None, true), b"00:00:00");
        assert_eq!(apparent_time_string(None, false), b"0:00:00 AM");
        // The sentinel is the pin's `-1f` and not some other negative, so the
        // two routes to the fallback agree.
        assert_eq!(NO_ENVIRONMENT_DAY_FRACTION, -1.0);
        assert_eq!(apparent_time_seconds(Some(-1.0)), 0.0);
        assert_eq!(apparent_time_string(Some(-1.0), true), b"00:00:00");
        assert_eq!(apparent_time_string(Some(-1.0), false), b"0:00:00 AM");
    }

    /// The four format arms' shapes, read off the pin's format strings rather
    /// than computed: hour 0 is `AM` with an unpadded `0`, hour 12 is `PM` with
    /// a `12`, hour 13 wraps to `1 PM`, and the 24-hour form pads all three
    /// fields including a `24`.
    #[test]
    fn the_four_arms_keep_the_pins_asymmetries() {
        // A fraction whose 24 hours land exactly on the hour: 0, 12 and 13 are
        // 1/24, 12/24 and 13/24 of the day, and `24f * f` answers each of them.
        assert_eq!(apparent_time_string(Some(0.0), false), b"0:00:00 AM");
        assert_eq!(apparent_time_string(Some(0.0), true), b"00:00:00");
        assert_eq!(
            apparent_time_string(Some(12.0 / 24.0), false),
            b"12:00:00 PM"
        );
        assert_eq!(apparent_time_string(Some(12.0 / 24.0), true), b"12:00:00");
        assert_eq!(
            apparent_time_string(Some(13.0 / 24.0), false),
            b"1:00:00 PM"
        );
        assert_eq!(apparent_time_string(Some(13.0 / 24.0), true), b"13:00:00");
        // The clamp's maximum: a full day is hour 24, which the 24-hour form
        // prints as `24` and the 12-hour form wraps to `12 PM`.
        assert_eq!(apparent_time_string(Some(1.0), false), b"12:00:00 PM");
        assert_eq!(apparent_time_string(Some(1.0), true), b"24:00:00");
        // A zero day length reaches the same maximum through the clamp's NaN
        // arm (`EnvironmentModule.cs` 1013-1018), so the two are one answer.
        assert_eq!(apparent_time_seconds(Some(1.0)), 86400.0);
    }

    /// The seconds body is `86400f * f` and nothing else: the fraction of a day
    /// scales exactly, and the no-module sentinel is folded in above.
    #[test]
    fn the_seconds_body_is_one_multiplication() {
        assert_eq!(apparent_time_seconds(Some(0.5)), 43200.0);
        assert_eq!(apparent_time_seconds(Some(0.25)), 21600.0);
        assert_eq!(apparent_time_seconds(Some(0.0)), 0.0);
    }

    /// The recording carries no fraction where the two precisions part, so this
    /// is the test single precision rests on. Over the six distinct fractions
    /// its nine sections hold, the `f32` chain and the same chain in `f64`
    /// render alike, and the seconds answer does not part either:
    /// `86400f * 0.49999997f` is `43199.99609375` in `f32` and
    /// `43199.997425079346` in `f64`, and the wider product narrows to that
    /// same `f32`, so a chain widened to `f64` and narrowed once at the end
    /// answers every recorded number and every recorded string. The two
    /// fractions below are where `docs/found/Q547.md`'s census measures the
    /// chains parting, and the expectations are the pin's `OsslTimeToString`
    /// (`LSLSystemAPI.cs` 14117-14123) read at them and recorded in that bullet:
    /// one second and nine seconds into the day, each as the `f32` nearest it.
    #[test]
    fn the_recording_carries_no_fraction_where_the_two_precisions_part() {
        // The `f32` nearest 1/86400 and the `f32` nearest 9/86400, the two the
        // census bullet writes out by bits so the claim can be checked by eye.
        let one_second = f32::from_bits(0x37422e45);
        let nine_seconds = f32::from_bits(0x38da740e);
        assert_eq!(one_second, (1.0f64 / 86400.0f64) as f32);
        assert_eq!(nine_seconds, (9.0f64 / 86400.0f64) as f32);
        // `f32` truncates each field; `f64` answers `00:00:00` and `00:00:09`,
        // which is the divergence and the reason neither chain can be checked
        // against the recording alone.
        assert_eq!(apparent_time_string(Some(one_second), true), b"00:00:01");
        assert_eq!(apparent_time_string(Some(nine_seconds), true), b"00:00:08");
    }
}
