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

/// The largest stored `Message` text this service writes and reads back.
///
/// A `STORE` body is already bounded by `ferroan_http::MAX_QUERY_BYTES` (1 MiB),
/// and a raw `&` cannot reach a value because the parser splits on `&` before it
/// decodes, so the widest growth one raw body byte makes is `<` to `&lt;`, four
/// times, plus the envelope the writer opens and closes the document with and
/// the base64 of the bucket. Measured, the widest body the HTTP layer admits
/// writes 4,194,477 bytes — 173 bytes past four times the request bound, which
/// is what this cap was before the measurement — so the cap is five times it:
/// a request the HTTP layer admits is a row this service stores and reads back,
/// and `store_message` refuses a document the writer would produce past the cap
/// rather than write one every later read would refuse. A row longer than that
/// was not written by this service and is refused before it is decoded or copied
/// into a reply.
pub(crate) const MESSAGE_BYTE_CAP: usize = 5 * ferroan_http::MAX_QUERY_BYTES;

/// One `GridInstantMessage`, as `OfflineIMDataUtils` builds it from a form or
/// as the stored XML holds it. The region's Hypergrid arrival fetch
/// (`hg_arrival.rs`) decodes a `METHOD=GET` reply's message maps with
/// [`from_fields`](Self::from_fields), the same pinned grammar the store's
/// own writer and reader run.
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
    /// `byte.Parse` or `UInt32.Parse` threw. A `FormatException` and an
    /// `OverflowException` are one refusal here: the handler's catch answers
    /// both with the same failure result, so the two are not told apart.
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

impl std::error::Error for ParseFailure {}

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
            message.binary_bucket = hex_bytes(&text);
        }
        if let Some(text) = string_field(fields, "Dialog") {
            message.dialog = parse_byte(&text)?;
        }
        if let Some(text) = string_field(fields, "FromAgentID") {
            message.from_agent_id = parse_guid(&text).ok_or(ParseFailure::Guid)?;
        }
        if let Some(text) = string_field(fields, "FromAgentName") {
            message.from_agent_name = text;
        }
        if let Some(text) = string_field(fields, "FromGroup") {
            message.from_group = parse_bool(&text)?;
        }
        if let Some(text) = string_field(fields, "SessionID") {
            message.im_session_id = parse_guid(&text).ok_or(ParseFailure::Guid)?;
        }
        if let Some(text) = string_field(fields, "Message") {
            message.message = text;
        }
        if let Some(text) = string_field(fields, "Offline") {
            message.offline = parse_byte(&text)?;
        }
        if let Some(text) = string_field(fields, "EstateID") {
            message.parent_estate_id = parse_u32(&text)?;
        }
        if let Some(text) = string_field(fields, "Position") {
            message.position = parse_position(&text).ok_or(ParseFailure::Position)?;
        }
        if let Some(text) = string_field(fields, "RegionID") {
            message.region_id = parse_guid(&text).ok_or(ParseFailure::Guid)?;
        }
        if let Some(text) = string_field(fields, "Timestamp") {
            message.timestamp = parse_u32(&text)?;
        }
        if let Some(text) = string_field(fields, "ToAgentID") {
            message.to_agent_id = parse_guid(&text).ok_or(ParseFailure::Guid)?;
        }
        Ok(message)
    }

    /// `OfflineIMDataUtils.GridInstantMessage(GridInstantMessage)`
    /// (`IOfflineIMService.cs` 100-119 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), the thirteen strings the
    /// pin writes twice: into the `METHOD=GET` reply a `GetMessages` answers
    /// (`ServerUtils.BuildQueryString` never sees this one, it is the handler's
    /// `RESULT` map) and into the request body a region's `STORE` posts
    /// (`OfflineIMServiceRemoteConnector.cs` 123, Q869). One writer serves both
    /// because the pin has one: the same call builds the dictionary either way,
    /// and `MakeRequest` 164 adds `METHOD` afterwards, so the region's client
    /// appends it to what this answers rather than writing a fourteenth field.
    ///
    /// The order is the pin's insertion order and `FieldMap` is an `IndexMap`,
    /// so a caller that posts these as a form puts them on the wire in that
    /// order and `fixtures/instant-message`'s recorded `STORE` body agrees with
    /// it byte for byte.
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
        // C#'s `bool.ToString()`, which the reply carries in title case. The
        // stored document's `<fromGroup>` is the serializer's own, which is the
        // lexical `false`; `fixtures/offlineim/service.json` records both.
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

fn string_field(fields: &FieldMap, key: &str) -> Option<String> {
    match fields.get(key) {
        Some(Field::Str(text)) => Some(text.clone()),
        Some(Field::Uuid(text)) => Some(text.clone()),
        // `otmp is string` is false for the `List<string>` a `name[]` term
        // produces, so the field keeps its default.
        _ => None,
    }
}

/// `new Guid(string)`, which the STORE form runs on `FromAgentID`, `ToAgentID`,
/// `SessionID` and `RegionID`: the D, N, B and P forms, each with optional
/// leading and trailing white space, and nothing else. Rust's parser also takes
/// the URN form, which `Guid` refuses, so a colon is refused here first.
/// `fixtures/offlineim/parsers.json` records the pinned verdict for each form.
fn parse_guid(text: &str) -> Option<Uuid> {
    let trimmed = text.trim();
    let body = trimmed
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(trimmed);
    if body.contains(':') {
        return None;
    }
    Uuid::parse_str(body).ok()
}

/// The pin's white space for the integer parsers: the five ASCII controls
/// U+0009 through U+000D and space, and nothing else — the six characters
/// `inventory`'s `PIN_WHITE` states for `int.TryParse`. `str::trim` takes
/// every Unicode white space, which the pinned `byte.Parse` and `UInt32.Parse`
/// refuse — the probe in `docs/found/Q28c.md` recorded that for
/// `int.TryParse`, and the `byte` and `uint32` groups of
/// `fixtures/offlineim/parsers.json` record it again for these two parsers.
const PIN_WHITE: &[char] = &['\t', '\n', '\x0B', '\x0C', '\r', ' '];

