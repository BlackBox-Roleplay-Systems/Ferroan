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
//   Source/OpenSim.Framework/GridInstantMessage.cs
//   Source/OpenSim.Services.Interfaces/IOfflineIMService.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The stored instant message and the XML `OfflineIMService` keeps in the
//! `Message` column.
//!
//! `StoreMessage` writes the whole `GridInstantMessage` through
//! `XmlSerializer(typeof(GridInstantMessage))` with `Util.UTF8NoBomEncoding`,
//! and `GetMessages` reads it back. Both directions are therefore part of the
//! wire between a Rust Robust and a C# region sharing one `im_offline` table,
//! and `fixtures/offlineim` records what the pinned serializer writes.
//!
//! `StoredMessage` is the same thirteen fields in the same order. The C# class
//! has no property, so the serializer writes one element per public field, in
//! declaration order, with the field's own name.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ferroan_http::{Field, FieldMap};
use uuid::Uuid;

/// The largest stored `Message` text this service reads back.
///
/// A `STORE` body is already bounded by `ferroan_http::MAX_QUERY_BYTES`, and a
/// raw `&` cannot reach a value: the parser splits on `&` before it decodes, so
/// an ampersand arrives as `%26`, three body bytes for five column bytes. A raw
/// `<` or `>` arrives as one body byte and the writer escapes it to four, which
/// is the widest growth any field makes; the base64 bucket shrinks against the
/// hex the body carried and every other field is fixed width or numeric. The
/// column is therefore at most four times the body plus the envelope the writer
/// opens and closes the document with, and five times the request bound carries
/// that with room. A row longer than this was not written by this service and is
/// refused before it is decoded or copied into a reply.
pub const MESSAGE_BYTE_CAP: usize = 5 * ferroan_http::MAX_QUERY_BYTES;

/// One `GridInstantMessage`, as `OfflineIMDataUtils` builds it from a form or
/// as the stored XML holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredMessage {
    pub from_agent_id: Uuid,
    pub from_agent_name: String,
    pub to_agent_id: Uuid,
    pub dialog: u8,
    pub from_group: bool,
    pub message: String,
    pub im_session_id: Uuid,
    pub offline: u8,
    pub position: (f32, f32, f32),
    pub binary_bucket: Vec<u8>,
    pub parent_estate_id: u32,
    pub region_id: Uuid,
    pub timestamp: u32,
}

impl Default for StoredMessage {
    /// `GridInstantMessage()`'s parameterless constructor: every field at its
    /// default, and an empty bucket rather than null.
    fn default() -> Self {
        Self {
            from_agent_id: Uuid::nil(),
            from_agent_name: String::new(),
            to_agent_id: Uuid::nil(),
            dialog: 0,
            from_group: false,
            message: String::new(),
            im_session_id: Uuid::nil(),
            offline: 0,
            position: (0.0, 0.0, 0.0),
            binary_bucket: Vec::new(),
            parent_estate_id: 0,
            region_id: Uuid::nil(),
            timestamp: 0,
        }
    }
}

/// A field the pinned parsers refuse. The handler turns this into its failure
/// reply; it never reaches the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseFailure {
    /// `new Guid(text)` threw a `FormatException`.
    Guid,
    /// `byte.Parse`, `UInt32.Parse` or `Convert.ToUInt32` threw.
    Number,
    /// `bool.Parse` threw.
    Bool,
    /// `Vector3.Parse` threw.
    Position,
}

impl std::fmt::Display for ParseFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self {
            Self::Guid => "agent id",
            Self::Number => "number",
            Self::Bool => "boolean",
            Self::Position => "position",
        };
        formatter.write_str(what)
    }
}

