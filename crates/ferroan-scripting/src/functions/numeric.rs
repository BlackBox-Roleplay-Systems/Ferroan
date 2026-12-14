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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Framework/Util.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The three P4.F1.11 bodies that answer with .NET's own rules follow
// osIsUUID (12340-12343), iwVerifyType (18350-18377) and
// osUnixTimeToTimestamp (12568-12571), with SlConst.cs 409-415's TYPE_*
// values and Util.cs's UnixEpoch (185-186) and ToDateTime (1170-1172). The
// C# source is not copied.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The three P4.F1.11 numeric helpers (Q345) whose answers are .NET's own
//! rules, not arithmetic: [`is_uuid`], [`verify_type`] and
//! [`unix_time_to_timestamp`].
//!
//! Each follows its Phlox body in `LSLSystemAPI.cs` at the pin in
//! [REFERENCES.md](../../../../docs/REFERENCES.md). The other eight bodies of
//! the row are arithmetic and live in the shim (`executor.cpp`); the split is
//! the one P4.F1.7 made, where the culture- and parser-sensitive bodies are
//! Rust and the arithmetic ones are C++.
//!
//! The text the shim hands over is the engine's UTF-8 bytes. The bodies read
//! a .NET string, so the bytes decode lossily here: an unpaired surrogate
//! becomes U+FFFD, which no arm accepts — the comma count of
//! `iwVerifyType`'s vector and rotation guards does not count it, and every
//! `TryParse` in the row refuses it, as it refuses the surrogate the pin's
//! own string holds. The verdict is therefore the same for both.
//!
//! `iwVerifyType`'s null arms (`str == null` at 18367 and 18370) are not
//! oracle cases: an LSL script cannot pass a null string, and the shim hands
//! over bytes for every string argument it accepts.

use std::borrow::Cow;

use crate::functions::{net, omv};

/// `SlConst.TYPE_INTEGER` (`SlConst.cs` 410).
const TYPE_INTEGER: i32 = 1;
/// `SlConst.TYPE_FLOAT` (409).
const TYPE_FLOAT: i32 = 2;
/// `SlConst.TYPE_STRING` (414).
const TYPE_STRING: i32 = 3;
/// `SlConst.TYPE_KEY` (412).
const TYPE_KEY: i32 = 4;
/// `SlConst.TYPE_VECTOR` (415).
const TYPE_VECTOR: i32 = 5;
/// `SlConst.TYPE_ROTATION` (413).
const TYPE_ROTATION: i32 = 6;

/// The five types the auto-detect arm tries, in the pin's order (18354-18359).
const AUTO_DETECT: [i32; 5] = [
    TYPE_INTEGER,
    TYPE_FLOAT,
    TYPE_KEY,
    TYPE_VECTOR,
    TYPE_ROTATION,
];

/// The engine's bytes as the string the bodies read.
fn decoded(text: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(text)
}

/// Phlox's `osIsUUID` (`LSLSystemAPI.cs` 12340-12342): `UUID.TryParse(thing,
/// out _) ? 1 : 0`, ungated. The parse is OpenMetaverse's
/// ([`omv::uuid_try_parse`]), which accepts the dashed and the undashed form,
/// leading and trailing spaces, and either case, and refuses a braced form.
pub fn is_uuid(text: &[u8]) -> i32 {
    i32::from(omv::uuid_try_parse(&decoded(text)).is_some())
}

/// Phlox's `iwVerifyType` (`LSLSystemAPI.cs` 18350-18377): the type number
/// the string is, `3` when nothing else is and `-1` for a type the switch has
/// no arm for. Type `0` tries [`AUTO_DETECT`] in order and returns the first
/// that answers 1, or [`TYPE_STRING`]; the five named arms parse with
/// `int.TryParse`, `float.TryParse`, `UUID.TryParse`, `Vector3.TryParse` and
/// `Quaternion.TryParse` under the server's culture, and the vector and
/// rotation arms first require exactly two and three commas (18366-18371).
/// [`net::try_parse_integer`] and [`net::try_parse_float`] are the en-US
/// parses P4.F2.8 probed: the integer arm refuses a grouping separator and
/// the float arm accepts one, so `"1,024"` is a float and not an integer.
pub fn verify_type(text: &[u8], kind: i32) -> i32 {
    let s = decoded(text);
    if kind != 0 {
        return verify_one(&s, kind);
    }
    for &index in &AUTO_DETECT {
        if verify_one(&s, index) == 1 {
            return index;
        }
    }
    TYPE_STRING
}

