// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite LSLSystemAPI.cs 1–7 and 9–37. The full Halcyon terms are also in
// licenses/Halcyon.txt.
//
// Source/Phlox.ScriptEngine/WallclockZone.cs 1-5 carries (c) 2026 Legion Builds
// under the Mozilla Public License, v. 2.0 (the full text is in
// licenses/MPL-2.0.txt); the port keeps its notice:
//
// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// This port remains available under MPL-2.0 and forms part of Ferroan's
// MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 1883-1884 (llGetDate,
//     llGetTimestamp), 1886 (the WallclockUtcNow seam), 1891-1914
//     (WallclockTimeZone, llGetWallclock, llGetGMTclock, llGetUnixTime)
//   Source/Phlox.ScriptEngine/WallclockZone.cs 18-50 (the zone cache, Resolve
//     and SecondsSinceMidnight)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: it keeps the five getters' answers and the zone's
// resolve-once, unknown-is-UTC rules, carries the zone as chrono-tz's IANA
// database where the pin reads the system's, and derives each answer from one
// reading per call. It is not the script engine. Ferroan changes: Copyright
// (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The wall-clock answers of the Time row (Q510, P4.G12.13): the five
//! getters that read "now" — `llGetWallclock`, `llGetGMTclock`,
//! `llGetUnixTime`, `llGetDate` and `llGetTimestamp` — and the zone the
//! wall clock reports in.
//!
//! The pin's bodies are the contract, at Pin10 7dbaf74dd6
//! (`LSLSystemAPI.cs` 1883-1914):
//!
//! - `llGetDate` is `DateTime.UtcNow.ToString("yyyy-MM-dd")` (1883),
//! - `llGetTimestamp` is `DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ")`
//!   (1884) — six fractional digits, truncated, with the literal `T` and
//!   `Z`,
//! - `llGetWallclock` is `WallclockZone.SecondsSinceMidnight(WallclockUtcNow(),
//!   WallclockTimeZone)` (1912), the truncated whole seconds since midnight
//!   in the zone `WallclockZone.cs` resolves from `GetWallclockTimeZone` in
//!   `[InWorldz.Phlox]`, else `[YEngine]`, else UTC — an unknown id is UTC
//!   with one warning for the life of the process (`WallclockZone.cs`
//!   27-49),
//! - `llGetGMTclock` is `(float)DateTime.UtcNow.TimeOfDay.TotalSeconds`
//!   (1913) — not truncated, the fraction kept,
//! - `llGetUnixTime` is `(int)DateTimeOffset.UtcNow.ToUnixTimeSeconds()`
//!   (1914) — the C# int cast, which wraps past 2^31 the way `as i32` does.
//!
//! The zone is carried as data: `chrono-tz` holds the IANA database the
//! pin's `TimeZoneInfo.FindSystemTimeZoneById` reads from the system, so a
//! region resolves the configured id the same way on every host. One
//! measured difference is recorded in `docs/found/Q510.md`: .NET on Unix
//! also maps Windows time-zone ids (`"Pacific Standard Time"` resolves
//! here), and chrono-tz parses IANA ids alone, so a Windows-style id reads
//! as the pin's unknown id — UTC with the warning — in Ferroan.
//!
//! The floats follow .NET's arithmetic step for step, against the values
//! the committed Q510 recording carries — `fixtures/time-row/
//! measurements.txt`, written by `tools/time-oracle` on the .NET 10
//! runtime its header names, in the committed form of the first round's
//! scratch probes: `TimeOfDay.TotalSeconds` is the day's ticks over 10^7
//! as a double before the `f32` cast, and the truncation is on that
//! double.

use chrono::DateTime;
use chrono::Timelike;
use chrono::Utc;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

/// The ticks of one day: .NET's `TimeSpan.TicksPerSecond` (10^7) times
/// 86,400 seconds.
const TICKS_PER_DAY: i64 = 864_000_000_000;

/// A resolved wall-clock zone, the pin's `TimeZoneInfo` behind
/// `WallclockTimeZone` (`WallclockZone.cs` 18-50 at Pin10).
#[derive(Clone, Debug)]
pub struct WallclockZone(chrono_tz::Tz);

impl WallclockZone {
    /// The zone's id, as the database spells it.
    pub fn name(&self) -> &'static str {
        self.0.name()
    }
}

/// What [`lookup_zone`] answered for a configured id: the pin's three
/// outcomes — no id (UTC, no warning), a known zone, and an unknown id
/// (UTC, with the pin's one warning for the life of the process,
/// `WallclockZone.cs` 38-40).
#[derive(Debug)]
pub enum ZoneLookup {
    /// The id was empty or whitespace: UTC, and the pin warns nothing.
    Empty,
    /// The id resolved to a zone.
    Known(WallclockZone),
    /// The id is not a known time zone: UTC, and the caller warns once.
    Unknown,
}