impl StoredMessage {
    /// `OfflineIMDataUtils.GridInstantMessage(Dictionary<string, object>)`.
    ///
    /// A key that is absent, or whose value is not a string (a `name[]` term
    /// parses to a `List<string>`), leaves the field at its default. A key
    /// whose value is a string that the field's parser refuses throws, and the
    /// handler answers its failure result.
    pub fn from_fields(fields: &FieldMap) -> Result<Self, ParseFailure> {
        let mut message = Self::default();
        if let Some(text) = string_field(fields, "BinaryBucket") {
            // HexStringToBytes never throws, so the bucket cannot fail here.
            message.binary_bucket = hex_bytes(text);
        }
        if let Some(text) = string_field(fields, "Dialog") {
            message.dialog = parse_byte(text)?;
        }
        if let Some(text) = string_field(fields, "FromAgentID") {
            message.from_agent_id = parse_guid(text).ok_or(ParseFailure::Guid)?;
        }
        if let Some(text) = string_field(fields, "FromAgentName") {
            message.from_agent_name = text.to_string();
        }
        if let Some(text) = string_field(fields, "FromGroup") {
            message.from_group = parse_bool(text)?;
        }
        if let Some(text) = string_field(fields, "SessionID") {
            message.im_session_id = parse_guid(text).ok_or(ParseFailure::Guid)?;
        }
        if let Some(text) = string_field(fields, "Message") {
            message.message = text.to_string();
        }
        if let Some(text) = string_field(fields, "Offline") {
            message.offline = parse_byte(text)?;
        }
        if let Some(text) = string_field(fields, "EstateID") {
            message.parent_estate_id = parse_u32(text)?;
        }
        if let Some(text) = string_field(fields, "Position") {
            message.position = parse_position(text).ok_or(ParseFailure::Position)?;
        }
        if let Some(text) = string_field(fields, "RegionID") {
            message.region_id = parse_guid(text).ok_or(ParseFailure::Guid)?;
        }
        if let Some(text) = string_field(fields, "Timestamp") {
            message.timestamp = parse_u32(text)?;
        }
        if let Some(text) = string_field(fields, "ToAgentID") {
            message.to_agent_id = parse_guid(text).ok_or(ParseFailure::Guid)?;
        }
        Ok(message)
    }

    /// `OfflineIMDataUtils.GridInstantMessage(GridInstantMessage)`, the
    /// thirteen strings the `METHOD=GET` reply carries.
    pub fn to_fields(&self) -> FieldMap {
        let mut fields = FieldMap::new();
        fields.insert(
            "BinaryBucket".to_string(),
            Field::Str(hex_string(&self.binary_bucket)),
        );
        fields.insert("Dialog".to_string(), Field::Str(self.dialog.to_string()));
        fields.insert(
            "FromAgentID".to_string(),
            Field::Str(self.from_agent_id.to_string()),
        );
        fields.insert(
            "FromAgentName".to_string(),
            Field::Str(self.from_agent_name.clone()),
        );
        // `bool.ToString()` in the invariant culture, which is what the pin's
        // dictionary carries and what the reply writes.
        fields.insert(
            "FromGroup".to_string(),
            Field::Str(if self.from_group { "True" } else { "False" }.to_string()),
        );
        fields.insert(
            "SessionID".to_string(),
            Field::Str(self.im_session_id.to_string()),
        );
        fields.insert("Message".to_string(), Field::Str(self.message.clone()));
        fields.insert("Offline".to_string(), Field::Str(self.offline.to_string()));
        fields.insert(
            "EstateID".to_string(),
            Field::Str(self.parent_estate_id.to_string()),
        );
        fields.insert(
            "Position".to_string(),
            Field::Str(position_text(self.position)),
        );
        fields.insert(
            "RegionID".to_string(),
            Field::Str(self.region_id.to_string()),
        );
        fields.insert(
            "Timestamp".to_string(),
            Field::Str(self.timestamp.to_string()),
        );
        fields.insert(
            "ToAgentID".to_string(),
            Field::Str(self.to_agent_id.to_string()),
        );
        fields
    }
}

fn string_field<'fields>(fields: &'fields FieldMap, key: &str) -> Option<&'fields str> {
    match fields.get(key) {
        Some(Field::Str(text)) | Some(Field::Uuid(text)) => Some(text.as_str()),
        // `otmp is string` is false for the `List<string>` a `name[]` term
        // produces, and for every other field kind, so the field keeps its
        // default.
        _ => None,
    }
}