/// One named arm of [`verify_type`], including the `3` and the `-1` the
/// switch answers.
fn verify_one(s: &str, kind: i32) -> i32 {
    match kind {
        TYPE_INTEGER => i32::from(net::try_parse_integer(s).is_some()),
        TYPE_FLOAT => i32::from(net::try_parse_float(s).is_some()),
        TYPE_KEY => i32::from(omv::uuid_try_parse(s).is_some()),
        TYPE_VECTOR => {
            if commas(s) != 2 {
                0
            } else {
                i32::from(omv::vector3_try_parse(s).is_some())
            }
        }
        TYPE_ROTATION => {
            if commas(s) != 3 {
                0
            } else {
                i32::from(omv::quaternion_try_parse(s).is_some())
            }
        }
        TYPE_STRING => 1,
        _ => -1,
    }
}

/// `str.Count(c => c == ',')` (18367, 18370): the comma count of the text the
/// two guards read. C# counts UTF-16 code units; no unit of a surrogate pair
/// is a comma, so counting the decoded string's characters is the same count.
fn commas(s: &str) -> usize {
    s.chars().filter(|&c| c == ',').count()
}

/// The seconds of a day, the tick count of one second and the digits the
/// format's `.fffffff` writes (`Util.cs` 185-186 and the custom format at
/// `LSLSystemAPI.cs` 12568-12570).
const SECONDS_PER_DAY: i64 = 86_400;
const FRACTION_DIGITS: usize = 7;

/// Phlox's `osUnixTimeToTimestamp` (`LSLSystemAPI.cs` 12568-12571):
/// `Util.ToDateTime(time).ToString("yyyy-MM-ddTHH:mm:ss.fffffffZ")`, ungated.
///
/// `ToDateTime` is `UnixEpoch.AddSeconds(seconds)` (`Util.cs` 1170-1172) and
/// `UnixEpoch` is 1970-01-01T00:00:00 UTC (185-186), so the answer is that
/// instant plus the seconds, in UTC. `AddSeconds` adds whole seconds, so the
/// seven fraction digits are always zero; they are written from the same
/// count the format asks for rather than hardcoded, and the calendar is the
/// en-US Gregorian one the harness and the server run under
/// ([PHASE4-FUNCTIONS-PURE.md](../../../docs/plans/PHASE4-FUNCTIONS-PURE.md)
/// question 5), with `:` its time separator and `T` and `Z` literals of the
/// custom format. An `int` of seconds stays inside year 1 to 9999 (about plus
/// or minus 68 years from 1970), so `AddSeconds` cannot leave the `DateTime`
/// range and the pin throws nothing here.
pub fn unix_time_to_timestamp(seconds: i32) -> Vec<u8> {
    let total = i64::from(seconds);
    // AddSeconds keeps the instant whole, so the day is the floor division and
    // the remainder is the time of that day.
    let days = total.div_euclid(SECONDS_PER_DAY);
    let of_day = total.rem_euclid(SECONDS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let hour = of_day / 3_600;
    let minute = (of_day / 60) % 60;
    let second = of_day % 60;
    let mut out = Vec::with_capacity(28);
    push_padded(&mut out, year, 4);
    out.push(b'-');
    push_padded(&mut out, month, 2);
    out.push(b'-');
    push_padded(&mut out, day, 2);
    out.push(b'T');
    push_padded(&mut out, hour, 2);
    out.push(b':');
    push_padded(&mut out, minute, 2);
    out.push(b':');
    push_padded(&mut out, second, 2);
    out.push(b'.');
    // The ticks AddSeconds leaves past the second are zero, and the format asks
    // for that many digits of them.
    out.extend(std::iter::repeat_n(b'0', FRACTION_DIGITS));
    out.push(b'Z');
    out
}

/// Writes `value` in at least `width` digits, zero padded, as `yyyy`, `MM`,
/// `dd`, `HH`, `mm` and `ss` do.
fn push_padded(out: &mut Vec<u8>, value: i64, width: usize) {
    let text = value.to_string();
    for _ in 0..width.saturating_sub(text.len()) {
        out.push(b'0');
    }
    out.extend_from_slice(text.as_bytes());
}

/// The proleptic Gregorian date `days` days after 1970-01-01, the calendar
/// .NET's `DateTime` holds and en-US reads. `days` is the count
/// [`unix_time_to_timestamp`] derives from an `int` of seconds, so it stays
/// inside the range this walk is exact for (year 1 to 9999).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    // The era-shifted day count, so the year is computed in a range where the
    // leap rules below divide evenly.
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let of_era = shifted - era * 146_097;
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_position = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month_position + 2) / 5 + 1;
    let month = if month_position < 10 {
        month_position + 3
    } else {
        month_position - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
