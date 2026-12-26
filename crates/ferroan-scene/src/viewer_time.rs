// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (UpdateEnvTime 931-939, UpdateClientsSunTime 941-984: the 2.5 s gate and
//       the two sun-phase forms this file reduces to pure arithmetic)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendViewerTime 3350-3365, the packet this file builds)
//   Source/OpenSim.Framework/Util.cs
//     (GetTimeStamp 3678-3681 with TimeStampClockPeriod 154, the gate's clock;
//       UnixTimeSinceEpoch_uS 1150-1154, the packet's first field)
//   OpenMetaverse.Types/Utils.cs at libopenmetaverse
//     a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
//     (PI 40, TWO_PI 41, the float Clamp 87-90 the remap ends in)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The viewer-time delivery's arithmetic and its installed wiring (Q569e,
//! P5.80e): the two 2.5 s gates' clock, the four-branch remap the legacy form
//! applies, the advanced form's single multiply, and the six-field packet both
//! forms send. The frame half — the gate's caller, the walk over the viewers
//! and the parcel-entry handler — is the `scene_viewer_time` module under
//! `frame.rs`, which declares it; this file holds nothing that reaches the
//! frame thread's scene.
//!
//! Every number here is the pin's and is transcribed, not re-derived: the
//! three legacy constants are `SendViewerTime`'s own literals
//! (`LLClientView.cs` 3358-3360), and the two π constants are
//! `OpenMetaverse.Types/Utils.cs`'s `PI` (40) and `TWO_PI` (41), the latter
//! already transcribed as `crate::viewer_environment::TWO_PI` for Q569b's
//! geometry and reused here rather than written a second time.

use std::sync::Arc;

use ferroan_protocol::msgs::{SimulatorViewerTimeMessage, simulator_viewer_time_message::TimeInfo};
use ferroan_scripting::WallNow;
use uuid::Uuid;

use crate::light_share::ViewerCapsState;
use crate::viewer_environment::TWO_PI;

/// `Utils.PI` (`OpenMetaverse.Types/Utils.cs` 40): `MathF.PI`, the f32 nearest
/// π, `0x40490fdb`. The legacy form's last step multiplies by it (980);
/// [`TWO_PI`] is `Utils.TWO_PI` (41), `MathF.PI * 2.0f` — the same mantissa
/// with the exponent raised by one, which is exact in binary floating point
/// and why `crate::viewer_environment::TWO_PI`'s `0x40c90fdb` is this constant
/// doubled and not a second reading of π.
pub(crate) const PI: f32 = std::f32::consts::PI;

/// `if (now - m_framets < 2.5)` (`EnvironmentModule.cs` 934), whose own trailing
/// comment names it a configuration option the pin never made one. Seconds, on
/// the monotonic clock [`gate_clock`] reads, and the only place the number
/// appears in the pin: 934's comparison and nothing else.
pub const GATE_SECONDS: f64 = 2.5;

/// `viewertime.TimeInfo.SecPerDay = 14400; // legacy` (`LLClientView.cs`
/// 3359). The pin's own comment: the value is the four-hour SL day in seconds
/// and does not follow the region's day length, which is why
/// [`GATE_SECONDS`] and the day cycle never meet.
pub const SEC_PER_DAY: u32 = 14_400;

/// `viewertime.TimeInfo.SecPerYear = 158400; // legacy` (3360): 11 ×
/// `SEC_PER_DAY`, the same literal and the same comment.
pub const SEC_PER_YEAR: u32 = 158_400;

/// The sun direction both call sites pass. `SendViewerTime(Vector3.Zero, …)`
/// at `EnvironmentModule.cs` 966 (the advanced form) and 982 (the legacy
/// form) — the pin's only two callers, so the field is never anything else,
/// and 3350's parameter is a formality the module never exercises.
pub const SUN_DIRECTION: glam::Vec3 = glam::Vec3::ZERO;

/// `viewertime.TimeInfo.SunAngVelocity = Vector3.Zero; //legacy` (3358): the
/// pin's comment over its own zero.
pub const SUN_ANG_VELOCITY: glam::Vec3 = glam::Vec3::ZERO;