fn parse_guid(text: &str) -> Option<Uuid> {
    // `new Guid(string)` takes the D, N, B and P formats and nothing else:
    // hyphenated, 32 hex digits, and the two bracketed forms wrapping the
    // hyphenated one, with the runtime's white space trimmed around them and
    // NUL refused. It throws a FormatException on `urn:uuid:...`, which
    // `Uuid::parse_str` takes, and on the parenthesised form, which it does
    // not, so the acceptance set is spelled out here rather than left to the
    // crate. The recorded verdicts are the `store ... to agent id` steps and
    // the `seed ... from agent id` steps of `fixtures/offlineim/service.json`;
    // both the STORE form and the stored-document decode reach this one
    // parser, through `from_fields` and `assign`.
    let trimmed = text.trim();
    let bytes = trimmed.as_bytes();
    let inner: &[u8] = match bytes.len() {
        32 | 36 => bytes,
        38 if bytes[0] == b'{' && bytes[37] == b'}' => &bytes[1..37],
        38 if bytes[0] == b'(' && bytes[37] == b')' => &bytes[1..37],
        _ => return None,
    };
    let hyphenated = inner.len() == 36;
    if hyphenated
        && (inner[8] != b'-' || inner[13] != b'-' || inner[18] != b'-' || inner[23] != b'-')
    {
        return None;
    }
    for (index, byte) in inner.iter().enumerate() {
        let hyphen_slot = hyphenated && matches!(index, 8 | 13 | 18 | 23);
        if !hyphen_slot && !byte.is_ascii_hexdigit() {
            return None;
        }
    }
    // The shape check above leaves exactly the D and N formats, which
    // `Uuid::parse_str` takes; a bracketed form never reaches it whole.
    let inner = std::str::from_utf8(inner).ok()?;
    Uuid::parse_str(inner).ok()
}

/// The pinned runtime's white space for the number parsers: the five ASCII
/// controls U+0009 through U+000D and U+0020, and nothing else.
///
/// `str::trim` takes every Unicode white space, so it accepts U+00A0 where the
/// pinned parsers throw. Measured on 12 December 2026 against .NET 10.0.15,
/// the runtime `tools/offlineim-oracle` builds with: `XmlConvert.ToByte`,
/// `ToUInt32`, `ToInt32` and `ToBoolean` each answer a `FormatException` on a
/// value padded with U+00A0 and read one padded with U+0000 as the number,
/// while `char.IsWhiteSpace` is true for U+00A0; `Byte.Parse` and `Int32.Parse`
/// agree, and refuse U+2003 as well. The same rule is recorded for
/// `int.TryParse` and `short.TryParse` over 72 runs in `docs/found/Q28c.md`,
/// and `crates/ferroan-http/src/xmlrpc.rs` already trims with these six
/// characters. The recording adds two STORE forms for the two parsers this
/// handler reaches — a U+00A0-padded `Dialog` and `EstateID`, each answered
/// `<RESULT>False</RESULT>` — against a space-padded `Dialog`'s
/// `<RESULT>True</RESULT>`. The float parser takes the same rule and the same
/// capture now carries its three forms; see `number_trim` below.
const PIN_WHITE: &[char] = &['\t', '\n', '\x0B', '\x0C', '\r', ' '];

/// The number parsers' padding in the runtime's order: leading white, then a
/// trailing NUL block, then trailing white. The order is the measurement and
/// not a style: a value followed by white and then NULs parses, while a NUL
/// before white refuses the whole parse, and a leading or interior NUL is never
/// skipped. `docs/found/Q28c.md` records that shape for `int.TryParse`.
fn number_trim(text: &str) -> &str {
    text.trim_start_matches(PIN_WHITE)
        .trim_end_matches('\0')
        .trim_end_matches(PIN_WHITE)
}

fn parse_byte(text: &str) -> Result<u8, ParseFailure> {
    // `byte.Parse` allows leading and trailing white space and a sign; the
    // padding is `number_trim`'s, and the recording states which characters
    // count as white here.
    let text = number_trim(text);
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let value: u8 = digits.parse().map_err(|_| ParseFailure::Number)?;
    if negative {
        // `byte.Parse("-1")` throws on the pinned runtime; a `-0` is zero.
        if value != 0 {
            return Err(ParseFailure::Number);
        }
        return Ok(0);
    }
    Ok(value)
}

fn parse_u32(text: &str) -> Result<u32, ParseFailure> {
    // `UInt32.Parse` takes no sign, and its padding is `number_trim`'s.
    let text = number_trim(text);
    let digits = text.strip_prefix('+').unwrap_or(text);
    digits.parse().map_err(|_| ParseFailure::Number)
}

