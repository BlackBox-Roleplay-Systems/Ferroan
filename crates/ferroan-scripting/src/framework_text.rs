// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/Codecs/FrameworkText.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// The .NET Framework 4.x text behaviour this file reproduces for Halcyon's
// iwStringCodec: the Char.IsLetterOrDigit and Char.IsDigit tables of Framework 4.8.1,
// Uri.EscapeDataString as Framework 4.x ran it for a 4.7.1 target, and the two
// UriFormatException texts. The C# also maps .NET 10 exception messages back to
// Framework wording (FrameworkText.WithFrameworkMessage); the Rust port raises the
// Framework text directly at each throw, so that mapping is not carried here. The
// character tables index a UTF-16 code unit, as the C# `char` does, and so answer for
// the surrogate units themselves (never a letter or a digit). This port remains
// available under MPL-2.0 and forms part of Ferroan's MIT-licensed work.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0

//! The .NET Framework 4.x text rules `HalcyonStringCodec` leans on (P4.F1.14, Q349).
//!
//! [`is_letter_or_digit`] and [`is_digit`] are Framework 4.8.1's `Char.IsLetterOrDigit`
//! and `Char.IsDigit` over the BMP runs the pin's `framework-char-classes.txt` recorded;
//! .NET 10's newer tables differ on 259 BMP characters, and the codec validates with the
//! Framework ones. [`escape_data_string`] is Framework's `Uri.EscapeDataString` for a 4.7.1
//! target: 65520 or more characters is [`UriEscapeError::TooLong`], a run of characters
//! above U+007F is taken in at most 39, a run that ends in a high surrogate is
//! [`UriEscapeError::BadString`] unless its low half follows, and everything else is
//! %XX of its UTF-8 bytes with the RFC 3986 unreserved set kept.

/// `Uri.EscapeDataString`'s two Framework failure texts (FrameworkText.cs 51-52).
pub const URI_TOO_LONG: &str = "Invalid URI: The Uri string is too long.";
/// See [`URI_TOO_LONG`].
pub const URI_BAD_STRING: &str = "Invalid URI: There is an invalid sequence in the string.";

/// Why [`escape_data_string`] refused, the Framework `UriFormatException` it raises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UriEscapeError {
    /// The string has 65520 (`0xFFF0`) or more characters.
    TooLong,
    /// A run above U+007F ends in a high surrogate with no low half to take with it.
    BadString,
}

/// `Char.IsLetterOrDigit` as .NET Framework 4.8.1 answers it (FrameworkText.cs 111),
/// over one UTF-16 code unit. A surrogate unit is in no run, so it answers false.
pub fn is_letter_or_digit(unit: u16) -> bool {
    in_ranges(&LETTER_OR_DIGIT_RANGES, unit)
}

/// `Char.IsDigit` as .NET Framework 4.8.1 answers it (FrameworkText.cs 114), over one
/// UTF-16 code unit. Halcyon's base16 validation uses it, where a Unicode digit (the
/// Arabic-Indic `٠`, a fullwidth `０`) passes and a letter does not.
pub fn is_digit(unit: u16) -> bool {
    in_ranges(&DIGIT_RANGES, unit)
}

/// The binary search of FrameworkText.cs 116-127 over sorted, disjoint (first, last)
/// pairs.
fn in_ranges<const N: usize>(ranges: &[u16; N], unit: u16) -> bool {
    let mut lo = 0isize;
    let mut hi = (ranges.len() / 2) as isize - 1;
    while lo <= hi {
        let mid = ((lo + hi) / 2) as usize;
        let first = ranges[2 * mid];
        let last = ranges[2 * mid + 1];
        if unit < first {
            hi = mid as isize - 1;
        } else if unit > last {
            lo = mid as isize + 1;
        } else {
            return true;
        }
    }
    false
}

/// RFC 3986 unreserved: `A`..`Z` (0x41..0x5A), `a`..`z` (0x61..0x7A), `0`..`9`
/// (0x30..0x39), `-` (0x2D), `_` (0x5F), `.` (0x2E), `~` (0x7E). The bounds are literals
/// because an `as u16` cast is not a pattern.
fn is_unreserved(unit: u16) -> bool {
    matches!(
        unit,
        0x41..=0x5A | 0x61..=0x7A | 0x30..=0x39 | 0x2D | 0x5F | 0x2E | 0x7E
    )
}

