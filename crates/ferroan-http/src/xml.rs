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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Server.Base/ServerUtils.cs
//   BuildXmlResponse, ParseXmlResponse
//   OpenSim-NGC/OpenSim-Tranquillity @ 713857f10b8e91a639a967d4354a4682b080793c
// Element names use XmlConvert.EncodeLocalName / DecodeName. That .NET source
// is not copied; the escapes are what those methods produce.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `ServerUtils.BuildXmlResponse` and both of its `ParseXmlResponse`
//! overloads.
//!
//! The pin has two readers of a reply and they do not answer the same.
//! `ParseXmlResponse(string)` (509-526) wraps the reader in a `try`, logs the
//! failure and falls through to `return []` (525), so a document Tranquillity
//! cannot read is indistinguishable from a document with nothing in it.
//! `ParseXmlResponse(Stream)` (537-545) has no `catch`: the same document is
//! an exception. Which one a reply goes through is a fact about the call site
//! and not about the bytes — the service connectors read through the second,
//! `XInventoryServicesConnector.MakePostDicRequest` (791) calling it at 841 and
//! rethrowing at 847, from both of `MakeRequest`'s two forms (700 and 708) — so
//! [`parse_xml_response`] and [`parse_xml_response_stream`] are two ports and
//! not one port twice.
//!
//! A document past the character cap or the depth cap is an error in both, and
//! neither overload catches it. Tranquillity's cap is the character count; it
//! has no depth cap.

use ferroan_diag::{self, HTTP_XML_CHARS, HTTP_XML_DEPTH, Kind};

use crate::error::HttpError;
use crate::value::{Field, FieldMap};
use crate::{MAX_XML_CHARS, MAX_XML_DEPTH};

enum Fail {
    Bad,
    Limit,
}

/// What one read of a reply produced, before either overload decides what a
/// document it cannot parse is worth. The two overloads differ only in the
/// middle of these three.
enum Decoded {
    Map(FieldMap),
    /// The reader threw. `ParseXmlResponse(string)` catches it at 520; the
    /// stream overload has nothing to catch it with.
    Bad,
    /// Past a cap. Both overloads return an error and neither catches it.
    Limit(HttpError),
}

pub fn build_xml_response(fields: &FieldMap) -> Result<String, HttpError> {
    let mut out = String::from("<?xml version=\"1.0\"?>");
    write_map_element(&mut out, "ServerResponse", fields, false, 1)?;
    Ok(out)
}

pub fn parse_xml_response(data: &str) -> Result<FieldMap, HttpError> {
    parse_xml_response_limited(data, MAX_XML_CHARS, MAX_XML_DEPTH)
}

pub fn parse_xml_response_limited(
    data: &str,
    max_chars: usize,
    max_depth: usize,
) -> Result<FieldMap, HttpError> {
    match parse_reply(data, max_chars, max_depth) {
        Decoded::Map(map) => Ok(map),
        // 520-525: the `catch` logs and falls through to `return []`, so an
        // undecodable document answers the same empty map an empty one does.
        Decoded::Bad => Ok(FieldMap::new()),
        Decoded::Limit(error) => Err(error),
    }
}

/// `ServerUtils.ParseXmlResponse(Stream)` (537-545), the overload the service
/// connectors read their reply through and the one with no `catch`.
///
/// Ferroan takes a reply as already decoded text, so the name keeps the pin's
/// overload rather than describing the argument: what separates the two is not
/// where the bytes come from but that this one lets a document the reader
/// cannot parse be an [`HttpError::Xml`]. A caller whose pin site catches the
/// throw — `XInventoryServicesConnector.GetItem` (536-561) answers null for
/// one — wants [`parse_xml_response`], and reaches the same null either way;
/// the move is the call site that does not catch, and for it the decoding
/// failure has to arrive as a failure.
pub fn parse_xml_response_stream(data: &str) -> Result<FieldMap, HttpError> {
    match parse_reply(data, MAX_XML_CHARS, MAX_XML_DEPTH) {
        Decoded::Map(map) => Ok(map),
        Decoded::Bad => Err(HttpError::Xml("undecodable reply")),
        Decoded::Limit(error) => Err(error),
    }
}