fn parse_bool(text: &str) -> Result<bool, ParseFailure> {
    // `bool.Parse` takes Unicode white space *and* NUL from both ends, in any
    // interleaving, and `str::trim` takes the white space but not the NUL, so a
    // `FromGroup` padded with U+0000 was refused here where the pin stores it.
    // Measured at the pin on 12 December 2026 and recorded in
    // `fixtures/offlineim/service.json` rather than argued: `FromGroup=True%00`,
    // `FromGroup=True%C2%A0`, `FromGroup=%20True%20`, `FromGroup=%00True` and
    // `FromGroup=%00false` each answer `<RESULT>True</RESULT>`, against
    // `store bad fromgroup`'s `<RESULT>False</RESULT>`. The interior control is
    // what fixes the rule at the ends and not everywhere: `FromGroup=Tr%00ue`
    // answers `<RESULT>False</RESULT>`, so a rule that stripped NUL at any
    // position would pass every other step in the fixture and is not the pin's.
    //
    // The NUL is not borrowed from the number parsers, and the self-review at
    // `3b605a75c` was right that borrowing it left the one shape nobody had
    // measured. `docs/found/Q28c.md` 13 records 72 runs of `int.TryParse` and
    // `short.TryParse` over which a leading or interior NUL is never skipped,
    // and 26 tabulates `"\u{0}21"` and `"\u{0}\u{0}21"` among the refusals;
    // `bool.Parse` answers the first of those two shapes with `True`. The white
    // set is `str::trim`'s and was so before this round: U+00A0 is measured for
    // this parser and the rest of Unicode white space is not, and the number
    // parsers take a narrower set still, the six ASCII characters `PIN_WHITE`.
    //
    // The comparison is case-insensitive and not six exact spellings: .NET's
    // boolean converters compare with `OrdinalIgnoreCase`, so a `FromGroup` of
    // `tRuE` was refused here where the pin stores it. Measured at the pin on
    // 12 December 2026 and recorded in `fixtures/offlineim/service.json`
    // rather than taken on report: `FromGroup=tRuE` answers
    // `<RESULT>True</RESULT>`.
    //
    // Folding ASCII is the whole of the fix and not a narrowing of it. Of the
    // eight ASCII letters in `true` and `false`, exactly one has a non-ASCII
    // form that uppercases to it — U+017F, the long s — and the pin refuses
    // `FromGroup=tru%C5%BF` with `<RESULT>False</RESULT>`, which is what
    // `eq_ignore_ascii_case` gives. Both steps are in the fixture, so the
    // boundary is recorded at both sides and not argued. What is not measured
    // is .NET's own folding of code points outside that single-character
    // uppercasing rule; none can reach these two spellings through it, and the
    // port refuses rather than guesses there.
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    if text.eq_ignore_ascii_case("true") {
        return Ok(true);
    }
    if text.eq_ignore_ascii_case("false") {
        return Ok(false);
    }
    Err(ParseFailure::Bool)
}

