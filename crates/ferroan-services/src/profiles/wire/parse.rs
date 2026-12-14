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
// The LitJson lexer and reader are ported from Lexer.cs, JsonReader.cs and
// ParserToken.cs (LitJson): the authors disclaim copyright to this source code.
// For more details, see the COPYING file included with the LitJson distribution.
//
// Ported to Rust for Ferroan from those files at OpenSim-NGC/libopenmetaverse @
// a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b, which is the reader
// OSDParser.DeserializeJson runs, and from BaseHttpServer.cs 1426-1494 at
// OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// The number forms and the two failures the capture records are pinned by
// fixtures/profiles/service.json and by the sibling status port in
// crates/ferroan-client/src/json_rpc_root.rs, whose lexer boundaries these
// reproduce. Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `OSDParser.DeserializeJson`: the request body as an OSD value.
//!
//! The body is read through `StreamReader`, so a byte order mark names UTF-16 or
//! UTF-32 and undecodable input becomes U+FFFD; the grammar below compares only
//! ASCII, so whole characters stand in for UTF-16 code units. LitJson allows
//! `//` and `/* */` comments and single-quoted strings, and the top level must
//! open with `{` or `[`: any other first token, and any input that ends inside a
//! value, is a `JsonException` the wire layer answers `-32604`. An empty body
//! reads as no value at all, which `HandleRequest` answers 500.
//!
//! A number is boxed the way `JsonReader.ProcessNumber` boxes it. `long.TryParse`
//! first, then `ulong.TryParse`, then `double`. A positive integer only `ulong`
//! holds (2^63 to 2^64-1, no fraction or exponent) is boxed as a `ulong`, and
//! `JsonMapper.ReadValue`'s `(long)` cast on it throws an `InvalidCastException`
//! the wire layer does not catch: 500, at any depth. A negative number past
//! `long`, a fraction, an exponent and a number past `ulong` all become a real,
//! which is answered. The capture's `number past long` step is the evidence.
//!
//! Ferroan adds two bounds the pin has none of. The body byte cap is checked
//! here, before the first reservation is sized from the body, and again by the
//! caller, whose check is the path that reports the refusal through
//! `profiles.rpc-bytes`; the nesting cap is checked here, because the pin would
//! recurse until the stack overflows where Ferroan refuses and reports
//! `profiles.rpc-depth`.

use super::rpc::MAX_RPC_BODY_BYTES;
use super::value::Osd;
use indexmap::IndexMap;

/// The message a `JsonException` carries for input that is not a complete JSON
/// text. The capture's `malformed json` step records it; LitJson's other failure
/// messages are not in the pin's source, so every parse failure here carries it.
const PARSE_ERROR: &str = "Input doesn't evaluate to proper JSON text";

/// Why `deserialize_json` did not produce a value.
#[derive(Debug, PartialEq, Eq)]
pub enum JsonError {
    /// A LitJson `JsonException`. `HandleJsonRpcRequests` catches it and answers
    /// `-32604` with the message and no `id`.
    Invalid(String),
    /// An empty or comment-only body: the reader returns no value before any
    /// token, which `HandleRequest` answers 500 with no body.
    NoValue,
    /// The `(long)` cast on a number only `ulong` holds. Not caught: 500.
    Overflow,
    /// Ferroan's nesting cap. The pin has none and would recurse until the stack
    /// overflows; Ferroan refuses and reports `profiles.rpc-depth`.
    Depth,
    /// The body is past [`MAX_RPC_BODY_BYTES`], the cap [`deserialize_json`]
    /// enforces itself before its first reservation. The production caller
    /// checks the same cap first and reports the refusal through
    /// `profiles.rpc-bytes`, so on that path this arm is unreachable; it is the
    /// bound of last resort for any other caller of this `pub` function, so the
    /// reservations inside the decoder are sized from a body the cap bounds.
    TooLarge,
}

