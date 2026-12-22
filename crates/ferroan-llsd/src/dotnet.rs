// Copyright (c) 2006-2016, openmetaverse.co
// All rights reserved.
//
// - Redistribution and use in source and binary forms, with or without
//   modification, are permitted provided that the following conditions are met:
//
// - Redistributions of source code must retain the above copyright notice, this
//   list of conditions and the following disclaimer.
// - Neither the name of the openmetaverse.co nor the names
//   of its contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
// Written for Ferroan from the C# sources
//   OpenMetaverse.Types/UUID.cs (UUID.TryParse)
//   OpenMetaverse.Types/UtilsConversions.cs (Utils.TryParseDouble, HexNibble)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// and from the documented behaviour of .NET's Double.TryParse
// (NumberStyles.Float, en-US) and Convert.FromBase64String, checked against
// .NET 10 through the C# oracle. Contains no Aurora Viewer code.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The .NET and OpenMetaverse parsing rules the LLSD readers depend on.

/// `double.NaN`: the quiet NaN .NET returns, with the sign bit set.
pub(crate) const DOTNET_NAN: f64 = f64::from_bits(0xfff8_0000_0000_0000);

/// The characters `NumberStyles.AllowLeadingWhite` and `AllowTrailingWhite`
/// accept: tab through carriage return, and space.
fn is_number_white(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ')
}

/// `Utils.TryParseDouble`: `Double.TryParse(s, NumberStyles.Float,
/// EnUsCulture)`. The number is an optional sign, digits with at most one
/// decimal point (at least one digit), and an optional exponent with at
/// least one digit. Too large a number is infinity. Failing that, the
/// culture's symbols are tried, ignoring case: on the ICU build the
/// infinity symbol is `∞`, so the word `Infinity` is not a number.
///
/// Public since Q279: the YEngine snapshot wrapper's vector, rotation and
/// `LSLFloat` texts are parsed with the same call the pin's `LSL_Types`
/// string constructors and their explicit-style `Double.TryParse` calls use.
/// The wrapper's `<scrpTime>` and `<mEvtDly>` texts take the default-style
/// overload (`NumberStyles.Float | NumberStyles.AllowThousands`) instead,
/// which is this rule behind the separator stripping in `ferroan-scripting`.
/// The rule is checked against .NET 10 here rather than copied a second time.
pub fn parse_double(text: &str) -> Option<f64> {
    let s = text.trim_matches(is_number_white);
    if is_float_syntax(s) {
        return s.parse().ok();
    }
    let lower = s.to_lowercase();
    match lower.as_str() {
        "∞" | "+∞" => Some(f64::INFINITY),
        "-∞" => Some(f64::NEG_INFINITY),
        "nan" | "+nan" | "-nan" => Some(DOTNET_NAN),
        _ => None,
    }
}

/// `[sign] digits [. digits] [(e|E) [sign] digits]`, where the mantissa has
/// at least one digit on either side of the point.
fn is_float_syntax(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    let int_start = i;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let mut digits = i - int_start;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let frac_start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        digits += i - frac_start;
    }
    if digits == 0 {
        return false;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let exp_start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == exp_start {
            return false;
        }
    }
    i == b.len()
}

fn sextet(c: u8) -> Option<u8> {
    Some(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    })
}

/// How many bytes [`from_base64`] returns for `text`, counted without
/// decoding it, so a reader can charge its budget before the bytes are
/// allocated. Only the alphabet symbols count; for text that is not base64
/// it is an upper bound.
///
/// Public since Q279, with [`from_base64`]: the snapshot wrapper decodes its
/// `<Snapshot>` element with `Convert.FromBase64String` semantics and needs
/// the bound before the allocation, as the LLSD readers already do.
pub fn base64_decoded_len(text: &str) -> usize {
    let symbols = text.bytes().filter(|&c| sextet(c).is_some()).count();
    symbols / 4 * 3
        + match symbols % 4 {
            2 => 1,
            3 => 2,
            _ => 0,
        }
}