/// `Vector3.Parse`: three floats separated by commas, in the invariant
/// culture, and nothing after the third.
fn parse_position(text: &str) -> Option<(f32, f32, f32)> {
    let mut parts = text.split(',');
    let x = parse_float(parts.next()?)?;
    let y = parse_float(parts.next()?)?;
    let z = parse_float(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((x, y, z))
}

/// One axis of a `Position`, read with `NumberStyles.Float` in the invariant
/// culture: an optional sign, digits with an optional point and an optional
/// exponent, and nothing else.
///
/// Rust's float parser also takes a hex float and the words `inf` and `NaN`,
/// which the pinned parser refuses, so the grammar is checked before the parse.
/// A value past the `f32` range becomes an infinity rather than an error, which
/// is what the pin does with `"1e40"`.
fn parse_float(text: &str) -> Option<f32> {
    // `Vector3.Parse` takes the pinned runtime's number padding and not
    // `str::trim`'s: U+0009 through U+000D, U+0020 and a trailing NUL, and
    // nothing else. Measured at the pin on 12 December 2026 and recorded rather
    // than argued — `Position=5%C2%A0%2C6%2C7` answers `<RESULT>False</RESULT>`
    // in the handler's failure shape, while `Position=5%00%2C6%2C7` and
    // `Position=%205%20%2C%206%20%2C%207%20` each answer
    // `<RESULT>True</RESULT>`. `number_trim` is that rule, already recorded for
    // `byte.Parse` and `UInt32.Parse` by the same capture's two integer steps.
    let text = number_trim(text);
    // The pinned parser takes the word `NaN` in any case and refuses
    // `Infinity` and `inf`.
    if text.eq_ignore_ascii_case("nan") {
        return Some(f32::NAN);
    }
    if !float_grammar(text) {
        return None;
    }
    // Read as an f64 so the range of an f32 is decided by the cast, not by the
    // parser.
    match text.parse::<f64>() {
        Ok(value) => Some(value as f32),
        // Past the f64 range as well, and still a number the pin accepts.
        Err(_) => Some(if text.starts_with('-') {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        }),
    }
}

/// The `NumberStyles.Float` grammar: sign, digits, at most one point, and an
/// optional signed exponent.
fn float_grammar(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = usize::from(matches!(bytes.first(), Some(b'+') | Some(b'-')));
    let mut digits = 0;
    let mut point = false;
    while at < bytes.len() {
        match bytes[at] {
            b'0'..=b'9' => digits += 1,
            b'.' if !point => point = true,
            _ => break,
        }
        at += 1;
    }
    if digits == 0 {
        return false;
    }
    if at < bytes.len() && matches!(bytes[at], b'e' | b'E') {
        at += 1;
        at += usize::from(matches!(bytes.get(at), Some(b'+') | Some(b'-')));
        let mut exponent = 0;
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            exponent += 1;
            at += 1;
        }
        if exponent == 0 {
            return false;
        }
    }
    at == bytes.len()
}

/// One axis of a stored `Position`. The serializer writes the three special
/// values as `INF`, `-INF` and `NaN`, and reads them back by name; the grammar
/// above covers every other text it writes.
fn axis_float(text: &str) -> Option<f32> {
    match text.trim() {
        "INF" => Some(f32::INFINITY),
        "-INF" => Some(f32::NEG_INFINITY),
        "NaN" => Some(f32::NAN),
        _ => parse_float(text),
    }
}

/// `Utils.HexStringToBytes(text, true)`.
///
/// The pinned library drops every character that is not a hex digit and then
/// reads `floor(n / 2)` pairs from the left, so it never throws and an odd or
/// non-hex input simply loses its tail. `tools/offlineim-oracle/README.md`
/// records the probe that established this: `"0x0a0b"` reads as `00 a0`, which
/// only the drop-then-pair rule produces. The `true` argument reverses nothing
/// observable here.
fn hex_bytes(text: &str) -> Vec<u8> {
    let values: Vec<u8> = text.bytes().filter_map(hex_digit).collect();
    // An odd number of digits loses its tail, as the pinned reader's does.
    values
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| pair[0] * 16 + pair[1])
        .collect()
}

/// The value of one hex digit, and `None` for every other byte.
fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// The upper-case digits `Utils.BytesToHexString` writes.
const HEX_UPPER: [u8; 16] = *b"0123456789ABCDEF";

/// `Utils.BytesToHexString(data, data.Length, null)`: upper-case hex, one space
/// between bytes, and an empty string for an empty bucket. The oracle recorded
/// `"0A 0B 0C"` for three bytes.
fn hex_string(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        out.push(char::from(HEX_UPPER[usize::from((byte >> 4) & 0x0f)]));
        out.push(char::from(HEX_UPPER[usize::from(byte & 0x0f)]));
    }
    out
}

/// `Vector3.ToString()`, the form `OfflineIMDataUtils` puts in the reply.
fn position_text(position: (f32, f32, f32)) -> String {
    format!(
        "<{}, {}, {}>",
        float_text(position.0),
        float_text(position.1),
        float_text(position.2)
    )
}

/// `Vector3.ToString()` spells the three special values with the infinity
/// symbol. The serializer's axis element spells them `INF`, `-INF` and `NaN`.
fn float_text(value: f32) -> String {
    if value.is_nan() {
        return String::from("NaN");
    }
    if value.is_infinite() {
        return String::from(if value.is_sign_negative() {
            "-\u{221e}"
        } else {
            "\u{221e}"
        });
    }
    number_text(value)
}