fn append_escaped(dest: &mut Vec<u16>, byte: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    dest.push(b'%' as u16);
    dest.push(HEX[(byte >> 4) as usize] as u16);
    dest.push(HEX[(byte & 0xF) as usize] as u16);
}

/// `Encoding.UTF8.GetBytes` over a run of UTF-16 units, with the replacement fallback
/// .NET's UTF-8 encoding uses: a surrogate pair becomes its astral code point's four
/// bytes, and a lone surrogate becomes U+FFFD's three. The hash arm of `iwStringCodec`
/// (Q350) hashes this encoding of `str + ":" + nonce` (HalcyonStringCodec.cs 881),
/// where the alphabets' encode uses `Encoding.Unicode`'s instead.
pub(crate) fn utf8_encode(units: &[u16]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        if (0xD800..0xDC00).contains(&unit)
            && i + 1 < units.len()
            && (0xDC00..0xE000).contains(&units[i + 1])
        {
            let cp = 0x10000 + ((unit as u32 - 0xD800) << 10) + (units[i + 1] as u32 - 0xDC00);
            push_utf8(&mut out, cp);
            i += 2;
        } else if (0xD800..0xE000).contains(&unit) {
            push_utf8(&mut out, 0xFFFD);
            i += 1;
        } else {
            push_utf8(&mut out, unit as u32);
            i += 1;
        }
    }
    out
}

fn push_utf8(out: &mut Vec<u8>, cp: u32) {
    if cp < 0x80 {
        out.push(cp as u8);
    } else if cp < 0x800 {
        out.push(0xC0 | (cp >> 6) as u8);
        out.push(0x80 | (cp & 0x3F) as u8);
    } else if cp < 0x10000 {
        out.push(0xE0 | (cp >> 12) as u8);
        out.push(0x80 | ((cp >> 6) & 0x3F) as u8);
        out.push(0x80 | (cp & 0x3F) as u8);
    } else {
        out.push(0xF0 | (cp >> 18) as u8);
        out.push(0x80 | ((cp >> 12) & 0x3F) as u8);
        out.push(0x80 | ((cp >> 6) & 0x3F) as u8);
        out.push(0x80 | (cp & 0x3F) as u8);
    }
}

/// `Uri.EscapeDataString` as .NET Framework 4.x ran it for an application targeting 4.5
/// or later (Halcyon targets 4.7.1): FrameworkText.cs 62-96. 65520 or more characters is
/// [`UriEscapeError::TooLong`]; the RFC 3986 unreserved characters stay; everything else
/// is %XX (upper case) of its UTF-8 bytes. Characters above U+007F are taken in runs of
/// at most 39; when a run ends in a high surrogate the next character is taken with it,
/// and a run of one or a run reaching the end that ends in a high surrogate is
/// [`UriEscapeError::BadString`]. .NET 10 writes U+FFFD at a lone high surrogate and has
/// no length limit; this is the Framework behaviour the codec's base4096 decode saw.
pub fn escape_data_string(s: &[u16]) -> Result<Vec<u16>, UriEscapeError> {
    let end = s.len();
    if end >= 0xFFF0 {
        return Err(UriEscapeError::TooLong);
    }
    let mut dest: Vec<u16> = Vec::with_capacity(end.saturating_mul(3));
    let mut i = 0;
    while i < end {
        let ch = s[i];
        if ch > 0x7F {
            let max_size = (end - i).min(39);
            let mut count = 1;
            while count < max_size && s[i + count] > 0x7F {
                count += 1;
            }
            let last = s[i + count - 1];
            if (0xD800..=0xDBFF).contains(&last) {
                if count == 1 || count == end - i {
                    return Err(UriEscapeError::BadString);
                }
                count += 1;
            }
            let bytes = utf8_encode(&s[i..i + count]);
            if bytes.is_empty() {
                return Err(UriEscapeError::BadString);
            }
            i += count;
            for byte in bytes {
                append_escaped(&mut dest, byte);
            }
        } else if is_unreserved(ch) {
            dest.push(ch);
            i += 1;
        } else {
            append_escaped(&mut dest, ch as u8);
            i += 1;
        }
    }
    Ok(dest)
}