/// The advanced form's phase: `dayFrac * Utils.TWO_PI` (966), the whole of the
/// `0x8000` branch's arithmetic. No remap, no clamp — the advanced viewer is
/// told the day's fraction scaled to a turn and does the rest itself.
pub fn advanced_sun_phase(day_frac: f32) -> f32 {
    day_frac * TWO_PI
}

/// The legacy form's phase: the four-branch remap (970-977), the clamp (979)
/// and the multiply by π (980), in the pin's order.
///
/// The branch order is the pin's and not a partition of `[0, 1]`: 970 takes
/// `dayFrac <= 0.25f` first and 972 takes `> 0.75f`, so the third branch at
/// 974 only ever sees `[0.333333, 0.75]` and the fourth at 976 the rest of it,
/// `(0.25, 0.333333)`. The clamp at 979 is `Utils.Clamp(float, float, float)`
/// (`Utils.cs` 87-90), the overload this call resolves to of the three the
/// class declares: the `int` one at 113 is out on a `float` argument, and the
/// `double` one at 100 loses the first, where `float` to `float` is an identity
/// conversion and `float` to `double` is not. Its body is
/// `(value < max) ? (value > min ? value : min) : max`. It cannot bite
/// on any fraction `GetDayFractionTime` (1013-1018) answers, since that
/// clamps to `[0, 1]` and all four branches land inside `[0, 2)`; it is
/// transcribed because the pin has it and because a day-length or offset that
/// made the clamp live would have to fail the same way here.
///
/// `3f * dayFrac` is an f32 multiply at both 975 and 977, and the four steps
/// beside them — `+= 1.5f` at 971, `+= 0.5f` at 973, `- 1f` at 975 and `+ 1f`
/// at 977 — are three f32 adds and a subtraction: every step is single
/// precision, as the pin's local `float dayFrac` is.
pub fn legacy_sun_phase(day_frac: f32) -> f32 {
    let mut phase = if day_frac <= 0.25 {
        day_frac + 1.5
    } else if day_frac > 0.75 {
        day_frac + 0.5
    } else if day_frac >= 0.333_333 {
        3.0 * day_frac - 1.0
    } else {
        3.0 * day_frac + 1.0
    };
    phase = if phase < 2.0 {
        if phase > 0.0 { phase } else { 0.0 }
    } else {
        2.0
    };
    phase * PI
}

/// `SendViewerTime`'s packet (`LLClientView.cs` 3350-3365) with the phase the
/// caller computed: the six `TimeInfo` fields in the template's order
/// (`message_template.msg` 3409-3414), the three legacy constants and the two
/// zero vectors the pin writes, and `usec_since_start` from
/// [`unix_micros`].
///
/// The header the pin sets — `Reliable = false` (3362) and `Zerocoded = true`
/// (3363) — is not here: the template marks 150 `Trusted Unencoded`, so
/// `encode_payload` answers `Coding::Plain` and `reliable: true` and the
/// circuit's arm overrides both. The packet carries no `AgentData`, so no
/// session id is stamped on this side either.
pub fn viewer_time_message(usec_since_start: u64, sun_phase: f32) -> SimulatorViewerTimeMessage {
    SimulatorViewerTimeMessage {
        time_info: TimeInfo {
            usec_since_start,
            sec_per_day: SEC_PER_DAY,
            sec_per_year: SEC_PER_YEAR,
            sun_direction: SUN_DIRECTION,
            sun_phase,
            sun_ang_velocity: SUN_ANG_VELOCITY,
        },
    }
}