/// The `XmlSerializer` axis element of a stored `Position`.
fn axis_text(value: f32) -> String {
    if value.is_nan() {
        return String::from("NaN");
    }
    if value.is_infinite() {
        return String::from(if value.is_sign_negative() {
            "-INF"
        } else {
            "INF"
        });
    }
    number_text(value)
}

/// .NET's shortest round-trip `f32` in the invariant culture, which both
/// spellings share.
///
/// F notation holds while the decimal exponent is in `-4..=8`; outside it .NET
/// writes the digits, `E`, a sign and at least two exponent digits. Rust's
/// `Display` for `f32` is also the shortest round-trip and never uses E
/// notation, so it agrees on every value in the F range and the two forms are
/// built here from Rust's own digits.
fn number_text(value: f32) -> String {
    let expanded = format!("{:e}", value);
    // LowerExp always writes an exponent, so the split cannot fail; the fallback
    // keeps it total rather than relying on that.
    let (mantissa, digits) = expanded.split_once('e').unwrap_or(("", "0"));
    // An f32 exponent is within ±45, so `abs` cannot overflow.
    let exponent = digits.parse::<i32>().unwrap_or(0);
    if (-4..=8).contains(&exponent) {
        return format!("{value}");
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}E{sign}{:02}", exponent.abs())
}

/// What the pinned `XmlSerializer` refuses to write. Its writer throws on a
/// character XML 1.0 does not allow, the connector catches that and answers its
/// failure result, and nothing reaches the store.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EncodeFailure {
    /// A character outside the XML 1.0 `Char` production.
    #[error("the message text holds a character XML does not allow")]
    Character,
}

/// The root the pinned writer opens every stored message with. It declares both
/// prefixes on every document, whether or not a member needs them.
const ROOT_OPEN: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>",
    "<GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"",
    " xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">",
);

/// `XmlSerializer(typeof(GridInstantMessage))` with
/// `XmlWriterSettings { Encoding = Util.UTF8NoBomEncoding }`: one line, the
/// declaration naming utf-8, the two prefix declarations the class does not use,
/// and one element per public field in declaration order. An element whose text
/// is empty comes out self-closing.
pub fn encode(message: &StoredMessage) -> Result<String, EncodeFailure> {
    let mut out = String::from(ROOT_OPEN);
    push_element(&mut out, "fromAgentID", &message.from_agent_id.to_string())?;
    push_element(&mut out, "fromAgentName", &message.from_agent_name)?;
    push_element(&mut out, "toAgentID", &message.to_agent_id.to_string())?;
    push_element(&mut out, "dialog", &message.dialog.to_string())?;
    push_element(&mut out, "fromGroup", &message.from_group.to_string())?;
    push_element(&mut out, "message", &message.message)?;
    push_element(&mut out, "imSessionID", &message.im_session_id.to_string())?;
    push_element(&mut out, "offline", &message.offline.to_string())?;
    push_position(&mut out, message.position)?;
    push_element(
        &mut out,
        "binaryBucket",
        &STANDARD.encode(&message.binary_bucket),
    )?;
    push_element(
        &mut out,
        "ParentEstateID",
        &message.parent_estate_id.to_string(),
    )?;
    push_element(&mut out, "RegionID", &message.region_id.to_string())?;
    push_element(&mut out, "timestamp", &message.timestamp.to_string())?;
    out.push_str("</GridInstantMessage>");
    Ok(out)
}

fn push_element(out: &mut String, name: &str, text: &str) -> Result<(), EncodeFailure> {
    if text.is_empty() {
        out.push('<');
        out.push_str(name);
        // The space before the slash is what the pinned writer leaves.
        out.push_str(" />");
        return Ok(());
    }
    out.push('<');
    out.push_str(name);
    out.push('>');
    push_escaped(out, text)?;
    out.push_str("</");
    out.push_str(name);
    out.push('>');
    Ok(())
}

fn push_position(out: &mut String, position: (f32, f32, f32)) -> Result<(), EncodeFailure> {
    out.push_str("<Position>");
    for (name, value) in [("X", position.0), ("Y", position.1), ("Z", position.2)] {
        push_element(out, name, &axis_text(value))?;
    }
    out.push_str("</Position>");
    Ok(())
}