/// Resolve a configured `GetWallclockTimeZone` id the way
/// `WallclockZone.Resolve` does (`WallclockZone.cs` 27-42): trimmed, empty
/// or whitespace is UTC without a word, an IANA id resolves, and anything
/// else — including the Windows-style ids .NET maps on Unix — is the
/// unknown id, UTC with the warning.
pub fn lookup_zone(id: &str) -> ZoneLookup {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return ZoneLookup::Empty;
    }
    match trimmed.parse::<chrono_tz::Tz>() {
        Ok(tz) => ZoneLookup::Known(WallclockZone(tz)),
        Err(_) => ZoneLookup::Unknown,
    }
}

/// One wall-clock reading: Unix seconds and the sub-second nanoseconds,
/// the pair every answer below is computed from. Each Ferroan call reads
/// one instant — the frame's `wall_now()` takes the verification cell's
/// injected instant, else the host clock — and derives that call's answer
/// from the single reading, so no call mixes two instants: the pin's
/// `llGetAndResetTime` reads the clock twice, the elapsed and the reset
/// (`LSLSystemAPI.cs` 1939-1944), and Ferroan's one step takes both at one
/// reading. Across the calls of one event the getters read the host clock
/// per call, as the pin's `DateTime.UtcNow` reads are, and can straddle a
/// tick; the recording's cross-checks allow the second either way, and the
/// replay's injected instant is what makes all of its lines answer the one
/// moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallNow {
    /// Unix seconds (UTC).
    pub secs: i64,
    /// Nanoseconds into the second, 0..1_000_000_000.
    pub nanos: u32,
}

impl WallNow {
    /// The host's wall clock now, `SystemTime::now`. A reading before the
    /// Unix epoch — no host produces one — reads as the epoch.
    pub fn now() -> Self {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => WallNow {
                secs: i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
                nanos: d.subsec_nanos(),
            },
            Err(_) => WallNow { secs: 0, nanos: 0 },
        }
    }

    /// The reading at `nanos` Unix nanoseconds, for a seam that injects
    /// one instant (the pin's `WallclockUtcNow` test seam, the frame's
    /// verification cell).
    pub fn from_unix_nanos(nanos: i64) -> Self {
        WallNow {
            secs: nanos.div_euclid(1_000_000_000),
            nanos: nanos.rem_euclid(1_000_000_000) as u32,
        }
    }

    /// The instant as .NET's tick count would hold it: the seconds' ticks
    /// plus the nanoseconds' ticks truncated, the conversion .NET's
    /// `DateTime` makes from the clock's nanoseconds.
    fn ticks(&self) -> i64 {
        self.secs.saturating_mul(10_000_000) + i64::from(self.nanos) / 100
    }

    /// The UTC date-and-time as chrono reads it. Every answer's conversion
    /// of the reading; `None` is out of chrono's range, which no
    /// `SystemTime`-derived reading reaches, and the callers answer the
    /// epoch's shape rather than panic on an internal invariant.
    fn utc(&self) -> Option<DateTime<Utc>> {
        DateTime::<Utc>::from_timestamp(self.secs, self.nanos)
    }
}

/// `llGetWallclock` (1912): the truncated whole seconds since midnight in
/// the zone, UTC when the region configured none — `WallclockZone.
/// SecondsSinceMidnight` (`WallclockZone.cs` 45-49): `ConvertTimeFromUtc`,
/// then `Math.Truncate(TimeOfDay.TotalSeconds)` as a float.
pub fn wallclock_seconds(now: WallNow, zone: Option<&WallclockZone>) -> f32 {
    match (now.utc(), zone) {
        (Some(utc), Some(zone)) => utc
            .with_timezone(&zone.0)
            .naive_local()
            .time()
            .num_seconds_from_midnight() as f32,
        (Some(utc), None) => utc.naive_utc().time().num_seconds_from_midnight() as f32,
        (None, _) => 0.0,
    }
}

/// `llGetGMTclock` (1913): `(float)DateTime.UtcNow.TimeOfDay.TotalSeconds`
/// — the day's ticks over 10^7 as a double, then the float cast. The
/// fraction is kept; only the wall clock truncates.
pub fn gmt_seconds(now: WallNow) -> f32 {
    let ticks_of_day = now.ticks().rem_euclid(TICKS_PER_DAY);
    (ticks_of_day as f64 / 1e7) as f32
}

/// `llGetUnixTime` (1914): `(int)DateTimeOffset.UtcNow.ToUnixTimeSeconds()`
/// — the C# int cast of the Unix seconds, wrapping past 2^31 exactly as
/// `as i32` does.
pub fn unix_seconds(now: WallNow) -> i32 {
    now.secs as i32
}