/// The caps and the read, shared by both overloads. The character count is
/// checked first, as `MaxCharactersInDocument` is at 501 and 534, and an empty
/// document answers an empty map without reaching the reader, as 511's
/// `IsNullOrEmpty` does and as the stream overload's `ReadToFollowing` does at
/// 541 when there is nothing to follow.
fn parse_reply(data: &str, max_chars: usize, max_depth: usize) -> Decoded {
    let chars = data.chars().count();
    if chars > max_chars {
        ferroan_diag::refuse(
            HTTP_XML_CHARS,
            Kind::Hard,
            max_chars as u64,
            chars as u64,
            "xml",
        );
        return Decoded::Limit(HttpError::Limit {
            what: "xml",
            limit: max_chars,
            got: chars,
        });
    }
    if data.is_empty() {
        return Decoded::Map(FieldMap::new());
    }
    match parse_document(data, max_depth) {
        Ok(map) => Decoded::Map(map),
        Err(Fail::Bad) => Decoded::Bad,
        Err(Fail::Limit) => {
            ferroan_diag::refuse(
                HTTP_XML_DEPTH,
                Kind::Hard,
                max_depth as u64,
                (max_depth + 1) as u64,
                "xml",
            );
            Decoded::Limit(HttpError::Limit {
                what: "xml depth",
                limit: max_depth,
                got: max_depth + 1,
            })
        }
    }
}

fn write_map_element(
    out: &mut String,
    name: &str,
    fields: &FieldMap,
    list: bool,
    depth: usize,
) -> Result<(), HttpError> {
    if depth > MAX_XML_DEPTH {
        ferroan_diag::refuse(
            HTTP_XML_DEPTH,
            Kind::Hard,
            MAX_XML_DEPTH as u64,
            depth as u64,
            "xml",
        );
        return Err(HttpError::Limit {
            what: "xml depth",
            limit: MAX_XML_DEPTH,
            got: depth,
        });
    }
    let encoded = encode_local_name(name);
    if encoded.is_empty() {
        return Err(HttpError::Xml("empty element name"));
    }
    out.push('<');
    out.push_str(&encoded);
    if list {
        out.push_str(" type=\"List\"");
    }
    let mut body = String::new();
    let mut any = false;
    for (key, value) in fields {
        if matches!(value, Field::Null) {
            continue;
        }
        any = true;
        match value {
            Field::Map(nested) => write_map_element(&mut body, key, nested, true, depth + 1)?,
            Field::Str(_) | Field::Bool(_) | Field::Int(_) | Field::Uuid(_) => {
                let text = value.csharp_text().ok_or(HttpError::Xml("missing text"))?;
                write_text_element(&mut body, key, &text)?;
            }
            Field::List(_) => return Err(HttpError::Xml("a list is not an xml value")),
            Field::Null => {}
        }
    }
    if !any {
        out.push_str(" />");
        return Ok(());
    }
    out.push('>');
    out.push_str(&body);
    out.push_str("</");
    out.push_str(&encoded);
    out.push('>');
    Ok(())
}

fn write_text_element(out: &mut String, name: &str, text: &str) -> Result<(), HttpError> {
    let encoded = encode_local_name(name);
    if encoded.is_empty() {
        return Err(HttpError::Xml("empty element name"));
    }
    if !xml_chars(text) {
        return Err(HttpError::Xml("text is not xml"));
    }
    out.push('<');
    out.push_str(&encoded);
    out.push('>');
    push_escaped(out, text);
    out.push_str("</");
    out.push_str(&encoded);
    out.push('>');
    Ok(())
}

fn xml_chars(text: &str) -> bool {
    text.chars().all(is_xml_char)
}

fn is_xml_char(ch: char) -> bool {
    matches!(ch, '\u{9}' | '\u{A}' | '\u{D}')
        || ('\u{20}'..='\u{D7FF}').contains(&ch)
        || ('\u{E000}'..='\u{FFFD}').contains(&ch)
        || ('\u{10000}'..='\u{10FFFF}').contains(&ch)
}