/// What the pinned writer does to character data: `&`, `<` and `>` become
/// entities, `"` and `'` stay as they are, a carriage return or a CRLF pair
/// becomes one line feed, and a character XML 1.0 does not allow throws. Tab,
/// line feed, DEL and every printable character pass through as themselves.
fn push_escaped(out: &mut String, text: &str) -> Result<(), EncodeFailure> {
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => {
                if characters.peek() == Some(&'\n') {
                    characters.next();
                }
                out.push('\n');
            }
            _ if forbidden(character) => return Err(EncodeFailure::Character),
            _ => out.push(character),
        }
    }
    Ok(())
}

/// Outside the XML 1.0 `Char` production. The probe behind this range: NUL, BEL,
/// BS, VT, FF, US, ESC, U+FFFE and U+FFFF all throw in the pinned writer, while
/// tab, LF, CR, DEL and U+0080 do not.
fn forbidden(character: char) -> bool {
    matches!(
        character,
        '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'
    )
}

/// What the pinned `XmlSerializer.Deserialize` refuses on a stored row.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DecodeFailure {
    /// Not XML 1.0, or a doctype, which the serializer does not read.
    #[error("the stored message is not XML")]
    Document,
    /// The root element is not `GridInstantMessage`.
    #[error("the stored message root is not GridInstantMessage")]
    Root,
    /// Nesting past `ferroan_http::MAX_XML_DEPTH`.
    #[error("the stored message is nested too deeply")]
    Depth,
    /// A field's text is not the type that field holds.
    #[error("the stored {0} is not a value this field holds")]
    Field(&'static str),
}

/// The thirteen fields, in the order `GridInstantMessage` declares them.
const FIELDS: [&str; 13] = [
    "fromAgentID",
    "fromAgentName",
    "toAgentID",
    "dialog",
    "fromGroup",
    "message",
    "imSessionID",
    "offline",
    "Position",
    "binaryBucket",
    "ParentEstateID",
    "RegionID",
    "timestamp",
];

const POSITION_AXES: [&str; 3] = ["X", "Y", "Z"];

/// The one field that is not a scalar: [`FIELDS`][POSITION].
const POSITION: usize = 8;

/// What the element now open is being read as.
#[derive(Clone, Copy)]
enum Reading {
    /// The `GridInstantMessage` root.
    Root,
    /// A scalar field, whose text becomes the value.
    Scalar(usize),
    /// The `Position` element, whose children are the three axes.
    Position,
    /// One axis of an open `Position`.
    Axis(usize),
    /// An element the serializer does not read. Its subtree is skipped whole.
    Skipped,
}

