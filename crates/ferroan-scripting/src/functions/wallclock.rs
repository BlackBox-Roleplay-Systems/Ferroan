// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `osGetPSTWallclock` (Q546, the P4.G23.1 Creation stamps row): seconds
//! since midnight, Pacific time.
//!
//! The pin's body is `LSLSystemAPI.cs` 14144-14148 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and it is ungated — the row's
//! plan reads "no `OsslCheck`", and neither the body nor a helper two calls
//! down reaches the gate:
//!
//! ```csharp
//! if (OsslPstZone == null) return (float)DateTime.Now.TimeOfDay.TotalSeconds;
//! return (float)TimeZoneInfo.ConvertTime(DateTime.UtcNow, OsslPstZone).TimeOfDay.TotalSeconds;
//! ```
//!
//! `OsslPstZone` is `FindPst()` (14135-14141): the first of
//! `Pacific Standard Time` and `America/Los_Angeles` that
//! `TimeZoneInfo.FindSystemTimeZoneById` resolves on this host, or null. On a
//! host that resolves neither the pin answers the host's own local reading
//! instead, and that branch is a property of the host, not of the zone: the
//! recording's `wallclock-zone` line names the zone the pin's run resolved,
//! and Ferroan's rule below is the zone that run resolved. On this host both
//! ids resolve and the first wins, so the recording names
//! `Pacific Standard Time` (probe, 12 December 2026).
//!
//! # The rule
//!
//! Ferroan carries the zone's rule rather than reading a zone database, which
//! it has none of (`chrono` without `chrono-tz`, and no new dependency for one
//! row): Pacific time is UTC-8 in the standard and UTC-7 in the daylight, and
//! since the Energy Policy Act of 2005 the daylight runs from 02:00 local
//! standard time on the second Sunday of March to 02:00 local daylight time on
//! the first Sunday of November. Those two local hours are 10:00 UTC and
//! 09:00 UTC, which is what [`pacific_offset_seconds`] compares against.
//!
//! The rule is the one in force from 2007 onward. .NET reads the host's zone
//! data and so carries the whole history, and Ferroan does not: the probe of
//! 12 December 2026 lists **one hundred** adjustment rules for the zone the
//! pin's `FindPst` resolves on this host, the first beginning 0001-01-01 and
//! the last running to 9999-12-31, and **sixty-eight** of them ending before
//! 2007 — the last of those ending 2006-10-29, the last Sunday of October,
//! which is the pre-2007 rule's end. `osGetPSTWallclock` reads
//! `DateTime.UtcNow`, the present, so the era the function can observe is the
//! era this rule covers; the recording's instants are all 2007 and later, and
//! docs/found/Q546.md records the bound. A host whose zone data carried a
//! different rule for a year after 2007 would diverge from this, and that is a
//! recorded limit rather than a silent one.
//!
//! Both halves of this divergence are the recorded decision D227: the carried
//! rule, and the unimplemented null-zone fallback — the pin's
//! `OsslPstZone == null` branch at `LSLSystemAPI.cs` 14146, which answers the
//! host's own local reading when neither zone id resolves on the host, is not
//! taken here. D227's found-note half is docs/found/Q546.md.
//!
//! # The answer
//!
//! `(float)TimeOfDay.TotalSeconds` is a `double` of whole and fractional
//! seconds cast to a 32-bit float, so the live reading carries the fraction of
//! the second and the recording's fixed instants — whole seconds — do not.
//! .NET's `DateTime` keeps 100 ns ticks where chrono keeps nanoseconds; at the
//! magnitudes involved (under 86 400, so an f32 ulp of about 0.0078 s) the two
//! fractions cast to the same float, and the recording's comparisons carry a
//! tolerance for the clock's travel between the two readings.

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, Utc, Weekday};

/// The standard offset from UTC in seconds: Pacific Standard Time, the zone's
/// `BaseUtcOffset` (probed: `-08:00:00`).
const PST_SECONDS: i32 = -8 * 3600;

/// The daylight offset: Pacific Daylight Time, the standard offset plus the
/// zone's one-hour daylight delta.
const PDT_SECONDS: i32 = -7 * 3600;

/// The hour, UTC, at which the daylight saving begins: 02:00 local standard
/// time on the second Sunday of March, which is 10:00 UTC at UTC-8.
const SPRING_UTC_HOUR: u32 = 10;

/// The hour, UTC, at which it ends: 02:00 local daylight time on the first
/// Sunday of November, which is 09:00 UTC at UTC-7.
const FALL_UTC_HOUR: u32 = 9;

/// The seconds in a day, the modulus [`wallclock_f32`] reduces to.
const SECONDS_PER_DAY: i64 = 86_400;

