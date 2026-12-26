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
//   Source/OpenSim.Services.Interfaces/IGridUserService.cs
//   Source/OpenSim.Services.UserAccountService/GridUserService.cs
//   Source/OpenSim.Framework/Util.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 1d7abb8337a477842fe1d7dd84beffe389ee52ac
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Grid-user values on the wire.
//!
//! A document reformats the stored row: region ids are hyphenated, positions
//! use `<x, y, z>` in the en-US general spelling, online is `True` or `False`,
//! and login and logout are the invariant general date (D37). A value that
//! does not parse becomes the zero region, the zero vector, offline, or the
//! epoch. `∞` and `-∞` parse as infinities.

use ferroan_http::{Field, FieldMap, build_xml_response};
use uuid::Uuid;

use super::model::GridUser;

pub const ZERO_REGION: &str = "00000000-0000-0000-0000-000000000000";

/// `Util.DocToBytes` of `<result>Failure</result>`.
pub const FAILURE_XML: &[u8] =
    b"<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Failure</result>\n</ServerResponse>";

/// `Util.DocToBytes` of `<result>Success</result>`.
pub const SUCCESS_XML: &[u8] =
    b"<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Success</result>\n</ServerResponse>";

const DEFAULT_X: f32 = 128.0;
const DEFAULT_Y: f32 = 128.0;
const DEFAULT_Z: f32 = 70.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const DEFAULT_POSITION: Self = Self {
        x: DEFAULT_X,
        y: DEFAULT_Y,
        z: DEFAULT_Z,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridUserInfo {
    pub user_id: String,
    pub home_region: String,
    pub home_position: String,
    pub home_look: String,
    pub last_region: String,
    pub last_position: String,
    pub last_look: String,
    pub online: bool,
    pub login: i32,
    pub logout: i32,
}

pub fn to_info(row: &GridUser) -> GridUserInfo {
    GridUserInfo {
        user_id: row.user_id.clone(),
        home_region: region_text(row.field("HomeRegionID")),
        home_position: vector_text(row.field("HomePosition")),
        home_look: vector_text(row.field("HomeLookAt")),
        last_region: region_text(row.field("LastRegionID")),
        last_position: vector_text(row.field("LastPosition")),
        last_look: vector_text(row.field("LastLookAt")),
        online: row.field("Online").and_then(parse_bool).unwrap_or(false),
        login: row.field("Login").and_then(parse_i32).unwrap_or(0),
        logout: row.field("Logout").and_then(parse_i32).unwrap_or(0),
    }
}

pub fn info_document(info: &GridUserInfo) -> Vec<u8> {
    let mut outer = FieldMap::new();
    outer.insert("result".to_string(), Field::Map(info_fields(info)));
    document(&outer)
}

pub fn infos_document(infos: &[Option<GridUserInfo>]) -> Vec<u8> {
    let mut outer = FieldMap::new();
    if infos.is_empty() {
        outer.insert("result".to_string(), Field::Str("null".to_string()));
        return document(&outer);
    }
    let mut index = 0_u32;
    for info in infos {
        let Some(info) = info else {
            continue;
        };
        outer.insert(format!("griduser{index}"), Field::Map(info_fields(info)));
        index = index.saturating_add(1);
    }
    document(&outer)
}

pub fn parse_uuid(text: &str) -> Option<Uuid> {
    let trimmed = text.trim();
    let bare = trimmed
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
        .unwrap_or(trimmed);
    if let Ok(id) = Uuid::parse_str(bare) {
        return Some(id);
    }
    if bare.len() == 32 && bare.chars().all(|ch| ch.is_ascii_hexdigit()) {
        let hyphenated = format!(
            "{}-{}-{}-{}-{}",
            &bare[0..8],
            &bare[8..12],
            &bare[12..16],
            &bare[16..20],
            &bare[20..32]
        );
        return Uuid::parse_str(&hyphenated).ok();
    }
    None
}

pub fn parse_vector(text: &str) -> Option<Vec3> {
    let inner = text.trim().trim_matches(|ch| ch == '<' || ch == '>');
    let mut parts = inner.split(',');
    let x = parse_coordinate(parts.next()?.trim())?;
    let y = parse_coordinate(parts.next()?.trim())?;
    let z = parse_coordinate(parts.next()?.trim())?;
    if parts.next().is_some() {
        return None;
    }
    Some(Vec3 { x, y, z })
}

fn parse_coordinate(text: &str) -> Option<f32> {
    match text {
        "∞" | "+∞" => Some(f32::INFINITY),
        "-∞" => Some(f32::NEG_INFINITY),
        _ => text.parse().ok(),
    }
}

pub fn format_vector(value: Vec3) -> String {
    format!(
        "<{}, {}, {}>",
        format_f32(value.x),
        format_f32(value.y),
        format_f32(value.z)
    )
}

pub fn parse_bool(text: &str) -> Option<bool> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else if text.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

pub fn parse_i32(text: &str) -> Option<i32> {
    text.trim().parse().ok()
}

/// Invariant general date, the same spelling as the account console.
pub fn unix_general(seconds: i32) -> String {
    let (year, month, day, hour, minute, second) = clock_parts(seconds);
    format!("{month:02}/{day:02}/{year:04} {hour:02}:{minute:02}:{second:02}")
}

/// en-US general date. The hour has no leading zero, and midnight is 12.
/// This spelling uses a normal space before `AM`/`PM`. The captured process
/// culture uses a narrow no-break space there. The fixture fold accepts both.
#[cfg(test)]
pub fn en_us_general(seconds: i32) -> String {
    let (year, month, day, hour, minute, second) = clock_parts(seconds);
    let (hour12, suffix) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    format!("{month}/{day}/{year} {hour12}:{minute:02}:{second:02} {suffix}")
}

fn clock_parts(seconds: i32) -> (i32, u32, u32, i32, i32, i32) {
    let days = i64::from(seconds.div_euclid(86_400));
    let time = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = time / 3600;
    let minute = (time % 3600) / 60;
    let second = time % 60;
    (year, month, day, hour, minute, second)
}

fn info_fields(info: &GridUserInfo) -> FieldMap {
    let mut fields = FieldMap::new();
    fields.insert("UserID".to_string(), Field::Str(info.user_id.clone()));
    fields.insert(
        "HomeRegionID".to_string(),
        Field::Str(info.home_region.clone()),
    );
    fields.insert(
        "HomePosition".to_string(),
        Field::Str(info.home_position.clone()),
    );
    fields.insert("HomeLookAt".to_string(), Field::Str(info.home_look.clone()));
    fields.insert(
        "LastRegionID".to_string(),
        Field::Str(info.last_region.clone()),
    );
    fields.insert(
        "LastPosition".to_string(),
        Field::Str(info.last_position.clone()),
    );
    fields.insert("LastLookAt".to_string(), Field::Str(info.last_look.clone()));
    fields.insert(
        "Online".to_string(),
        Field::Str(if info.online {
            "True".to_string()
        } else {
            "False".to_string()
        }),
    );
    fields.insert("Login".to_string(), Field::Str(unix_general(info.login)));
    fields.insert("Logout".to_string(), Field::Str(unix_general(info.logout)));
    fields
}

fn region_text(value: Option<&str>) -> String {
    value
        .and_then(parse_uuid)
        .map(|id| id.to_string())
        .unwrap_or_else(|| ZERO_REGION.to_string())
}

fn vector_text(value: Option<&str>) -> String {
    value
        .and_then(parse_vector)
        .map(format_vector)
        .unwrap_or_else(|| format_vector(Vec3::ZERO))
}

fn document(fields: &FieldMap) -> Vec<u8> {
    build_xml_response(fields)
        .map(|text| text.into_bytes())
        .unwrap_or_else(|_| FAILURE_XML.to_vec())
}

/// en-US general spelling, including non-finite coordinates.
pub fn format_f32(value: f32) -> String {
    super::float_text::format_f32(value)
}

/// A `Login` or `Logout` cell read back to unix seconds, the inverse of
/// [`unix_general`] and D37's other half.
///
/// This crate's own service writes the invariant spelling. The pinned service
/// writes the en-US one instead, because `GridUserInfo.ToKeyValuePairs` puts
/// `Login.ToString()` on the wire and that follows the process culture
/// (IGridUserService.cs 95): `1/1/1970 12:00:00 AM` on an en-US machine, with
/// this runtime's narrow no-break space before `AM`/`PM` where the invariant
/// form has a plain one. D37 records that a region parses either spelling, and
/// the two differ only in padding and in the meridiem, so one rule reads both:
/// `M/d/yyyy H:mm:ss`, with an optional `AM` or `PM` that makes the hour
/// twelve-hour. The year is four digits and the minute and second are two, as
/// both spellings write them; a cell that is not one of the two answers `None`.
///
/// Both spellings name a UTC instant, and the caller reads them as one. The
/// pinned `GridUserService.ToInfo` builds the `DateTime` from
/// `Util.ToDateTime` over `Util.UnixEpoch`, a UTC `DateTime`
/// (GridUserService.cs 200-203, Util.cs 185-186), and
/// `XmlRpcUserExistsMethod` reads it back with `Util.ToUnixTime`
/// (RemoteAdminPlugin.cs 1293, Util.cs 1157-1161) — the seconds it was built
/// from, with no zone shift on either side of the wire.
///
/// A cell that is neither spelling answers `None`, and the caller reads that as
/// the epoch. The pinned runtime does something else there: a failed
/// `DateTime.TryParse` leaves `Login` at `DateTime.MinValue`
/// (IGridUserService.cs 72-73), and `Util.ToUnixTime` of that is about -62
/// billion seconds, which the `(int)` cast at Util.cs 1157 wraps into a
/// negative number no cell asked for. No viewer or server reads a
/// misconfigured culture's grid-user date, so Ferroan answers zero and
/// docs/found/Q694a.md records the choice.
pub fn parse_general_date(text: &str) -> Option<i32> {
    // The runtime separates the meridiem with U+202F on this platform; the
    // invariant form and a plain-space en-US form both separate with U+0020.
    let text = text.replace('\u{202f}', " ");
    let mut parts = text.split(' ');
    let date = parts.next()?;
    let time = parts.next()?;
    let meridiem = parts.next();
    if parts.next().is_some() {
        return None;
    }
    let mut date_parts = date.split('/');
    let month_field = date_parts.next()?;
    let day_field = date_parts.next()?;
    let year_field = date_parts.next()?;
    // Four digits is the year both spellings write; a two-digit year belongs
    // to another pattern's pivot rule and is not one D37 names.
    if date_parts.next().is_some() || year_field.len() != 4 {
        return None;
    }
    let (month, day, year) = (
        digits(month_field)?,
        digits(day_field)?,
        digits(year_field)?,
    );
    if !(1..=12).contains(&month) {
        return None;
    }
    let mut time_parts = time.split(':');
    let hour_field = time_parts.next()?;
    let minute = padded(time_parts.next()?)?;
    let second = padded(time_parts.next()?)?;
    if time_parts.next().is_some() || minute > 59 || second > 59 {
        return None;
    }
    let hour = match (digits(hour_field)?, meridiem) {
        (hour, None) if hour <= 23 => hour,
        // The general format's meridiem reads case-insensitively, and `12` is
        // the hour both readings share: midnight and noon.
        (hour @ 1..=12, Some(text)) if text.eq_ignore_ascii_case("AM") => hour % 12,
        (hour @ 1..=12, Some(text)) if text.eq_ignore_ascii_case("PM") => hour % 12 + 12,
        _ => return None,
    };
    if !valid_day(year, month, day) {
        return None;
    }
    let seconds = days_from_civil(year, month, day) * 86_400
        + i64::from(hour) * 3600
        + i64::from(minute) * 60
        + i64::from(second);
    i32::try_from(seconds).ok()
}

/// One component of a general date: ASCII digits only, no sign, and no padding
/// rule of its own.
fn digits(text: &str) -> Option<i32> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The minute and second of a general date, which both spellings pad to two
/// digits.
fn padded(text: &str) -> Option<i32> {
    (text.len() == 2).then(|| digits(text)).flatten()
}

fn valid_day(year: i32, month: i32, day: i32) -> bool {
    if day < 1 {
        return false;
    }
    let length = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    day <= length
}

/// Days from the civil epoch, the inverse of [`civil_from_days`] (Hinnant's
/// `days_from_civil`, which that function inverts).
fn days_from_civil(year: i32, month: i32, day: i32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let shifted = if year >= 0 { year } else { year - 399 };
    let era = shifted / 400;
    let year_of_era = year - era * 400;
    let month_of_era = i64::from(if month > 2 { month - 3 } else { month + 9 });
    let day_of_year = (153 * month_of_era + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    (year as i32, month as u32, day as u32)
}

#[cfg(test)]
mod general_date_tests {
    use super::{en_us_general, parse_general_date, unix_general};

    /// The pinned runtime's own five date texts, recorded by
    /// `tools/remote-admin-oracle` at Pin10 into
    /// `fixtures/remote-admin/user-exists.json`. The source is the capture and
    /// not a text written beside these assertions: a writer and a parser that
    /// agreed with each other and disagreed with the pin would pass a round
    /// trip between them, and the capture is the only place the two spellings
    /// and the read-back are witnessed from the pinned runtime.
    fn recorded_spellings() -> serde_json::Value {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/remote-admin/user-exists.json");
        let text = std::fs::read_to_string(&path).expect("the user-exists fixture");
        serde_json::from_str(&text).expect("json")
    }

    /// D37's two spellings at both ends, against the capture. The writer: this
    /// crate's invariant spelling is the text the pin's invariant culture wrote,
    /// and its en-US helper is the pin's en-US text apart from the meridiem's
    /// space, which the pin writes as U+202F on this runtime and this crate's
    /// test-only helper writes as U+0020. The parser: all three of those texts
    /// read back to the instant the pin names, which is the read-back the
    /// pinned runtime's own `DateTime.TryParse` gives and the fixture records
    /// beside each one.
    #[test]
    fn the_pinned_runtime_s_five_probes_read_back_to_the_instant_they_name() {
        let recorded = recorded_spellings();
        assert_eq!(
            recorded["login"]["epoch_unix"], 0,
            "the epoch the pin writes"
        );
        let spellings = recorded["login"]["spellings"]
            .as_array()
            .expect("the spellings");
        // A short or empty section would satisfy every assert below while
        // comparing nothing, so the count is asserted first.
        assert_eq!(spellings.len(), 5, "the fixture probes five instants");
        for probe in spellings {
            let seconds = i32::try_from(probe["unix"].as_i64().expect("an instant"))
                .expect("an instant an i32 of unix seconds holds");
            let en_us = probe["en_us"].as_str().expect("the en-US text");
            let invariant = probe["invariant"].as_str().expect("the invariant text");
            assert!(
                probe["en_us_reads_back"]
                    .as_bool()
                    .expect("the en-US read-back")
                    && probe["invariant_reads_back"]
                        .as_bool()
                        .expect("the invariant read-back"),
                "the pin reads both of {seconds}'s spellings back"
            );
            // The writer, against the text the pinned runtime wrote for it.
            assert_eq!(
                unix_general(seconds),
                invariant,
                "the invariant spelling of {seconds}"
            );
            let plain = en_us.replace('\u{202f}', " ");
            assert_ne!(
                plain, en_us,
                "the pin's en-US text carries U+202F: {seconds}"
            );
            assert_eq!(
                en_us_general(seconds),
                plain,
                "the en-US spelling of {seconds} apart from that one space"
            );
            // The parser, against all three, the plain-space face of the
            // en-US spelling included: D37's "a region parses either spelling"
            // covers both halves of that one difference.
            assert_eq!(
                parse_general_date(en_us),
                Some(seconds),
                "the en-US text of {seconds}"
            );
            assert_eq!(
                parse_general_date(&plain),
                Some(seconds),
                "the plain-space text of {seconds}"
            );
            assert_eq!(
                parse_general_date(invariant),
                Some(seconds),
                "the invariant text of {seconds}"
            );
        }
    }

    /// A leap day, and the two hours the meridiem shares. The capture's five
    /// instants carry no leap day and no pre-epoch second, so these two come
    /// from the calendar rule and not from the fixture: the first asserts what
    /// this crate's writer prints for 2024-02-29 and then reads that same text
    /// back, and the four below are [D37](../../../../docs/decisions/D37-grid-user-login-and.md)'s
    /// epoch spelling and its two shared hours, the first of them written there
    /// as `1/1/1970 12:00:00 AM` with the runtime's narrow no-break space, which
    /// the test above already requires the parser to read from the capture.
    #[test]
    fn the_calendar_and_the_shared_hours_read() {
        let leap = unix_general(1_709_164_800);
        assert_eq!(
            leap, "02/29/2024 00:00:00",
            "2024-02-29 in the invariant form"
        );
        assert_eq!(parse_general_date(&leap), Some(1_709_164_800));
        assert_eq!(parse_general_date("1/1/1970 12:00:00 AM"), Some(0));
        assert_eq!(parse_general_date("1/1/1970 12:00:00 PM"), Some(43_200));
        assert_eq!(parse_general_date("1/1/1970 01:00:00 PM"), Some(46_800));
        assert_eq!(parse_general_date("12/31/1969 23:59:59"), Some(-1));
    }

    /// A cell that is not one of the two spellings answers `None`: a two-digit
    /// year, a month or a day the calendar refuses, an hour or a minute out of
    /// range, a meridiem the rule does not know, a zero hour with one, a date
    /// with no time, and a second second past the `i32` range.
    ///
    /// The eighteen texts below are this rule's own edges and not a capture.
    /// The pinned `DateTime.TryParse` reads more than D37's two spellings —
    /// a two-digit year among them — so the list is where Ferroan's rule is
    /// narrower than the runtime's by design, and no reference claim rests on
    /// it. The acceptance half is the capture-driven test above.
    #[test]
    fn a_cell_the_rule_does_not_name_reads_as_nothing() {
        for text in [
            "",
            "1/1/1970",
            "1/1/70 00:00:00",
            "13/01/1970 00:00:00",
            "00/01/1970 00:00:00",
            "02/30/1970 00:00:00",
            "02/29/1970 00:00:00",
            "1/1/1970 24:00:00",
            "1/1/1970 00:60:00",
            "1/1/1970 00:00:60",
            "1/1/1970 0:0:0",
            "1/1/1970 0:00:00 AM",
            "1/1/1970 13:00:00 PM",
            "1/1/1970 12:00:00 XM",
            "1/1/1970T00:00:00",
            "1-1-1970 00:00:00",
            " 1/1/1970 00:00:00",
            "1/1/1970  00:00:00",
        ] {
            assert_eq!(
                parse_general_date(text),
                None,
                "{text:?} is not a named spelling"
            );
        }
        // One second past the range an `i32` of unix seconds holds.
        assert_eq!(parse_general_date(&unix_general(i32::MAX)), Some(i32::MAX));
        assert_eq!(parse_general_date("01/20/2038 03:14:48"), None);
    }
}