/// The number parsers' padding — the two integers and the two floats — in
/// the runtime's order: leading white, then a
/// trailing NUL block, then trailing white. The accepted tails are white then
/// NUL in any count — `"5 \0"` and `"5\0\0"` parse to 5 — while a NUL before
/// white refuses the whole parse — `"5\0 "` answers a `FormatException` — and a
/// leading or interior NUL is never skipped. `inventory`'s `parsed` states the
/// same rule for `int.TryParse`
/// (`crates/ferroan-services/src/inventory/pgsql.rs`); the thirty-eight padding
/// cases this round's recording adds include every shape the two rules must
/// agree on, and `numbers_match_the_pin` replays all sixty. The position and
/// axis recordings state the same rule for the float parsers: `Vector3.Parse`
/// refuses the Unicode white space `str::trim` takes, takes a trailing NUL and
/// refuses a NUL before white exactly as `byte.Parse` does, and the
/// serializer's axis read agrees case for case; thirteen position cases and
/// eight axis cases record it, and `position_matches_the_pin` and
/// `axis_text_matches_the_pin` replay them.
fn number_trim(text: &str) -> &str {
    text.trim_start_matches(PIN_WHITE)
        .trim_end_matches('\0')
        .trim_end_matches(PIN_WHITE)
}

fn parse_byte(text: &str) -> Result<u8, ParseFailure> {
    // `byte.Parse` allows the pin's white space and a sign; the padding rule is
    // `number_trim`'s, recorded case by case in `parsers.json`.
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
    // `UInt32.Parse` takes a sign and the pin's white space like `byte.Parse`,
    // and a `-0` is zero. Every other negative number is an `OverflowException`
    // there and a `FormatException` here is the same refusal: the handler's
    // catch answers both with the failure result.
    let text = number_trim(text);
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let value: u32 = digits.parse().map_err(|_| ParseFailure::Number)?;
    if negative && value != 0 {
        return Err(ParseFailure::Number);
    }
    Ok(value)
}

/// `bool.Parse`: the two words in any case, with optional surrounding padding.
/// `1` and `0` are not booleans on the pinned runtime, so they are refused here
/// as they are there.
///
/// The padding is not what `str::trim` takes. The pinned runtime trims NUL as
/// well as Unicode white space and nothing beyond the two: `U+0000` on either
/// side and `U+0000` twice are padding, while `U+0001`, `U+0008` and `U+001F`
/// are not — so the rule is neither Unicode white space nor every character at
/// or below `U+0020`. `fixtures/offlineim/parsers.json` `bool` records the
/// fifteen padding cases and `boolean_matches_the_pin` replays them. The two
/// integer parsers above take their padding from `number_trim`, the rule
/// `parsers.json`'s `byte` and `uint32` groups record for them: leading white,
/// a trailing NUL block, then trailing white.
fn parse_bool(text: &str) -> Result<bool, ParseFailure> {
    let trimmed = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if trimmed.eq_ignore_ascii_case("true") {
        return Ok(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return Ok(false);
    }
    Err(ParseFailure::Bool)
}

/// `Vector3.Parse` (`Vector3.cs` 858–914 at libopenmetaverse `a3596616c1`, the
/// OpenMetaverse build Tranquillity ships). The scan walks the text for `,`,
/// `<`, `>` and ` `, and hands three slices to `float.TryParse` with
/// `NumberStyles.Float` and the en-US culture.
///
/// The walk is over `char`s, where .NET walks UTF-16 code units. Every index
/// this algorithm uses is 0, the position just after an ASCII separator, or the
/// length of the text, and no separator can fall inside a surrogate pair, so a
/// pair adds the same one to a token index and to the length and the two walks
/// reach the same verdict. `fixtures/offlineim/parsers.json` records the pinned
/// verdict for each of the thirty-four positions the port claims.
fn parse_position(text: &str) -> Option<(f32, f32, f32)> {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if len < 5 {
        return None;
    }
    // The first `,` or `<`. With neither, `comma` ends at the length and the
    // first check below refuses.
    let mut comma = 0usize;
    let found = loop {
        let character = chars[comma];
        if character == ',' || character == '<' {
            break character;
        }
        comma += 1;
        if comma >= len {
            break chars[len - 1];
        }
    };
    let mut start = 0usize;
    if found == '<' {
        comma += 1;
        start = comma;
        comma = scan_to(&chars, comma, len, &[',']);
    }
    if comma > len - 3 {
        return None;
    }
    let x = parse_float(&token(&chars, start, comma)?)?;
    comma += 1;
    start = comma;
    comma = scan_to(&chars, comma, len, &[',']);
    if comma > len - 1 {
        return None;
    }
    let y = parse_float(&token(&chars, start, comma)?)?;
    comma += 1;
    start = comma;
    // The third component has no length check of its own: the scan stops at a
    // space or at `>`, and the end of the text ends the token either way.
    comma = scan_to(&chars, comma, len, &[' ', '>']);
    let z = parse_float(&token(&chars, start, comma)?)?;
    Some((x, y, z))
}

/// `while (++comma < sp.Length) { if (stops.contains(sp[comma])) break; }`,
/// which ends at the length when no stop follows.
fn scan_to(chars: &[char], mut comma: usize, len: usize, stops: &[char]) -> usize {
    loop {
        comma += 1;
        if comma >= len {
            return len;
        }
        if stops.contains(&chars[comma]) {
            return comma;
        }
    }
}

/// One `sp[start..comma]` slice. The checks above keep `comma` inside the text;
/// a range that is still outside it, or runs backwards, is a bug in this port,
/// and the safe direction is the refusal the pinned parser would give.
fn token(chars: &[char], start: usize, comma: usize) -> Option<String> {
    if start > comma || comma > chars.len() {
        return None;
    }
    Some(chars[start..comma].iter().collect())
}

/// `float.TryParse(token, NumberStyles.Float, Utils.EnUsCulture)`. The style
/// allows leading and trailing white space, one leading sign, a decimal point
/// and an exponent, and nothing else: no thousands separator, no parentheses and
/// no hex. A Rust float parse takes the same grammar plus an infinity, which the
/// pinned runtime does not: `fixtures/offlineim/parsers.json` records
/// `Infinity,0,0` as a `FormatException`, so both spellings are refused here.
/// `NaN` is one both take.
fn parse_float(token: &str) -> Option<f32> {
    let trimmed = number_trim(token);
    if trimmed.is_empty() {
        return None;
    }
    let unsigned = trimmed.trim_start_matches(['+', '-']);
    if unsigned.eq_ignore_ascii_case("inf") || unsigned.eq_ignore_ascii_case("infinity") {
        return None;
    }
    trimmed.parse().ok()
}

/// One `<X>` text as `XmlSerializer` reads it into `Position`, which is not
/// [`parse_float`]'s grammar: the serializer takes the two infinities that
/// `Vector3.Parse` refuses, and it takes its three special values in spellings
/// [`parse_float`] would not. A C# region writes the short forms the XML Schema
/// lexical space names — `INF`, `-INF` and `NaN`, which is what
/// `fixtures/offlineim/parsers.json` records the serializer emitting for the
/// three — and the same fixture records what it reads back:
///
/// * the short form with no plus sign and in no other casing, so `INF` and
///   `-INF` are read and `+INF` and `inf` are refused;
/// * the long form and `NaN` with an optional sign and in any casing, so
///   `Infinity`, `-Infinity`, `+Infinity`, `NaN`, `-NaN`, `NAN` and `nan` are
///   read. The fixture proves the three `NaN` casings and the three signed
///   `Infinity` spellings; the long form is read as loosely as `NaN` is;
/// * an overflow, which saturates to an infinity as `1e40` does here;
/// * and nothing else, so `0x1` and the empty text an absent axis leaves are
///   refused.
///
/// A Rust float parse takes every casing of all three words and a plus on the
/// short form, so a token that is none of the readings above and still looks
/// like one of them is refused here rather than left to it.
fn parse_axis(token: &str) -> Option<f32> {
    let trimmed = number_trim(token);
    if trimmed.is_empty() {
        return None;
    }
    match trimmed {
        "INF" => return Some(f32::INFINITY),
        "-INF" => return Some(f32::NEG_INFINITY),
        _ => {}
    }
    let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    if unsigned.eq_ignore_ascii_case("infinity") {
        return Some(if trimmed.starts_with('-') {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        });
    }
    if unsigned.eq_ignore_ascii_case("nan") {
        return Some(f32::NAN);
    }
    if unsigned.eq_ignore_ascii_case("inf") {
        return None;
    }
    trimmed.parse().ok()
}

/// `Utils.HexStringToBytes(text, true)`: keep the hex digits, pair them, and
/// drop a trailing odd digit. Every other character is skipped, so white space,
/// `x`, `z` and a sign all disappear and no text is an error.
/// `fixtures/offlineim/parsers.json` records the pinned result for each rule:
/// `abc` is `AB`, `zz` is empty, and `0x0a0b0c` is `00A0B0`.
fn hex_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 2 + 1);
    let mut high: Option<u32> = None;
    for byte in text.bytes() {
        let Some(digit) = (byte as char).to_digit(16) else {
            continue;
        };
        match high {
            Some(previous) => {
                out.push((previous * 16 + digit) as u8);
                high = None;
            }
            None => high = Some(digit),
        }
    }
    out
}