/// The `n`th Sunday of one month, one-based: the month's first Sunday plus
/// whole weeks, or `None` for a year or a day chrono cannot build a date in.
///
/// The day of month stays inside the month for both months this is called
/// with — March has 31 days and its second Sunday falls by the 14th, November
/// 30 and its first by the 7th — and `from_ymd_opt` refuses a day the month
/// does not have rather than rolling it into the next one.
fn nth_sunday(year: i32, month: u32, n: u32) -> Option<NaiveDate> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    // `Weekday::num_days_from_sunday` answers `u32`, and the difference of two of
    // them is negative for every weekday but Sunday, so subtracting in `u32`
    // overflows: a debug build panics and a release build wraps to a date up to
    // six days out. The subtraction is therefore done in `i64`, and `rem_euclid`
    // brings the result back into 0..7.
    let days = i64::from(Weekday::Sun.num_days_from_sunday())
        - i64::from(first.weekday().num_days_from_sunday());
    let ahead = u32::try_from(days.rem_euclid(7)).ok()?;
    NaiveDate::from_ymd_opt(year, month, 1 + ahead + 7 * (n - 1))
}

/// The zone's offset from UTC in seconds at one UTC instant, daylight
/// included: [`PDT_SECONDS`] between the two transition instants of the
/// instant's own year and [`PST_SECONDS`] everywhere else, which is the whole
/// of the rule because both instants fall inside the year they are compared
/// against and a January or December instant is outside both.
fn pacific_offset_seconds(utc: NaiveDateTime) -> i32 {
    let year = utc.year();
    let (Some(spring), Some(fall)) = (nth_sunday(year, 3, 2), nth_sunday(year, 11, 1)) else {
        // A year chrono cannot build a March or a November in. Unreachable
        // for an instant `DateTime<Utc>` holds, and the standard offset is the
        // answer for every instant outside the daylight window anyway.
        return PST_SECONDS;
    };
    let Some(spring_at) = spring.and_hms_opt(SPRING_UTC_HOUR, 0, 0) else {
        return PST_SECONDS;
    };
    let Some(fall_at) = fall.and_hms_opt(FALL_UTC_HOUR, 0, 0) else {
        return PST_SECONDS;
    };
    if utc >= spring_at && utc < fall_at {
        PDT_SECONDS
    } else {
        PST_SECONDS
    }
}

/// The seconds since midnight, Pacific time, at one UTC instant — the pin's
/// `TimeZoneInfo.ConvertTime(DateTime.UtcNow, OsslPstZone).TimeOfDay` with the
/// clock fixed to `unix_seconds`. A whole-second instant answers a whole
/// number of seconds; the fraction only the live reading carries.
///
/// An instant outside chrono's range answers 0, which no instant
/// `DateTime<Utc>` produces; the pin's own cast of an out-of-range `double`
/// would answer infinity, and nothing here reaches either.
pub fn pst_wallclock_at(unix_seconds: i64) -> f32 {
    match DateTime::<Utc>::from_timestamp(unix_seconds, 0) {
        Some(at) => wallclock_f32(at.naive_utc()),
        None => 0.0,
    }
}

/// [`pst_wallclock_at`] at the host clock: the pin's
/// `(float)TimeZoneInfo.ConvertTime(DateTime.UtcNow, OsslPstZone).TimeOfDay.TotalSeconds`.
/// One reading of the clock, as Q567's local-time bodies take.
pub fn pst_wallclock_now() -> f32 {
    wallclock_f32(Utc::now().naive_utc())
}