/// `XmlSerializer(typeof(GridInstantMessage)).Deserialize`.
///
/// An element the class has no member for is skipped with its whole subtree, and
/// a member written twice is read once, so the first value is the one that
/// stands. A row longer than [`MESSAGE_BYTE_CAP`] is refused before any of it is
/// decoded. A child element inside a scalar field is refused: the pinned
/// serializer's reader throws on one, and the handler answers its failure result
/// either way.
pub fn decode(text: &str) -> Result<StoredMessage, DecodeFailure> {
    use ::xml::common::XmlVersion;
    use ::xml::reader::{ParserConfig, XmlEvent};
    use ferroan_http::MAX_XML_DEPTH;

    if text.len() > MESSAGE_BYTE_CAP {
        ferroan_diag::refuse(
            ferroan_diag::OFFLINEIM_MESSAGE_BYTES,
            ferroan_diag::Kind::Hard,
            MESSAGE_BYTE_CAP as u64,
            text.len() as u64,
            "offlineim",
        );
        return Err(DecodeFailure::Document);
    }

    let reader = ParserConfig::new()
        .allow_multiple_root_elements(false)
        .ignore_comments(false)
        .coalesce_characters(false)
        .create_reader(text.as_bytes());

    let mut message = StoredMessage::default();
    // One entry per open element, innermost last, so its length is the depth.
    let mut open: Vec<Reading> = Vec::new();
    // Which members have been read, so a second occurrence is skipped.
    let mut seen = [false; FIELDS.len()];
    let mut current = String::new();

    for event in reader {
        match event.map_err(|_| DecodeFailure::Document)? {
            XmlEvent::StartDocument { version, .. } if version != XmlVersion::Version10 => {
                return Err(DecodeFailure::Document);
            }
            XmlEvent::Doctype { .. } => return Err(DecodeFailure::Document),
            XmlEvent::StartElement { name, .. } => {
                current.clear();
                let reading = match open.last() {
                    None => {
                        if name.namespace.is_some() || name.local_name != "GridInstantMessage" {
                            return Err(DecodeFailure::Root);
                        }
                        Reading::Root
                    }
                    Some(Reading::Skipped) => Reading::Skipped,
                    Some(Reading::Position) => match POSITION_AXES
                        .iter()
                        .position(|axis| *axis == name.local_name)
                    {
                        Some(index) => Reading::Axis(index),
                        None => Reading::Skipped,
                    },
                    Some(Reading::Root) => {
                        match FIELDS.iter().position(|key| *key == name.local_name) {
                            Some(index) if !seen[index] => {
                                seen[index] = true;
                                if index == POSITION {
                                    Reading::Position
                                } else {
                                    Reading::Scalar(index)
                                }
                            }
                            // An element the class has no member for, or a member
                            // already read: both are skipped with their subtree.
                            _ => Reading::Skipped,
                        }
                    }
                    // A child inside an element that holds text. The pinned
                    // serializer's reader throws on one.
                    Some(Reading::Scalar(index)) => {
                        return Err(DecodeFailure::Field(FIELDS[*index]));
                    }
                    Some(Reading::Axis(_)) => return Err(DecodeFailure::Field("Position")),
                };
                if open.len() + 1 > MAX_XML_DEPTH {
                    ferroan_diag::refuse(
                        ferroan_diag::HTTP_XML_DEPTH,
                        ferroan_diag::Kind::Hard,
                        MAX_XML_DEPTH as u64,
                        (open.len() + 1) as u64,
                        "offlineim",
                    );
                    return Err(DecodeFailure::Depth);
                }
                open.push(reading);
            }
            XmlEvent::EndElement { .. } => match open.pop() {
                Some(Reading::Scalar(index)) => assign(index, &current, &mut message)?,
                Some(Reading::Axis(index)) => {
                    let value = axis_float(&current).ok_or(DecodeFailure::Field("Position"))?;
                    match index {
                        0 => message.position.0 = value,
                        1 => message.position.1 = value,
                        _ => message.position.2 = value,
                    }
                }
                _ => {}
            },
            XmlEvent::CData(value) | XmlEvent::Characters(value) | XmlEvent::Whitespace(value) => {
                if matches!(
                    open.last(),
                    Some(Reading::Scalar(_)) | Some(Reading::Axis(_))
                ) {
                    current.push_str(&value);
                }
            }
            _ => {}
        }
    }

    if !open.is_empty() {
        return Err(DecodeFailure::Document);
    }
    Ok(message)
}

fn assign(index: usize, text: &str, message: &mut StoredMessage) -> Result<(), DecodeFailure> {
    let name = FIELDS[index];
    let fail = || DecodeFailure::Field(name);
    match index {
        0 => message.from_agent_id = parse_guid(text).ok_or_else(fail)?,
        1 => message.from_agent_name = text.to_string(),
        2 => message.to_agent_id = parse_guid(text).ok_or_else(fail)?,
        3 => message.dialog = parse_byte(text).map_err(|_| fail())?,
        4 => message.from_group = parse_bool(text).map_err(|_| fail())?,
        5 => message.message = text.to_string(),
        6 => message.im_session_id = parse_guid(text).ok_or_else(fail)?,
        7 => message.offline = parse_byte(text).map_err(|_| fail())?,
        // Position is read axis by axis at depth three.
        8 => {}
        9 => {
            let cleaned: Vec<u8> = text
                .bytes()
                .filter(|byte| !byte.is_ascii_whitespace())
                .collect();
            message.binary_bucket = STANDARD
                .decode(&cleaned)
                .map_err(|_| DecodeFailure::Field("binaryBucket"))?;
        }
        10 => message.parent_estate_id = parse_u32(text).map_err(|_| fail())?,
        11 => message.region_id = parse_guid(text).ok_or_else(fail)?,
        12 => message.timestamp = parse_u32(text).map_err(|_| fail())?,
        _ => return Err(fail()),
    }
    Ok(())
}