// Generated from Framework 4.8.1 (FrameworkText.cs 130-199): every char 0..0xFFFF,
// (first, last) pairs of consecutive runs of `Char.IsLetterOrDigit`.
const LETTER_OR_DIGIT_RANGES: [u16; 794] = [
    0x0030, 0x0039, 0x0041, 0x005A, 0x0061, 0x007A, 0x00AA, 0x00AA, 0x00B5, 0x00B5, 0x00BA, 0x00BA,
    0x00C0, 0x00D6, 0x00D8, 0x00F6, 0x00F8, 0x02C1, 0x02C6, 0x02D1, 0x02E0, 0x02E4, 0x02EC, 0x02EC,
    0x02EE, 0x02EE, 0x0370, 0x0374, 0x0376, 0x0377, 0x037A, 0x037D, 0x037F, 0x037F, 0x0386, 0x0386,
    0x0388, 0x038A, 0x038C, 0x038C, 0x038E, 0x03A1, 0x03A3, 0x03F5, 0x03F7, 0x0481, 0x048A, 0x052F,
    0x0531, 0x0556, 0x0559, 0x0559, 0x0561, 0x0587, 0x05D0, 0x05EA, 0x05F0, 0x05F2, 0x0620, 0x064A,
    0x0660, 0x0669, 0x066E, 0x066F, 0x0671, 0x06D3, 0x06D5, 0x06D5, 0x06E5, 0x06E6, 0x06EE, 0x06FC,
    0x06FF, 0x06FF, 0x0710, 0x0710, 0x0712, 0x072F, 0x074D, 0x07A5, 0x07B1, 0x07B1, 0x07C0, 0x07EA,
    0x07F4, 0x07F5, 0x07FA, 0x07FA, 0x0800, 0x0815, 0x081A, 0x081A, 0x0824, 0x0824, 0x0828, 0x0828,
    0x0840, 0x0858, 0x08A0, 0x08B4, 0x0904, 0x0939, 0x093D, 0x093D, 0x0950, 0x0950, 0x0958, 0x0961,
    0x0966, 0x096F, 0x0971, 0x0980, 0x0985, 0x098C, 0x098F, 0x0990, 0x0993, 0x09A8, 0x09AA, 0x09B0,
    0x09B2, 0x09B2, 0x09B6, 0x09B9, 0x09BD, 0x09BD, 0x09CE, 0x09CE, 0x09DC, 0x09DD, 0x09DF, 0x09E1,
    0x09E6, 0x09F1, 0x0A05, 0x0A0A, 0x0A0F, 0x0A10, 0x0A13, 0x0A28, 0x0A2A, 0x0A30, 0x0A32, 0x0A33,
    0x0A35, 0x0A36, 0x0A38, 0x0A39, 0x0A59, 0x0A5C, 0x0A5E, 0x0A5E, 0x0A66, 0x0A6F, 0x0A72, 0x0A74,
    0x0A85, 0x0A8D, 0x0A8F, 0x0A91, 0x0A93, 0x0AA8, 0x0AAA, 0x0AB0, 0x0AB2, 0x0AB3, 0x0AB5, 0x0AB9,
    0x0ABD, 0x0ABD, 0x0AD0, 0x0AD0, 0x0AE0, 0x0AE1, 0x0AE6, 0x0AEF, 0x0AF9, 0x0AF9, 0x0B05, 0x0B0C,
    0x0B0F, 0x0B10, 0x0B13, 0x0B28, 0x0B2A, 0x0B30, 0x0B32, 0x0B33, 0x0B35, 0x0B39, 0x0B3D, 0x0B3D,
    0x0B5C, 0x0B5D, 0x0B5F, 0x0B61, 0x0B66, 0x0B6F, 0x0B71, 0x0B71, 0x0B83, 0x0B83, 0x0B85, 0x0B8A,
    0x0B8E, 0x0B90, 0x0B92, 0x0B95, 0x0B99, 0x0B9A, 0x0B9C, 0x0B9C, 0x0B9E, 0x0B9F, 0x0BA3, 0x0BA4,
    0x0BA8, 0x0BAA, 0x0BAE, 0x0BB9, 0x0BD0, 0x0BD0, 0x0BE6, 0x0BEF, 0x0C05, 0x0C0C, 0x0C0E, 0x0C10,
    0x0C12, 0x0C28, 0x0C2A, 0x0C39, 0x0C3D, 0x0C3D, 0x0C58, 0x0C5A, 0x0C60, 0x0C61, 0x0C66, 0x0C6F,
    0x0C85, 0x0C8C, 0x0C8E, 0x0C90, 0x0C92, 0x0CA8, 0x0CAA, 0x0CB3, 0x0CB5, 0x0CB9, 0x0CBD, 0x0CBD,
    0x0CDE, 0x0CDE, 0x0CE0, 0x0CE1, 0x0CE6, 0x0CEF, 0x0CF1, 0x0CF2, 0x0D05, 0x0D0C, 0x0D0E, 0x0D10,
    0x0D12, 0x0D3A, 0x0D3D, 0x0D3D, 0x0D4E, 0x0D4E, 0x0D5F, 0x0D61, 0x0D66, 0x0D6F, 0x0D7A, 0x0D7F,
    0x0D85, 0x0D96, 0x0D9A, 0x0DB1, 0x0DB3, 0x0DBB, 0x0DBD, 0x0DBD, 0x0DC0, 0x0DC6, 0x0DE6, 0x0DEF,
    0x0E01, 0x0E30, 0x0E32, 0x0E33, 0x0E40, 0x0E46, 0x0E50, 0x0E59, 0x0E81, 0x0E82, 0x0E84, 0x0E84,
    0x0E87, 0x0E88, 0x0E8A, 0x0E8A, 0x0E8D, 0x0E8D, 0x0E94, 0x0E97, 0x0E99, 0x0E9F, 0x0EA1, 0x0EA3,
    0x0EA5, 0x0EA5, 0x0EA7, 0x0EA7, 0x0EAA, 0x0EAB, 0x0EAD, 0x0EB0, 0x0EB2, 0x0EB3, 0x0EBD, 0x0EBD,
    0x0EC0, 0x0EC4, 0x0EC6, 0x0EC6, 0x0ED0, 0x0ED9, 0x0EDC, 0x0EDF, 0x0F00, 0x0F00, 0x0F20, 0x0F29,
    0x0F40, 0x0F47, 0x0F49, 0x0F6C, 0x0F88, 0x0F8C, 0x1000, 0x102A, 0x103F, 0x1049, 0x1050, 0x1055,
    0x105A, 0x105D, 0x1061, 0x1061, 0x1065, 0x1066, 0x106E, 0x1070, 0x1075, 0x1081, 0x108E, 0x108E,
    0x1090, 0x1099, 0x10A0, 0x10C5, 0x10C7, 0x10C7, 0x10CD, 0x10CD, 0x10D0, 0x10FA, 0x10FC, 0x1248,
    0x124A, 0x124D, 0x1250, 0x1256, 0x1258, 0x1258, 0x125A, 0x125D, 0x1260, 0x1288, 0x128A, 0x128D,
    0x1290, 0x12B0, 0x12B2, 0x12B5, 0x12B8, 0x12BE, 0x12C0, 0x12C0, 0x12C2, 0x12C5, 0x12C8, 0x12D6,
    0x12D8, 0x1310, 0x1312, 0x1315, 0x1318, 0x135A, 0x1380, 0x138F, 0x13A0, 0x13F5, 0x13F8, 0x13FD,
    0x1401, 0x166C, 0x166F, 0x167F, 0x1681, 0x169A, 0x16A0, 0x16EA, 0x16F1, 0x16F8, 0x1700, 0x170C,
    0x170E, 0x1711, 0x1720, 0x1731, 0x1740, 0x1751, 0x1760, 0x176C, 0x176E, 0x1770, 0x1780, 0x17B3,
    0x17D7, 0x17D7, 0x17DC, 0x17DC, 0x17E0, 0x17E9, 0x1810, 0x1819, 0x1820, 0x1877, 0x1880, 0x18A8,
    0x18AA, 0x18AA, 0x18B0, 0x18F5, 0x1900, 0x191E, 0x1946, 0x196D, 0x1970, 0x1974, 0x1980, 0x19AB,
    0x19B0, 0x19C9, 0x19D0, 0x19D9, 0x1A00, 0x1A16, 0x1A20, 0x1A54, 0x1A80, 0x1A89, 0x1A90, 0x1A99,
    0x1AA7, 0x1AA7, 0x1B05, 0x1B33, 0x1B45, 0x1B4B, 0x1B50, 0x1B59, 0x1B83, 0x1BA0, 0x1BAE, 0x1BE5,
    0x1C00, 0x1C23, 0x1C40, 0x1C49, 0x1C4D, 0x1C7D, 0x1CE9, 0x1CEC, 0x1CEE, 0x1CF1, 0x1CF5, 0x1CF6,
    0x1D00, 0x1DBF, 0x1E00, 0x1F15, 0x1F18, 0x1F1D, 0x1F20, 0x1F45, 0x1F48, 0x1F4D, 0x1F50, 0x1F57,
    0x1F59, 0x1F59, 0x1F5B, 0x1F5B, 0x1F5D, 0x1F5D, 0x1F5F, 0x1F7D, 0x1F80, 0x1FB4, 0x1FB6, 0x1FBC,
    0x1FBE, 0x1FBE, 0x1FC2, 0x1FC4, 0x1FC6, 0x1FCC, 0x1FD0, 0x1FD3, 0x1FD6, 0x1FDB, 0x1FE0, 0x1FEC,
    0x1FF2, 0x1FF4, 0x1FF6, 0x1FFC, 0x2071, 0x2071, 0x207F, 0x207F, 0x2090, 0x209C, 0x2102, 0x2102,
    0x2107, 0x2107, 0x210A, 0x2113, 0x2115, 0x2115, 0x2119, 0x211D, 0x2124, 0x2124, 0x2126, 0x2126,
    0x2128, 0x2128, 0x212A, 0x212D, 0x212F, 0x2139, 0x213C, 0x213F, 0x2145, 0x2149, 0x214E, 0x214E,
    0x2183, 0x2184, 0x2C00, 0x2C2E, 0x2C30, 0x2C5E, 0x2C60, 0x2CE4, 0x2CEB, 0x2CEE, 0x2CF2, 0x2CF3,
    0x2D00, 0x2D25, 0x2D27, 0x2D27, 0x2D2D, 0x2D2D, 0x2D30, 0x2D67, 0x2D6F, 0x2D6F, 0x2D80, 0x2D96,
    0x2DA0, 0x2DA6, 0x2DA8, 0x2DAE, 0x2DB0, 0x2DB6, 0x2DB8, 0x2DBE, 0x2DC0, 0x2DC6, 0x2DC8, 0x2DCE,
    0x2DD0, 0x2DD6, 0x2DD8, 0x2DDE, 0x2E2F, 0x2E2F, 0x3005, 0x3006, 0x3031, 0x3035, 0x303B, 0x303C,
    0x3041, 0x3096, 0x309D, 0x309F, 0x30A1, 0x30FA, 0x30FC, 0x30FF, 0x3105, 0x312D, 0x3131, 0x318E,
    0x31A0, 0x31BA, 0x31F0, 0x31FF, 0x3400, 0x4DB5, 0x4E00, 0x9FD5, 0xA000, 0xA48C, 0xA4D0, 0xA4FD,
    0xA500, 0xA60C, 0xA610, 0xA62B, 0xA640, 0xA66E, 0xA67F, 0xA69D, 0xA6A0, 0xA6E5, 0xA717, 0xA71F,
    0xA722, 0xA788, 0xA78B, 0xA7AD, 0xA7B0, 0xA7B7, 0xA7F7, 0xA801, 0xA803, 0xA805, 0xA807, 0xA80A,
    0xA80C, 0xA822, 0xA840, 0xA873, 0xA882, 0xA8B3, 0xA8D0, 0xA8D9, 0xA8F2, 0xA8F7, 0xA8FB, 0xA8FB,
    0xA8FD, 0xA8FD, 0xA900, 0xA925, 0xA930, 0xA946, 0xA960, 0xA97C, 0xA984, 0xA9B2, 0xA9CF, 0xA9D9,
    0xA9E0, 0xA9E4, 0xA9E6, 0xA9FE, 0xAA00, 0xAA28, 0xAA40, 0xAA42, 0xAA44, 0xAA4B, 0xAA50, 0xAA59,
    0xAA60, 0xAA76, 0xAA7A, 0xAA7A, 0xAA7E, 0xAAAF, 0xAAB1, 0xAAB1, 0xAAB5, 0xAAB6, 0xAAB9, 0xAABD,
    0xAAC0, 0xAAC0, 0xAAC2, 0xAAC2, 0xAADB, 0xAADD, 0xAAE0, 0xAAEA, 0xAAF2, 0xAAF4, 0xAB01, 0xAB06,
    0xAB09, 0xAB0E, 0xAB11, 0xAB16, 0xAB20, 0xAB26, 0xAB28, 0xAB2E, 0xAB30, 0xAB5A, 0xAB5C, 0xAB65,
    0xAB70, 0xABE2, 0xABF0, 0xABF9, 0xAC00, 0xD7A3, 0xD7B0, 0xD7C6, 0xD7CB, 0xD7FB, 0xF900, 0xFA6D,
    0xFA70, 0xFAD9, 0xFB00, 0xFB06, 0xFB13, 0xFB17, 0xFB1D, 0xFB1D, 0xFB1F, 0xFB28, 0xFB2A, 0xFB36,
    0xFB38, 0xFB3C, 0xFB3E, 0xFB3E, 0xFB40, 0xFB41, 0xFB43, 0xFB44, 0xFB46, 0xFBB1, 0xFBD3, 0xFD3D,
    0xFD50, 0xFD8F, 0xFD92, 0xFDC7, 0xFDF0, 0xFDFB, 0xFE70, 0xFE74, 0xFE76, 0xFEFC, 0xFF10, 0xFF19,
    0xFF21, 0xFF3A, 0xFF41, 0xFF5A, 0xFF66, 0xFFBE, 0xFFC2, 0xFFC7, 0xFFCA, 0xFFCF, 0xFFD2, 0xFFD7,
    0xFFDA, 0xFFDC,
];