/// `Utils.BytesToHexString(data, data.Length, null)`, which
/// `OfflineIMDataUtils.GridInstantMessage(GridInstantMessage)` puts in the
/// `BinaryBucket` key of a `METHOD=GET` reply: upper-case pairs separated by one
/// space, no trailing space, and an empty string for an empty bucket. This is
/// neither the text `Utils.HexStringToBytes` reads above nor the base64 the
/// stored document carries, and the shipped OpenMetaverse is a NuGet package, so
/// `fixtures/offlineim/parsers.json` records the text for eight byte arrays.
fn hex_string(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        for shift in [4_u32, 0] {
            let digit = u32::from(byte >> shift) & 0x0f;
            let letter = char::from_digit(digit, 16).unwrap_or('0');
            out.push(letter.to_ascii_uppercase());
        }
    }
    out
}

/// `Vector3.ToString()` (`Vector3.cs` 1466–1477), the form
/// `OfflineIMDataUtils.GridInstantMessage(GridInstantMessage)` puts in the
/// `Position` key of the reply: `<x, y, z>`, each coordinate in the en-US
/// general format. `crate::griduser::format_f32` spells that format and
/// `fixtures/griduser/float-text.txt` records it against 7,450,000 C# values.
///
/// Public beside `decode` for the hypergrid groups replay, which reads back the
/// invitation's stored message and compares its thirteen fields against
/// `fixtures/groups/hg-groups.json` (`HgGroupsCases.cs` `Messages` writes the
/// same `Position.ToString()` under a different key name); a second spelling of
/// this text in the test could then disagree with the reply's own.
pub fn position_text(position: (f32, f32, f32)) -> String {
    format!(
        "<{}, {}, {}>",
        crate::griduser::format_f32(position.0),
        crate::griduser::format_f32(position.1),
        crate::griduser::format_f32(position.2)
    )
}

/// The text `XmlSerializer` writes for one `Position` axis, which is not the
/// text `Vector3.ToString()` writes: the serializer spells an infinity `INF`,
/// where the en-US general format spells it U+221E. `fixtures/offlineim/
/// parsers.json` records the serializer's text for each probed position.
fn float_text(value: f32) -> String {
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-INF"
        } else {
            "INF"
        }
        .to_owned();
    }
    crate::griduser::format_f32(value)
}

/// What the pinned serializer refuses to write. `XmlWriterSettings` leaves
/// `CheckCharacters` at its default of true, so the writer throws an
/// `ArgumentException` on a character XML 1.0 does not allow and
/// `XmlSerializer.Serialize` rethrows it as an `InvalidOperationException`; the
/// handler's outer `catch (Exception e)` answers its failure result either way,
/// and nothing reaches the store.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum EncodeFailure {
    /// A character outside the XML 1.0 `Char` production.
    #[error("the text holds a character XML does not allow")]
    Character,
}

/// `XmlSerializer(typeof(GridInstantMessage))` with
/// `XmlWriterSettings { Encoding = Util.UTF8NoBomEncoding }`: one line, the
/// declaration naming utf-8, the two namespace declarations the pinned writer
/// puts on the root, and one element per public field in declaration order. An
/// element whose text is empty is written `<name />`, which is how `XmlWriter`
/// writes an empty `WriteString`, an empty `WriteBase64` and an empty `byte[]`.
///
/// `fixtures/offlineim/service.json` records the whole document for a stored
/// message, and `fixtures/offlineim/parsers.json` records the `<Position>` text
/// the same serializer writes for each probed position. A text the writer
/// refuses is an [`EncodeFailure::Character`], which no fixture records: the
/// recorded steps carry no character outside the production below.
pub(crate) fn encode(message: &StoredMessage) -> Result<String, EncodeFailure> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
         xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">",
    );
    push_text(&mut out, "fromAgentID", &message.from_agent_id.to_string())?;
    push_text(&mut out, "fromAgentName", &message.from_agent_name)?;
    push_text(&mut out, "toAgentID", &message.to_agent_id.to_string())?;
    push_text(&mut out, "dialog", &message.dialog.to_string())?;
    push_text(
        &mut out,
        "fromGroup",
        if message.from_group { "true" } else { "false" },
    )?;
    push_text(&mut out, "message", &message.message)?;
    push_text(&mut out, "imSessionID", &message.im_session_id.to_string())?;
    push_text(&mut out, "offline", &message.offline.to_string())?;
    push_position(&mut out, message.position)?;
    let mut bucket = String::new();
    if !message.binary_bucket.is_empty() {
        bucket = STANDARD.encode(&message.binary_bucket);
    }
    push_text(&mut out, "binaryBucket", &bucket)?;
    push_text(
        &mut out,
        "ParentEstateID",
        &message.parent_estate_id.to_string(),
    )?;
    push_text(&mut out, "RegionID", &message.region_id.to_string())?;
    push_text(&mut out, "timestamp", &message.timestamp.to_string())?;
    out.push_str("</GridInstantMessage>");
    Ok(out)
}

