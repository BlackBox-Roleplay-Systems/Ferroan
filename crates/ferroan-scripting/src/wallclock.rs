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
// Cite LSLSystemAPI.cs 1–7 and 9–37, which carry the Halcyon grant, and
// Util.cs 1–26, which carries the OpenSimulator grant. The full Halcyon terms
// are also in licenses/Halcyon.txt and the OpenSimulator terms in
// licenses/OpenSimulator-BSD-3-Clause.txt.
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
//     (WallclockTimeZone, llGetWallclock, llGetGMTclock, llGetUnixTime),
//     1915-1926 (llGetTimeOfDay, llGetRegionTimeOfDay) and 10163 (the
//     TimeOfDay.TotalHours read llGetSunDirection's no-module fallback takes)
//   Source/OpenSim.Framework/Util.cs (UnixTimeSinceEpochSecs 1136-1140)
//   Source/Phlox.ScriptEngine/WallclockZone.cs 18-50 (the zone cache, Resolve
//     and SecondsSinceMidnight)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: it keeps the five getters' answers and the zone's
// resolve-once, unknown-is-UTC rules, carries the zone as chrono-tz's IANA
// database where the pin reads the system's, and derives each answer from one
// reading per call. Q461 adds the three clock reads the sun, moon and day row
// shares — the epoch seconds, the four-hour time of day and the day's hours —
// each built the pin's own way, down to which tick count is divided. It is not
// the script engine. Ferroan changes: Copyright (c) 2026 Ferroan contributors,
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
    /// `DateTime` makes from the clock's nanoseconds. Public because Q569e's
    /// `unix_micros` casts the count to a `double` the way `TimeSpan` does,
    /// and a second transcription of the same two terms would only drift.
    pub fn ticks(&self) -> i64 {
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

/// `Util.UnixTimeSinceEpochSecs` (`Util.cs` 1136-1140):
/// `TimeSpan t = DateTime.UtcNow - UnixEpoch; return t.TotalSeconds;` — the
/// instant as a `double` of seconds since the Unix epoch. This is the clock the
/// environment module's day fraction reads, inside the method
/// (`EnvironmentModule.cs` 1013-1018), and it is not an LSL function: Q461's
/// nine direction and rotation getters reach it through the environment module
/// — the four position forms `llGetSunDirection`, `llGetMoonDirection`,
/// `llGetSunRotation` and `llGetMoonRotation`, and the five region forms
/// `llGetRegionSunDirection`, `llGetRegionSunRotation`,
/// `llGetRegionMoonDirection`, `llGetRegionMoonRotation` and
/// `llGetRegionLightDir` — and nothing else here does. The row's other six
/// names take no part: the two time-of-day names read the wall clock, and the
/// four day-length and day-offset names answer a field of the environment
/// (`GetDayLength` 1027-1030, `GetDayOffset` 1033-1036, `GetRegionDayLength`
/// 1063-1066, `GetRegionDayOffset` 1069-1072) without ever computing a
/// fraction.
///
/// It is not [`unix_seconds`], which is `llGetUnixTime`'s `(int)` cast of the
/// same reading and throws the fraction away; the module's arithmetic runs in
/// `f64` and casts to `f32` only at the end, so the fraction of the second is
/// part of the answer.
///
/// The expression is the pin's down to its rounding. `TimeSpan.TotalSeconds`
/// divides the tick count by `1e7` as an `f64`, and a present day's tick count
/// is past `2^53` — 1.8e16 against 9.0e15 — so the count itself is held to two
/// ticks, 200 ns, and the quotient's own ulp at 1.8e9 seconds is 2.4e-7 s.
/// Building the same count from the reading and dividing the same way
/// reproduces both; the true instant would not. The two part company by well
/// under an `f32` ulp of a day fraction anywhere but within 2.4e-7 s of a wrap,
/// which is inside any clock window a recording can carry.
///
/// **Measured on the runtime, not read off its source.** .NET could compute
/// `TotalSeconds` as `_ticks * (1.0 / TicksPerSecond)`, a rounded reciprocal,
/// and that path lands up to 1 ulp from a division at a quarter of the tick
/// counts a day holds, so which one it is decides the answer's bits. On the
/// .NET 10.0.114 runtime that wrote this row's recording, `new TimeSpan(ticks)
/// .TotalSeconds` and `.TotalHours` were compared against both paths over every
/// count where the two disagree — 304,142 and 226,485 of them across a day's
/// seconds at ten sub-second offsets, and 10,028 more past `2^53` for the
/// epoch's own count — and matched the division bit for bit in all 540,655 and
/// the multiply in none. The probe is recorded in
/// [`docs/found/Q461.md`](../../../docs/found/Q461.md). The division below is
/// therefore the pin's arithmetic and not an approximation of it: switching to
/// the reciprocal would introduce a divergence rather than remove one.
pub fn unix_time_since_epoch_secs(now: WallNow) -> f64 {
    now.ticks() as f64 / 1e7
}

/// `llGetTimeOfDay` (`LSLSystemAPI.cs` 1915-1919):
/// `(float)(DateTime.UtcNow.TimeOfDay.TotalSeconds % (3600.0 * 4.0))` — the
/// seconds since midnight over the four-hour SL day, the pin's own comment over
/// the body naming the cycle. `llGetRegionTimeOfDay` is `return
/// llGetTimeOfDay();` (1921-1926) and answers the same number, the region's day
/// offset playing no part in it; the body is one line and this is the whole of
/// what it calls.
///
/// The float cast lands **after** the modulo and not before, which is the whole
/// difference from [`gmt_seconds`], and it is observable: at 72000.004 s into
/// the day the cast-first route loses the fraction to an ulp of 0.0078125 and
/// answers 0.0078125 where this answers 0.004. Both read the day's ticks the
/// same way, and a day is 8.64e11 ticks, inside an `f64`'s exact integers, so
/// the numerator is exact and the division is one rounding of it; the quotient
/// is not itself exact at a fraction — 72000.004 carries 8.1e-6 of a tick —
/// and the two share the reading and not the rounding. Neither reads an
/// environment module, and neither has a seam:
/// `WallclockUtcNow` (1886) serves `llGetWallclock` alone, so the frame's
/// verification cell is what fixes the instant for a replay, as it does for
/// Q510's four unseamable "now" getters.
pub fn time_of_day_seconds(now: WallNow) -> f32 {
    let total_seconds = now.ticks().rem_euclid(TICKS_PER_DAY) as f64 / 1e7;
    (total_seconds % (3600.0 * 4.0)) as f32
}

/// `DateTime.UtcNow.TimeOfDay.TotalHours`, the read `llGetSunDirection`'s
/// no-module fallback takes (`LSLSystemAPI.cs` 10163 at Pin10): the day's ticks
/// over `TimeSpan.TicksPerHour`, 3.6e10.
///
/// This divides the day's tick count and not the epoch's, and the difference is
/// the answer's bits. The epoch's tick count for a present day is past `2^53`,
/// so [`unix_time_since_epoch_secs`] holds it to two ticks and its seconds
/// quotient carries an ulp of 2.4e-7 s; a time of day's tick count is at most
/// 8.64e11, inside an `f64`'s exact integers, so this division is one rounding
/// of an exact numerator and the angle built from it lands where the pin's
/// lands. That the pin takes the same single rounding is measured and not
/// assumed: `TimeSpan.TotalHours` matched this division bit for bit in all
/// 226,485 tick counts where a reciprocal multiply would have differed, and in
/// none where it would not have — `unix_time_since_epoch_secs` above carries the
/// probe. Route the fallback through the epoch reading instead and the angle
/// moves by some 1.8e-11 rad, which is below an `f32` ulp of a cosine but not
/// far enough below it to be provably never a tie.
///
/// Not [`gmt_seconds`], which is the same numerator over `1e7` and then cast to
/// `f32`: this one keeps the `f64` because the pin's next two operations are
/// `f64`.
pub fn time_of_day_hours(now: WallNow) -> f64 {
    now.ticks().rem_euclid(TICKS_PER_DAY) as f64 / 36_000_000_000.0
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

    /// The epoch seconds the environment module's day fraction reads, at two of
    /// the probe's own instants. The whole-second value is the `unix` column
    /// `the_answers_match_the_probe_at_every_instant` above reads out of
    /// `fixtures/time-row/measurements.txt`, so the expectation is the
    /// recording's and not this file's arithmetic; the fraction is the same
    /// reading at 750 ms, which is what separates this from `unix_seconds` —
    /// the `(int)` cast the same test asserts throws it away.
    #[test]
    fn the_epoch_seconds_keep_the_fraction_the_int_cast_drops() {
        let whole = at(2026, 3, 8, 10, 0, 0, 0);
        assert_eq!(unix_time_since_epoch_secs(whole), 1772964000.0);
        let fractional = at(2026, 3, 8, 10, 0, 0, 750);
        assert_eq!(unix_time_since_epoch_secs(fractional), 1772964000.75);
        assert_eq!(unix_seconds(fractional), 1772964000);
        assert_eq!(unix_seconds(whole), 1772964000);
    }

    /// `llGetTimeOfDay`'s four-hour cycle: the wrap at the end of it, the two
    /// whole days the modulo crosses, and the last second of the SL day.
    /// Every instant here is a whole number of seconds, so the day's tick count
    /// over `1e7` is exact and the expected value is the day's seconds modulo
    /// 14400 written out — 3:59:59 is 14399, 4:00:00 is 14400 and wraps to 0,
    /// 12:00:00 is 43200 and wraps to 0, 12:34:56 is 45296 less 43200, and
    /// 23:59:59 is 86399 less 72000.
    ///
    /// The pin's witness for this function is not a recording and cannot be:
    /// the row's committed recording, `fixtures/script-oracle/sun-moon-day.txt`,
    /// covers only the environment module's seam and carries no
    /// `llGetTimeOfDay` instant, and the wall clock has no seam on either side —
    /// the pin reads `DateTime.UtcNow.TimeOfDay` inside the body with nothing
    /// to inject, and an instant derived from the run's clock would move the
    /// fixture on every run. The four-hour cycle and the wrap are pinned here
    /// by hand from the pin's `LSLSystemAPI.cs` expression at 1915-1919, with
    /// the structure the transcription has to keep — the cycle's length, the
    /// wrap, and that `llGetRegionTimeOfDay` answers the same number — and the
    /// cast's place after the modulo, which the doc above shows is observable
    /// at a fraction; [docs/found/Q461.md](../../../docs/found/Q461.md)
    /// records the measurement behind that place.
    #[test]
    fn the_time_of_day_cycles_on_four_hours() {
        let cases: [(u32, u32, u32, f32); 7] = [
            (0, 0, 0, 0.0),
            (3, 59, 59, 14399.0),
            (4, 0, 0, 0.0),
            (4, 0, 1, 1.0),
            (12, 0, 0, 0.0),
            (12, 34, 56, 2096.0),
            (23, 59, 59, 14399.0),
        ];
        for (hour, minute, second, want) in cases {
            let now = at(2026, 6, 1, hour, minute, second, 0);
            assert_eq!(
                time_of_day_seconds(now),
                want,
                "{hour:02}:{minute:02}:{second:02} into the day"
            );
        }
    }

    /// The float cast lands after the modulo and not before it, and at a
    /// four-hour boundary the two orders answer a whole ulp apart. 20:00:00.004
    /// UTC is 72000.004 s into the day and an `f32`'s ulp at that magnitude is
    /// 0.0078125, so the cast-first route rounds the reading up to
    /// 72000.0078125 and its modulo answers 0.0078125, where the pin's own
    /// order keeps the fraction and answers 0.004. The day's tick count is
    /// inside an `f64`'s exact integers, so both routes read the same instant;
    /// only the rounding differs.
    #[test]
    fn the_float_cast_sits_after_the_modulo_and_not_before_it() {
        let now = at(2026, 6, 1, 20, 0, 0, 4);
        let answered = time_of_day_seconds(now);
        assert_eq!(answered, 0.004f32);
        let cast_first = (72000.004f64 as f32) % 14400.0f32;
        assert_eq!(cast_first, 0.0078125f32);
        assert_ne!(cast_first, answered);
    }

    /// `llGetSunDirection`'s no-module fallback reads `TimeOfDay.TotalHours`,
    /// and the numerator is the day's tick count and not the epoch's: 06:00 UTC
    /// answers 6.0 hours here, where the epoch's own count for the same instant
    /// answers some 4.95e5. The doc above measures what routing the fallback
    /// through the epoch reading would cost the angle instead.
    #[test]
    fn the_hours_numerator_is_the_days_ticks_and_not_the_epochs() {
        let cases: [(u32, u32, u32, u32, f64); 5] = [
            (0, 0, 0, 0, 0.0),
            (2, 30, 0, 0, 2.5),
            (6, 0, 0, 0, 6.0),
            (12, 0, 0, 0, 12.0),
            (23, 59, 59, 999, 23.99999972222222),
        ];
        for (hour, minute, second, millis, want) in cases {
            let now = at(2026, 6, 1, hour, minute, second, millis);
            let answered = time_of_day_hours(now);
            assert!(
                (answered - want).abs() < 1e-9,
                "{hour:02}:{minute:02}:{second:02}.{millis:03} answered {answered}"
            );
        }
        let morning = at(2026, 6, 1, 6, 0, 0, 0);
        let epoch_hours = morning.ticks() as f64 / 36_000_000_000.0;
        assert!(epoch_hours > 4.9e5, "{epoch_hours}");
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