/// `Convert.FromBase64String`: spaces, tabs, CR and LF anywhere are
/// ignored; what is left must be whole groups of four from the standard
/// alphabet, with at most two `=` and only at the end. Unused bits in the
/// last group may be set. The output is allocated once, at the size
/// [`base64_decoded_len`] gives.
///
/// Public since Q279, with [`base64_decoded_len`].
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(base64_decoded_len(text));
    let mut group = 0u32;
    let mut in_group = 0usize;
    let mut padding = 0usize;
    for c in text.bytes() {
        if matches!(c, b' ' | b'\t' | b'\r' | b'\n') {
            continue;
        }
        if c == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None;
        }
        group = (group << 6) | u32::from(sextet(c)?);
        in_group += 1;
        if in_group == 4 {
            out.extend_from_slice(&group.to_be_bytes()[1..]);
            group = 0;
            in_group = 0;
        }
    }
    if padding > 2 || !(in_group + padding).is_multiple_of(4) {
        return None;
    }
    // A group of four that is all padding, or holds one symbol, is no byte.
    if (padding > 0 && in_group == 0) || in_group == 1 {
        return None;
    }
    if in_group > 0 {
        let n = group << (6 * (4 - in_group));
        out.extend_from_slice(&n.to_be_bytes()[1..in_group]);
    }
    Some(out)
}

/// OpenMetaverse `UUID.TryParse` over a `&str`, the shape callers outside
/// this crate hold their text in (Q279). The rules are [`parse_uuid`]'s:
/// leading U+0020 only, the body, and spaces after it. The pin's `UUID.Parse`
/// and the `UUID(string)` constructor are looser at the tail — they ignore
/// everything after the first 36 or 32 characters — and live in
/// [`parse_uuid_lenient_str`].
pub fn parse_uuid_str(text: &str) -> Option<uuid::Uuid> {
    parse_uuid(&text.encode_utf16().collect::<Vec<u16>>())
}

/// OpenMetaverse `UUID.Parse` / the `UUID(string)` constructor over a `&str`,
/// the shape callers outside this crate hold their text in (Q279): the
/// [`parse_uuid_str`] scan without its trailing-space rule. The pin's Parse
/// and constructor skip leading U+0020 only, read the first 36 or 32
/// characters and ignore everything after them (`UUID.cs` 92-118 and
/// 642-666 at the pinned `a3596616`); the constructor throws
/// `FormatException` where this answers `None`, so a reader that fails the
/// load on `None` matches the throw-and-catch. The leading-space and
/// ignored-tail acceptance is measured through the pinned connector in the
/// experience fixture's `agent tail` rows.
pub fn parse_uuid_lenient_str(text: &str) -> Option<uuid::Uuid> {
    parse_uuid_ignored_tail(&text.encode_utf16().collect::<Vec<u16>>())
}

/// OpenMetaverse `UUID.TryParse`: leading spaces are skipped, then either
/// 36 characters with hyphens at 8, 13, 18 and 23 or 32 hex digits, and only
/// spaces after that. Hex digits may be either case.
pub(crate) fn parse_uuid(text: &[u16]) -> Option<uuid::Uuid> {
    parse_uuid_scan(text, true)
}

/// The `UUID.Parse` / constructor scan: [`parse_uuid`] without the
/// trailing-space rule — the pin reads the body and ignores the tail.
fn parse_uuid_ignored_tail(text: &[u16]) -> Option<uuid::Uuid> {
    parse_uuid_scan(text, false)
}

fn parse_uuid_scan(text: &[u16], spaces_only_tail: bool) -> Option<uuid::Uuid> {
    let start = text.iter().position(|&c| c != u16::from(b' '))?;
    let s = &text[start..];
    if s.len() < 32 {
        return None;
    }
    let hyphenated = s.get(8) == Some(&u16::from(b'-'));
    let body = if hyphenated { 36 } else { 32 };
    if s.len() < body || (spaces_only_tail && s[body..].iter().any(|&c| c != u16::from(b' '))) {
        return None;
    }
    let mut nibbles = [0u8; 32];
    let mut n = 0;
    for (i, &c) in s[..body].iter().enumerate() {
        if hyphenated && matches!(i, 8 | 13 | 18 | 23) {
            if c != u16::from(b'-') {
                return None;
            }
            continue;
        }
        nibbles[n] = hex_nibble(c)?;
        n += 1;
    }
    let mut bytes = [0u8; 16];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = nibbles[2 * i] << 4 | nibbles[2 * i + 1];
    }
    Some(uuid::Uuid::from_bytes(bytes))
}