fn push_position(out: &mut String, position: (f32, f32, f32)) -> Result<(), EncodeFailure> {
    out.push_str("<Position>");
    for (name, value) in [("X", position.0), ("Y", position.1), ("Z", position.2)] {
        push_text(out, name, &float_text(value))?;
    }
    out.push_str("</Position>");
    Ok(())
}

/// `XmlWriter`'s text element: `<name />` when the text is empty, and the three
/// characters XML requires escaped otherwise. `"` and `'` are not escaped in
/// text, which the recorded document shows.
fn push_text(out: &mut String, name: &str, text: &str) -> Result<(), EncodeFailure> {
    out.push('<');
    out.push_str(name);
    if text.is_empty() {
        out.push_str(" />");
        return Ok(());
    }
    out.push('>');
    push_escaped(out, text)?;
    out.push_str("</");
    out.push_str(name);
    out.push('>');
    Ok(())
}

/// What the pinned writer does to character data: `&`, `<` and `>` become
/// entities, a line end becomes one line feed, and a character XML 1.0 does not
/// allow throws. Tab, DEL and every printable character pass through as
/// themselves.
fn push_escaped(out: &mut String, text: &str) -> Result<(), EncodeFailure> {
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // The writer normalizes a line end rather than escaping it: a lone
            // CR and a CRLF pair each come out as one LF, so `&#13;` never
            // appears in a document this service writes. Measured through both
            // `WriteElementString` and `XmlSerializer.Serialize`, the call the
            // pin makes; the recorded steps carry only `%0A` and `%09`.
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

/// Outside the XML 1.0 `Char` production, `#x9 | #xA | #xD | [#x20-#xD7FF] |
/// [#xE000-#xFFFD] | [#x10000-#x10FFFF]`. A Rust `char` holds no surrogate, so
/// the ranges below are the whole of what is left out. Measured with the writer
/// the pin uses, through both calls above: U+0000, U+0001, U+0007, U+0008,
/// U+000B, U+000C, U+000E, U+001F, U+FFFE and U+FFFF throw, while U+0009,
/// U+007F, U+0080, U+0085, U+2028, U+D7FF, U+E000 and U+FFFD are written.
fn forbidden(character: char) -> bool {
    matches!(
        character,
        '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'
    )
}

/// What the pinned `XmlSerializer.Deserialize` refuses on a stored row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeFailure {
    /// Not XML 1.0, or a doctype, which the serializer does not read.
    Document,
    /// The root element is not `GridInstantMessage`.
    Root,
    /// Nesting past `ferroan_http::MAX_XML_DEPTH`.
    Depth,
    /// A field's text is not the type that field holds.
    Field(&'static str),
}

impl std::error::Error for DecodeFailure {}

impl std::fmt::Display for DecodeFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Document => formatter.write_str("the stored message is not XML"),
            Self::Root => formatter.write_str("the stored message root is not GridInstantMessage"),
            Self::Depth => formatter.write_str("the stored message is nested too deeply"),
            Self::Field(name) => {
                write!(
                    formatter,
                    "the stored {name} is not a value this field holds"
                )
            }
        }
    }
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

/// The element depth after one end tag closes it.
///
/// `decode` counts `depth` from the events the reader hands it and decrements it
/// on every `EndElement`. The reader keeps its own element stack and refuses a
/// closing tag it cannot match, so on every document `xml` 1.4.0 parses this
/// never sees a zero: measured over fourteen unmatched-end shapes — a second
/// root close, a close tag after the root closed, a leading close tag, a mismatched
/// inner close, an unclosed root and a close tag inside an open `Position` — each
/// was refused with a `Syntax` error before any `EndElement` arrived. That is an
/// invariant of a third-party crate, and this module states no part of it.
///
/// The checked subtraction is what makes the invariant this module's own: a
/// reader that ever handed an end tag with no open element to close is refused
/// as a document here — the same verdict the pinned `Deserialize` gives one —
/// instead of wrapping `depth` to `usize::MAX` in a release build, where every
/// later `depth >= open` skip test and `depth == 2`/`depth == 3` arm would
/// answer against a garbage counter for the rest of the loop.
fn close_depth(depth: usize) -> Result<usize, DecodeFailure> {
    depth.checked_sub(1).ok_or(DecodeFailure::Document)
}