/// The wall clock at one UTC instant: the local epoch's remainder over a day,
/// plus the instant's own sub-second fraction, which a whole-second offset
/// leaves unchanged.
fn wallclock_f32(utc: NaiveDateTime) -> f32 {
    let offset = i64::from(pacific_offset_seconds(utc));
    let at = utc.and_utc();
    let whole = at
        .timestamp()
        .saturating_add(offset)
        .rem_euclid(SECONDS_PER_DAY);
    let total = whole as f64 + f64::from(at.timestamp_subsec_nanos()) / 1_000_000_000.0;
    total as f32
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::{PDT_SECONDS, PST_SECONDS, pacific_offset_seconds, pst_wallclock_at};
    use chrono::NaiveDate;

    /// One instant as a UTC `NaiveDateTime`, from its year, month, day, hour and
    /// minute UTC. The seconds are **zero**: an instant one second before the
    /// one named here adds to [`epoch`]'s answer rather than passing a second.
    fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    /// The same instant as Unix seconds, seconds field zero as above.
    fn epoch(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
        at(year, month, day, hour, minute).and_utc().timestamp()
    }

    /// The 2026 transitions the pin's own zone carries (probed: the rule runs
    /// 2026-03-08 to 2026-11-01, and the offset changes across both days).
    #[test]
    fn the_offset_changes_at_the_two_2026_transitions() {
        // Before the spring switch: standard. The instants the helper names
        // carry whole minutes — the seconds-field-zero instants one second
        // before a transition are built with `+ 59` in the wall-clock test
        // below, not here.
        assert_eq!(
            pacific_offset_seconds(at(2026, 3, 8, 9, 59)),
            PST_SECONDS,
            "one minute before 10:00 UTC is still Pacific Standard Time"
        );
        // At it, and after: daylight.
        assert_eq!(
            pacific_offset_seconds(at(2026, 3, 8, 10, 0)),
            PDT_SECONDS,
            "10:00 UTC on the second Sunday of March is Pacific Daylight Time"
        );
        assert_eq!(pacific_offset_seconds(at(2026, 7, 15, 18, 0)), PDT_SECONDS);
        // Before the fall switch: daylight; at it and after: standard.
        assert_eq!(pacific_offset_seconds(at(2026, 11, 1, 8, 59)), PDT_SECONDS);
        assert_eq!(
            pacific_offset_seconds(at(2026, 11, 1, 9, 0)),
            PST_SECONDS,
            "09:00 UTC on the first Sunday of November is back to standard"
        );
        assert_eq!(pacific_offset_seconds(at(2026, 1, 15, 18, 0)), PST_SECONDS);
        assert_eq!(pacific_offset_seconds(at(2026, 12, 31, 23, 0)), PST_SECONDS);
    }

    /// The second Sunday of March is not always the eighth, and the first
    /// Sunday of November not always the first: the rule is a weekday rule, so
    /// a fixed date would be wrong in most years.
    #[test]
    fn the_transitions_move_with_the_weekday() {
        // 2027: the second Sunday of March is the 14th and the first Sunday of
        // November is the 7th (the pin's zone carries 2027-03-14 and
        // 2027-11-07).
        assert_eq!(pacific_offset_seconds(at(2027, 3, 14, 9, 59)), PST_SECONDS);
        assert_eq!(pacific_offset_seconds(at(2027, 3, 14, 10, 0)), PDT_SECONDS);
        assert_eq!(pacific_offset_seconds(at(2027, 11, 7, 8, 59)), PDT_SECONDS);
        assert_eq!(pacific_offset_seconds(at(2027, 11, 7, 9, 0)), PST_SECONDS);
        // 2007, the first year of the rule: the 11th of March and the 4th of
        // November.
        assert_eq!(pacific_offset_seconds(at(2007, 3, 11, 10, 0)), PDT_SECONDS);
        assert_eq!(pacific_offset_seconds(at(2007, 11, 4, 9, 0)), PST_SECONDS);
    }

    /// The wall clock itself, at the instants the recording carries: the two
    /// ends of a day, the two transitions' both sides, and the ambiguous hour
    /// the fall-back produces, whose two instants answer the same reading
    /// under two offsets.
    #[test]
    fn the_wallclock_reads_the_instants_the_recording_carries() {
        // 2026-01-15T18:00:00Z is 10:00 PST.
        assert_eq!(pst_wallclock_at(epoch(2026, 1, 15, 18, 0)), 36_000.0);
        // Midnight exactly, and the second before it — 06:59:59 UTC, so the
        // minutes-only helper's answer with a second added.
        assert_eq!(pst_wallclock_at(epoch(2026, 6, 1, 7, 0)), 0.0);
        assert_eq!(pst_wallclock_at(epoch(2026, 6, 1, 6, 59) + 59), 86_399.0);
        // The spring switch: 01:59:59 PST, then 03:00:00 PDT — the hour that
        // does not exist.
        assert_eq!(pst_wallclock_at(epoch(2026, 3, 8, 9, 59) + 59), 7_199.0);
        assert_eq!(pst_wallclock_at(epoch(2026, 3, 8, 10, 0)), 10_800.0);
        // The fall switch: 01:59:59 PDT, then 01:00:00 PST — the hour that
        // happens twice.
        assert_eq!(pst_wallclock_at(epoch(2026, 11, 1, 8, 59) + 59), 7_199.0);
        assert_eq!(pst_wallclock_at(epoch(2026, 11, 1, 9, 0)), 3_600.0);
        // The two instants of the ambiguous 01:30 hour read the same.
        assert_eq!(
            pst_wallclock_at(epoch(2026, 11, 1, 8, 30)),
            pst_wallclock_at(epoch(2026, 11, 1, 9, 30))
        );
    }

    /// The year boundary: the last second of a Pacific day and the first of
    /// the next, in the standard offset.
    #[test]
    fn the_day_boundary_wraps() {
        assert_eq!(pst_wallclock_at(epoch(2026, 12, 31, 7, 59) + 59), 86_399.0);
        assert_eq!(pst_wallclock_at(epoch(2027, 1, 1, 8, 0)), 0.0);
    }
}