/// `OSDParser.DeserializeJson`.
///
/// `max_depth` is the nesting cap; a cap of 0 refuses every container with
/// [`JsonError::Depth`]. A body past [`MAX_RPC_BODY_BYTES`] is refused with
/// [`JsonError::TooLarge`] before the first reservation is sized from it; the
/// production caller checks the same cap first and reports the refusal through
/// `profiles.rpc-bytes`. The returned value is the top-level OSD; the wire layer
/// casts it to a map and answers 500 when it is not one.
pub fn deserialize_json(body: &[u8], max_depth: usize) -> Result<Osd, JsonError> {
    // The byte cap is checked here, before the decoder reserves anything from
    // the body, so this `pub` function's allocations are bounded by the cap
    // itself and not only by a check another module's caller is trusted to make.
    if body.len() > MAX_RPC_BODY_BYTES {
        return Err(JsonError::TooLarge);
    }
    let chars = decode(body);
    let mut parser = Parser {
        chars: &chars,
        pos: 0,
        depth: 0,
        max_depth,
    };
    parser.skip_trivia();
    // The parse table's start rule only expands for `[` and `{`, so a top-level
    // scalar throws where the wire layer would otherwise cast it.
    match parser.peek() {
        Some('{') | Some('[') => {}
        Some(_) => return Err(JsonError::Invalid(PARSE_ERROR.to_string())),
        None => return Err(JsonError::NoValue),
    }
    parser.parse_value()
}

/// `StreamReader(stream)`: UTF-8 unless a byte order mark names UTF-16 or
/// UTF-32. Undecodable input becomes U+FFFD.
///
/// All four marks are the pin's too. `decoder_bodies` in
/// `fixtures/profiles/scalars.json` measures it over a UTF-16LE, a UTF-16BE and
/// a UTF-32LE body beside the two UTF-8 ones, and the pin reads every one.
fn decode(body: &[u8]) -> Vec<char> {
    let mut out = match body {
        [0x00, 0x00, 0xFE, 0xFF, rest @ ..] => units32(rest, true),
        [0xFF, 0xFE, 0x00, 0x00, rest @ ..] => units32(rest, false),
        [0xFE, 0xFF, rest @ ..] => units16(rest, true),
        [0xFF, 0xFE, rest @ ..] => units16(rest, false),
        [0xEF, 0xBB, 0xBF, rest @ ..] => utf8(rest),
        _ => utf8(body),
    };
    // A trailing odd unit or surrogate reads as U+FFFD, matching the decoder.
    out.shrink_to_fit();
    out
}

fn utf8(bytes: &[u8]) -> Vec<char> {
    let mut out = Vec::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.extend(chunk.valid().chars());
        if !chunk.invalid().is_empty() {
            out.push(char::REPLACEMENT_CHARACTER);
        }
    }
    out
}

fn units16(rest: &[u8], big: bool) -> Vec<char> {
    let units: Vec<u16> = rest
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if big {
                u16::from_be_bytes(*pair)
            } else {
                u16::from_le_bytes(*pair)
            }
        })
        .collect();
    let mut out = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        // A high unit takes the low unit after it, which is what the pin's reader
        // does with a pair a body carries as two units: `decoder_bodies`' three
        // emoji rows hold D83D and DE00 and answer U+1F600, not two replacement
        // characters. A unit that is not paired answers U+FFFD, as before.
        if (0xD800..=0xDBFF).contains(&unit)
            && let Some(low) = units.get(index + 1)
            && (0xDC00..=0xDFFF).contains(low)
        {
            let paired = 0x10000 + (u32::from(unit) - 0xD800) * 0x400 + (u32::from(*low) - 0xDC00);
            out.push(char::from_u32(paired).unwrap_or(char::REPLACEMENT_CHARACTER));
            index += 2;
            continue;
        }
        out.push(
            char::decode_utf16([unit])
                .next()
                .and_then(|unit| unit.ok())
                .unwrap_or(char::REPLACEMENT_CHARACTER),
        );
        index += 1;
    }
    if !rest.len().is_multiple_of(2) {
        out.push(char::REPLACEMENT_CHARACTER);
    }
    out
}