/// The digits of a numeric character reference, parsed only once they are known
/// to be digits of the radix they claim.
///
/// The grammar allows one or more of them and nothing else between the `&#x` or
/// `&#` and the `;`, so an empty body, a sign and a letter are each a refusal
/// here rather than something left to the parse. The parse this replaces took a
/// leading `+` on both branches — `u32::from_str_radix` on the hexadecimal one
/// and `str::parse` on the decimal one — and neither tolerance is the
/// grammar's: .NET raises "Invalid syntax for a hexadecimal numeric entity
/// reference" for `&#x+41;` and "Invalid syntax for a decimal numeric entity
/// reference" for `&#+41;`, both measured at .NET 10.0.15 over the pin's own
/// reader settings. A body that is all digits still fails here when it does not
/// fit a `char`, which is what the reader raises as an invalid value rather
/// than as a syntax error, and both are one refusal to a caller that keeps or
/// swallows the failure.
fn numeric_reference(body: &str, hex: bool) -> Result<u32, Fail> {
    let radix = if hex { 16 } else { 10 };
    if body.is_empty()
        || !body.bytes().all(|byte| {
            if hex {
                byte.is_ascii_hexdigit()
            } else {
                byte.is_ascii_digit()
            }
        })
    {
        return Err(Fail::Bad);
    }
    u32::from_str_radix(body, radix).map_err(|_| Fail::Bad)
}

/// One character of character data or of an attribute value.
///
/// Tranquillity's reader enforces the XML 1.0 `Char` production in both places,
/// so a control character makes the whole document unreadable and
/// `ParseXmlResponse` returns an empty map. The same check already runs on a
/// character a numeric reference produces; this extends it to the characters
/// written in the document. The pin's answers for text, CDATA and a reference
/// are recorded in [docs/found/Q583.md](../../../docs/found/Q583.md).
fn push_xml_char(text: &mut String, ch: char) -> Result<(), Fail> {
    if is_xml_char(ch) {
        text.push(ch);
        Ok(())
    } else {
        Err(Fail::Bad)
    }
}

fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            ch => out.push(ch),
        }
    }
}

fn encode_local_name(name: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = name.chars().collect();
    let escapes = escape_underscores(&chars);
    let mut escape_at = 0;
    let mut out = String::new();
    let mut index = 0;
    let next_escape = |escape_at: &mut usize| {
        if *escape_at < escapes.len() && escapes[*escape_at] == 0 {
            *escape_at += 1;
        }
    };
    if !is_name_start(chars[0]) || escapes.first() == Some(&0) {
        push_encoded(&mut out, chars[0]);
        index = 1;
        next_escape(&mut escape_at);
    }
    while index < chars.len() {
        let matched = escape_at < escapes.len() && escapes[escape_at] == index;
        if matched {
            escape_at += 1;
        }
        if !is_name_char(chars[index]) || matched {
            push_encoded(&mut out, chars[index]);
        } else {
            out.push(chars[index]);
        }
        index += 1;
    }
    if out.is_empty() {
        name.to_string()
    } else {
        out
    }
}

fn push_encoded(out: &mut String, ch: char) {
    out.push_str("_x");
    if (ch as u32) > 0xFFFF {
        push_hex(out, ch as u32, 8);
    } else {
        push_hex(out, ch as u32, 4);
    }
    out.push('_');
}

fn push_hex(out: &mut String, value: u32, digits: usize) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for shift in (0..digits).rev() {
        let nibble = (value >> (shift * 4)) & 0x0f;
        out.push(HEX[nibble as usize] as char);
    }
}

fn escape_underscores(chars: &[char]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if let Some(len) = escape_len(chars, index) {
            found.push(index);
            index += len;
        } else {
            index += 1;
        }
    }
    found
}