/// `XmlSerializer(typeof(GridInstantMessage)).Deserialize`.
///
/// At depth two the first unqualified occurrence of each field is the one read
/// and an unknown or repeated subtree is skipped as complete XML, the rule
/// `auth/authorize.rs` states for Pin8's authorization request. A row longer
/// than [`MESSAGE_BYTE_CAP`] is refused before any of it is decoded.
///
/// The serializer reads one occurrence of each member and skips a repeated
/// element with its whole subtree rather than letting it overwrite what the
/// first arrived with: at depth two the first unqualified occurrence of a field
/// is the one read, and at depth three the first occurrence of an axis is the
/// one that lands. A row longer than [`MESSAGE_BYTE_CAP`] is refused before any
/// of it is decoded.
///
/// Both halves are recorded, and the second was the wrong way round until the
/// recording was widened. `fixtures/offlineim/parsers.json` `nested` holds
/// sixteen documents: the doubled ones read `<message>first</message>` over
/// `<message>second</message>` as `first`, and
/// `<Position><X>1</X><X>2</X><Y>0</Y><Z>0</Z></Position>` as `<1, 0, 0>`; the
/// last two are the namespaced pair, skipped with their subtrees as elements
/// the serializer has no member for.
/// The depth three arm below used to assign every axis it met, so a doubled
/// `<X>` landed on the second; the depth two rule was carried over from
/// `auth/authorize.rs`, which states it for Pin8's authorization request and
/// whose own recording holds no doubled field either.
/// Public because [`StoredMessage`] and [`ParseFailure`] already are: the
/// hypergrid groups replay reads back what an invitation stored and compares
/// the fields, and the only thing a store hands it is the `Message` text
/// (Q37f1). The service's own read path is [`crate::offlineim::OfflineImHttp`]'s.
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
    let mut seen = [false; FIELDS.len()];
    // The three axes of an open `Position`, already read. Scoped to the document
    // like `seen` above, which is enough: a second `<Position>` is skipped at
    // depth two with its whole subtree, so it never reaches this table again.
    let mut seen_axis = [false; POSITION_AXES.len()];
    let mut depth = 0usize;
    // The field whose text is being collected, at depth two.
    let mut field = None;
    // Whether the open depth two field is `Position`, whose three axes are the
    // only depth three elements the serializer reads.
    let mut axes = false;
    // The axis of an open `Position`, at depth three.
    let mut axis = None;
    // Depth of an unknown or repeated subtree being skipped.
    let mut skip = None;
    let mut current = String::new();

    for event in reader {
        match event.map_err(|_| DecodeFailure::Document)? {
            XmlEvent::StartDocument { version, .. } if version != XmlVersion::Version10 => {
                return Err(DecodeFailure::Document);
            }
            XmlEvent::Doctype { .. } => return Err(DecodeFailure::Document),
            XmlEvent::StartElement { name, .. } => {
                if let Some(open) = skip
                    && depth >= open
                {
                    depth += 1;
                    continue;
                }
                depth += 1;
                if depth > MAX_XML_DEPTH {
                    ferroan_diag::refuse(
                        ferroan_diag::HTTP_XML_DEPTH,
                        ferroan_diag::Kind::Hard,
                        MAX_XML_DEPTH as u64,
                        depth as u64,
                        "offlineim",
                    );
                    return Err(DecodeFailure::Depth);
                }
                match depth {
                    1 => {
                        if name.namespace.is_some() || name.local_name != "GridInstantMessage" {
                            return Err(DecodeFailure::Root);
                        }
                    }
                    2 => {
                        field = None;
                        axis = None;
                        axes = false;
                        current.clear();
                        match FIELDS.iter().position(|key| *key == name.local_name) {
                            // The namespace check is what makes this arm the
                            // "first *unqualified* occurrence" the doc above
                            // states: the serializer's members carry no
                            // namespace, so `<m:message>` is an element it has
                            // no member for and skips, and a namespaced name
                            // takes the same route as an unknown one.
                            Some(index) if !seen[index] && name.namespace.is_none() => {
                                seen[index] = true;
                                field = Some(index);
                                // `assign` leaves this field alone and its three
                                // axes are read at depth three. The flag is what
                                // tells those axes from the children of another
                                // field, which the serializer skips.
                                axes = name.local_name == "Position";
                            }
                            // An unknown element, a namespaced one, or a field
                            // already read: the serializer skips the whole
                            // subtree.
                            _ => skip = Some(depth),
                        }
                    }
                    3 if axes => {
                        match POSITION_AXES
                            .iter()
                            .position(|axis| *axis == name.local_name)
                        {
                            // The same namespace check as depth two: the
                            // serializer reads `Position` as one complex type
                            // whose members are unqualified, so `<m:X>` is an
                            // element its reader has no member for and skips,
                            // and the axes around it still arrive.
                            Some(index) if !seen_axis[index] && name.namespace.is_none() => {
                                seen_axis[index] = true;
                                axis = Some(index + 1);
                                current.clear();
                            }
                            // A fourth child is skipped, not refused: the
                            // serializer reads `Position` as one complex type and
                            // its generated reader skips an element it has no
                            // member for, so the three axes around it still
                            // arrive. The seed `seed unknown axis` records that,
                            // and a document with no `<Position>` at all never
                            // reaches this arm. An axis already read takes the
                            // same route, which is what depth two does with a
                            // repeated field: `<Position><X>1</X><X>2</X>…`
                            // records the first of the two arriving and the
                            // second skipped, so the position is `<1, 0, 0>`.
                            _ => skip = Some(depth),
                        }
                    }
                    // A child element under a field the serializer maps to a
                    // value is a document it refuses, not one it reads with the
                    // child dropped: `fixtures/offlineim/parsers.json` records
                    // `InvalidOperationException` for `<message><b>x</b></message>`,
                    // `<message>a<b/>c</message>`, `<message><a><b>x</b></a></message>`,
                    // `<fromAgentName><b>x</b></fromAgentName>`,
                    // `<dialog><b>0</b></dialog>` and
                    // `<binaryBucket><b>x</b></binaryBucket>`, and reads the
                    // three controls beside them. Skipping the child instead
                    // would deliver the message with that field at its default
                    // and delete the row, where the pin delivers nothing and
                    // leaves the whole set in place.
                    3 => {
                        return Err(match field {
                            Some(index) => DecodeFailure::Field(FIELDS[index]),
                            None => DecodeFailure::Document,
                        });
                    }
                    // Depth four is reached only inside an axis element, which
                    // the serializer maps to a float and refuses a child on:
                    // `<Position><X><b>1</b></X></Position>` records the same
                    // exception. An unknown child of `Position` never gets here,
                    // because the arm above skips its whole subtree, and the
                    // pin skips that too.
                    _ => return Err(DecodeFailure::Field("Position")),
                }
            }
            XmlEvent::EndElement { .. } => {
                if let Some(open) = skip
                    && depth >= open
                {
                    depth = close_depth(depth)?;
                    if depth < open {
                        skip = None;
                    }
                    continue;
                }
                if depth == 3 {
                    if let Some(index) = axis {
                        let value = parse_axis(&current).ok_or(DecodeFailure::Field("Position"))?;
                        match index {
                            1 => message.position.0 = value,
                            2 => message.position.1 = value,
                            _ => message.position.2 = value,
                        }
                    }
                    axis = None;
                } else if depth == 2 {
                    if let Some(index) = field {
                        assign(index, &current, &mut message)?;
                    }
                    field = None;
                }
                depth = close_depth(depth)?;
            }
            XmlEvent::CData(value) | XmlEvent::Characters(value) | XmlEvent::Whitespace(value)
                if field.is_some() || axis.is_some() =>
            {
                current.push_str(&value);
            }
            _ => {}
        }
    }

    if depth != 0 {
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
#[cfg(test)]
mod tests {
    use super::{
        DecodeFailure, EncodeFailure, StoredMessage, close_depth, decode, encode, hex_bytes,
        hex_string, parse_bool, parse_byte, parse_guid, parse_position, parse_u32, position_text,
        push_position,
    };
    use crate::offlineim::uuid_text;

    /// `fixtures/offlineim/parsers.json`, recorded by
    /// `cargo xtask offlineim parsers-generate` from the pinned runtime: the
    /// verdict of each OpenMetaverse and .NET call the offline IM path makes on
    /// text from outside, for each input.
    fn parsers() -> serde_json::Value {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/offlineim/parsers.json");
        let text = std::fs::read_to_string(&path).expect("parsers fixture");
        let document: serde_json::Value = serde_json::from_str(&text).expect("parsers json");
        assert_eq!(
            document["pin"].as_str().expect("pin"),
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        );
        document["parsers"].clone()
    }

    /// One recorded verdict: the value the pinned call produced, or the
    /// exception it threw.
    fn recorded<'a>(case: &'a serde_json::Value, key: &str) -> Option<&'a str> {
        case[key].as_str()
    }

    #[test]
    fn uuid_constructor_and_try_parse_match_the_pin() {
        let parsers = parsers();
        let mut apart = 0;
        for case in parsers["uuid"].as_array().expect("uuid cases") {
            let input = case["input"].as_str().expect("input");
            // `new UUID(string)`, which the GET and DELETE handlers run.
            let parsed = uuid_text::parse(input).map(|id| id.to_string());
            match recorded(case, "parsed") {
                Some(expected) => assert_eq!(parsed.as_deref(), Some(expected), "{input:?}"),
                None => assert!(parsed.is_none(), "{input:?} was read as {parsed:?}"),
            }
            // `UUID.TryParse`, which `DBGuid.FromDB` runs on a stored column.
            let tried = uuid_text::try_parse(input).map(|id| id.to_string());
            match recorded(case, "try_parse") {
                Some("false") => assert!(tried.is_none(), "{input:?} was read as {tried:?}"),
                Some(expected) => assert_eq!(tried.as_deref(), Some(expected), "{input:?}"),
                None => panic!("{input:?} records no TryParse verdict"),
            }
            if parsed != tried {
                apart += 1;
            }
        }
        // The two are not the same parser. If the recording ever stopped showing
        // that, a port that collapsed them would pass, so the count is asserted.
        assert!(
            apart >= 3,
            "only {apart} texts the two parsers read differently"
        );
    }

    #[test]
    fn guid_matches_the_pin() {
        let parsers = parsers();
        for case in parsers["guid"].as_array().expect("guid cases") {
            let input = case["input"].as_str().expect("input");
            let parsed = parse_guid(input).map(|id| id.to_string());
            match recorded(case, "parsed") {
                Some(expected) => assert_eq!(parsed.as_deref(), Some(expected), "{input:?}"),
                None => assert!(parsed.is_none(), "{input:?} was read as {parsed:?}"),
            }
        }
    }

    /// The writer group: what the pinned `XmlSerializer` writes for each probed
    /// text in each of the two fields a `STORE` form carries arbitrary text in,
    /// and what it refuses. `encode` has to agree with both halves. A text it
    /// writes that the pin refuses is a row the pin's own `GetMessages` cannot
    /// deserialize, which leaves that principal's whole set in place until the
    /// two-week expiry removes it; a text it refuses that the pin writes is a
    /// message this service drops.
    #[test]
    fn the_writer_matches_the_pin() {
        let parsers = parsers();
        let cases = parsers["writer"].as_array().expect("writer cases");
        let mut refused = 0;
        let mut written = 0;
        for case in cases {
            let field = case["field"].as_str().expect("field");
            let input = case["input"].as_str().expect("input");
            let mut subject = StoredMessage::default();
            match field {
                "message" => subject.message = input.to_string(),
                "fromAgentName" => subject.from_agent_name = input.to_string(),
                other => panic!("{other:?} is not a field a STORE form carries text in"),
            }
            match (encode(&subject), recorded(case, "written")) {
                (Ok(document), Some(expected)) => {
                    written += 1;
                    let open = format!("<{field}>");
                    let close = format!("</{field}>");
                    let at = document
                        .find(&open)
                        .unwrap_or_else(|| panic!("{field} {input:?} wrote no {open:?}"));
                    let end = document
                        .find(&close)
                        .unwrap_or_else(|| panic!("{field} {input:?} wrote no {close:?}"));
                    assert_eq!(
                        &document[at + open.len()..end],
                        expected,
                        "{field} {input:?}"
                    );
                }
                (Err(error), None) => {
                    refused += 1;
                    assert_eq!(
                        error,
                        EncodeFailure::Character,
                        "{field} {input:?}: the pin threw {} and this port said {error:?}",
                        recorded(case, "error").expect("a refusal with no exception name")
                    );
                }
                (Ok(document), None) => panic!(
                    "{field} {input:?} wrote {document:?}, and the pin threw {}",
                    recorded(case, "error").expect("a refusal with no exception name")
                ),
                (Err(error), Some(expected)) => panic!(
                    "{field} {input:?} was refused with {error:?}, and the pin wrote {expected:?}"
                ),
            }
        }
        // Both halves are in the recording, and the line end is normalized rather
        // than escaped: a recording that stopped showing either would let a port
        // that passes a control character through, or that writes `&#13;`, match
        // it. The counts are the production's own edges, not what was probed.
        assert!(refused >= 20, "only {refused} texts the pin refuses");
        assert!(written >= 30, "only {written} texts the pin writes");
        assert!(
            cases.iter().any(|case| {
                case["input"]
                    .as_str()
                    .is_some_and(|text| text.contains('\r'))
                    && recorded(case, "written").is_some_and(|text| {
                        text.contains('\n') && !text.contains('\r') && !text.contains("&#13;")
                    })
            }),
            "the recording no longer shows a line end normalized to one LF"
        );
        assert!(
            cases.iter().any(|case| {
                case["input"]
                    .as_str()
                    .is_some_and(|text| text.contains('&') && text.contains('<'))
                    && recorded(case, "written").is_some_and(|text| {
                        text.contains("&amp;") && text.contains("&lt;") && text.contains("&gt;")
                    })
            }),
            "the recording no longer shows the three escapes XML requires"
        );
    }

    fn number_cases(cases: &serde_json::Value, label: &str, parse: fn(&str) -> Option<String>) {
        for case in cases.as_array().expect("number cases") {
            let input = case["input"].as_str().expect("input");
            let parsed = parse(input);
            match recorded(case, "parsed") {
                Some(expected) => {
                    assert_eq!(parsed.as_deref(), Some(expected), "{label} {input:?}")
                }
                None => assert!(parsed.is_none(), "{label} {input:?} was read as {parsed:?}"),
            }
        }
    }

    #[test]
    fn numbers_match_the_pin() {
        let parsers = parsers();
        number_cases(&parsers["byte"], "byte", |text| {
            parse_byte(text).map(|value| value.to_string()).ok()
        });
        number_cases(&parsers["uint32"], "uint32", |text| {
            parse_u32(text).map(|value| value.to_string()).ok()
        });
    }

    #[test]
    fn boolean_matches_the_pin() {
        let parsers = parsers();
        for case in parsers["bool"].as_array().expect("bool cases") {
            let input = case["input"].as_str().expect("input");
            let parsed = parse_bool(input)
                .map(|value| if value { "True" } else { "False" })
                .ok();
            match recorded(case, "parsed") {
                Some(expected) => assert_eq!(parsed, Some(expected), "{input:?}"),
                None => assert!(parsed.is_none(), "{input:?} was read as {parsed:?}"),
            }
        }
    }

    #[test]
    fn position_matches_the_pin() {
        let parsers = parsers();
        for case in parsers["position"].as_array().expect("position cases") {
            let input = case["input"].as_str().expect("input");
            let Some(position) = parse_position(input) else {
                assert!(
                    case.get("error").is_some(),
                    "{input:?} was refused and the pin read it"
                );
                continue;
            };
            assert_eq!(
                position_text(position),
                recorded(case, "text").expect("text"),
                "{input:?}"
            );
            assert_eq!(
                position_xml(position),
                recorded(case, "xml").expect("xml"),
                "{input:?}"
            );
        }
    }

    /// The three values `Vector3.Parse` refuses and a stored Message can still
    /// carry, because a C# region writes them through the serializer.
    #[test]
    fn special_positions_match_the_pin() {
        let parsers = parsers();
        for case in parsers["special"].as_array().expect("special cases") {
            let name = case["name"].as_str().expect("name");
            let value = match name {
                "NaN" => f32::NAN,
                "Infinity" => f32::INFINITY,
                "-Infinity" => f32::NEG_INFINITY,
                other => panic!("unrecorded position {other}"),
            };
            let position = (value, 0f32, 0f32);
            assert_eq!(
                position_text(position),
                recorded(case, "text").expect("text"),
                "{name}"
            );
            assert_eq!(
                position_xml(position),
                recorded(case, "xml").expect("xml"),
                "{name}"
            );
        }
    }

    /// What `decode` reads back for one `<X>` text. The serializer's float
    /// grammar is not `Vector3.Parse`'s: it takes the two infinities, which
    /// `Parse` refuses.
    #[test]
    fn axis_text_matches_the_pin() {
        let parsers = parsers();
        for case in parsers["axis"].as_array().expect("axis cases") {
            let input = case["input"].as_str().expect("input");
            let decoded = decode(&axis_document(input));
            match recorded(case, "value") {
                Some(value) => {
                    let message = decoded.unwrap_or_else(|error| panic!("{input:?}: {error}"));
                    let expected: f32 = value.parse().expect("recorded axis value");
                    if expected.is_nan() {
                        assert!(
                            message.position.0.is_nan(),
                            "{input:?} was read as {:?}",
                            message.position
                        );
                    } else {
                        assert_eq!(
                            message.position.0.to_bits(),
                            expected.to_bits(),
                            "{input:?} was read as {:?}",
                            message.position
                        );
                    }
                    assert_eq!(message.position.1, 0.0, "{input:?}");
                    assert_eq!(message.position.2, 0.0, "{input:?}");
                }
                None => {
                    let error: DecodeFailure = decoded.expect_err(&format!("{input:?} was read"));
                    assert!(
                        matches!(error, DecodeFailure::Field("Position")),
                        "{input:?} refused as {error}"
                    );
                }
            }
        }
    }

    #[test]
    fn bucket_matches_the_pin() {
        let parsers = parsers();
        // The read direction: `Utils.HexStringToBytes`, whose recorded result is
        // `Convert.ToHexString` of the bytes the pinned call returned.
        for case in parsers["hex"].as_array().expect("hex cases") {
            let input = case["input"].as_str().expect("input");
            let recorded = recorded(case, "bytes").expect("bytes");
            let expected: Vec<u8> = recorded
                .as_bytes()
                .chunks(2)
                .map(|pair| {
                    let text = std::str::from_utf8(pair).expect("hex pair");
                    u8::from_str_radix(text, 16).expect("hex digits")
                })
                .collect();
            assert_eq!(hex_bytes(input), expected, "{input:?}");
        }
        // The reply direction: `Utils.BytesToHexString`, recorded verbatim. It is
        // upper-case pairs separated by one space, which is neither the text read
        // above nor the base64 the stored document carries.
        for case in parsers["bucket-text"].as_array().expect("bucket texts") {
            let hex = recorded(case, "bytes").expect("bytes");
            assert_eq!(
                hex_string(&hex_bytes(hex)),
                recorded(case, "text").expect("text"),
                "{hex:?}"
            );
        }
    }

    /// The `<Position>` element the pinned serializer writes for one position.
    fn position_xml(position: (f32, f32, f32)) -> String {
        let mut out = String::new();
        // An axis text is digits, a sign, an `E` and the three short forms, none
        // of which the writer refuses.
        push_position(&mut out, position).expect("an axis text the writer writes");
        out
    }

    /// The document the recording uses for one axis text: `Position` and nothing
    /// else, which the pinned deserializer reads.
    fn axis_document(axis: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
             <GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
             xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\
             <Position><X>{axis}</X><Y>0</Y><Z>0</Z></Position>\
             </GridInstantMessage>"
        )
    }

    /// The document the recording uses for one stored field: the wrapper the
    /// pinned serializer writes around `inner`, which is that field's element.
    fn nested_document(inner: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
             <GridInstantMessage xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
             xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\
             {inner}\
             </GridInstantMessage>"
        )
    }

    /// What `decode` reads back for a stored document whose field holds a child
    /// element, beside the repeated and the namespaced shapes. The pinned
    /// serializer refuses every one of them but the three controls, the two
    /// `Position` cases and the two namespaced ones its generated reader skips,
    /// and the refusal is what keeps the whole set in place: `GetMessages`
    /// decodes the set before it deletes it, so a document read with a field
    /// silently dropped is delivered and the rows go.
    #[test]
    fn nested_documents_match_the_pin() {
        let parsers = parsers();
        for case in parsers["nested"].as_array().expect("nested cases") {
            let input = case["input"].as_str().expect("input");
            let decoded = decode(&nested_document(input));
            if recorded(case, "error").is_some() {
                let failure = decoded.expect_err(input);
                assert!(
                    matches!(failure, DecodeFailure::Field(_)),
                    "{input:?} was refused as {failure:?}, not as the field its child broke"
                );
                continue;
            }
            let message = decoded.unwrap_or_else(|error| panic!("{input:?}: {error}"));
            // `<null>` is the pin having produced no text for the field — the
            // document does not carry it, or carries it in a shape the
            // serializer skips — and the comparison runs in both directions:
            // the port must hold its default wherever the pin read nothing, or
            // a field read by local name alone would slip past the case the
            // namespace guard exists for. `<m:message>` is that case, and the
            // mutant that drops the guard reads it.
            for (key, actual) in [
                ("message", message.message.as_str()),
                ("fromAgentName", message.from_agent_name.as_str()),
            ] {
                match recorded(case, key) {
                    Some(expected) if expected != "<null>" => {
                        assert_eq!(actual, expected, "{input:?} {key}");
                    }
                    Some(_) => assert!(
                        actual.is_empty(),
                        "{input:?} {key}: the pin produced no text and the port read {actual:?}"
                    ),
                    None => {}
                }
            }
            assert_eq!(
                message.dialog.to_string(),
                recorded(case, "dialog").expect("dialog"),
                "{input:?}"
            );
            assert_eq!(
                position_text(message.position),
                recorded(case, "position").expect("position"),
                "{input:?}"
            );
            assert_eq!(
                message.binary_bucket.len().to_string(),
                recorded(case, "bucket").expect("bucket"),
                "{input:?}"
            );
        }
    }

    /// The stored documents whose unknown subtrees walk two thousand elements
    /// deep. The sixth self-review pass reported that `decode`'s skip branch
    /// walks `depth` past `MAX_XML_DEPTH` unrefused, where the pinned reader's
    /// quotas were assumed to refuse the document; the recording refutes the
    /// premise — `XmlSerializer.Deserialize`, the very call `GetMessages` makes,
    /// reads every one of them and delivers the message — so the port's
    /// unbounded skip path is the reference behavior, and a bound the pin does
    /// not have would refuse a document the pin delivers. The group records the
    /// acceptance, so a later tightening of the skip path fails here instead of
    /// diverging on the wire.
    #[test]
    fn deep_subtrees_match_the_pin() {
        let parsers = parsers();
        for case in parsers["depth"].as_array().expect("deep cases") {
            let input = case["input"].as_str().expect("input");
            let message = match decode(&nested_document(input)) {
                Ok(message) => message,
                Err(error) => panic!(
                    "{input:?}: the recording has the pin reading this document and decode answered {error:?}"
                ),
            };
            assert_eq!(message.message, "deep", "{input:?}");
            assert_eq!(
                message.dialog.to_string(),
                recorded(case, "dialog").expect("dialog"),
                "{input:?}"
            );
            let from = recorded(case, "fromAgentName").expect("fromAgentName");
            if from == "<null>" {
                assert!(
                    message.from_agent_name.is_empty(),
                    "{input:?}: the pin produced no name and the port read {:?}",
                    message.from_agent_name
                );
            } else {
                assert_eq!(message.from_agent_name.as_str(), from, "{input:?}");
            }
            assert_eq!(
                position_text(message.position),
                recorded(case, "position").expect("position"),
                "{input:?}"
            );
            assert_eq!(
                message.binary_bucket.len().to_string(),
                recorded(case, "bucket").expect("bucket"),
                "{input:?}"
            );
        }
    }

    /// An end tag with no open element to close. `decode` counts `depth` from the
    /// events the reader hands it and decrements it on every `EndElement`, so one
    /// arriving at depth zero would take `depth` past zero: a panic under the
    /// overflow checks and a wrap without them, which would then answer `Ok` for
    /// a document the pin throws on. The reader is what stops it today — it keeps
    /// its own element stack and refuses a closing tag it cannot match — and
    /// [`close_depth`] is what stops it if the reader ever changes: both
    /// decrements run through the checked subtraction, so an end tag at depth
    /// zero is refused as a document here rather than wrapping the counter the
    /// rest of the loop reads. These nine shapes hold the reader's half of that,
    /// and the pin's verdict on each is the refusal they assert. The third is the
    /// case the self-review named, a second `</GridInstantMessage>` after the
    /// root has closed; the seventh puts the same close tag inside an open
    /// `Position`. Every one is refused as a document, and none reaches the
    /// decrement at depth zero.
    #[test]
    fn an_unbalanced_end_tag_is_refused_rather_than_a_depth_underflow() {
        const DOCUMENTS: [&str; 9] = [
            "<GridInstantMessage><message>a</message></GridInstantMessage></GridInstantMessage>",
            "<GridInstantMessage><message>a</message></GridInstantMessage></message>",
            "</GridInstantMessage>",
            "<GridInstantMessage><message>a</message>",
            "<GridInstantMessage><message>a</b></message></GridInstantMessage>",
            "<GridInstantMessage><message>a</message></GridInstantMessage>trailing",
            "<GridInstantMessage><Position><X>1</X></Position></X></GridInstantMessage>",
            "<GridInstantMessage><message>a</message></GridInstantMessage></GridInstantMessage></GridInstantMessage>",
            "<GridInstantMessage><message>a</message><dialog>0</dialog></GridInstantMessage></dialog>",
        ];
        for text in DOCUMENTS {
            assert!(
                matches!(decode(text), Err(DecodeFailure::Document)),
                "{text:?} was not refused as a document"
            );
        }
    }

    /// The guard both of `decode`'s end-tag decrements run through. This is an
    /// internal invariant, not a recorded value: the reader never hands `decode`
    /// a zero today, so no document shape reaches the branch, and the test calls
    /// the helper directly because that is the one place the underflow is
    /// observable. The verdict it feeds is the reference one — an unmatched end
    /// tag is a document the pinned `Deserialize` throws on, which the nine
    /// shapes above assert — and the guard's job is to answer that verdict
    /// instead of wrapping. Reverting `close_depth` to `depth - 1` fails this
    /// test under the overflow checks and answers `usize::MAX` without them.
    #[test]
    fn closing_at_depth_zero_is_refused_rather_than_wrapping() {
        assert_eq!(close_depth(0), Err(DecodeFailure::Document));
        assert_eq!(close_depth(1), Ok(0));
        assert_eq!(close_depth(2), Ok(1));
    }
}
