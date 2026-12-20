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
//   Source/OpenSim.Framework.Servers.HttpServer/JsonRpcResponse.cs (30-133)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// and from the OpenMetaverse.StructuredData OSD value and its JSON writer, read
// through tools/profiles-oracle at that revision (OSDParser.SerializeJsonString
// and OSD.SerializeMembers; OpenMetaverse is a NuGet assembly with no source in
// the pin). Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The OSD value the JSON-RPC wire layer carries, and the JSON writer
//! `OSDParser.SerializeJsonString` is.
//!
//! `OSD` is OpenMetaverse's structured-data value. This port keeps the variants
//! the profiles wire layer exchanges — map, array, string, integer, real,
//! boolean, UUID and undef — and nothing else: the six model classes
//! (`UserProfiles.cs` 33-124) declare `UUID`, `int`, `bool` and `string` fields
//! and no property is a date, URI or binary, and the reply envelope carries
//! strings, integers, arrays and maps. An integer is an `i64` here because
//! OpenMetaverse boxes one as a `long`; `ferroan_llsd::Llsd` narrows it to an
//! `i32`, which a request number past `int` would not survive, so the wire layer
//! keeps its own value rather than borrow that narrowing.
//!
//! The writer drops a map member whose value is `false`, the integer `0`, the
//! empty string, the zero UUID or undef, at every depth. `tools/profiles-oracle`
//! `members` is the record: a default `UserClassifiedAdd` serializes to
//! `{"GlobalPos":"<0,0,0>"}` alone even though `SerializeMembers` puts all
//! fifteen of its fields in the map (the fixture's `types` lists every key), and
//! a `UserAppData` keeps its `UserId` because that field is a `string` holding
//! the zero UUID's text, not a UUID. The reply envelope shows the same rule on
//! the `id`: a null `id` becomes the empty string and the writer leaves it out.

use indexmap::IndexMap;
use uuid::Uuid;

/// One OSD value, one variant per `OSDType` the profiles wire layer exchanges.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Osd {
    /// `OSDType.Nil`: a JSON `null`, or a member that was never set.
    #[default]
    Undef,
    Boolean(bool),
    /// OpenMetaverse boxes an integer as a `long`.
    Integer(i64),
    Real(f64),
    String(String),
    Uuid(Uuid),
    Array(Vec<Osd>),
    /// An ordered map: `SerializeMembers` and the reply envelope both keep the
    /// insertion order, and `SerializeJsonString` writes it back in that order.
    Map(IndexMap<String, Osd>),
}

impl Osd {
    pub fn map() -> Self {
        Osd::Map(IndexMap::new())
    }

    /// `OSDMap`'s indexer on a missing key: C# yields `null` rather than
    /// throwing, which `HandleJsonRpcRequests` reads as a missing `method`.
    pub fn get<'a>(&'a self, key: &str) -> &'a Osd {
        match self {
            Osd::Map(map) => map.get(key).unwrap_or(&Osd::Undef),
            _ => &Osd::Undef,
        }
    }

    pub fn contains_key(&self, key: &str) -> bool {
        match self {
            Osd::Map(map) => map.contains_key(key),
            _ => false,
        }
    }

    pub fn insert(&mut self, key: impl Into<String>, value: Osd) {
        if let Osd::Map(map) = self {
            map.insert(key.into(), value);
        }
    }

    /// `OSD.AsString`, measured form by form in
    /// `fixtures/profiles/scalars.json`'s `osd_as_string` array: a string is
    /// itself, an integer its decimal text, a Real [`ferroan_llsd`]'s text, and a
    /// null, a map or an array the empty string, which is what the writer drops.
    /// A boolean is **`"1"` or `"0"`**, not Rust's word for it, and
    /// `json_id` records a boolean `id` beside the numbers because the reply
    /// carries whatever this answers. The `Uuid` arm is the one this record does
    /// not carry — a request body carries a UUID as a string — but it is not
    /// unmeasured: `members.json`'s `coerce` array carries two UUID-typed
    /// inputs against both string kinds, whose cells reach this arm and are
    /// compared with the pin's recorded value.
    ///
    /// A `Real` goes out as `OSDReal.AsString`, which is **not** the text
    /// [`serialize_json_string`] writes for the same value: the two differ in
    /// the exponent letter's case and in what an infinity is. See
    /// [`format_json_real`], which names both.
    pub fn as_string(&self) -> String {
        match self {
            Osd::String(text) => text.clone(),
            Osd::Integer(value) => value.to_string(),
            Osd::Real(value) => ferroan_llsd::format_real(*value),
            Osd::Boolean(value) => if *value { "1" } else { "0" }.to_owned(),
            Osd::Uuid(value) => value.to_string(),
            _ => String::new(),
        }
    }

    /// Whether the writer drops this value: `false`, the integer `0`, the empty
    /// string, the zero UUID or undef. A `Real` is never dropped — no evidence
    /// at the pin reaches one, so the rule is not invented for it.
    fn is_dropped(&self) -> bool {
        match self {
            Osd::Undef => true,
            Osd::Boolean(false) => true,
            Osd::Integer(0) => true,
            Osd::String(text) => text.is_empty(),
            Osd::Uuid(value) => value.is_nil(),
            _ => false,
        }
    }
}