fn escape_len(chars: &[char], underscore: usize) -> Option<usize> {
    let rest = chars.get(underscore + 1..)?;
    if chars[underscore] != '_' || rest.len() < 6 {
        return None;
    }
    if rest[0] != 'X' && rest[0] != 'x' {
        return None;
    }
    if !rest[1..5].iter().copied().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    if rest[5] == '_' {
        return Some(7);
    }
    if rest.len() >= 10
        && rest[5..9].iter().copied().all(|ch| ch.is_ascii_hexdigit())
        && rest[9] == '_'
    {
        return Some(11);
    }
    None
}

fn is_name_start(ch: char) -> bool {
    matches!(
        ch,
        'A'..='Z'
            | '_'
            | 'a'..='z'
            | '\u{00C0}'..='\u{00D6}'
            | '\u{00D8}'..='\u{00F6}'
            | '\u{00F8}'..='\u{02FF}'
            | '\u{0370}'..='\u{037D}'
            | '\u{037F}'..='\u{1FFF}'
            | '\u{200C}'..='\u{200D}'
            | '\u{2070}'..='\u{218F}'
            | '\u{2C00}'..='\u{2FEF}'
            | '\u{3001}'..='\u{D7FF}'
            | '\u{F900}'..='\u{FDCF}'
            | '\u{FDF0}'..='\u{FFFD}'
    ) || ('\u{10000}'..='\u{EFFFF}').contains(&ch)
}

fn is_name_char(ch: char) -> bool {
    is_name_start(ch)
        || matches!(
            ch,
            '-' | '.' | '0'..='9' | '\u{00B7}' | '\u{0300}'..='\u{036F}' | '\u{203F}'..='\u{2040}'
        )
}

fn decode_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if let Some((scalar, len)) = encoded_scalar(&chars, index) {
            if let Some(ch) = char::from_u32(scalar) {
                out.push(ch);
            }
            index += len;
        } else {
            out.push(chars[index]);
            index += 1;
        }
    }
    out
}

fn encoded_scalar(chars: &[char], index: usize) -> Option<(u32, usize)> {
    let len = escape_len(chars, index)?;
    let hex: String = chars[index + 2..index + len - 1].iter().collect();
    let scalar = u32::from_str_radix(&hex, 16).ok()?;
    if scalar > 0x10_FFFF {
        return None;
    }
    Some((scalar, len))
}

struct Cursor<'a> {
    text: &'a str,
    byte: usize,
    depth: usize,
    max_depth: usize,
}

fn parse_document(data: &str, max_depth: usize) -> Result<FieldMap, Fail> {
    let mut cursor = Cursor {
        text: data,
        byte: 0,
        depth: 1,
        max_depth,
    };
    cursor.find_server_response()
}