/// `Utils.HexNibble`: the value of one hex digit, or `None` where C# throws.
pub(crate) fn hex_nibble(c: u16) -> Option<u8> {
    let c = u8::try_from(c).ok()?;
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn doubles_follow_number_styles_float() {
        for (text, want) in [
            ("1.5", Some(1.5)),
            (" -2 ", Some(-2.0)),
            ("+.5", Some(0.5)),
            ("5.", Some(5.0)),
            ("1E3", Some(1000.0)),
            ("1e-2", Some(0.01)),
            ("1e999", Some(f64::INFINITY)),
            ("∞", Some(f64::INFINITY)),
            ("-∞", Some(f64::NEG_INFINITY)),
            ("", None),
            (".", None),
            ("1e", None),
            ("1e+", None),
            ("e5", None),
            ("1,5", None),
            ("0x10", None),
            ("Infinity", None),
            ("inf", None),
            ("--1", None),
        ] {
            assert_eq!(parse_double(text), want, "{text:?}");
        }
        for nan in ["nan", "NaN", "-nan", "+NAN"] {
            assert_eq!(
                parse_double(nan).map(f64::to_bits),
                Some(DOTNET_NAN.to_bits())
            );
        }
    }

    #[test]
    fn base64_follows_convert() {
        assert_eq!(from_base64("AQID"), Some(vec![1, 2, 3]));
        assert_eq!(from_base64(" AQ\r\n== "), Some(vec![1]));
        assert_eq!(from_base64("AR=="), Some(vec![1]));
        assert_eq!(from_base64("AQJ="), Some(vec![1, 2]));
        assert_eq!(from_base64(""), Some(vec![]));
        for bad in [
            "AQ",
            "AQI",
            "A===",
            "AQ=A",
            "====",
            "A",
            "AQ-_",
            "AQ\u{a0}ID",
            "AQID=",
        ] {
            assert_eq!(from_base64(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn uuids_follow_openmetaverse() {
        let want = uuid::Uuid::parse_str("97f4aeca-88a1-42a1-b385-b97b18abb255").unwrap();
        for good in [
            "97f4aeca-88a1-42a1-b385-b97b18abb255",
            "97F4AECA-88A1-42A1-B385-B97B18ABB255",
            "  97f4aeca-88a1-42a1-b385-b97b18abb255  ",
            "97f4aeca88a142a1b385b97b18abb255    ",
        ] {
            assert_eq!(parse_uuid(&units(good)), Some(want), "{good:?}");
        }
        for bad in [
            "{97f4aeca-88a1-42a1-b385-b97b18abb255}",
            "\n97f4aeca-88a1-42a1-b385-b97b18abb255",
            "97f4aeca-88a1-42a1-b385-b97b18abb255x",
            "97f4aeca-88a1-42a1_b385-b97b18abb255",
            "97f4aeca88a142a1b385b97b18abbz55",
            "short",
        ] {
            assert_eq!(parse_uuid(&units(bad)), None, "{bad:?}");
        }
    }

    #[test]
    fn uuids_parse_and_construct_ignore_the_tail() {
        let want = uuid::Uuid::parse_str("97f4aeca-88a1-42a1-b385-b97b18abb255").unwrap();
        // The pin's Parse and the UUID(string) constructor read the first 36
        // or 32 characters and ignore everything after them: a tail of any
        // text, spaces included, still parses.
        for good in [
            "97f4aeca-88a1-42a1-b385-b97b18abb255",
            "  97f4aeca-88a1-42a1-b385-b97b18abb255",
            "97f4aeca-88a1-42a1-b385-b97b18abb255x",
            "97f4aeca-88a1-42a1-b385-b97b18abb255 xyz",
            "97f4aeca88a142a1b385b97b18abb255tail",
            "97f4aeca88a142a1b385b97b18abb255",
        ] {
            assert_eq!(
                parse_uuid_ignored_tail(&units(good)),
                Some(want),
                "{good:?}"
            );
        }
        // What the Parse and the constructor refuse: leading non-space
        // white, a brace, a short or mis-dashed body, a non-hex digit inside
        // the body, nothing at all.
        for bad in [
            "\n97f4aeca-88a1-42a1-b385-b97b18abb255",
            "\t97f4aeca-88a1-42a1-b385-b97b18abb255",
            "{97f4aeca-88a1-42a1-b385-b97b18abb255}",
            "97f4aeca-88a1-42a1_b385-b97b18abb255",
            "97f4aeca-88a1-42a1-b385-b97b18abb25",
            "97f4aeca88a142a1b385b97b18abbz55",
            "short",
            "",
            "   ",
        ] {
            assert_eq!(parse_uuid_ignored_tail(&units(bad)), None, "{bad:?}");
        }
    }
}