/// `OSDParser.SerializeJsonString`: the OSD value as JSON, with `Formatting.None`
/// (no whitespace between tokens) and the map members the writer drops left out.
pub fn serialize_json_string(value: &Osd) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Osd, out: &mut String) {
    match value {
        Osd::Map(map) => {
            out.push('{');
            let mut first = true;
            for (key, item) in map {
                if item.is_dropped() {
                    continue;
                }
                if !first {
                    out.push(',');
                }
                first = false;
                write_string(key, out);
                out.push(':');
                write_value(item, out);
            }
            out.push('}');
        }
        Osd::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Osd::String(text) => write_string(text, out),
        Osd::Uuid(value) => write_string(&value.to_string(), out),
        Osd::Integer(value) => {
            use std::fmt::Write;
            let _ = write!(out, "{value}");
        }
        Osd::Real(value) => {
            use std::fmt::Write;
            let _ = write!(out, "{}", format_json_real(*value));
        }
        Osd::Boolean(value) => out.push_str(if *value { "true" } else { "false" }),
        // The envelope never serialises a bare undef: `Serialize` adds `result`
        // only when it is set and `error` only when the code is not 0, and a
        // member this low is one the map writer already dropped. An array can
        // hold one, and JSON has no undef, so it is written as `null`.
        Osd::Undef => out.push_str("null"),
    }
}

/// A JSON string literal, measured form by form in
/// `fixtures/profiles/scalars.json`'s `string_bodies` array: `"` and `\` are
/// escaped, the five controls with a short form are short, `/` and every
/// character from space to tilde are raw, and **everything else is escaped as
/// `\uXXXX` with upper-case digits** — a control with no short form is `\u001F`,
/// DEL is `\u007F`, an accented `e` posted raw comes back as `\u00E9`, and an
/// astral character comes back as the two escapes its UTF-16 units are,
/// `\uD83D\uDE00`.
///
/// The upper-case digit is the record's and not Rust's default, and the raw run
/// is measured at both ends: `~` (0x7E) is raw and DEL (0x7F) is escaped.
///
/// A lone surrogate is the one form the port cannot carry. A Rust `String` holds
/// no broken half, so a body's high surrogate reads here as U+FFFD and writes
/// back as `\uFFFD`, where the pin's string keeps the unit and writes it back
/// unchanged. The record's `lone high`, `lone low`, `high then BMP` and
/// `low then high` rows are that divergence, and `docs/found/Q34d.md` records it
/// rather than the port closing it: doing so would mean carrying UTF-16 code
/// units through every string the wire layer holds, which is a different value
/// type than this row's `Osd::String`.
fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        let code = ch as u32;
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{09}' => out.push_str("\\t"),
            '\u{0a}' => out.push_str("\\n"),
            '\u{0c}' => out.push_str("\\f"),
            '\u{0d}' => out.push_str("\\r"),
            // Everything the record escapes: the controls without a short form
            // above, DEL and every character above it.
            _ if !(0x20..0x7F).contains(&code) => write_escape(code, out),
            _ => out.push(ch),
        }
    }
    out.push('"');
}

/// One code point as the writer escapes it. An astral character is two escapes,
/// its UTF-16 units, because that is what the pin's string holds and what its
/// writer writes back.
fn write_escape(code: u32, out: &mut String) {
    use std::fmt::Write;
    if code >= 0x10000 {
        let paired = code - 0x10000;
        let _ = write!(
            out,
            "\\u{:04X}\\u{:04X}",
            0xD800 + (paired >> 10),
            0xDC00 + (paired & 0x3FF)
        );
    } else {
        let _ = write!(out, "\\u{code:04X}");
    }
}