/// `llGetTimestamp` (1884): `DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ")`
/// — the literal `T` and `Z`, and six fractional digits truncated from the
/// reading's nanoseconds.
pub fn timestamp_text(now: WallNow) -> String {
    match now.utc() {
        Some(utc) => utc.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string(),
        None => "1970-01-01T00:00:00.000000Z".to_string(),
    }
}

/// `llGetDate` (1883): `DateTime.UtcNow.ToString("yyyy-MM-dd")`.
pub fn date_text(now: WallNow) -> String {
    match now.utc() {
        Some(utc) => utc.format("%Y-%m-%d").to_string(),
        None => "1970-01-01".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    /// A reading at a UTC date and time, built the way the probe's
    /// `DateTimeOffset` instants were.
    fn at(year: i32, month: u32, day: u32, h: u32, mi: u32, s: u32, millis: u32) -> WallNow {
        let date = NaiveDate::from_ymd_opt(year, month, day).expect("the test date");
        let secs = date
            .and_hms_opt(h, mi, s)
            .expect("the test time")
            .and_utc()
            .timestamp();
        WallNow {
            secs,
            nanos: millis * 1_000_000,
        }
    }

    /// The probe's instants, as the committed recording answers them
    /// (`fixtures/time-row/measurements.txt`, `wall` section — the
    /// first round's probe.cs, committed as `tools/time-oracle`): the
    /// wall clock in Los Angeles across both 2026 daylight changes, the
    /// UTC reading, the GMT clock, the Unix seconds, the date and the
    /// timestamp text.
    #[test]
    fn the_answers_match_the_probe_at_every_instant() {
        let la = match lookup_zone("America/Los_Angeles") {
            ZoneLookup::Known(zone) => zone,
            other => panic!("the IANA id did not resolve: {other:?}"),
        };
        // (instant, la, utc, gmt, unix, ts fraction end)
        let cases: [(WallNow, f32, f32, f32, i32); 10] = [
            (
                at(2026, 3, 8, 9, 59, 59, 0),
                7199.0,
                35999.0,
                35999.0,
                1772963999,
            ),
            (
                at(2026, 3, 8, 10, 0, 0, 0),
                10800.0,
                36000.0,
                36000.0,
                1772964000,
            ),
            (
                at(2026, 3, 8, 9, 59, 59, 750),
                7199.0,
                35999.0,
                35999.75,
                1772963999,
            ),
            (
                at(2026, 11, 1, 8, 59, 59, 0),
                7199.0,
                32399.0,
                32399.0,
                1793523599,
            ),
            (
                at(2026, 11, 1, 9, 0, 0, 0),
                3600.0,
                32400.0,
                32400.0,
                1793523600,
            ),
            (
                at(2026, 11, 1, 9, 59, 59, 0),
                7199.0,
                35999.0,
                35999.0,
                1793527199,
            ),
            (
                at(2026, 1, 15, 19, 30, 45, 500),
                41445.0,
                70245.0,
                70245.5,
                1768505445,
            ),
            (
                at(2026, 7, 15, 19, 30, 45, 0),
                45045.0,
                70245.0,
                70245.0,
                1784143845,
            ),
            (
                at(2026, 7, 15, 7, 0, 0, 0),
                0.0,
                25200.0,
                25200.0,
                1784098800,
            ),
            (
                at(2026, 7, 15, 6, 59, 59, 999),
                86399.0,
                25199.0,
                25199.998,
                1784098799,
            ),
        ];
        for (now, la_s, utc_s, gmt_s, unix) in cases {
            assert_eq!(
                wallclock_seconds(now, Some(&la)).to_bits(),
                la_s.to_bits(),
                "the Pacific wall clock at {} lost bits",
                timestamp_text(now)
            );
            assert_eq!(
                wallclock_seconds(now, None).to_bits(),
                utc_s.to_bits(),
                "the UTC wall clock at {} lost bits",
                timestamp_text(now)
            );
            assert!(
                (gmt_seconds(now) - gmt_s).abs() < 0.002,
                "the GMT clock at {} is {}, not {gmt_s}",
                timestamp_text(now),
                gmt_seconds(now)
            );
            assert_eq!(unix_seconds(now), unix, "the Unix seconds at {now:?}");
        }
    }

    /// The GMT clock's float bits at the probe's quarter-second instant:
    /// 70245.75 read as `478932e0`, the ticks-over-10^7 order kept.
    #[test]
    fn the_gmt_clock_keeps_the_pins_float_bits() {
        let now = at(2026, 7, 15, 19, 30, 45, 750);
        assert_eq!(gmt_seconds(now).to_bits(), 0x4789_32e0);
    }

    /// The six fractional digits truncate; they do not round. Every instant
    /// the first probe measured carried zeros past the millisecond, so a
    /// rounding port answered the same text there and nothing in the row
    /// told the two apart. The recording's `truncate` section — the second
    /// probe, committed as `tools/time-oracle` — measures the case that
    /// does: a seventh tick digit of
    /// 7 gives `.123456`, and `.9999999` gives `.999999` with no carry into
    /// the next second. The same run's GMT column is the other half — at
    /// `.9999999` the pin's `(float)TimeOfDay.TotalSeconds` rounds to 70246.0,
    /// the f32's own ulp at that magnitude, while the wall clock at the same
    /// instant truncates to the whole second.
    #[test]
    fn the_six_fractional_digits_truncate_not_round() {
        let base = at(2026, 7, 15, 19, 30, 45, 0);
        // (nanoseconds into the second, the pin's text, the GMT clock's bits)
        let cases: [(u32, &str, u32); 4] = [
            (100_000_000, "2026-07-15T19:30:45.100000Z", 0x4789_328d), // 70245.1
            (123_456_700, "2026-07-15T19:30:45.123456Z", 0x4789_3290), // 70245.125
            (500_000_000, "2026-07-15T19:30:45.500000Z", 0x4789_32c0), // 70245.5
            (999_999_900, "2026-07-15T19:30:45.999999Z", 0x4789_3300), // 70246
        ];
        for (nanos, text, bits) in cases {
            let now = WallNow {
                secs: base.secs,
                nanos,
            };
            assert_eq!(timestamp_text(now), text, "the timestamp at {nanos} ns");
            assert_eq!(
                gmt_seconds(now).to_bits(),
                bits,
                "the GMT clock at {nanos} ns is {:?}, not the pin's {bits:#x}",
                gmt_seconds(now)
            );
        }
    }

    /// The timestamp and date text at the probe's instants, including the
    /// truncated six fractional digits and the literals.
    #[test]
    fn the_texts_match_the_probe() {
        assert_eq!(
            timestamp_text(at(2026, 3, 8, 9, 59, 59, 750)),
            "2026-03-08T09:59:59.750000Z"
        );
        assert_eq!(
            timestamp_text(at(2026, 7, 15, 6, 59, 59, 999)),
            "2026-07-15T06:59:59.999000Z"
        );
        assert_eq!(
            timestamp_text(at(2026, 3, 8, 10, 0, 0, 0)),
            "2026-03-08T10:00:00.000000Z"
        );
        assert_eq!(date_text(at(2026, 3, 8, 10, 0, 0, 0)), "2026-03-08");
        assert_eq!(date_text(at(2026, 1, 15, 19, 30, 45, 500)), "2026-01-15");
    }

    /// The zone lookup's three outcomes, and the measured Windows-id
    /// difference: chrono-tz parses IANA ids alone, so the id .NET maps on
    /// Unix reads as the pin's unknown id here (docs/found/Q510.md).
    #[test]
    fn the_zone_lookup_has_the_pins_three_outcomes() {
        assert!(matches!(lookup_zone(""), ZoneLookup::Empty));
        assert!(matches!(lookup_zone("   "), ZoneLookup::Empty));
        assert!(matches!(
            lookup_zone("America/Los_Angeles"),
            ZoneLookup::Known(_)
        ));
        assert!(matches!(lookup_zone("Not/AZone-Q510"), ZoneLookup::Unknown));
        assert!(matches!(
            lookup_zone("Pacific Standard Time"),
            ZoneLookup::Unknown
        ));
        let trimmed = match lookup_zone(" America/Los_Angeles ") {
            ZoneLookup::Known(zone) => zone.name().to_owned(),
            other => panic!("a padded IANA id did not resolve: {other:?}"),
        };
        assert_eq!(trimmed, "America/Los_Angeles", "the pin trims the id");
    }

    /// The wall clock stays inside the day at every instant, including the
    /// spring-forward jump: 7199 one second before 10:00Z and 10800 at it,
    /// the hour that does not exist.
    #[test]
    fn the_spring_forward_jump_is_recorded_not_smoothed() {
        let la = match lookup_zone("America/Los_Angeles") {
            ZoneLookup::Known(zone) => zone,
            other => panic!("the IANA id did not resolve: {other:?}"),
        };
        let before = wallclock_seconds(at(2026, 3, 8, 9, 59, 59, 0), Some(&la));
        let at_jump = wallclock_seconds(at(2026, 3, 8, 10, 0, 0, 0), Some(&la));
        assert_eq!(at_jump - before, 3601.0, "the jump is 7199 -> 10800");
    }
}