// Generated from Framework 4.8.1 (FrameworkText.cs 201-210): the `Char.IsDigit` runs.
const DIGIT_RANGES: [u16; 74] = [
    0x0030, 0x0039, 0x0660, 0x0669, 0x06F0, 0x06F9, 0x07C0, 0x07C9, 0x0966, 0x096F, 0x09E6, 0x09EF,
    0x0A66, 0x0A6F, 0x0AE6, 0x0AEF, 0x0B66, 0x0B6F, 0x0BE6, 0x0BEF, 0x0C66, 0x0C6F, 0x0CE6, 0x0CEF,
    0x0D66, 0x0D6F, 0x0DE6, 0x0DEF, 0x0E50, 0x0E59, 0x0ED0, 0x0ED9, 0x0F20, 0x0F29, 0x1040, 0x1049,
    0x1090, 0x1099, 0x17E0, 0x17E9, 0x1810, 0x1819, 0x1946, 0x194F, 0x19D0, 0x19D9, 0x1A80, 0x1A89,
    0x1A90, 0x1A99, 0x1B50, 0x1B59, 0x1BB0, 0x1BB9, 0x1C40, 0x1C49, 0x1C50, 0x1C59, 0xA620, 0xA629,
    0xA8D0, 0xA8D9, 0xA900, 0xA909, 0xA9D0, 0xA9D9, 0xA9F0, 0xA9F9, 0xAA50, 0xAA59, 0xABF0, 0xABF9,
    0xFF10, 0xFF19,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The full comparison of the two tables against the pin's recorded runs
    /// (`fixtures/framework-char-classes/runs.txt`, derived from the pin's
    /// `framework-char-classes.txt`). Every code unit the runs cover must answer as the
    /// run says and every code unit outside them must answer false, so a wrong run
    /// boundary — a shifted endpoint, a dropped or merged run — goes red in the default
    /// suite, not only in the spot set below.
    #[test]
    fn the_char_class_tables_match_the_recorded_runs() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/framework-char-classes/runs.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let mut lod: Vec<(u16, u16)> = Vec::new();
        let mut dig: Vec<(u16, u16)> = Vec::new();
        let mut lod_count = None;
        let mut dig_count = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut words = line.split_whitespace();
            match (words.next(), words.next(), words.next()) {
                (Some("lod-runs"), Some(n), None) => lod_count = Some(n.parse().unwrap()),
                (Some("dig-runs"), Some(n), None) => dig_count = Some(n.parse().unwrap()),
                (Some("lod"), Some(a), Some(b)) => lod.push((
                    u16::from_str_radix(a, 16).unwrap(),
                    u16::from_str_radix(b, 16).unwrap(),
                )),
                (Some("dig"), Some(a), Some(b)) => dig.push((
                    u16::from_str_radix(a, 16).unwrap(),
                    u16::from_str_radix(b, 16).unwrap(),
                )),
                _ => panic!("unrecognised line in runs.txt: {line}"),
            }
        }
        assert_eq!(
            lod_count,
            Some(lod.len()),
            "the lod count header matches its runs"
        );
        assert_eq!(
            dig_count,
            Some(dig.len()),
            "the dig count header matches its runs"
        );
        assert_eq!(
            lod.len(),
            LETTER_OR_DIGIT_RANGES.len() / 2,
            "lod run count matches the table"
        );
        assert_eq!(
            dig.len(),
            DIGIT_RANGES.len() / 2,
            "dig run count matches the table"
        );
        // Every code unit: the tables must agree with the recorded runs on all of them.
        for unit in 0u32..=0xFFFF {
            let unit = unit as u16;
            let in_lod = lod.iter().any(|&(a, b)| a <= unit && unit <= b);
            let in_dig = dig.iter().any(|&(a, b)| a <= unit && unit <= b);
            assert_eq!(
                is_letter_or_digit(unit),
                in_lod,
                "is_letter_or_digit({unit:#06X}) disagrees with the recorded runs"
            );
            assert_eq!(
                is_digit(unit),
                in_dig,
                "is_digit({unit:#06X}) disagrees with the recorded runs"
            );
        }
    }

    #[test]
    fn the_char_classes_match_the_framework_tables() {
        // A spot set across the runs and the gaps, including the astral-adjacent units
        // and the surrogate range the tables never carry.
        assert!(is_letter_or_digit(0x0041)); // A
        assert!(is_letter_or_digit(0x00E9)); // é
        assert!(is_letter_or_digit(0x4E00)); // CJK
        assert!(is_letter_or_digit(0xD7A3)); // the last Hangul syllable
        assert!(!is_letter_or_digit(0xD7A4)); // the gap after Hangul
        assert!(!is_letter_or_digit(0x0020)); // space
        assert!(!is_letter_or_digit(0xD800)); // a high surrogate unit
        assert!(!is_letter_or_digit(0xDFFF)); // a low surrogate unit
        assert!(is_digit(0x0035)); // 5
        assert!(is_digit(0x0660)); // Arabic-Indic zero
        assert!(is_digit(0xFF10)); // fullwidth zero
        assert!(!is_digit(0x0061)); // a is not a digit
        assert!(!is_digit(0x0041)); // A is not a digit
    }

    #[test]
    fn escape_data_string_keeps_unreserved_and_escapes_the_rest() {
        let s = "a-_.~09AZaz".encode_utf16().collect::<Vec<u16>>();
        assert_eq!(escape_data_string(&s).unwrap(), s);
        let s = " ".encode_utf16().collect::<Vec<u16>>();
        assert_eq!(
            escape_data_string(&s).unwrap(),
            "%20".encode_utf16().collect::<Vec<u16>>()
        );
    }

    #[test]
    fn escape_data_string_encodes_a_run_as_utf8() {
        // é is U+00E9, two UTF-8 bytes.
        let s = "\u{E9}".encode_utf16().collect::<Vec<u16>>();
        assert_eq!(
            escape_data_string(&s).unwrap(),
            "%C3%A9".encode_utf16().collect::<Vec<u16>>()
        );
        // An astral character is a surrogate pair, taken as one run, four UTF-8 bytes.
        let s = "\u{1F600}".encode_utf16().collect::<Vec<u16>>();
        assert_eq!(
            escape_data_string(&s).unwrap(),
            "%F0%9F%98%80".encode_utf16().collect::<Vec<u16>>()
        );
    }

    #[test]
    fn escape_data_string_refuses_a_lone_high_surrogate_and_a_long_string() {
        let lone = vec![0xD800u16];
        assert_eq!(escape_data_string(&lone), Err(UriEscapeError::BadString));
        let long = vec![b'a' as u16; 0xFFF0];
        assert_eq!(escape_data_string(&long), Err(UriEscapeError::TooLong));
    }
}