/// A `Real` as `OSDParser.SerializeJsonString` writes it: .NET's
/// `double.ToString(invariant)`, with `.0` appended when that text carries
/// neither a decimal point nor an exponent. The suffix is what makes a whole
/// real a JSON number rather than a string — `2.0` goes out as `2.0` — and
/// leaves an exponential one alone, `1e-5` as `1E-05`.
///
/// .NET's general format and `OSDReal.AsString` — [`Osd::as_string`]'s text,
/// which is [`ferroan_llsd::format_real`] — are the same shortest round-trip
/// digits in the same exponent window, fixed from -4 to 16 and exponential
/// below -4 and from 17 up. `fixtures/profiles/scalars.json` records both
/// texts for the same thirty-two values at the pin, and the only two
/// differences it measures are the exponent letter's case and what an infinity
/// is: `E` and the word here, `e` and U+221E there. So this is that text with
/// those two put back, and the version `2.0` reads back as `2` there while it
/// reads back as `2.0` here.
///
/// One value diverges and is recorded rather than fixed: `0.70682525634765625`
/// is an exact tie between two 16-digit texts, .NET rounds it half to even to
/// `0.7068252563476562` and [`ferroan_llsd::format_real`]'s shortest form
/// gives `0.7068252563476563`. That divergence is
/// [the llsd crate's](../../../../ferroan-llsd/README.md) and belongs to
/// its own item; this wire layer inherits it on both texts.
fn format_json_real(value: f64) -> String {
    if value.is_nan() {
        return json_number("NaN");
    }
    if value.is_infinite() {
        return json_number(if value.is_sign_negative() {
            "-Infinity"
        } else {
            "Infinity"
        });
    }
    // A finite value's text carries a lowercase `e` only as its exponent
    // marker and no U+221E, so those two substitutions are the whole of the
    // measured difference.
    json_number(&ferroan_llsd::format_real(value).replace('e', "E"))
}

/// The writer's rule: `.0` unless the text already carries a decimal point or
/// an exponent.
fn json_number(text: &str) -> String {
    if text.contains('.') || text.contains('E') {
        text.to_owned()
    } else {
        format!("{text}.0")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `members` records a default `UserClassifiedAdd` as `GlobalPos` alone, and
    /// the writer is what drops the other fourteen members.
    #[test]
    fn the_writer_drops_the_default_members() {
        let mut map = IndexMap::new();
        map.insert("ClassifiedId".to_string(), Osd::Uuid(Uuid::nil()));
        map.insert("CreationDate".to_string(), Osd::Integer(0));
        map.insert("Name".to_string(), Osd::String(String::new()));
        map.insert("Flags".to_string(), Osd::Boolean(false));
        map.insert("Notes".to_string(), Osd::Undef);
        map.insert("GlobalPos".to_string(), Osd::String("<0,0,0>".to_string()));
        let json = serialize_json_string(&Osd::Map(map));
        assert_eq!(json, r#"{"GlobalPos":"<0,0,0>"}"#);
    }

    /// A `string` field holding the zero UUID's text is kept: the drop is by
    /// OSD type, and `UserAppData.UserId` is a string, not a UUID.
    #[test]
    fn a_zero_uuid_text_string_is_not_dropped() {
        let mut map = IndexMap::new();
        map.insert(
            "UserId".to_string(),
            Osd::String("00000000-0000-0000-0000-000000000000".to_string()),
        );
        map.insert("TagId".to_string(), Osd::String(String::new()));
        let json = serialize_json_string(&Osd::Map(map));
        assert_eq!(json, r#"{"UserId":"00000000-0000-0000-0000-000000000000"}"#);
    }

    /// The envelope's `id` is copied before `jsonrpc`, so a reply opens with it;
    /// a null `id` becomes the empty string and the writer leaves it out.
    #[test]
    fn the_envelope_order_and_the_null_id() {
        let mut reply = IndexMap::new();
        reply.insert("id".to_string(), Osd::String(String::new()));
        reply.insert("jsonrpc".to_string(), Osd::String("2.0".to_string()));
        let mut error = IndexMap::new();
        error.insert("code".to_string(), Osd::Integer(-32600));
        error.insert("message".to_string(), Osd::String("No handler".to_string()));
        reply.insert("error".to_string(), Osd::Map(error));
        let json = serialize_json_string(&Osd::Map(reply));
        assert_eq!(
            json,
            r#"{"jsonrpc":"2.0","error":{"code":-32600,"message":"No handler"}}"#
        );
    }

    /// The version `2.0` is a real and reads back as `2`, so it never equals the
    /// string `"2.0"` and the request takes the not-2.0 error path.
    #[test]
    fn a_real_version_does_not_compare_equal_to_the_string() {
        assert_ne!(Osd::Real(2.0).as_string(), "2.0");
        assert_eq!(Osd::Real(2.0).as_string(), "2");
        assert_eq!(Osd::Integer(7).as_string(), "7");
        assert_eq!(Osd::Undef.as_string(), "");
    }

    /// The escaping rule on one string holding all five of its kinds at once. The
    /// per-form measurement is `string_bodies` in the fixture and
    /// `the_string_escapes_match_the_pinned_writer` in `wire/tests.rs`; this is
    /// the unit that fails first.
    #[test]
    fn strings_escape_what_the_pin_escapes() {
        let mut map = IndexMap::new();
        map.insert("m".to_string(), Osd::String("a\"b\\c/d\u{0}é".to_string()));
        let json = serialize_json_string(&Osd::Map(map));
        assert_eq!(json, r#"{"m":"a\"b\\c/d\u0000\u00E9"}"#);
    }
}