fn units32(rest: &[u8], big: bool) -> Vec<char> {
    let mut out = Vec::with_capacity(rest.len() / 4);
    for quad in rest.as_chunks::<4>().0 {
        let value = if big {
            u32::from_be_bytes(*quad)
        } else {
            u32::from_le_bytes(*quad)
        };
        out.push(char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER));
    }
    if !rest.len().is_multiple_of(4) {
        out.push(char::REPLACEMENT_CHARACTER);
    }
    out
}

/// LitJson's `is_space`: the space and the C0 controls tab through carriage
/// return, and no other Unicode whitespace.
fn is_space(c: char) -> bool {
    c == ' ' || ('\t'..='\r').contains(&c)
}

struct Parser<'a> {
    chars: &'a [char],
    pos: usize,
    depth: usize,
    max_depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn bump(&mut self) {
        self.pos += 1;
    }

    /// Whitespace and the two comment forms, which the lexer skips between every
    /// pair of tokens. An unterminated block comment ends the input.
    fn skip_trivia(&mut self) {
        loop {
            match self.peek() {
                Some(c) if is_space(c) => self.bump(),
                Some('/') if matches!(self.peek_at(1), Some('/') | Some('*')) => {
                    if self.peek_at(1) == Some('/') {
                        self.pos += 2;
                        while let Some(c) = self.peek() {
                            self.bump();
                            if c == '\n' {
                                break;
                            }
                        }
                    } else {
                        self.pos += 2;
                        while let Some(c) = self.peek() {
                            self.bump();
                            if c == '*' && self.peek() == Some('/') {
                                self.bump();
                                break;
                            }
                        }
                    }
                }
                _ => return,
            }
        }
    }

    fn parse_value(&mut self) -> Result<Osd, JsonError> {
        self.skip_trivia();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') | Some('\'') => Ok(Osd::String(self.parse_string()?)),
            Some('-') | Some('0'..='9') => self.parse_number(),
            Some('t') => self.literal("true", Osd::Boolean(true)),
            Some('f') => self.literal("false", Osd::Boolean(false)),
            Some('n') => self.literal("null", Osd::Undef),
            Some(_) => Err(JsonError::Invalid(PARSE_ERROR.to_string())),
            None => Err(JsonError::Invalid(PARSE_ERROR.to_string())),
        }
    }

    fn literal(&mut self, word: &str, value: Osd) -> Result<Osd, JsonError> {
        for expected in word.chars() {
            if self.peek() != Some(expected) {
                return Err(JsonError::Invalid(PARSE_ERROR.to_string()));
            }
            self.bump();
        }
        Ok(value)
    }

    /// Enters a container: the depth cap is checked before the contents are read,
    /// so a body of nested brackets is refused where the pin would recurse.
    fn enter(&mut self, open: char) -> Result<(), JsonError> {
        if self.peek() != Some(open) {
            return Err(JsonError::Invalid(PARSE_ERROR.to_string()));
        }
        self.bump();
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(JsonError::Depth);
        }
        Ok(())
    }

    fn parse_object(&mut self) -> Result<Osd, JsonError> {
        self.enter('{')?;
        let mut map = IndexMap::new();
        self.skip_trivia();
        if self.peek() == Some('}') {
            self.bump();
            self.depth -= 1;
            return Ok(Osd::Map(map));
        }
        loop {
            self.skip_trivia();
            let key = self.parse_string()?;
            self.skip_trivia();
            if self.peek() != Some(':') {
                return Err(JsonError::Invalid(PARSE_ERROR.to_string()));
            }
            self.bump();
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_trivia();
            match self.peek() {
                Some(',') => self.bump(),
                Some('}') => {
                    self.bump();
                    self.depth -= 1;
                    return Ok(Osd::Map(map));
                }
                _ => return Err(JsonError::Invalid(PARSE_ERROR.to_string())),
            }
        }
    }

    fn parse_array(&mut self) -> Result<Osd, JsonError> {
        self.enter('[')?;
        let mut items = Vec::new();
        self.skip_trivia();
        if self.peek() == Some(']') {
            self.bump();
            self.depth -= 1;
            return Ok(Osd::Array(items));
        }
        loop {
            self.skip_trivia();
            items.push(self.parse_value()?);
            self.skip_trivia();
            match self.peek() {
                Some(',') => self.bump(),
                Some(']') => {
                    self.bump();
                    self.depth -= 1;
                    return Ok(Osd::Array(items));
                }
                _ => return Err(JsonError::Invalid(PARSE_ERROR.to_string())),
            }
        }
    }

    /// A double- or single-quoted string with the escapes LitJson's lexer accepts.
    /// A `\uXXXX` escape becomes the one character its code point names, and a
    /// high one takes the low escape that follows it as a pair — see
    /// [`Parser::escaped`], which is measured row by row in
    /// `fixtures/profiles/scalars.json`'s `string_bodies` array.
    fn parse_string(&mut self) -> Result<String, JsonError> {
        let quote = self
            .peek()
            .ok_or_else(|| JsonError::Invalid(PARSE_ERROR.to_string()))?;
        if quote != '"' && quote != '\'' {
            return Err(JsonError::Invalid(PARSE_ERROR.to_string()));
        }
        self.bump();
        let mut out = String::new();
        loop {
            let c = self
                .peek()
                .ok_or_else(|| JsonError::Invalid(PARSE_ERROR.to_string()))?;
            self.bump();
            match c {
                ch if ch == quote => return Ok(out),
                '\\' => {
                    let esc = self
                        .peek()
                        .ok_or_else(|| JsonError::Invalid(PARSE_ERROR.to_string()))?;
                    self.bump();
                    match esc {
                        '"' => out.push('"'),
                        '\'' => out.push('\''),
                        '/' => out.push('/'),
                        '\\' => out.push('\\'),
                        'b' => out.push('\u{08}'),
                        'f' => out.push('\u{0c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let mut code = 0u32;
                            for _ in 0..4 {
                                let digit = self
                                    .peek()
                                    .ok_or_else(|| JsonError::Invalid(PARSE_ERROR.to_string()))?;
                                self.bump();
                                code = code * 16
                                    + digit.to_digit(16).ok_or_else(|| {
                                        JsonError::Invalid(PARSE_ERROR.to_string())
                                    })?;
                            }
                            out.push(self.escaped(code));
                        }
                        _ => return Err(JsonError::Invalid(PARSE_ERROR.to_string())),
                    }
                }
                _ => out.push(c),
            }
        }
    }

    /// One `u`-escape's character, its code point already read.
    ///
    /// A high surrogate takes the low escape that follows it as a pair, and the
    /// two become the one astral character. That is what the pin's reader leaves
    /// in its UTF-16 string and what its UTF-8 encoding then writes: the record's
    /// `paired emoji` row holds the units D83D and DE00 and answers the bytes
    /// `f0 9f 98 80`, which is U+1F600 and not two replacement characters. A Rust
    /// `char` cannot hold a broken half, so a surrogate that is not paired — or
    /// that is followed by something which is not a low escape — answers U+FFFD,
    /// which is also what the pin's own UTF-8 encoding writes for it: the record's
    /// `lone high`, `lone low`, `high then BMP` and `low then high` rows each
    /// answer `ef bf bd` for the half and keep whatever follows it.
    ///
    /// The second escape is consumed only once its four digits are hex and it is a
    /// low one, so a high surrogate followed by anything else leaves that text to
    /// be read on its own.
    fn escaped(&mut self, high: u32) -> char {
        if !(0xD800..=0xDBFF).contains(&high) {
            return char::from_u32(high).unwrap_or(char::REPLACEMENT_CHARACTER);
        }
        let another_escape = self.peek() == Some('\\') && self.peek_at(1) == Some('u');
        if !another_escape {
            return char::REPLACEMENT_CHARACTER;
        }
        let mut low = 0u32;
        for offset in 2..6 {
            let Some(digit) = self.peek_at(offset).and_then(|c| c.to_digit(16)) else {
                return char::REPLACEMENT_CHARACTER;
            };
            low = low * 16 + digit;
        }
        if !(0xDC00..=0xDFFF).contains(&low) {
            return char::REPLACEMENT_CHARACTER;
        }
        // A valid pair always names an astral character, so the `None` arm is a
        // bound and not a case the record reaches.
        let paired = 0x10000 + (high - 0xD800) * 0x400 + (low - 0xDC00);
        match char::from_u32(paired) {
            Some(value) => {
                self.pos += 6;
                value
            }
            None => char::REPLACEMENT_CHARACTER,
        }
    }

    /// `JsonReader.ProcessNumber` and `JsonMapper.ReadValue`'s cast, reduced to
    /// the value and the one failure they produce.
    fn parse_number(&mut self) -> Result<Osd, JsonError> {
        let start = self.pos;
        let negative = self.peek() == Some('-');
        if negative {
            self.bump();
        }
        match self.peek() {
            Some('0') => self.bump(),
            Some(c) if c.is_ascii_digit() => {
                while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                    self.bump();
                }
            }
            _ => return Err(JsonError::Invalid(PARSE_ERROR.to_string())),
        }
        let mut real = false;
        if self.peek() == Some('.') {
            real = true;
            self.bump();
            match self.peek() {
                Some(c) if c.is_ascii_digit() => {
                    while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                        self.bump();
                    }
                }
                _ => return Err(JsonError::Invalid(PARSE_ERROR.to_string())),
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            real = true;
            self.bump();
            if matches!(self.peek(), Some('+') | Some('-')) {
                self.bump();
            }
            match self.peek() {
                Some(c) if c.is_ascii_digit() => {
                    while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                        self.bump();
                    }
                }
                _ => return Err(JsonError::Invalid(PARSE_ERROR.to_string())),
            }
        }
        // The token must end where a number may end: at whitespace, a separator,
        // a closing bracket or the end of the input. `01` and `1a` throw here.
        match self.peek() {
            None | Some(',') | Some(']') | Some('}') => {}
            Some(c) if is_space(c) => {}
            _ => return Err(JsonError::Invalid(PARSE_ERROR.to_string())),
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        if real {
            let value: f64 = text
                .parse()
                .map_err(|_| JsonError::Invalid(PARSE_ERROR.to_string()))?;
            return Ok(Osd::Real(value));
        }
        if negative {
            // long.TryParse fails past i64::MIN and ulong.TryParse refuses a
            // negative, so it becomes a real rather than failing the cast.
            return match text.parse::<i64>() {
                Ok(value) => Ok(Osd::Integer(value)),
                Err(_) => self.real_of(&text),
            };
        }
        match text.parse::<i64>() {
            Ok(value) => Ok(Osd::Integer(value)),
            Err(_) => match text.parse::<u64>() {
                // Boxed as a ulong; ReadValue's (long) cast throws.
                Ok(_) => Err(JsonError::Overflow),
                Err(_) => self.real_of(&text),
            },
        }
    }

    fn real_of(&self, text: &str) -> Result<Osd, JsonError> {
        let value: f64 = text
            .parse()
            .map_err(|_| JsonError::Invalid(PARSE_ERROR.to_string()))?;
        Ok(Osd::Real(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(body: &str) -> Result<Osd, JsonError> {
        deserialize_json(body.as_bytes(), 256)
    }

    /// The capture's `number past long` step and the boundaries the sibling
    /// status port pins: only a positive integer in 2^63..2^64-1 fails the cast.
    #[test]
    fn only_a_positive_integer_past_long_fails_the_cast() {
        let at = |n: &str| deserialize_json(format!("{{\"a\":{n}}}").as_bytes(), 256);
        assert!(matches!(at("9223372036854775807"), Ok(Osd::Map(_))));
        assert_eq!(at("9223372036854775808"), Err(JsonError::Overflow));
        assert_eq!(at("18446744073709551615"), Err(JsonError::Overflow));
        assert!(matches!(at("18446744073709551616"), Ok(Osd::Map(_))));
        assert!(matches!(at("-9223372036854775809"), Ok(Osd::Map(_))));
        assert!(matches!(at("9223372036854775808.0"), Ok(Osd::Map(_))));
        assert!(matches!(at("9223372036854775808e0"), Ok(Osd::Map(_))));
        // At depth, the failure still ends the whole body.
        assert_eq!(
            deserialize_json(b"[[9223372036854775808]]", 256),
            Err(JsonError::Overflow)
        );
    }

    /// A number that becomes a real keeps its value, and a whole real reads back
    /// the way C# writes it.
    #[test]
    fn numbers_become_integers_and_reals() {
        assert_eq!(parse(r#"{"a":7}"#).unwrap().get("a"), &Osd::Integer(7));
        assert_eq!(parse(r#"{"a":-3}"#).unwrap().get("a"), &Osd::Integer(-3));
        assert_eq!(parse(r#"{"a":2.5}"#).unwrap().get("a"), &Osd::Real(2.5));
        assert_eq!(parse(r#"{"a":2.0}"#).unwrap().get("a"), &Osd::Real(2.0));
        assert_eq!(Osd::Real(2.0).as_string(), "2");
    }

    /// The capture's `malformed json` step: input that ends inside a value is a
    /// JsonException, and a top-level scalar throws where the cast would not run.
    #[test]
    fn malformed_input_is_a_json_exception() {
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":"#),
            Err(JsonError::Invalid(PARSE_ERROR.to_string()))
        );
        assert_eq!(parse("5"), Err(JsonError::Invalid(PARSE_ERROR.to_string())));
        assert_eq!(
            parse("\"x\""),
            Err(JsonError::Invalid(PARSE_ERROR.to_string()))
        );
        assert_eq!(
            parse(r#"{"a":1,}"#),
            Err(JsonError::Invalid(PARSE_ERROR.to_string()))
        );
        assert_eq!(
            parse(r#"{"a" 1}"#),
            Err(JsonError::Invalid(PARSE_ERROR.to_string()))
        );
    }

    /// An empty or comment-only body reads as no value, which the wire layer
    /// answers 500 rather than -32604.
    #[test]
    fn an_empty_body_reads_as_no_value() {
        assert_eq!(parse(""), Err(JsonError::NoValue));
        assert_eq!(parse("   "), Err(JsonError::NoValue));
        assert_eq!(parse("// hi"), Err(JsonError::NoValue));
        assert_eq!(parse("/* hi */"), Err(JsonError::NoValue));
    }

    /// LitJson allows comments and single-quoted strings between tokens.
    #[test]
    fn comments_and_single_quotes_are_accepted() {
        let value = parse("// lead\n{\"a\": 'b' /* mid */}").unwrap();
        assert_eq!(value.get("a"), &Osd::String("b".to_string()));
    }

    /// The nesting cap refuses where the pin would recurse.
    #[test]
    fn deep_nesting_is_refused_at_the_cap() {
        let deep = format!("{}1{}", "[".repeat(300), "]".repeat(300));
        assert_eq!(
            deserialize_json(deep.as_bytes(), 256),
            Err(JsonError::Depth)
        );
        // The capture's eighty-deep params parse under the cap.
        let ok = format!("{}1{}", "[".repeat(80), "]".repeat(80));
        assert!(deserialize_json(ok.as_bytes(), 256).is_ok());
    }

    /// A zero nesting cap refuses every container with `Depth` rather than
    /// panicking: the counter starts at 0, its first increment is 1, and 1 is
    /// already past the cap, so the increment cannot overflow. A body that
    /// never enters a container answers before the cap is reached.
    #[test]
    fn a_zero_cap_refuses_containers_and_nothing_else() {
        assert_eq!(deserialize_json(b"{}", 0), Err(JsonError::Depth));
        assert_eq!(deserialize_json(b"[1]", 0), Err(JsonError::Depth));
        // The top-level scalar throws where the cast would otherwise run, and
        // the empty body reads as no value: neither reaches the cap.
        assert_eq!(
            deserialize_json(b"5", 0),
            Err(JsonError::Invalid(PARSE_ERROR.to_string()))
        );
        assert_eq!(deserialize_json(b"", 0), Err(JsonError::NoValue));
    }

    /// A body past the byte cap is refused before the decoder reserves anything
    /// from it, so the bound holds inside this function and not only at the
    /// caller whose check reports it; a body at the cap is read.
    #[test]
    fn an_over_cap_body_is_refused_before_decoding() {
        let over = vec![b'x'; MAX_RPC_BODY_BYTES + 1];
        assert_eq!(deserialize_json(&over, 256), Err(JsonError::TooLarge));
        // Exactly at the cap the body is read: whitespace-only is no value, and
        // the guard refuses one byte past, not the cap itself.
        let at = vec![b' '; MAX_RPC_BODY_BYTES];
        assert_eq!(deserialize_json(&at, 256), Err(JsonError::NoValue));
    }

    /// A top-level array parses to an array; the wire layer's map cast is what
    /// turns it into the capture's 500.
    #[test]
    fn a_top_level_array_is_a_value_not_an_error() {
        assert_eq!(
            parse("[1,2]").unwrap(),
            Osd::Array(vec![Osd::Integer(1), Osd::Integer(2)])
        );
        assert_eq!(parse("{}").unwrap(), Osd::Map(IndexMap::new()));
        assert_eq!(parse("[]").unwrap(), Osd::Array(vec![]));
    }

    /// String escapes, including the ones the recorded messages do not use.
    #[test]
    fn string_escapes_decode() {
        assert_eq!(
            parse(r#"{"a":"x\"y\\z\/w"}"#).unwrap().get("a"),
            &Osd::String("x\"y\\z/w".to_string())
        );
        assert_eq!(
            parse(r#"{"a":"p\nq\tr"}"#).unwrap().get("a"),
            &Osd::String("p\nq\tr".to_string())
        );
        assert_eq!(
            parse(r#"{"a":"é"}"#).unwrap().get("a"),
            &Osd::String("é".to_string())
        );
        // An escape LitJson's lexer does not accept is a parse failure.
        assert_eq!(
            parse(r#"{"a":"\q"}"#),
            Err(JsonError::Invalid(PARSE_ERROR.to_string()))
        );
    }

    /// A byte order mark names the encoding, and undecodable input becomes U+FFFD
    /// the way StreamReader does.
    #[test]
    fn a_byte_order_mark_names_the_encoding() {
        // A UTF-8 BOM before a valid body is not part of it.
        let mut body = vec![0xEF, 0xBB, 0xBF];
        body.extend_from_slice(br#"{"a":1}"#);
        assert_eq!(
            deserialize_json(&body, 256).unwrap().get("a"),
            &Osd::Integer(1)
        );
        // A UTF-16LE body: the BOM names it and the units decode to `{}`.
        let utf16 = [0xFF, 0xFE, 0x7B, 0x00, 0x7D, 0x00];
        assert_eq!(
            deserialize_json(&utf16, 256).unwrap(),
            Osd::Map(IndexMap::new())
        );
        // An undecodable byte becomes U+FFFD, which is not a valid key, so it
        // throws rather than panicking.
        let bad = [0x7B, 0xFF, 0x7D];
        assert_eq!(
            deserialize_json(&bad, 256),
            Err(JsonError::Invalid(PARSE_ERROR.to_string()))
        );
    }
}