impl<'a> Cursor<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.byte..]
    }

    fn eof(&self) -> bool {
        self.byte >= self.text.len()
    }

    fn bump(&mut self) -> Option<char> {
        let mut chars = self.rest().chars();
        let ch = chars.next()?;
        self.byte += ch.len_utf8();
        Some(ch)
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix)
    }

    fn skip_misc(&mut self) -> Result<(), Fail> {
        loop {
            self.skip_ws();
            if self.starts_with("<!--") {
                self.skip_comment()?;
                continue;
            }
            if self.starts_with("<?") {
                self.skip_pi()?;
                continue;
            }
            if self.starts_with("<!DOCTYPE") {
                return Err(Fail::Bad);
            }
            break;
        }
        Ok(())
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.rest().chars().next() {
            if !matches!(ch, ' ' | '\t' | '\n' | '\r') {
                break;
            }
            self.bump();
        }
    }

    /// Read past character data up to the next `<`, or to the end.
    ///
    /// `ReadToFollowing` (`ServerUtils.cs` 541) moves the reader node by node
    /// and does not stop at character data, and the reader is built with
    /// `ConformanceLevel.Fragment` (532), which allows text at the top level;
    /// `ScanXmlResponse`'s child reads move the same way, so text before the
    /// first child and between two is read past there too. A scan that refused
    /// it would answer a document the pin answers, and — for a caller that
    /// keeps a decode failure instead of swallowing it — would fail a move the
    /// pin refuses. Only markup that does not parse is a failure here, and
    /// `read_start`, `read_text` and `expect_end` are what report it.
    ///
    /// Reading past text is not reading past anything, and the two strings XML
    /// forbids inside character data are failures like the markup ones. An `&`
    /// opens an entity reference or a character reference and nothing else is
    /// character data, and `]]>` outside a CDATA section ends the data, so the
    /// reader raises on both where it reaches them and `ReadToFollowing` throws
    /// instead of finding a root after them. `fixtures/http` records the pin's
    /// answer for each: `xml-stream-bare-ampersand`,
    /// `xml-stream-ampersand-before-root`,
    /// `xml-stream-ampersand-between-children` and `xml-stream-close-bracket`
    /// throw, while `xml-stream-entity-in-skipped-text` and
    /// `xml-stream-character-reference-in-skipped-text` — a reference the reader
    /// resolves — read past to the root exactly as `xml-stream-leading-text`
    /// does. [`Cursor::read_entity`] is the test for the first, and it is the
    /// same one [`Cursor::read_text`] and [`Cursor::read_attr`] already make, so
    /// the three reads of character data refuse the same bytes.
    fn skip_text(&mut self) -> Result<(), Fail> {
        while !self.eof() && !self.starts_with("<") {
            if self.starts_with("]]>") {
                return Err(Fail::Bad);
            }
            if self.bump().ok_or(Fail::Bad)? == '&' {
                // The character a resolved reference answers is text this scan
                // is throwing away, so it is dropped here; what is kept is the
                // refusal of one it cannot resolve.
                self.read_entity()?;
            }
        }
        Ok(())
    }

    fn skip_comment(&mut self) -> Result<(), Fail> {
        if !self.starts_with("<!--") {
            return Err(Fail::Bad);
        }
        self.byte += 4;
        while !self.eof() {
            if self.starts_with("-->") {
                self.byte += 3;
                return Ok(());
            }
            self.bump();
        }
        Err(Fail::Bad)
    }

    fn skip_pi(&mut self) -> Result<(), Fail> {
        if !self.starts_with("<?") {
            return Err(Fail::Bad);
        }
        self.byte += 2;
        while !self.eof() {
            if self.starts_with("?>") {
                self.byte += 2;
                return Ok(());
            }
            self.bump();
        }
        Err(Fail::Bad)
    }

    fn find_server_response(&mut self) -> Result<FieldMap, Fail> {
        loop {
            self.skip_misc()?;
            if self.eof() {
                return Ok(FieldMap::new());
            }
            if !self.starts_with("<") {
                // Character data before the root, which the scan reads past
                // rather than refuses; see [`Cursor::skip_text`]. The `continue`
                // puts the next `<` back through `skip_misc`, so a comment or a
                // processing instruction after the text is still skipped.
                self.skip_text()?;
                continue;
            }
            let saved = self.byte;
            let (name, _, empty) = self.read_start()?;
            if name == "ServerResponse" {
                if empty {
                    return Ok(FieldMap::new());
                }
                let map = self.read_children()?;
                self.expect_end("ServerResponse")?;
                return Ok(map);
            }
            if empty {
                continue;
            }
            // Not the response. Step back and skip the whole element, then keep looking.
            self.byte = saved;
            self.skip_element(1)?;
        }
    }

    /// Skip one element and everything inside it.
    ///
    /// `depth` is the nesting level of this element, the first element in the
    /// document being 1. Tranquillity's `ReadToFollowing` does not recurse and
    /// so has no cap of its own; following the nesting here without one uses
    /// the stack without one, so this refuses past `max_depth` with the same
    /// `http.xml-depth` the reader reports for list nesting. Neither this site
    /// nor the reader's calls `ferroan_diag::refuse`: both return `Fail::Limit`,
    /// and `parse_xml_response_limited` reports the id in the one match arm that
    /// turns it into the error. `crates/ferroan-http/tests/xml_depth_readout.rs`
    /// measures one readout per refusal.
    fn skip_element(&mut self, depth: usize) -> Result<(), Fail> {
        if depth > self.max_depth {
            return Err(Fail::Limit);
        }
        let (name, _, empty) = self.read_start()?;
        if empty {
            return Ok(());
        }
        loop {
            self.skip_misc()?;
            if self.starts_with("</") {
                self.expect_end(&name)?;
                return Ok(());
            }
            if self.eof() {
                return Err(Fail::Bad);
            }
            if !self.starts_with("<") {
                // Character data inside the element being skipped, which the
                // scan reads past as it reads past text before the root: an
                // element that is not the response does not end the search for
                // it whatever text it carries, and only markup that does not
                // parse does. See [`Cursor::skip_text`].
                self.skip_text()?;
                continue;
            }
            self.skip_element(depth + 1)?;
        }
    }

    fn read_children(&mut self) -> Result<FieldMap, Fail> {
        let mut map = FieldMap::new();
        loop {
            self.skip_misc()?;
            if self.eof() || self.starts_with("</") {
                break;
            }
            if !self.starts_with("<") {
                // Character data before the first child or between two, which
                // `ScanXmlResponse`'s reads move past as `ReadToFollowing` does
                // before the root, so a child list carrying text still answers
                // its children. See [`Cursor::skip_text`].
                self.skip_text()?;
                continue;
            }
            let (name, is_list, empty) = self.read_start()?;
            let value = if empty {
                if is_list {
                    Field::Map(FieldMap::new())
                } else {
                    Field::Str(String::new())
                }
            } else if is_list {
                self.depth += 1;
                if self.depth > self.max_depth {
                    return Err(Fail::Limit);
                }
                let nested = self.read_children()?;
                self.expect_end(&name)?;
                self.depth -= 1;
                Field::Map(nested)
            } else {
                let text = self.read_text()?;
                self.expect_end(&name)?;
                Field::Str(text)
            };
            map.insert(decode_name(&name), value);
        }
        Ok(map)
    }

    fn read_start(&mut self) -> Result<(String, bool, bool), Fail> {
        if self.bump() != Some('<') {
            return Err(Fail::Bad);
        }
        let name = self.read_name()?;
        if name.is_empty() {
            return Err(Fail::Bad);
        }
        let mut is_list = false;
        loop {
            self.skip_ws();
            if self.starts_with("/>") {
                self.byte += 2;
                return Ok((name, is_list, true));
            }
            if self.starts_with(">") {
                self.byte += 1;
                return Ok((name, is_list, false));
            }
            let attr = self.read_name()?;
            self.skip_ws();
            if self.bump() != Some('=') {
                return Err(Fail::Bad);
            }
            self.skip_ws();
            let value = self.read_attr()?;
            if attr == "type" && value == "List" {
                is_list = true;
            }
        }
    }

    fn read_name(&mut self) -> Result<String, Fail> {
        let mut name = String::new();
        while let Some(ch) = self.rest().chars().next() {
            if is_name_char(ch) || (name.is_empty() && is_name_start(ch)) {
                name.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        Ok(name)
    }

    fn read_attr(&mut self) -> Result<String, Fail> {
        let quote = self.bump().ok_or(Fail::Bad)?;
        if quote != '"' && quote != '\'' {
            return Err(Fail::Bad);
        }
        let mut value = String::new();
        while let Some(ch) = self.bump() {
            if ch == quote {
                return Ok(value);
            }
            if ch == '&' {
                value.push(self.read_entity()?);
            } else {
                push_xml_char(&mut value, ch)?;
            }
        }
        Err(Fail::Bad)
    }

    fn read_text(&mut self) -> Result<String, Fail> {
        let mut text = String::new();
        while !self.eof() {
            if self.starts_with("</") {
                return Ok(normalize_newlines(&text));
            }
            if self.starts_with("<![CDATA[") {
                self.byte += 9;
                while !self.eof() {
                    if self.starts_with("]]>") {
                        self.byte += 3;
                        break;
                    }
                    push_xml_char(&mut text, self.bump().ok_or(Fail::Bad)?)?;
                }
                continue;
            }
            if self.starts_with("<!--") {
                self.skip_comment()?;
                continue;
            }
            if self.starts_with("<") {
                return Err(Fail::Bad);
            }
            let ch = self.bump().ok_or(Fail::Bad)?;
            if ch == '&' {
                text.push(self.read_entity()?);
            } else {
                push_xml_char(&mut text, ch)?;
            }
        }
        Err(Fail::Bad)
    }

    /// One entity or character reference, read at the `&` and closed by its `;`.
    ///
    /// The grammar is the reader's and not the widest reading of XML 1.0's
    /// `CharRef` production. .NET answers a numeric reference two ways and only
    /// two — `&#` with decimal digits, and `&#x` with hexadecimal ones — and an
    /// upper-case `&#X` is not the second of them: the reader takes the `&#`,
    /// looks for a decimal digit, finds the `X` and raises "Invalid syntax for a
    /// decimal numeric entity reference", where `&#xZZ;` and `&#x;` raise the same
    /// sentence with "hexadecimal" in it. Measured at .NET 10.0.15 over the pin's
    /// own settings (`ParseXmlStreamResponseXmlReaderSettings`,
    /// `ServerUtils.cs` 528-535) and recorded form by form in
    /// [fixtures/http](../../../fixtures/http):
    /// `xml-stream-uppercase-hex-ref-before-root` and
    /// `xml-stream-uppercase-hex-ref-in-element-text` for the upper case in the
    /// two places the pin reads a reference, `xml-stream-signed-hex-ref` and
    /// `xml-stream-signed-decimal-ref` for the sign both radices refuse,
    /// `xml-stream-lowercase-hex-ref-in-skipped-text` for the lower case the
    /// finding keeps valid, and `xml-stream-hex-ref-leading-zeros` as the control
    /// that says the tightening stops at the grammar — leading zeros are digits,
    /// so that one resolves to `A` — beside the older
    /// `xml-stream-character-reference-in-skipped-text`.
    ///
    /// The refusal belongs to the reference and not to any one read of
    /// character data: the same bytes raise in an attribute value
    /// ([`Cursor::read_attr`]) and in the element the pin reads
    /// ([`Cursor::read_text`]), where `ScanXmlResponse`'s
    /// `ReadElementContentAsString` (477) meets them. The repository's other
    /// readers of a character reference accept an upper-case `&#X` where this one
    /// now refuses it — `crates/ferroan-llsd/src/xml.rs`, the two under
    /// `crates/ferroan-services/src/asset/` and
    /// `crates/ferroan-region/src/experience_caps.rs` — except
    /// `crates/ferroan-scene/src/oar/assets.rs`, which does not. None of the five
    /// is a port of those two overloads, and what C# each stands against was not
    /// read, so no divergence there is claimed.
    fn read_entity(&mut self) -> Result<char, Fail> {
        let start = self.rest();
        let Some(end) = start.find(';') else {
            return Err(Fail::Bad);
        };
        let body = &start[..end];
        self.byte += end + 1;
        let ch = if let Some(hex) = body.strip_prefix("#x") {
            char::from_u32(numeric_reference(hex, true)?).ok_or(Fail::Bad)?
        } else if let Some(dec) = body.strip_prefix('#') {
            char::from_u32(numeric_reference(dec, false)?).ok_or(Fail::Bad)?
        } else {
            match body {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => return Err(Fail::Bad),
            }
        };
        if !is_xml_char(ch) {
            return Err(Fail::Bad);
        }
        Ok(ch)
    }

    fn expect_end(&mut self, name: &str) -> Result<(), Fail> {
        self.skip_ws();
        let closing = format!("</{name}>");
        if self.starts_with(&closing) {
            self.byte += closing.len();
            return Ok(());
        }
        // Whitespace before '>' is accepted by XmlReader.
        let marked = format!("</{name}");
        if self.starts_with(&marked) {
            self.byte += marked.len();
            self.skip_ws();
            if self.bump() == Some('>') {
                return Ok(());
            }
        }
        Err(Fail::Bad)
    }
}

fn normalize_newlines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}
