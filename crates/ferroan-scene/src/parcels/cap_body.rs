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
// This file is derived from:
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (ProcessPropertiesUpdate 2094-2192: the LandUpdateArgs build 2140-2164,
//      the obscure_moap key 2166-2167 and the see_avs triad 2168-2180)
//   The compiled ParcelPropertiesUpdateMessage.Deserialize of the
//   UtopiaSkye.OpenMetaverse 1.2.9 package the pin links, and the compiled
//   OpenMetaverse.StructuredData and OpenMetaverse.Types 1.2.9 conversions it
//   reads through (OSD.AsBoolean, AsInteger, AsUInteger, AsReal, AsString,
//   AsUUID, AsVector3, Vector3.Parse, UUID.TryParse, Utils.HexNibble,
//   Utils.DateTimeToUnixTime). The message and the conversions are generated
//   or library code in compiled packages, so their shapes are read from the
//   assemblies the pin links; tools/parcel-props-cap-oracle runs the pin's own
//   Deserialize and records what each key answers.
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `ParcelPropertiesUpdate` capability body: its LLSD map to the
//! [`LandUpdateArgs`] the pin's handler builds.
//!
//! `LandManagementModule.ProcessPropertiesUpdate` (2094-2192) deserializes
//! the POST body with `OSDParser.DeserializeLLSDXml`, casts the answer to an
//! `OSDMap` and runs `ParcelPropertiesUpdateMessage.Deserialize` over it (the
//! generated message of the pinned OpenMetaverse package), then maps the
//! message onto a `LandUpdateArgs` (2140-2164). The capability carries every
//! field, so `WithoutMediaDetailsAndAvatarSettings` stays false (its summary,
//! LandUpdateArgs.cs 61-66, names this cap as the form that carries them):
//! the media details and the avatar settings store (LandObject.cs 553-558 and
//! 640-648), which the UDP packet's `true` leaves stored.
//!
//! Two keys are the module's own, not the message's: `obscure_moap` (2166-2167,
//! a `TryGetValue` the message never reads — the message's `obscure_media` and
//! `obscure_music` keys map onto nothing in `LandUpdateArgs`) and the
//! `see_avs` triad, which both the message (its own `ContainsKey` branch) and
//! the module (2168-2180) read with the same rule: absent `see_avs` sets
//! `SeeAVs`, `AnyAVSounds` and `GroupAVSounds` all true; present `see_avs`
//! writes the three keys `see_avs`, `any_av_sounds` and `group_av_sounds`,
//! each missing one answering the OSD default of false.
//!
//! # The conversions answer the pin's, per type
//!
//! Every key is read through the OSDMap indexer, which answers `new OSD()` —
//! type `Unknown` — for a missing key, and every `OSD.As*` conversion has a
//! default arm: a missing key is the zero, false, empty or nil answer of that
//! conversion, never a failure. The one read that can fail is `AsVector3`
//! over a string: `Vector3.Parse` throws `FormatException` on a form it
//! refuses, the message's `Deserialize` does not catch, and the handler's
//! first catch (2109-2121) answers HTTP 400. That is [`CapBodyError`]; every
//! other conversion is total.
//!
//! The integer conversions keep the pin's quirks rather than tidier ones:
//! `AsInteger` rounds a real half to even (`Math.Round`) and floors a string,
//! `AsUInteger` clamps a real at 0 and `uint.MaxValue` and rounds half to
//! even, and a string or date past the destination type takes the cast's
//! saturated answer — the .NET 10 runtime the pin builds against saturates a
//! double cast at both ends of the type (the fixture's `int-string-arms` row
//! records `"3000000000"` answering `int.MaxValue` and `uint-string-arms`
//! records `"-1"` answering 0 and `"5000000000"` answering `uint.MaxValue`),
//! where a float cast answers the hardware's `int.MinValue` (the
//! `landing-huge-coordinate` fixture Q647 records for that other shape).
//! Rust's float-to-int `as` saturates at the runtime's ends, so the port
//! clamps explicitly rather than rely on the cast's saturation. A `NaN` floor
//! saturates to 0 in both arms.
//! `AsUUID` over a string takes the pin's two forms — the hyphenated 36 and
//! the simple 32, leading and trailing spaces allowed, hex validated
//! (`UUID.TryParse` and `Utils.HexNibble`) — and nothing else: a braced or
//! urn form the `uuid` crate reads is the nil UUID here, as it is at the pin,
//! and so is a binary, which has no arm. `AsBoolean` answers the empty map,
//! the empty array and the non-nil UUID by their content, and false for a
//! date, a URI, a binary, a NaN real and the unknown type.
//!
//! # Divergences
//!
//! [docs/found/Q660.md](../../../../docs/found/Q660.md) records the two this
//! file does not reproduce: `AsString` over a `URI` answers the text as
//! supplied, while the pin's answers an absolute URI's canonicalized
//! `AbsoluteUri`, and `AsString` over a tied real breaks the tie the other
//! way from .NET's, as the ferroan-llsd README's "Not claimed" documents.
//! The date arms (`Utils.DateTimeToUnixTime` under both integer conversions)
//! carry the same saturating cast as the string arms, and the fixture's date
//! rows probe them: the viewer's message never writes a date, and the pin's
//! own date reading moves with the server's timezone (TB361; D252 books the
//! choice) — docs/found/Q660.md records both.

use uuid::Uuid;

use crate::parcels::edit::LandUpdateArgs;

/// The body holds a string where `AsVector3` runs `Vector3.Parse`, and the
/// parse threw: the handler's first catch turns this into HTTP 400
/// (LandManagementModule.cs 2109-2121).
#[derive(Debug, thiserror::Error)]
#[error("the body's {field} is a string Vector3.Parse refuses")]
pub struct CapBodyError {
    /// The key that threw: `user_location` or `user_look_at`.
    pub field: &'static str,
}

/// `ParcelPropertiesUpdateMessage.Deserialize` over the handler's `OSDMap`,
/// then the module's mapping onto the `LandUpdateArgs` (2140-2180).
///
/// `body` is the parsed LLSD map; the handler has already refused a body that
/// is not one (the `(OSDMap)` cast, 2113). Every key reads through the
/// indexer's missing-key answer, so a body missing keys answers the pin's
/// defaults; the only failure is a `user_location` or `user_look_at` string
/// `Vector3.Parse` refuses, in the pin's read order (location first).
pub fn cap_args_from_body(body: &ferroan_llsd::Llsd) -> Result<LandUpdateArgs, CapBodyError> {
    // The message's reads, in its own order. The conversions are the pin's
    // per-type semantics below; `obscure_media`, `obscure_music` and
    // `privacy` are read by the message and mapped onto nothing here, as
    // `LandUpdateArgs` has no field for them (2140-2164 maps none).
    let auth_buyer = as_uuid(body.get("auth_buyer_id"));
    let auto_scale = as_bool(body.get("auto_scale"));
    let category = as_i32(body.get("category"));
    let desc = as_string(body.get("description"));
    let group = as_uuid(body.get("group_id"));
    let landing = as_u32(body.get("landing_type"));
    let media_desc = as_string(body.get("media_desc"));
    let media_height = as_i32(body.get("media_height"));
    let media_loop = as_bool(body.get("media_loop"));
    let media_id = as_uuid(body.get("media_id"));
    let media_type = as_string(body.get("media_type"));
    let media_url = as_string(body.get("media_url"));
    let media_width = as_i32(body.get("media_width"));
    let music_url = as_string(body.get("music_url"));
    let name = as_string(body.get("name"));
    let parcel_flags = as_u32(body.get("parcel_flags"));
    let pass_hours = as_real(body.get("pass_hours"));
    let pass_price = as_u32(body.get("pass_price"));
    let sale_price = as_u32(body.get("sale_price"));
    let snapshot = as_uuid(body.get("snapshot_id"));
    let user_location = as_vector3(body.get("user_location"), "user_location")?;
    let user_look_at = as_vector3(body.get("user_look_at"), "user_look_at")?;
    // The triad, read once: the message's `ContainsKey` branch and the
    // module's re-read (2168-2180) are the same rule over the same keys, and
    // both conversions are total, so the two reads cannot disagree and the
    // module's answer is the one that stores.
    let (see_avs, any_av_sounds, group_av_sounds) = if body.has("see_avs") {
        (
            as_bool(body.get("see_avs")),
            as_bool(body.get("any_av_sounds")),
            as_bool(body.get("group_av_sounds")),
        )
    } else {
        (true, true, true)
    };
    // The module's own key (2166-2167): a `TryGetValue`, so absent leaves
    // `ObscureMOAP` at its false initializer and present reads `AsBoolean`
    // of whatever the key holds.
    let obscure_moap = body.has("obscure_moap") && as_bool(body.get("obscure_moap"));

    Ok(LandUpdateArgs {
        // The module's casts (2140-2164): the category byte of the sbyte
        // enum, the landing byte of the byte enum, the auto-scale 0 or 1 of
        // `Convert.ToInt32` over the message's bool, and the two prices as
        // the unchecked uint-to-int of `(int)properties.PassPrice`.
        auth_buyer,
        category: category as u8,
        desc,
        group,
        landing_type: landing as u8,
        media_auto_scale: u8::from(auto_scale),
        media_id,
        media_url,
        music_url,
        name,
        parcel_flags,
        pass_hours: pass_hours as f32,
        pass_price: pass_price as i32,
        sale_price: sale_price as i32,
        snapshot,
        user_location,
        user_look_at,
        // The cap carries them all: the flag the UDP packet sets true
        // (LLClientView.cs 10929) stays false here.
        without_media_details: false,
        obscure_moap,
        see_avs,
        any_av_sounds,
        group_av_sounds,
        media_type,
        media_description: media_desc,
        media_width,
        media_height,
        media_loop,
    })
}

/// The parcel's local id, as the handler reads it for its land-list lookup
/// (2119, 2127): the message's `LocalID` is `map["local_id"].AsInteger()`,
/// so a missing or unconvertible key is 0, which no parcel holds and the
/// lookup answers 404.
pub fn cap_local_id_from_body(body: &ferroan_llsd::Llsd) -> i32 {
    as_i32(body.get("local_id"))
}

/// `OSD.AsBoolean`: a true boolean, a non-zero integer, a non-zero non-NaN
/// real, a string other than empty, `0` or `false` in any case, a non-nil
/// UUID, a non-empty map or array; false for everything else, the NaN real
/// and the unknown type included.
fn as_bool(value: &ferroan_llsd::Llsd) -> bool {
    use ferroan_llsd::Llsd;
    match value {
        Llsd::Boolean(b) => *b,
        Llsd::Integer(n) => *n != 0,
        Llsd::Real(r) => !r.is_nan() && *r != 0.0,
        Llsd::String(s) => !(s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false")),
        Llsd::Uuid(u) => !u.is_nil(),
        Llsd::Map(m) => !m.is_empty(),
        Llsd::Array(items) => !items.is_empty(),
        _ => false,
    }
}

/// `OSD.AsInteger`: the integer's own value, a boolean as 0 or 1, a real
/// clamped at the int ends and rounded half to even (`Math.Round`), a string
/// read as a double and floored, a binary as its big-endian first four bytes,
/// an array of four or more as the packed first four `AsInteger` bytes, a
/// date as the `(int)` of its Unix seconds, and 0 for everything else.
fn as_i32(value: &ferroan_llsd::Llsd) -> i32 {
    use ferroan_llsd::Llsd;
    match value {
        Llsd::Boolean(b) => i32::from(*b),
        Llsd::Integer(n) => *n,
        Llsd::Real(r) => {
            if r.is_nan() {
                0
            } else if *r >= 2147483647.0 {
                i32::MAX
            } else if *r <= -2147483648.0 {
                i32::MIN
            } else {
                // `Math.Round` halves to even; the clamps above keep the
                // cast in range.
                r.round_ties_even() as i32
            }
        }
        Llsd::String(s) => string_to_i32(s),
        Llsd::Binary(bytes) => bytes
            .first_chunk::<4>()
            .map_or(0, |head| i32::from_be_bytes(*head)),
        Llsd::Array(items) if items.len() >= 4 => {
            let byte = |item: &ferroan_llsd::Llsd| as_i32(item) as u8;
            // The pin's arm shifts promoted ints under C#'s unchecked
            // semantics (OSD.cs 136), so the wrapped bits are its answer;
            // Rust's shifts discard the bits past the top at the type level
            // and answer them too, in every profile — docs/found/Q660.md.
            ((byte(&items[0]) as i32) << 24)
                | ((byte(&items[1]) as i32) << 16)
                | ((byte(&items[2]) as i32) << 8)
                | byte(&items[3]) as i32
        }
        Llsd::Date(ticks) => date_unix_u32(*ticks) as i32,
        _ => 0,
    }
}

/// `OSD.AsUInteger`: the integer's bits, a boolean as 0 or 1, a real clamped
/// at 0 and `uint.MaxValue` and rounded half to even, a string read as a
/// double and floored, a date as its `(uint)` Unix seconds, a binary as its
/// big-endian first four bytes, an array of four or more as the packed first
/// four `AsInteger` bytes, and 0 for everything else.
fn as_u32(value: &ferroan_llsd::Llsd) -> u32 {
    use ferroan_llsd::Llsd;
    match value {
        Llsd::Boolean(b) => u32::from(*b),
        Llsd::Integer(n) => *n as u32,
        Llsd::Real(r) => {
            if r.is_nan() {
                0
            } else if *r > 4294967295.0 {
                u32::MAX
            } else if *r < 0.0 {
                0
            } else {
                r.round_ties_even() as u32
            }
        }
        Llsd::String(s) => string_to_u32(s),
        Llsd::Date(ticks) => date_unix_u32(*ticks),
        Llsd::Binary(bytes) => bytes
            .first_chunk::<4>()
            .map_or(0, |head| u32::from_be_bytes(*head)),
        Llsd::Array(items) if items.len() >= 4 => {
            let byte = |item: &ferroan_llsd::Llsd| as_i32(item) as u8;
            ((byte(&items[0]) as u32) << 24)
                | ((byte(&items[1]) as u32) << 16)
                | ((byte(&items[2]) as u32) << 8)
                | byte(&items[3]) as u32
        }
        _ => 0,
    }
}

/// `OSD.AsReal`: a boolean as 1.0 or 0.0, the integer or real's own value, a
/// string read as a double under [`parse_en_us_double`], and 0.0 for
/// everything else — the date included, which has no arm and answers the
/// default. The fixture's `string-specials` row records the parse's answer
/// for `"Infinity"`: 0.0, the refusal's default, not the infinity.
fn as_real(value: &ferroan_llsd::Llsd) -> f64 {
    use ferroan_llsd::Llsd;
    match value {
        Llsd::Boolean(b) => f64::from(u8::from(*b)),
        Llsd::Integer(n) => f64::from(*n),
        Llsd::Real(r) => *r,
        Llsd::String(s) => parse_en_us_double(s).unwrap_or(0.0),
        _ => 0.0,
    }
}

/// `OSD.AsString`, through the crate's verified port of it
/// ([`ferroan_llsd::Llsd::to_osd_string`]).
fn as_string(value: &ferroan_llsd::Llsd) -> String {
    value.to_osd_string()
}

/// `OSD.AsUUID`: the UUID's own value, a string in the pin's two forms, and
/// the nil UUID for everything else — the binary included, which has no arm
/// and answers the default (`OSD.cs`'s `AsUUID` cases are String, OSDUTF8 and
/// UUID only).
fn as_uuid(value: &ferroan_llsd::Llsd) -> Uuid {
    use ferroan_llsd::Llsd;
    match value {
        Llsd::Uuid(u) => *u,
        Llsd::String(s) => parse_uuid(s).unwrap_or_default(),
        _ => Uuid::nil(),
    }
}

/// `Vector3.Parse` over the string, or the array of exactly three reals the
/// pin's `AsVector3` reads; anything else is the zero vector. The string form
/// throws on a form the parse refuses, which is [`CapBodyError`].
fn as_vector3(value: &ferroan_llsd::Llsd, field: &'static str) -> Result<[f32; 3], CapBodyError> {
    use ferroan_llsd::Llsd;
    match value {
        Llsd::String(s) => parse_vector3(s)
            .map(|(x, y, z)| [x, y, z])
            .ok_or(CapBodyError { field }),
        Llsd::Array(items) if items.len() == 3 => Ok([
            as_real(&items[0]) as f32,
            as_real(&items[1]) as f32,
            as_real(&items[2]) as f32,
        ]),
        _ => Ok([0.0; 3]),
    }
}

/// A string under `double.TryParse` (en-US, `NumberStyles.Float`: surrounding
/// whitespace, a sign, a decimal point and an exponent) then the `(int)` of
/// the floor, the pin's `AsInteger` string arm. A parse failure answers 0. A
/// floor past the type's end takes the cast's saturated answer — the .NET 10
/// runtime saturates a double cast at both ends, so `"3000000000"` answers
/// `int.MaxValue` (the fixture's `int-string-arms` row) — where a float cast
/// answers the hardware's `int.MinValue`. Rust's float-to-int `as` saturates
/// at the same ends, so the bounds clamp explicitly rather than rely on the
/// cast's saturation. A `NaN` floor saturates to 0, as the fixture's
/// `string-specials` row records.
fn string_to_i32(text: &str) -> i32 {
    let Ok(parsed) = parse_en_us_double(text) else {
        return 0;
    };
    let floored = parsed.floor();
    if floored.is_nan() {
        0
    } else if floored >= 2147483648.0 {
        i32::MAX
    } else if floored <= -2147483649.0 {
        i32::MIN
    } else {
        floored as i32
    }
}

/// The same string arm under `(uint)` of the floor, the pin's `AsUInteger`.
/// A floor outside `[0, 2^32)` takes the cast's saturated answer: the
/// fixture's `uint-strings` row records `"-1"` answering 0 and
/// `"5000000000"` answering `uint.MaxValue`, and `uint-string-arms` repeats
/// it at `4294967297` — where the low-32-bits model answers 4294967295 and
/// 705032704. A `NaN` floor saturates to 0, as `string-specials` records.
fn string_to_u32(text: &str) -> u32 {
    let Ok(parsed) = parse_en_us_double(text) else {
        return 0;
    };
    let floored = parsed.floor();
    if floored.is_nan() || floored < 0.0 {
        0
    } else if floored >= 4294967296.0 {
        u32::MAX
    } else {
        floored as u32
    }
}

/// `Utils.DateTimeToUnixTime` — `(uint)(time - epoch).TotalSeconds`, the same
/// double division of the tick count under the same saturating cast as the
/// string arms: the fixture's `uint-string-arms` row records a 1969 date
/// answering 0 below the range, and above it the cast saturates as the
/// string arm's `"5000000000"` records. The viewer's message never writes a
/// date; the fixture's date rows probe the model.
fn date_unix_u32(ticks: i64) -> u32 {
    let seconds = ticks as f64 / 1e7;
    if seconds < 0.0 {
        0
    } else if seconds >= 4294967296.0 {
        u32::MAX
    } else {
        seconds as u32
    }
}

/// The pin's string-arm parse: `ferroan_llsd::parse_double`, the rule
/// `Utils.TryParseDouble` carries — `double.TryParse` under
/// `NumberStyles.Float` and en-US — checked against .NET 10 in the LLSD
/// crate rather than re-derived here, specials and whitespace set included
/// (the signed `NaN` spellings read, the `∞` symbol reads, the ASCII
/// infinity spellings and the hex float refuse). The fixture pins the
/// families against it: en-US reads the bare `NaN` (the `int-string-arms`
/// row records it as the NaN real, the helper's own signed quiet NaN) and
/// refuses the ASCII infinity spellings — en-US's `PositiveInfinitySymbol`
/// is `∞`, so `"Infinity"` fails the parse and the arm answers its default
/// (`string-specials` records all three of its keys at 0) — and reads the
/// `∞` symbol the culture carries (`parse-policy` records `pass_hours` as
/// the infinite real).
fn parse_en_us_double(text: &str) -> Result<f64, ()> {
    ferroan_llsd::parse_double(text).ok_or(())
}

/// `UUID.TryParse` (Types' `UUID.cs`), as `ferroan_llsd::parse_uuid_str`
/// carries it and the LLSD crate's oracle-checked rule answers: leading
/// U+0020 spaces skipped, then either the hyphenated 36 — dashes at 8, 13,
/// 18 and 23, hex elsewhere, everything from 36 on spaces — or the simple
/// 32, hex throughout and everything from 32 on spaces. `Utils.HexNibble`
/// throws on a character that is not hex, which the parse's catch turns
/// into a refusal, so any non-hex character outside the allowed spaces
/// answers the nil UUID. The helper scans UTF-16 units, so a multi-byte
/// character can neither pass for hex nor land a slice off a character
/// boundary. The fixture's `uuid-forms` row pins the hyphenated, the
/// simple, the leading-space and the braced shapes.
fn parse_uuid(text: &str) -> Option<Uuid> {
    ferroan_llsd::parse_uuid_str(text)
}

/// `Vector3.Parse` (Types' `Vector3.cs`), the string arm of `AsVector3`:
/// the first component up to the first `,` or the `<` wrapper's comma, the
/// second up to the next `,`, the third to the end or to a space or `>`,
/// each read as a float under en-US `NumberStyles.Float`. A string under
/// five characters, a component the parse refuses, or the bounds the pin
/// checks throw `FormatException`; this answers `None` for those. The index
/// arithmetic follows the pin's, `++num2` included: the second component's
/// bound is `num2 > len - 1`, so a string with no second comma fails even
/// when the first two components fit. The trailing comma is the pin's other
/// throw: the y component's comma at the string's end leaves `num` at `len`
/// and the third scan steps `num2` to `len + 1`, where the pin's `Slice`
/// bounds-violates with `ArgumentOutOfRangeException`; the handler's bare
/// catch answers that 400 like every refusal, so this answers `None` there
/// too.
fn parse_vector3(text: &str) -> Option<(f32, f32, f32)> {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if len < 5 {
        return None;
    }
    // `do { c = sp[num2]; } while (c != ',' && c != '<' && ++num2 < len);`
    let mut num2 = 0;
    let first = loop {
        let c = chars[num2];
        if c == ',' || c == '<' {
            break c;
        }
        num2 += 1;
        if num2 >= len {
            // The condition's `++num2 < len` failed: the pin exits with
            // `num2 == len` and `c` the last character.
            break c;
        }
    };
    let mut num = 0;
    if first == '<' {
        // `num = ++num2;` then the scan to the wrapper's comma.
        num = num2 + 1;
        num2 = num;
        loop {
            num2 += 1;
            if num2 >= len || chars[num2] == ',' {
                break;
            }
        }
    }
    if num2 > len - 3 {
        return None;
    }
    let x = parse_float(&chars[num..num2])?;
    num = num2 + 1;
    num2 = num;
    loop {
        num2 += 1;
        if num2 >= len || chars[num2] == ',' {
            break;
        }
    }
    if num2 > len - 1 {
        return None;
    }
    let y = parse_float(&chars[num..num2])?;
    num = num2 + 1;
    num2 = num;
    // `while (++num2 < len) { c = sp[num2]; if (c == ' ' || c == '>') break; }`
    loop {
        num2 += 1;
        if num2 >= len {
            break;
        }
        if chars[num2] == ' ' || chars[num2] == '>' {
            break;
        }
    }
    // The pin's third `Slice(num, num2 - num)` bounds-violates — it throws
    // ArgumentOutOfRangeException, not the FormatException the other
    // refusals throw — when the y component's comma is the string's last
    // character: `num` stands at `len` and the scan steps `num2` to
    // `len + 1`. The handler's bare catch (2117) answers that throw the
    // same 400, so the port refuses here instead of slicing out of range.
    if num2 > len {
        return None;
    }
    let z = parse_float(&chars[num..num2])?;
    Some((x, y, z))
}

/// A component under `float.TryParse(NumberStyles.Float, en-US)`: the
/// surrounding whitespace the style allows, and nothing else. The specials
/// mirror [`ferroan_llsd::parse_double`]'s checked rule at f64 — the
/// whitespace set, the signed `NaN` spellings, the `∞` symbol both signed,
/// the ASCII infinity spellings and the hex float refused — but the parse
/// itself stays in f32: the pin's `Vector3.Parse` rounds the decimal once,
/// and parsing the component as a double and casting would round twice.
fn parse_float(chars: &[char]) -> Option<f32> {
    let text: String = chars.iter().collect();
    let trimmed = text.trim_matches(|c: char| matches!(c, '\t'..='\r' | ' '));
    if trimmed.eq_ignore_ascii_case("nan")
        || trimmed.eq_ignore_ascii_case("+nan")
        || trimmed.eq_ignore_ascii_case("-nan")
    {
        // .NET's `Single.NaN`, the quiet NaN with the sign bit set, as the
        // helper's `DOTNET_NAN` is for the double.
        return Some(f32::from_bits(0xffc0_0000));
    }
    match trimmed {
        "∞" | "+∞" => return Some(f32::INFINITY),
        "-∞" => return Some(f32::NEG_INFINITY),
        _ => {}
    }
    // The refusals read the unsigned core, as .NET's symbol match does: the
    // sign is not part of any spelling, and Rust's parse reads the ASCII
    // infinity spellings and the hex float the culture refuses.
    let core = trimmed
        .strip_prefix('-')
        .or_else(|| trimmed.strip_prefix('+'))
        .unwrap_or(trimmed);
    let lower = core.to_ascii_lowercase();
    if lower == "inf" || lower == "infinity" || lower.contains('x') {
        return None;
    }
    trimmed.parse::<f32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_llsd::{Llsd, from_xml};

    fn body(pairs: &[(&str, Llsd)]) -> Llsd {
        let mut map = Llsd::new_map();
        for (key, value) in pairs {
            map.insert(*key, value.clone());
        }
        map
    }

    fn args(body: &Llsd) -> LandUpdateArgs {
        cap_args_from_body(body).expect("a body without a throwing vector string")
    }

    /// Every key absent: the pin's missing-key answers — the indexer's
    /// `new OSD()` and each conversion's default arm.
    #[test]
    fn an_empty_body_answers_the_defaults() {
        let parsed = args(&Llsd::new_map());
        assert!(parsed.auth_buyer.is_nil());
        assert_eq!(parsed.category, 0);
        assert!(parsed.desc.is_empty());
        assert!(parsed.group.is_nil());
        assert_eq!(parsed.landing_type, 0);
        assert!(parsed.media_url.is_empty());
        assert!(parsed.music_url.is_empty());
        assert!(parsed.name.is_empty());
        assert_eq!(parsed.parcel_flags, 0);
        assert_eq!(parsed.pass_hours, 0.0);
        assert_eq!(parsed.pass_price, 0);
        assert_eq!(parsed.sale_price, 0);
        assert!(parsed.snapshot.is_nil());
        assert_eq!(parsed.user_location, [0.0; 3]);
        assert_eq!(parsed.user_look_at, [0.0; 3]);
        // The cap carries the media details and the avatar settings: the
        // flag the UDP packet sets (LLClientView.cs 10929) is false here.
        assert!(!parsed.without_media_details);
        // The triad absent: all three true (2177-2179).
        assert!(parsed.see_avs && parsed.any_av_sounds && parsed.group_av_sounds);
        // `obscure_moap` absent: the false initializer (2166-2167).
        assert!(!parsed.obscure_moap);
        assert_eq!(parsed.media_auto_scale, 0);
        assert!(parsed.media_id.is_nil());
        assert!(parsed.media_type.is_empty());
        assert!(parsed.media_description.is_empty());
        assert_eq!(parsed.media_width, 0);
        assert_eq!(parsed.media_height, 0);
        assert!(!parsed.media_loop);
    }

    /// The triad's two shapes: absent `see_avs` sets all three true, present
    /// `see_avs` writes the three keys, each missing one answering false.
    #[test]
    fn the_see_avs_triad_follows_the_key() {
        let absent = args(&body(&[]));
        assert!(absent.see_avs && absent.any_av_sounds && absent.group_av_sounds);

        let present = args(&body(&[
            ("see_avs", Llsd::Boolean(false)),
            ("any_av_sounds", Llsd::Boolean(true)),
            ("group_av_sounds", Llsd::Boolean(false)),
        ]));
        assert!(!present.see_avs);
        assert!(present.any_av_sounds);
        assert!(!present.group_av_sounds);

        let partial = args(&body(&[("see_avs", Llsd::Boolean(true))]));
        assert!(partial.see_avs);
        assert!(!partial.any_av_sounds, "a missing key answers false");
        assert!(!partial.group_av_sounds);
    }

    /// The module's own key: `obscure_moap` present reads `AsBoolean` of
    /// whatever it holds; the message's `obscure_media` and `obscure_music`
    /// keys map onto nothing.
    #[test]
    fn obscure_moap_is_the_modules_own_key() {
        let off = args(&body(&[
            ("obscure_moap", Llsd::Boolean(false)),
            ("obscure_media", Llsd::Boolean(true)),
            ("obscure_music", Llsd::Boolean(true)),
        ]));
        assert!(!off.obscure_moap);
        let on = args(&body(&[("obscure_moap", Llsd::Integer(3))]));
        assert!(on.obscure_moap, "a non-zero integer is true");
    }

    /// The casts the module's mapping makes (2140-2164): the category and
    /// landing bytes truncate, the auto-scale bool becomes 0 or 1, and the
    /// two prices are the unchecked uint-to-int of `(int)`.
    #[test]
    fn the_module_casts_truncate_and_wrap() {
        let parsed = args(&body(&[
            ("category", Llsd::Integer(300)),
            ("landing_type", Llsd::Integer(258)),
            ("auto_scale", Llsd::Boolean(true)),
            ("pass_price", Llsd::Integer(-1)),
            ("sale_price", Llsd::Integer(-1)),
        ]));
        assert_eq!(parsed.category, 44, "300 truncates to the low byte");
        assert_eq!(parsed.landing_type, 2, "258 truncates to the low byte");
        assert_eq!(parsed.media_auto_scale, 1);
        assert_eq!(parsed.pass_price, -1);
        assert_eq!(parsed.sale_price, -1);
    }

    /// `AsInteger`'s real arm: NaN is 0, the clamps sit at the int ends and
    /// a tie rounds half to even (`Math.Round`), not half away from zero.
    #[test]
    fn as_integer_rounds_the_real_half_to_even() {
        assert_eq!(as_i32(&Llsd::Real(f64::NAN)), 0);
        assert_eq!(as_i32(&Llsd::Real(0.5)), 0);
        assert_eq!(as_i32(&Llsd::Real(1.5)), 2);
        assert_eq!(as_i32(&Llsd::Real(2.5)), 2);
        assert_eq!(as_i32(&Llsd::Real(-0.5)), 0);
        assert_eq!(as_i32(&Llsd::Real(2147483647.0)), i32::MAX);
        assert_eq!(as_i32(&Llsd::Real(-2147483648.0)), i32::MIN);
        assert_eq!(as_i32(&Llsd::Real(1e300)), i32::MAX);
    }

    /// `AsInteger`'s string arm: floored, and a floor past the type's end
    /// takes the saturating cast's answer — the fixture's `int-string-arms`
    /// row records `"3000000000"` answering `int.MaxValue` and `"1e3"`
    /// answering 1000, and `string-specials` records the specials' answers.
    #[test]
    fn as_integer_floors_the_string_and_saturates() {
        assert_eq!(as_i32(&Llsd::String("2.7".into())), 2);
        assert_eq!(as_i32(&Llsd::String("-2.7".into())), -3);
        assert_eq!(as_i32(&Llsd::String(" 7 ".into())), 7);
        assert_eq!(as_i32(&Llsd::String("abc".into())), 0);
        assert_eq!(as_i32(&Llsd::String("1e3".into())), 1000);
        assert_eq!(as_i32(&Llsd::String("3000000000".into())), i32::MAX);
        assert_eq!(as_i32(&Llsd::String("-3000000000".into())), i32::MIN);
        assert_eq!(as_i32(&Llsd::String("NaN".into())), 0);
        assert_eq!(as_i32(&Llsd::String("Infinity".into())), 0);
    }

    /// `AsInteger`'s array arm packs the first four `AsInteger` bytes, and the
    /// pin's C# shifts promoted ints under its default unchecked semantics: a
    /// first byte at or past 128 answers the wrapped negative (OSD.cs 136).
    /// The probe over the pinned StructuredData 1.2.9 assembly on .NET 10
    /// recorded it — `[255,1,2,3]` answers -16711165, `[128,0,0,0]` answers
    /// `int.MinValue` and `[-1,0,0,0]` answers -16777216 where the `(byte)`
    /// cast truncates, and the five-element control answers 0x01020304 — and
    /// Rust's shifts discard the bits past the top at the type level, so the
    /// arm's int shifts answer those same bits in every profile: under
    /// `-C overflow-checks=on` the rustc probe answers `255i32 << 24` =
    /// -16777216 and `1i32 << 31` = `int.MinValue` without a panic, and the
    /// shift-amount check fires only at a width or past it. The round that
    /// proposed repacking this arm in `u32` for an overflow that cannot
    /// happen is adjudicated with its probes in docs/found/Q660.md.
    #[test]
    fn the_packed_array_arm_wraps_where_the_pin_wraps() {
        let first_255 = Llsd::Array(vec![
            Llsd::Integer(255),
            Llsd::Integer(1),
            Llsd::Integer(2),
            Llsd::Integer(3),
        ]);
        assert_eq!(as_i32(&first_255), -16711165, "the pin's unchecked wrap");
        assert_eq!(as_u32(&first_255), 4278256131, "the same bits unsigned");
        let first_128 = Llsd::Array(vec![
            Llsd::Integer(128),
            Llsd::Integer(0),
            Llsd::Integer(0),
            Llsd::Integer(0),
        ]);
        assert_eq!(as_i32(&first_128), i32::MIN, "the overflow's end");
        let first_neg_one = Llsd::Array(vec![
            Llsd::Integer(-1),
            Llsd::Integer(0),
            Llsd::Integer(0),
            Llsd::Integer(0),
        ]);
        assert_eq!(as_i32(&first_neg_one), -16777216, "the byte cast truncates");
        let control = Llsd::Array(vec![
            Llsd::Integer(1),
            Llsd::Integer(2),
            Llsd::Integer(3),
            Llsd::Integer(4),
            Llsd::Integer(5),
        ]);
        assert_eq!(as_i32(&control), 0x01020304, "the five-element control");
    }

    /// `AsUInteger`'s arms: the real clamps and the even tie, the string's
    /// floor and the saturated answers outside the range — the fixture's
    /// `uint-strings` row records `"-1"` answering 0 and `"5000000000"`
    /// answering `uint.MaxValue`, where the low-32-bits model answers
    /// 4294967295 and 705032704 — the packed array, the binary and the
    /// date's Unix seconds.
    #[test]
    fn as_uinteger_keeps_the_pins_arms() {
        assert_eq!(as_u32(&Llsd::Real(2.5)), 2, "half to even");
        assert_eq!(as_u32(&Llsd::Real(3.5)), 4);
        assert_eq!(as_u32(&Llsd::Real(-1.0)), 0);
        assert_eq!(as_u32(&Llsd::Real(1e300)), u32::MAX);
        assert_eq!(as_u32(&Llsd::String("2.7".into())), 2);
        assert_eq!(
            as_u32(&Llsd::String("-1".into())),
            0,
            "the saturated answer"
        );
        assert_eq!(as_u32(&Llsd::String("4294967296".into())), u32::MAX);
        assert_eq!(as_u32(&Llsd::String("4294967297".into())), u32::MAX);
        assert_eq!(as_u32(&Llsd::String("5000000000".into())), u32::MAX);
        assert_eq!(as_u32(&Llsd::String("NaN".into())), 0);
        assert_eq!(as_u32(&Llsd::String("Infinity".into())), 0);
        assert_eq!(as_u32(&Llsd::Integer(-1)), u32::MAX, "the integer's bits");
        let packed = Llsd::Array(vec![
            Llsd::Integer(1),
            Llsd::Integer(2),
            Llsd::Integer(3),
            Llsd::Integer(4),
            Llsd::Integer(5),
        ]);
        assert_eq!(as_u32(&packed), 0x01020304, "the first four bytes, packed");
        assert_eq!(as_u32(&Llsd::Array(vec![Llsd::Integer(1); 3])), 0);
        assert_eq!(as_u32(&Llsd::Binary(vec![0, 0, 0, 1, 9])), 1);
        assert_eq!(as_u32(&Llsd::Binary(vec![1])), 0);
        // 1734528000 seconds at 100-nanosecond ticks.
        assert_eq!(as_u32(&Llsd::Date(17_345_280_000_000_000)), 1734528000);
    }

    /// The date arms under [`date_unix_u32`]: the saturating `(uint)` cast
    /// at both ends, and the wrapping `(int)` of the uint past 2038. The
    /// fixture's `uint-string-arms` row records the 1969 date answering 0
    /// and `date-arms` records 2040 answering the wrapped value; the
    /// in-range `int-date` and `uint-date` rows record the seconds above.
    #[test]
    fn the_date_arms_saturate_and_wrap() {
        // A 1969 date: 365 days below the epoch, saturating to 0.
        assert_eq!(as_u32(&Llsd::Date(-315360000000000)), 0);
        // 2040-01-01T00:00:00Z: 2208988800 seconds, past the int's end;
        // the uint-to-int cast wraps where a float cast would saturate.
        assert_eq!(as_i32(&Llsd::Date(22_089_888_000_000_000)), -2085978496);
        assert_eq!(as_i32(&Llsd::Date(17_345_280_000_000_000)), 1734528000);
    }

    /// `AsBoolean`'s content arms: the non-nil UUID, the non-empty map and
    /// array are true, the NaN real and the unknown-type arms are false.
    #[test]
    fn as_boolean_reads_content() {
        assert!(as_bool(&Llsd::Uuid(Uuid::from_u128(1))));
        assert!(!as_bool(&Llsd::Uuid(Uuid::nil())));
        let mut map = Llsd::new_map();
        map.insert("k", Llsd::Boolean(false));
        assert!(as_bool(&map), "a map with an entry is true");
        assert!(!as_bool(&Llsd::new_map()));
        assert!(as_bool(&Llsd::Array(vec![Llsd::Undef])));
        assert!(!as_bool(&Llsd::Array(Vec::new())));
        assert!(!as_bool(&Llsd::Real(f64::NAN)));
        assert!(!as_bool(&Llsd::Date(0)));
        assert!(!as_bool(&Llsd::Binary(vec![1])));
        assert!(!as_bool(&Llsd::String("False".into())));
        assert!(!as_bool(&Llsd::String("0".into())));
        assert!(as_bool(&Llsd::String("false-ish".into())));
    }

    /// `AsUUID` takes the pin's two string forms and nothing else: a braced
    /// or urn form the `uuid` crate reads is the nil UUID here, and so is a
    /// binary, which has no arm.
    #[test]
    fn as_uuid_takes_the_pins_two_forms() {
        let hyphenated = "00000000-0000-4000-8000-0000000000c1";
        let expected = Uuid::parse_str(hyphenated).unwrap();
        assert_eq!(as_uuid(&Llsd::String(hyphenated.into())), expected);
        let simple = "000000000000400080000000000000c1";
        assert_eq!(as_uuid(&Llsd::String(simple.into())), expected);
        assert_eq!(
            as_uuid(&Llsd::String(format!(" {hyphenated} "))),
            expected,
            "leading and trailing spaces"
        );
        assert_eq!(
            as_uuid(&Llsd::String(hyphenated.to_uppercase())),
            expected,
            "upper-case hex"
        );
        assert_eq!(
            as_uuid(&Llsd::String(format!("{{{hyphenated}}}"))),
            Uuid::nil()
        );
        assert_eq!(
            as_uuid(&Llsd::String(format!("urn:uuid:{hyphenated}"))),
            Uuid::nil()
        );
        assert_eq!(
            as_uuid(&Llsd::String("00000000-0000-4000-8000-0000000000g1".into())),
            Uuid::nil(),
            "a non-hex character"
        );
        assert_eq!(
            as_uuid(&Llsd::String("00000000-0000-4000-8000-0000000000c".into())),
            Uuid::nil(),
            "35 characters with a dash at 8"
        );
        assert_eq!(as_uuid(&Llsd::Binary(vec![0; 16])), Uuid::nil());
        assert_eq!(as_uuid(&Llsd::Integer(1)), Uuid::nil());
    }

    /// A multi-byte character in a uuid string is refused, not panicked on:
    /// the helper's scan reads UTF-16 units, so a two-byte character can
    /// neither pass for hex nor land a slice off a character boundary. A
    /// byte scan panics exactly here — the string runs 33 bytes and its 32nd
    /// byte is the `é`'s second one.
    #[test]
    fn a_multi_byte_uuid_character_is_refused() {
        let text = format!("{}é", "0".repeat(31));
        assert_eq!(text.len(), 33, "33 bytes, 32 UTF-16 units");
        assert_eq!(as_uuid(&Llsd::String(text)), Uuid::nil());
    }

    /// `AsVector3`'s array arm reads exactly three reals through `AsReal`;
    /// a two-element array and a non-array answer the zero vector.
    #[test]
    fn as_vector3_reads_the_three_element_array() {
        let array = Llsd::Array(vec![
            Llsd::Real(1.5),
            Llsd::String("2.5".into()),
            Llsd::Boolean(true),
        ]);
        assert_eq!(
            as_vector3(&array, "user_location").unwrap(),
            [1.5, 2.5, 1.0]
        );
        let short = Llsd::Array(vec![Llsd::Real(1.0), Llsd::Real(2.0)]);
        assert_eq!(as_vector3(&short, "user_location").unwrap(), [0.0; 3]);
        assert_eq!(
            as_vector3(&Llsd::Integer(4), "user_location").unwrap(),
            [0.0; 3]
        );
    }

    /// The string arm refuses the forms the pin refuses and reads the ones
    /// it accepts; a refusal is the handler's 400. The third component runs
    /// to the end or to a space or `>`, so a fourth element leaves its comma
    /// inside the component and the float parse refuses it.
    #[test]
    fn the_string_vector_form_refuses_like_the_pin() {
        assert_eq!(parse_vector3("1,2,3"), Some((1.0, 2.0, 3.0)));
        assert_eq!(parse_vector3("<1,2,3>"), Some((1.0, 2.0, 3.0)));
        assert_eq!(parse_vector3("1.5e1,2,3"), Some((15.0, 2.0, 3.0)));
        assert_eq!(
            parse_vector3("1,2,3 "),
            Some((1.0, 2.0, 3.0)),
            "a trailing space ends it"
        );
        assert_eq!(
            parse_vector3("1,2,3,4"),
            None,
            "the third component keeps the comma"
        );
        assert_eq!(parse_vector3("1,2"), None, "under five characters");
        assert_eq!(parse_vector3("abc,def,ghi"), None, "a refused component");
        assert_eq!(
            parse_vector3("12,34"),
            None,
            "no second comma fails the bound"
        );
        assert_eq!(parse_vector3("12345"), None, "no delimiter at all");
        let err = cap_args_from_body(&body(&[("user_location", Llsd::String("no".into()))]))
            .expect_err("a short string throws");
        assert_eq!(err.field, "user_location");
        // The look-at read comes second: a good location with a bad look-at
        // throws on the look-at, the pin's read order.
        let err = cap_args_from_body(&body(&[
            ("user_location", Llsd::Array(vec![Llsd::Real(0.0); 3])),
            ("user_look_at", Llsd::String("no".into())),
        ]))
        .expect_err("the look-at throws");
        assert_eq!(err.field, "user_look_at");
    }

    /// The trailing comma is the pin's other throw shape: `"1,22,"` leaves
    /// `num` at the string's end after the y component and the third scan
    /// steps `num2` one past it, where the pin's `sp.Slice(num, num2 - num)`
    /// bounds-violates with `ArgumentOutOfRangeException` — not the
    /// `FormatException` the other refusals throw — and the handler's bare
    /// catch answers every escaping throw the same 400. The port answers
    /// `None` there and never slices out of range; one character longer, the
    /// scan stops at the end and the empty component's parse refuses instead.
    /// The `<` wrapper reaches the same guard, and the wrapper's third scan
    /// does not stop at a comma, so `"<1,2,3,"` refuses the component.
    #[test]
    fn a_trailing_comma_vector_is_refused_not_panicked() {
        assert_eq!(parse_vector3("1,22,"), None);
        assert_eq!(parse_vector3("12,34,"), None);
        assert_eq!(parse_vector3("1,22, "), None);
        assert_eq!(
            parse_vector3("<1,22,"),
            None,
            "the wrapper reaches the guard"
        );
        assert_eq!(
            parse_vector3("<1,2,3,"),
            None,
            "the wrapper's third scan keeps the comma"
        );
        assert_eq!(parse_vector3("1,22,3"), Some((1.0, 22.0, 3.0)));
    }

    /// The whole body through the XML a viewer posts: every key with its pin
    /// type, the stored args carrying each value.
    #[test]
    fn a_full_body_reads_every_key() {
        let xml = "<llsd><map>\
            <key>auth_buyer_id</key><uuid>00000000-0000-4000-8000-0000000000a1</uuid>\
            <key>auto_scale</key><boolean>1</boolean>\
            <key>category</key><integer>4</integer>\
            <key>description</key><string>a quiet place</string>\
            <key>group_id</key><uuid>00000000-0000-4000-8000-0000000000f1</uuid>\
            <key>landing_type</key><integer>1</integer>\
            <key>local_id</key><integer>1</integer>\
            <key>media_desc</key><string>the media</string>\
            <key>media_height</key><integer>120</integer>\
            <key>media_loop</key><boolean>1</boolean>\
            <key>media_id</key><uuid>00000000-0000-4000-8000-0000000000b2</uuid>\
            <key>media_type</key><string>audio/mpeg</string>\
            <key>media_url</key><string>https://example.test/media</string>\
            <key>media_width</key><integer>96</integer>\
            <key>music_url</key><string>https://example.test/music</string>\
            <key>name</key><string>West Garden</string>\
            <key>obscure_moap</key><boolean>1</boolean>\
            <key>parcel_flags</key><integer>671096907</integer>\
            <key>pass_hours</key><real>2.5</real>\
            <key>pass_price</key><integer>13</integer>\
            <key>sale_price</key><integer>500</integer>\
            <key>snapshot_id</key><uuid>00000000-0000-4000-8000-0000000000c3</uuid>\
            <key>user_location</key><array><real>32</real><real>40</real><real>22</real></array>\
            <key>user_look_at</key><array><real>36</real><real>44</real><real>22</real></array>\
            <key>see_avs</key><boolean>1</boolean>\
            <key>any_av_sounds</key><boolean>1</boolean>\
            <key>group_av_sounds</key><boolean>0</boolean>\
            </map></llsd>";
        let parsed = from_xml(xml.as_bytes()).unwrap();
        let args = cap_args_from_body(&parsed).unwrap();
        assert_eq!(
            args.auth_buyer,
            Uuid::parse_str("00000000-0000-4000-8000-0000000000a1").unwrap()
        );
        assert_eq!(args.media_auto_scale, 1);
        assert_eq!(args.category, 4);
        assert_eq!(args.desc, "a quiet place");
        assert_eq!(
            args.group,
            Uuid::parse_str("00000000-0000-4000-8000-0000000000f1").unwrap()
        );
        assert_eq!(args.landing_type, 1);
        assert_eq!(cap_local_id_from_body(&parsed), 1);
        assert_eq!(args.media_description, "the media");
        assert_eq!(args.media_height, 120);
        assert!(args.media_loop);
        assert_eq!(
            args.media_id,
            Uuid::parse_str("00000000-0000-4000-8000-0000000000b2").unwrap()
        );
        assert_eq!(args.media_type, "audio/mpeg");
        assert_eq!(args.media_url, "https://example.test/media");
        assert_eq!(args.media_width, 96);
        assert_eq!(args.music_url, "https://example.test/music");
        assert_eq!(args.name, "West Garden");
        assert!(args.obscure_moap);
        assert_eq!(args.parcel_flags, 671096907);
        assert_eq!(args.pass_hours, 2.5);
        assert_eq!(args.pass_price, 13);
        assert_eq!(args.sale_price, 500);
        assert_eq!(
            args.snapshot,
            Uuid::parse_str("00000000-0000-4000-8000-0000000000c3").unwrap()
        );
        assert_eq!(args.user_location, [32.0, 40.0, 22.0]);
        assert_eq!(args.user_look_at, [36.0, 44.0, 22.0]);
        assert!(args.see_avs && args.any_av_sounds && !args.group_av_sounds);
        assert!(!args.without_media_details);
    }

    /// The Pin10 recording, written by `cargo xtask parcel-props-cap
    /// generate` from the pin's own pipeline: the XML is the round trip
    /// through the pin's encoder and parser, and `message` is every public
    /// field the pin's generated `Deserialize` filled (or the exception it
    /// threw). Every row's XML runs through the port here and every field is
    /// compared with the recording, so a regenerated fixture moves these
    /// assertions with it.
    const FIXTURE: &str = include_str!("../../../../fixtures/parcel-props-cap/cases.json");

    #[derive(serde::Deserialize)]
    struct Fixture {
        conversions: Vec<ConversionRow>,
    }

    #[derive(serde::Deserialize)]
    struct ConversionRow {
        label: String,
        xml: Option<String>,
        message: Option<serde_json::Value>,
        threw: Option<String>,
    }

    /// Every conversion row: the recorded XML through `cap_args_from_body`,
    /// field by field against the message the pin's `Deserialize` filled, or
    /// the refusal the row records.
    #[test]
    fn every_conversion_row_matches_the_pin() {
        let fixture: Fixture = serde_json::from_str(FIXTURE).expect("the fixture parses");
        assert!(
            fixture.conversions.len() >= 25,
            "the fixture carries the conversion rows"
        );
        for row in &fixture.conversions {
            let xml = row
                .xml
                .as_deref()
                .unwrap_or_else(|| panic!("{}: the row's XML survived the round trip", row.label));
            let parsed = from_xml(xml.as_bytes())
                .unwrap_or_else(|error| panic!("{}: the XML parses: {error}", row.label));
            match (&row.threw, &row.message) {
                (Some(threw), None) => {
                    let error = cap_args_from_body(&parsed).expect_err(&format!(
                        "{}: the pin's {} refuses the body",
                        row.label, threw
                    ));
                    assert_eq!(
                        error.field, "user_location",
                        "{}: the throwing key is the vector",
                        row.label
                    );
                }
                (None, Some(message)) => {
                    let args = cap_args_from_body(&parsed)
                        .unwrap_or_else(|error| panic!("{}: {error}", row.label));
                    check_message(&row.label, &args, cap_local_id_from_body(&parsed), message);
                }
                (threw, message) => {
                    panic!(
                        "{}: threw {threw:?} with a message present: {}",
                        row.label,
                        message.is_some()
                    )
                }
            }
        }
    }

    /// One row's args against the message dump: every field the module maps
    /// onto a `LandUpdateArgs`, the local id the handler reads for its
    /// land-list lookup, and the flag the cap never sets. The message's
    /// `obscure_media`, `obscure_music` and `privacy` map onto nothing here,
    /// and the module's own `obscure_moap` key is not in the dump; the
    /// region's request replay covers those through the stored row.
    fn check_message(
        label: &str,
        args: &LandUpdateArgs,
        local_id: i32,
        message: &serde_json::Value,
    ) {
        let text = |key: &str| {
            message[key]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: {key} is text"))
        };
        let number = |key: &str| {
            message[key]
                .as_i64()
                .unwrap_or_else(|| panic!("{label}: {key} is a number"))
        };
        let flag = |key: &str| {
            message[key]
                .as_bool()
                .unwrap_or_else(|| panic!("{label}: {key} is a boolean"))
        };
        let id = |key: &str| {
            Uuid::parse_str(text(key))
                .unwrap_or_else(|error| panic!("{label}: {key} is a uuid: {error}"))
        };
        assert_eq!(args.auth_buyer, id("AuthBuyerID"), "{label}: auth_buyer");
        assert_eq!(
            args.media_auto_scale,
            u8::from(flag("MediaAutoScale")),
            "{label}: media_auto_scale"
        );
        assert_eq!(args.category, number("Category") as u8, "{label}: category");
        assert_eq!(args.desc, text("Desc"), "{label}: desc");
        assert_eq!(args.group, id("GroupID"), "{label}: group");
        assert_eq!(
            args.landing_type,
            number("Landing") as u8,
            "{label}: landing_type"
        );
        assert_eq!(local_id, number("LocalID") as i32, "{label}: local_id");
        assert_eq!(
            args.media_description,
            text("MediaDesc"),
            "{label}: media_description"
        );
        assert_eq!(
            args.media_height,
            number("MediaHeight") as i32,
            "{label}: media_height"
        );
        assert_eq!(args.media_loop, flag("MediaLoop"), "{label}: media_loop");
        assert_eq!(args.media_id, id("MediaID"), "{label}: media_id");
        assert_eq!(args.media_type, text("MediaType"), "{label}: media_type");
        assert_eq!(args.media_url, text("MediaURL"), "{label}: media_url");
        assert_eq!(
            args.media_width,
            number("MediaWidth") as i32,
            "{label}: media_width"
        );
        assert_eq!(args.music_url, text("MusicURL"), "{label}: music_url");
        assert_eq!(args.name, text("Name"), "{label}: name");
        assert_eq!(
            args.parcel_flags,
            message["ParcelFlags"].as_u64().unwrap() as u32,
            "{label}: parcel_flags"
        );
        check_real(label, "pass_hours", args.pass_hours, &message["PassHours"]);
        assert_eq!(
            args.pass_price,
            message["PassPrice"].as_u64().unwrap() as u32 as i32,
            "{label}: pass_price"
        );
        assert_eq!(
            args.sale_price,
            message["SalePrice"].as_u64().unwrap() as u32 as i32,
            "{label}: sale_price"
        );
        assert_eq!(args.snapshot, id("SnapshotID"), "{label}: snapshot");
        assert_eq!(args.see_avs, flag("SeeAVs"), "{label}: see_avs");
        assert_eq!(
            args.any_av_sounds,
            flag("AnyAVSounds"),
            "{label}: any_av_sounds"
        );
        assert_eq!(
            args.group_av_sounds,
            flag("GroupAVSounds"),
            "{label}: group_av_sounds"
        );
        assert_eq!(
            args.user_location,
            vector_of(&message["UserLocation"]),
            "{label}: user_location"
        );
        assert_eq!(
            args.user_look_at,
            vector_of(&message["UserLookAt"]),
            "{label}: user_look_at"
        );
        assert!(
            !args.without_media_details,
            "{label}: the cap carries the media details and avatar settings"
        );
    }

    /// The dump's real: a number, or the non-finite float's name under the
    /// pinned culture — `NaN`, `∞` and `-∞`, the float's `ToString` answering
    /// the culture's symbols (`string-specials` and `parse-policy` carry two
    /// of the three).
    fn check_real(label: &str, field: &str, actual: f32, dump: &serde_json::Value) {
        match dump {
            serde_json::Value::String(name) => match name.as_str() {
                "NaN" => assert!(actual.is_nan(), "{label}: {field} is the NaN"),
                "∞" => assert_eq!(actual, f32::INFINITY, "{label}: {field}"),
                "-∞" => assert_eq!(actual, f32::NEG_INFINITY, "{label}: {field}"),
                other => panic!("{label}: {field} names {other}"),
            },
            number => assert_eq!(
                actual,
                number
                    .as_f64()
                    .unwrap_or_else(|| panic!("{label}: {field} is a real")) as f32,
                "{label}: {field}"
            ),
        }
    }

    /// The dump's vector: three components, finite or named.
    fn vector_of(dump: &serde_json::Value) -> [f32; 3] {
        let items = dump.as_array().expect("the vector is an array");
        let real = |index: usize| match &items[index] {
            serde_json::Value::Number(number) => number.as_f64().expect("a real") as f32,
            other => panic!("the vector component is a real: {other}"),
        };
        [real(0), real(1), real(2)]
    }
}