/// `Util.UnixTimeSinceEpoch_uS()` (`Util.cs` 1150-1154):
/// `(ulong)(t.TotalMilliseconds * 1000)` over `t = DateTime.UtcNow -
/// UnixEpoch`. Two roundings sit between the instant and the answer and both
/// are the pin's: `TimeSpan.TotalMilliseconds` is a **division** by 10 000
/// (`ticks / 1e4`), the path Q461 measured against the reciprocal on .NET 10
/// and recorded in [docs/found/Q461.md](../../../docs/found/Q461.md), and the
/// product is then truncated to the `ulong`. The scale is therefore
/// microseconds and not milliseconds — `ticks / 1e4 * 1000` is `ticks / 10` —
/// but it reaches that by two operations and not one, and a reader who
/// collapses them to `ticks / 10` would be answering a different question
/// about the last few bits.
///
/// The count reaches the double as [`WallNow::ticks`]'s own `i64`, and the
/// conversion is the pin's rounding and not a defect this port introduces: the
/// epoch's tick count is about 1.8 × 10¹⁷, past `2^53`, where a `double`'s
/// spacing is 32 ticks — 3.2 µs — so the first cast quantises the answer and
/// the truncation then drops what is left of the sub-microsecond. Recomputing
/// the count exactly in integers would answer a different number than the pin
/// does, by up to 1.6 µs, and no field of the packet nor any viewer's
/// resynchronisation depends on the difference.
///
/// The final cast truncates toward zero, as C#'s `(ulong)` does on a positive
/// value; Rust's `as` saturates instead of being undefined, and no host clock
/// reads before the epoch here.
pub fn unix_micros(now: WallNow) -> u64 {
    (now.ticks() as f64 / 1e4 * 1e3) as u64
}

/// The clock `UpdateEnvTime`'s gate reads: `Util.GetTimeStamp()`
/// (`Util.cs` 3678-3681), `Stopwatch.GetTimestamp() * TimeStampClockPeriod`,
/// where the period is `1.0 / Stopwatch.Frequency` (154). On .NET that
/// stopwatch is `clock_gettime(CLOCK_MONOTONIC)` — **seconds since the machine
/// booted**, not since the process or the region started — and the origin is
/// what makes the two resets observable: `RegionLoaded` 205 and `StoreOnRegion`
/// 241 write `m_framets = 0` and then call `UpdateEnvTime` inline, so the pin
/// fires on the spot (`now - 0` is the uptime, far past 2.5). A clock that
/// started at the process would turn both resets into "fire 2.5 s from now",
/// and a region loads during startup, so that is the common case and not an
/// edge one.
///
/// This reads the **realtime** clock instead — `SystemTime::now()` less
/// `UNIX_EPOCH`, about 1.8 × 10⁹ s — because the origin is the property the
/// resets need and `UNIX_EPOCH` is the only origin Rust names. It is also the
/// origin the pin's day-fraction clock uses (`Util.UnixTimeSinceEpochSecs`,
/// 1136-1140), so the module's two clocks share one. The substitution costs
/// monotonicity and nothing else the gate reads: a step forward makes the gate
/// fire a delivery early, which is idempotent, and a step backward by more
/// than [`GATE_SECONDS`] stops it firing until the clock passes the reading
/// `advance_framets` stored, bounded by the step — and NTP slews corrections
/// of that size rather than stepping them. [docs/found/Q569e.md](../../../docs/found/Q569e.md)
/// records it.
///
/// The pin multiplies its tick count by a rounded reciprocal and this divides,
/// a difference of at most an ulp that only moves the frame at which the gate
/// fires when `now - framets` lands exactly on 2.5; nothing transmitted carries
/// either reading. `Err` is a host clock before 1970, which no host produces,
/// and reads as 0 — the reset's own value, so the next call fires.
pub fn gate_clock() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64())
}

/// The two region-supplied closures the per-tick delivery needs and the scene
/// crate cannot build: `ferroan-scene` does not depend on `ferroan-client`, so
/// the caps registration and the event queue stay behind functions the region
/// closes over and installs once, as it does
/// [`RefreshSpec`](crate::light_share::RefreshSpec)'s two fields per call for
/// Q569d's walk.
///
/// `caps` is `client.GetViewerCaps()`'s registration half — the pin's
/// `m_scene.CapsModule.GetCapsForUser(CircuitCode)` answer, which
/// [`viewer_caps_word`](crate::light_share::viewer_caps_word) turns into the
/// word — and `event_sink` is `m_eventQueue.WindlightRefreshEvent(interpolate,
/// agentId)`, whose only caller here is the parcel-entry handler at 928.
#[derive(Clone)]
pub struct ViewerDelivery {
    /// One viewer's caps registration, by agent id.
    pub caps: Arc<dyn Fn(Uuid) -> ViewerCapsState + Send + Sync>,
    /// The viewer's own event queue: whether it took the entry.
    pub event_sink: Arc<dyn Fn(Uuid, i32) -> bool + Send + Sync>,
}
