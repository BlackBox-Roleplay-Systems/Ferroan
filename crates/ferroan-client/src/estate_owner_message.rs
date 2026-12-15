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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (convertParamStringToBool 6491–6500, HandleEstateOwnerMessage
//      11017–11042, the `setregioninfo` case at 11030–11039, the
//      `estateaccessdelta` case at 11148–11152, and the
//      `refreshmapvisibility` case at 11290–11316)
//   Source/OpenSim.Framework/IClientAPI.cs (SetEstateFlagsRequest 347–349)
//   Source/OpenSim.Framework/Culture.cs (NumberFormatInfo 84–88)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// and OpenMetaverse.Types/UtilsConversions.cs (BytesToString 1894–1902) at
// OpenSim-NGC/libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b.
// The .NET conversions the handler runs (`Convert.ToDecimal` under the en-US
// `NumberFormatInfo`, `Convert.ToInt16` on the decimal and on the string, and
// the `(float)` cast) are reproduced from runs of the runtime, not ported
// from source; the runs are recorded in fixtures/region-write and
// docs/found/Q616.md. The `UUID(string)` constructor the `estateaccessdelta`
// case runs is recorded in fixtures/estate-delta (`uuid260` rows) and
// docs/found/Q617.md. The gate, the
// clamp and bucket, the store and the fan-out are the region side's, in
// ferroan-region's `region_info_write`, following EstateManagementModule.cs
// 540–568 and 571–631 at the same pin; the estate manager delta's gate,
// list and replies are the region side's, in ferroan-region's `staff` and
// `main`, following EstateManagementModule.cs 812–817, 908–931 and
// 1202–1261 at the same pin.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The estate owner message (260) methods this crate converts: the circuit
//! decodes them and posts the converted arguments; the gate, the list and
//! the replies are the region side's.
//!
//! `HandleEstateOwnerMessage` (LLClientView.cs 11017–11341) reads the method
//! name and, for `setregioninfo`, gates on `CanIssueEstateCommand` and then
//! converts the nine parameter blocks into the `SetEstateFlagsRequest`
//! arguments (IClientAPI.cs 347–349). This module is the conversion; the
//! gate runs on the region side, where the staff state lives, and a gate
//! failure is silent — no alert, no write — exactly as `None` posts nothing.
//!
//! The `estateaccessdelta` case (LLClientView.cs 11148–11152, Q617) gates on
//! the same `CanIssueEstateCommand(agentId, false)` and then converts
//! parameter 1 with `Convert.ToInt16` and parameter 2 with the
//! `new UUID(...)` constructor, firing `OnUpdateEstateAccessDeltaRequest`
//! with the invoice, the access type and the user. [`estate_access_delta`]
//! is that conversion; the gates, the owner drop, the manager list and the
//! `setaccess` reply are the region side's.
//!
//! The `refreshmapvisibility` case (LLClientView.cs 11290–11316, Q740) reads
//! nothing else — the name is the whole input, so [`refresh_map_visibility`]
//! is the decoding rather than a conversion; the region side holds the gate,
//! the shared cooldown and the regeneration.
//!
//! The pin raises the handler on the per-client packet job queue
//! (LLClientView.cs 8641 registers 260 with `doAsync`). A parameter block
//! count below what the case reads throws `IndexOutOfRangeException`, and a
//! conversion that cannot parse throws `FormatException` or
//! `OverflowException`; `JobEngine.ProcessRequests` (JobEngine.cs 218–252)
//! logs the exception and continues, and a full queue drops the job the same
//! way (182–216). The write does not happen and the connection lives.
//! `set_region_info` and `estate_access_delta` answer `None` for all of
//! those cases: the same observable behaviour.
//!
//! `bytes_to_string` is `Utils.BytesToString` (one trailing NUL dropped, the
//! rest lossy UTF-8); it is not `ferroan_protocol::field_str`, which cuts at
//! the first NUL.

use ferroan_protocol::msgs;
use std::cmp::Ordering;
use uuid::Uuid;

/// The largest magnitude a `decimal` holds: 2^96 − 1, the digits `Convert.
/// ToDecimal` keeps before it throws `OverflowException`.
const DECIMAL_MAX_UNITS: i128 = 79_228_162_514_264_337_593_543_950_335;

/// The `decimal` scale limit: fraction digits past the 28th are dropped.
const DECIMAL_SCALE_MAX: u32 = 28;

/// One `setregioninfo` message with the nine arguments of
/// `SetEstateFlagsRequest` (IClientAPI.cs 347–349) already converted, in
/// delegate order. `block_land_resell` carries the `!` of LLClientView.cs
/// 11034; `EstateSetRegionInfoHandler` (EstateManagementModule.cs 540–568)
/// negates it once more, so the setting lands as parameter 3's
/// `convertParamStringToBool` said. The clamp on `max_agents`, the maturity
/// bucket, the store and the fan-out are the region side's.
#[derive(Clone, Debug, PartialEq)]
pub struct SetRegionInfoMessage {
    /// Parameter 0, stored as `BlockTerraform`.
    pub block_terraform: bool,
    /// Parameter 1, stored as `BlockFly`.
    pub no_fly: bool,
    /// Parameter 2, stored as `AllowDamage`.
    pub allow_damage: bool,
    /// Parameter 3 with the `!` of 11034 applied; the handler negates it
    /// again into `AllowLandResell`.
    pub block_land_resell: bool,
    /// Parameter 4: `Convert.ToInt16(Convert.ToDecimal(s, en-US))`.
    pub max_agents: i16,
    /// Parameter 5: `(float)Convert.ToDecimal(s, en-US)`.
    pub object_bonus_factor: f32,
    /// Parameter 6: `Convert.ToInt16(s)`, the plain culture conversion.
    pub mature_level: i16,
    /// Parameter 7, stored as `RestrictPushing`.
    pub restrict_push_object: bool,
    /// Parameter 8, stored as `AllowLandJoinDivide`.
    pub allow_parcel_changes: bool,
}

/// One `setregioninfo` message converted, or `None` when the pin writes
/// nothing: another method name, fewer than nine parameter blocks, or a
/// conversion that throws (see the module docs).
pub fn set_region_info(message: &msgs::EstateOwnerMessage) -> Option<SetRegionInfoMessage> {
    if bytes_to_string(&message.method_data.method) != "setregioninfo" {
        return None;
    }
    let params = message.param_list.as_slice();
    if params.len() < 9 {
        return None;
    }
    let parameter = |index: usize| params[index].parameter.as_slice();
    Some(SetRegionInfoMessage {
        block_terraform: convert_param_string_to_bool(parameter(0)),
        no_fly: convert_param_string_to_bool(parameter(1)),
        allow_damage: convert_param_string_to_bool(parameter(2)),
        block_land_resell: !convert_param_string_to_bool(parameter(3)),
        max_agents: decimal_en_us(parameter(4))
            .and_then(|value| value.to_int16())
            .ok()?,
        object_bonus_factor: decimal_en_us(parameter(5))
            .map(|value| value.to_f32())
            .ok()?,
        mature_level: to_int16_plain(parameter(6)).ok()?,
        restrict_push_object: convert_param_string_to_bool(parameter(7)),
        allow_parcel_changes: convert_param_string_to_bool(parameter(8)),
    })
}

/// Whether a (260) message carries the `refreshmapvisibility` method
/// (LLClientView.cs 11290). The case reads no parameter block and no other
/// field of the message: the method name, decoded by
/// [`bytes_to_string`] like every other case's, is the whole input, and the
/// region side holds the gate, the shared cooldown and the regeneration
/// (Q740). A name that differs by case, by a second trailing NUL or by any
/// other byte is another method: the pin's `switch` falls to its `default`
/// (11329-11341), which logs the unknown method and its parameters and
/// answers nothing.
pub fn refresh_map_visibility(message: &msgs::EstateOwnerMessage) -> bool {
    bytes_to_string(&message.method_data.method) == "refreshmapvisibility"
}

/// One `estateaccessdelta` message with the arguments the pin reads at
/// LLClientView.cs 11148–11152: the invoice the `setaccess` reply echoes
/// (`MethodData.Invoice`), the access type parameter 1 converts with
/// `Convert.ToInt16`, and the target user parameter 2 the `new UUID(...)`
/// constructor reads. The gate, the owner drop, the manager list and the
/// replies are the region side's.
#[derive(Clone, Debug, PartialEq)]
pub struct EstateAccessDeltaMessage {
    /// `MethodData.Invoice`, echoed by the `setaccess` reply (6517).
    pub invoice: Uuid,
    /// Parameter 1: `Convert.ToInt16(Utils.BytesToString(...))` (11150), the
    /// estate access bits the region tests.
    pub access_type: i16,
    /// Parameter 2: `new UUID(Utils.BytesToString(...))` (11152), the target
    /// user under the constructor's rules ([`omv_uuid_ctor`]).
    pub user: Uuid,
}

/// One `estateaccessdelta` message converted, or `None` when the pin does
/// nothing: another method name, fewer than three parameter blocks — the
/// case reads `ParamList[1]` and `ParamList[2]` and a short list throws
/// `IndexOutOfRangeException` into the job queue — or a conversion that
/// throws (`Convert.ToInt16` or the `UUID(string)` constructor, both
/// `FormatException` or `OverflowException`; see the module docs).
pub fn estate_access_delta(message: &msgs::EstateOwnerMessage) -> Option<EstateAccessDeltaMessage> {
    if bytes_to_string(&message.method_data.method) != "estateaccessdelta" {
        return None;
    }
    let params = message.param_list.as_slice();
    if params.len() < 3 {
        return None;
    }
    Some(EstateAccessDeltaMessage {
        invoice: message.method_data.invoice,
        access_type: to_int16_plain(params[1].parameter.as_slice()).ok()?,
        user: omv_uuid_ctor(&bytes_to_string(&params[2].parameter))?,
    })
}

/// The OpenMetaverse `UUID(string)` constructor the pin runs on parameter 2
/// (LLClientView.cs 11152): leading ASCII spaces skipped, then the
/// 36-character hyphenated form — dashes at indexes 8, 13, 18 and 23 — or
/// the 32-character flat hex form; everything past the body is ignored, and
/// text the body rules refuse throws `FormatException`, which the packet job
/// queue logs and continues past, so a refused field posts nothing. The rule
/// is the probe `ferroan-services`' `dotnet` module records against .NET 10
/// and `UtopiaSkye.OpenMetaverse.Types` 1.2.9 (`parse_uuid_ctor`: a tail, a
/// trailing NUL, a tab and garbage all construct; a leading NUL, an interior
/// NUL and a one-character-short body throw), and the fixture's `uuid260`
/// rows measure it on the assemblies the pin links; this crate keeps its own
/// copy because that module is crate-private, as `xmlrpc`'s does.
fn omv_uuid_ctor(text: &str) -> Option<Uuid> {
    let rest = text.trim_start_matches(' ');
    let chars: Vec<char> = rest.chars().collect();
    if chars.len() < 32 {
        return None;
    }
    let hyphenated = chars[8] == '-';
    let body_len = if hyphenated { 36 } else { 32 };
    if chars.len() < body_len {
        return None;
    }
    if hyphenated && (chars[13] != '-' || chars[18] != '-' || chars[23] != '-') {
        return None;
    }
    let mut body = String::with_capacity(body_len);
    for (index, ch) in chars.into_iter().take(body_len).enumerate() {
        let hyphen_slot = hyphenated && matches!(index, 8 | 13 | 18 | 23);
        if !hyphen_slot && !ch.is_ascii_hexdigit() {
            return None;
        }
        body.push(ch);
    }
    Uuid::parse_str(&body).ok()
}

/// `Utils.BytesToString` (UtilsConversions.cs 1894–1902): the empty field is
/// the empty string; one trailing NUL byte is dropped; what remains decodes
/// as UTF-8 with the bytes that do not decode replaced. Embedded NULs stay.
/// This is not `ferroan_protocol::field_str`, which cuts at the first NUL.
fn bytes_to_string(field: &[u8]) -> String {
    let bytes = field.strip_suffix(&[0]).unwrap_or(field);
    String::from_utf8_lossy(bytes).into_owned()
}

/// `convertParamStringToBool` (LLClientView.cs 6491–6500): the field decodes
/// first; `"1"` is true, and so are the lower-cased `"y"`, `"yes"`, `"t"` and
/// `"true"`. Everything else is false — `"yes "` and `"  y"` included, the
/// comparison is exact. The `ToLower` runs on the thread's culture; the
/// server's threads run an invariant-equivalent culture, where Rust's
/// `to_lowercase` agrees on every ASCII word.
fn convert_param_string_to_bool(field: &[u8]) -> bool {
    let text = bytes_to_string(field);
    if text == "1" {
        return true;
    }
    let lowered = text.to_lowercase();
    matches!(lowered.as_str(), "y" | "yes" | "t" | "true")
}

/// The exact value `Convert.ToDecimal` produces: all kept digits over a
/// power of ten, with the sign. A `decimal` is 96 bits of digits over a
/// power of ten up to 28; `units` never passes `DECIMAL_MAX_UNITS`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Decimal {
    negative: bool,
    units: i128,
    scale: u32,
}

/// Why a conversion threw: `FormatException` when the text is not a number
/// in the culture's format, `OverflowException` when the digits or the
/// rounded value leave the type's range. The pin lets both escape to the
/// packet job queue, which logs and continues.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ConversionError {
    Format,
    Overflow,
}

impl Decimal {
    /// `Convert.ToInt16(decimal)`: the value rounds to the nearest integer,
    /// ties to the even one, and the rounded integer must fit `i16`. The
    /// round comes before the range check: `32767.4` is 32767 and `-32768.4`
    /// is −32768, while `32767.5`, `-32768.6` and `40000` throw.
    fn to_int16(self) -> Result<i16, ConversionError> {
        let power = pow10(self.scale);
        let whole = self.units / power;
        let rest = self.units % power;
        let rounded = match (rest * 2).cmp(&power) {
            Ordering::Less => whole,
            Ordering::Greater => whole + 1,
            Ordering::Equal if whole % 2 == 0 => whole,
            Ordering::Equal => whole + 1,
        };
        let signed = if self.negative { -rounded } else { rounded };
        i16::try_from(signed).map_err(|_| ConversionError::Overflow)
    }

    /// `(float)` of the decimal: the exact value rounds to the nearest
    /// `f32`. The port divides in `f64` first, which double-rounds only
    /// past 15 significant digits — the bonus factor a viewer sends is far
    /// inside that, and every recorded case agrees.
    fn to_f32(self) -> f32 {
        let value = self.units as f64 / pow10(self.scale) as f64;
        let value = if self.negative { -value } else { value };
        value as f32
    }
}

/// 10^scale as `i128`; the scale never passes 28, so this cannot overflow.
fn pow10(scale: u32) -> i128 {
    let mut value = 1i128;
    for _ in 0..scale {
        value *= 10;
    }
    value
}

/// The white characters .NET's number parsers skip: U+0009 through U+000D
/// and U+0020, and nothing else. The fixture's `unicode` rows measure the
/// three parsers the (260) conversion runs — `Convert.ToDecimal`, the
/// single-argument `Convert.ToInt16` and the coercions' `Double.TryParse` —
/// refusing a leading or trailing U+0085, U+00A0, U+2003 or U+3000 that
/// `str::trim` would take, while U+000B, U+000C and U+000D parse. The set is
/// ASCII, so no UTF-8 continuation byte can match it.
fn is_dotnet_white(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ')
}

/// [`is_dotnet_white`] on a byte. The set is ASCII, so the parser's byte
/// loop can use it directly: a multi-byte character's bytes are all
/// ≥ 0x80 and never match.
fn is_dotnet_white_byte(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r' | b' ')
}

/// `String.Trim` under the .NET number parser's white set, where
/// [`str::trim`] takes every Unicode `White_Space` character.
fn dotnet_trim(text: &str) -> &str {
    text.trim_matches(is_dotnet_white)
}

/// `Convert.ToDecimal(s, Culture.NumberFormatInfo)` under the en-US format
/// (Culture.cs 84–88), as `HandleEstateOwnerMessage` runs it on parameters 4
/// and 5 (LLClientView.cs 11035–11036): the field decodes, trims, takes one
/// optional sign, then ASCII digits, group commas the parser skips wherever
/// a digit came before them in the integer part, and one decimal point. The
/// fixture's `convert260` rows (`fixtures/region-write/cases.txt`, generated
/// at Pin10 `7dbaf74dd6` through the same `Convert` calls the pin makes)
/// fix the grammar:
///
/// - `1,00`, `10,00`, `1,000,`, `1,,00`, `1,2,3`, `5,,` and `0,0` parse;
///   `,100`, `+,100`, `-,100`, `,5`, `,,5`, `1.000,5` and `1,000.5,` throw.
/// - `5.`, `.5`, `0.` and `+.5` parse; `.`, `1.5.5` and `1.2.3` throw.
/// - `" 12 "`, `"\t5"` and `"5\n"` parse; `""`, `" "`, `"--1"`, `"+-1"`,
///   `"+"`, `"-"` and `"1e2"` throw.
/// - The digits must fit 2^96 − 1. An integer part past the maximum throws
///   `OverflowException` whatever follows: `340282350000000000000000000000`,
///   `99999999999999999999999999999`, `79228162514264337593543950336` and
///   `340282350000000000000000000000.5` throw. A digit that no longer fits
///   — past the 28th fraction digit or past the coefficient — joins a
///   dropped part that rounds the last kept digit: above half up, exactly
///   half to the even digit, below half down, and once dropped a later
///   smaller digit does not re-enter. The fixture's `convert260 decimal`
///   rows carry the rule: `12345678901234567890123456789.5` is
///   `12345678901234567890123456790` (the tie rounds the odd digit up) and
///   `12345678901234567890123456788.5` stays `…788` (the tie holds the even
///   digit); `1.00000000000000000000000000006` is
///   `1.0000000000000000000000000001` and
///   `1.49999999999999999999999999995` is `1.5000000000000000000000000000`;
///   `79228162514264337593543950335.4` stays the maximum and `.5` on it
///   throws, the round-up passing it. A round-up that passes the maximum
///   throws. `79228162514264337593543950335` (2^96 − 1) parses and its
///   parameter-5 float cast is the power of two `7.9228163E+28`; the cast of
///   `12345678901234567890123456789.5` lands on `1.2345679E+28`, and the
///   nested parameter-4 `ToInt16` throws there.
///
/// Unicode digits are not digits under en-US: the fixture's `unicode` rows
/// record `EX:FormatException` from `Convert.ToDecimal` and both
/// `Convert.ToInt16` forms on `１２`, `٢٠`, `١٢٣` and `2０` (and 0 from the
/// OSD coercions), which the ASCII test here makes equivalent.
///
/// The trim is the .NET number parser's, not `str::trim`'s: U+0009 through
/// U+000D and U+0020 only. The fixture's `unicode` rows measure all three
/// parsers — `Convert.ToDecimal`, both `Convert.ToInt16` forms and the
/// coercions' `Double.TryParse` — refusing a leading or trailing U+0085,
/// U+00A0, U+2003 or U+3000 while U+000B, U+000C and U+000D parse.
///
/// `NumberStyles.Number` carries `AllowTrailingSign`: a sign may follow the
/// mantissa — with the style's white between them — and negates the value
/// when no leading sign was read. `"5-"`, `" 5- "`, `"5 -"`, `"5- "`,
/// `"1.5-"`, `"5+"`, `"1,000-"` and `"5.-"` parse; `"-5-"`, `"+5+"`, `"5-5"`,
/// `"- 5-"`, `"5--"` and `"-5 -"` throw. Parameter 6's single-argument
/// `Convert.ToInt16` runs `NumberStyles.Integer`, which carries no trailing
/// sign, and the coercions' `Float | AllowThousands` refuses it too; the
/// fixture's `convert260 int16` and `coerce` rows pin both refusals.
fn decimal_en_us(field: &[u8]) -> Result<Decimal, ConversionError> {
    let text = bytes_to_string(field);
    let trimmed = dotnet_trim(&text);
    let bytes = trimmed.as_bytes();
    let mut index = 0;
    let mut negative = false;
    let mut leading_sign = false;
    if matches!(bytes.first(), Some(b'+') | Some(b'-')) {
        negative = bytes[0] == b'-';
        leading_sign = true;
        index = 1;
    }
    let mut units: i128 = 0;
    let mut scale = 0;
    let mut kept_fraction = 0;
    let mut seen_digit = false;
    let mut saw_point = false;
    let mut fraction = false;
    // The digits the coefficient and the scale cannot keep: the first one,
    // and whether any non-zero digit follows it (the tie test).
    let mut dropped_first: Option<u8> = None;
    let mut dropped_nonzero = false;
    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            b'0'..=b'9' => {
                let digit = i128::from(byte - b'0');
                // A digit joins the coefficient while nothing has been
                // dropped yet, the scale has room and the coefficient still
                // fits 96 bits; the first digit that cannot join starts the
                // dropped part, and once started the part stays dropped —
                // the fixture's recovery-corner row shows a later smaller
                // digit does not re-enter a full coefficient. The dropped
                // part rounds the last kept digit once at the end.
                let next = units
                    .checked_mul(10)
                    .and_then(|value| value.checked_add(digit));
                let fits = !fraction
                    || (kept_fraction < DECIMAL_SCALE_MAX
                        && next.is_some_and(|value| value <= DECIMAL_MAX_UNITS));
                match next {
                    Some(value) if dropped_first.is_none() && fits => {
                        units = value;
                        if fraction {
                            kept_fraction += 1;
                            scale = kept_fraction;
                        }
                    }
                    Some(_) if dropped_first.is_none() => {
                        dropped_first = Some(byte - b'0');
                    }
                    Some(_) => {
                        if byte != b'0' {
                            dropped_nonzero = true;
                        }
                    }
                    // The integer part alone is past what `i128` holds; the
                    // pin's parse throws `OverflowException` on it too.
                    None => return Err(ConversionError::Overflow),
                }
                seen_digit = true;
                index += 1;
            }
            b',' => {
                // A group comma is skipped wherever a digit came before it
                // in the integer part; before any digit, or after the point,
                // it throws.
                if fraction || !seen_digit {
                    return Err(ConversionError::Format);
                }
                index += 1;
            }
            b'.' => {
                if saw_point {
                    return Err(ConversionError::Format);
                }
                saw_point = true;
                fraction = true;
                index += 1;
            }
            // The trailing sign: `AllowTrailingSign` lets a sign follow the
            // mantissa — directly, or with the style's white between — and
            // negate the whole value when no leading sign was read. Nothing
            // but white may follow that sign (the fixture's `5 - 5` row
            // throws), a leading sign rules it out (`-5-`, `-5 -`), and a
            // sign-less white or a second sign is a format error (`5 5`,
            // `5--`).
            _ if !leading_sign && (is_dotnet_white_byte(byte) || matches!(byte, b'+' | b'-')) => {
                while index < bytes.len() && is_dotnet_white_byte(bytes[index]) {
                    index += 1;
                }
                if index == bytes.len() {
                    break;
                }
                if !matches!(bytes[index], b'+' | b'-') {
                    return Err(ConversionError::Format);
                }
                negative = bytes[index] == b'-';
                index += 1;
                while index < bytes.len() && is_dotnet_white_byte(bytes[index]) {
                    index += 1;
                }
                if index != bytes.len() {
                    return Err(ConversionError::Format);
                }
                break;
            }
            _ => return Err(ConversionError::Format),
        }
    }
    if !seen_digit {
        return Err(ConversionError::Format);
    }
    // The dropped part rounds the last kept digit: above half up, exactly
    // half to the even digit, below half down. A round-up that passes the
    // maximum throws, and so does an integer part past it whatever follows
    // — the fixture's `convert260 decimal` rows carry both.
    if let Some(first) = dropped_first {
        let up = match first.cmp(&5) {
            Ordering::Less => false,
            Ordering::Greater => true,
            Ordering::Equal => dropped_nonzero || units % 2 == 1,
        };
        if up {
            units += 1;
        }
    }
    if units > DECIMAL_MAX_UNITS {
        return Err(ConversionError::Overflow);
    }
    Ok(Decimal {
        negative,
        units,
        scale,
    })
}

/// `Convert.ToInt16(string)` — the culture conversion parameter 6 runs
/// (LLClientView.cs 11037): trim, one optional sign, ASCII digits only, no
/// comma, point or exponent, and the value must fit `i16`. `"007"` is 7;
/// `"5.9"`, `"5.0"`, `"1,000"`, `"0x10"`, `"1e2"`, `"twenty"` and the
/// trailing sign `"5-"` throw `FormatException` — `NumberStyles.Integer`
/// carries `AllowLeadingSign` but no `AllowTrailingSign`; `"32768"`,
/// `"-32769"`, `"9223372036854775808"` and a 40-digit run throw
/// `OverflowException`. The trim is the .NET parser's white set
/// ([`is_dotnet_white`]): the fixture's `unicode` rows measure this form
/// refusing a leading or trailing U+0085, U+00A0, U+2003 or U+3000
/// (`"\u{3000}20"` throws where `str::trim` would take 20) while U+000B and
/// U+000C parse.
fn to_int16_plain(field: &[u8]) -> Result<i16, ConversionError> {
    let text = bytes_to_string(field);
    let trimmed = dotnet_trim(&text);
    let (negative, digits) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ConversionError::Format);
    }
    let mut value: i128 = 0;
    for byte in digits.bytes() {
        value = value
            .checked_mul(10)
            .and_then(|accumulated| accumulated.checked_add(i128::from(byte - b'0')))
            .ok_or(ConversionError::Overflow)?;
    }
    let value = if negative { -value } else { value };
    i16::try_from(value).map_err(|_| ConversionError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::{
        ConversionError, Decimal, EstateAccessDeltaMessage, SetRegionInfoMessage, bytes_to_string,
        convert_param_string_to_bool, decimal_en_us, estate_access_delta, omv_uuid_ctor,
        refresh_map_visibility, set_region_info, to_int16_plain,
    };
    use ferroan_protocol::msgs;
    use uuid::Uuid;

    fn message(method: &[u8], params: &[&[u8]]) -> msgs::EstateOwnerMessage {
        let mut message = msgs::EstateOwnerMessage::default();
        message.method_data.method = method.to_vec();
        message.param_list = params
            .iter()
            .map(|parameter| msgs::estate_owner_message::ParamList {
                parameter: parameter.to_vec(),
            })
            .collect();
        message
    }

    /// `Utils.BytesToString` (UtilsConversions.cs 1894–1902), the fixture's
    /// `param260 bytes` rows: one trailing NUL drops, embedded NULs stay, and
    /// invalid UTF-8 replaces per byte.
    #[test]
    fn bytes_to_string_drops_one_trailing_nul() {
        assert_eq!(bytes_to_string(b""), "");
        assert_eq!(bytes_to_string(b"\0"), "");
        assert_eq!(bytes_to_string(b"a\0"), "a");
        assert_eq!(bytes_to_string(b"a\0\0"), "a\0");
        assert_eq!(bytes_to_string(b"a\0b"), "a\0b");
        assert_eq!(bytes_to_string("éü".as_bytes()), "éü");
        assert_eq!(bytes_to_string(b"\xff\xfeA"), "\u{FFFD}\u{FFFD}A");
    }

    /// `convertParamStringToBool` (LLClientView.cs 6491–6500), the fixture's
    /// `param260 bool` rows, measured on the pin's private method through
    /// reflection. The comparison is exact; padding does not count.
    #[test]
    fn param_bool_table() {
        for text in [
            "1", "Y", "y", "YES", "Yes", "T", "t", "TRUE", "True", "true",
        ] {
            assert!(convert_param_string_to_bool(text.as_bytes()), "{text}");
        }
        for text in ["0", "yes ", "", "  y", "2", "TRUE "] {
            assert!(!convert_param_string_to_bool(text.as_bytes()), "{text}");
        }
    }

    /// `Convert.ToInt16(Convert.ToDecimal(s, enUS))`, the fixture's
    /// `convert260 int16(decimal …)` rows, which carry every case here: the
    /// group commas the parser skips, the point forms, the trim and sign
    /// rules, and the throws.
    #[test]
    fn decimal_parses_and_converts() {
        let cases: &[(&str, i16)] = &[
            // Grouping (the fixture's convert260 rows).
            ("1,000", 1000),
            ("1,00", 100),
            ("10,00", 1000),
            ("1,000,", 1000),
            ("1,,00", 100),
            ("1,2,3", 123),
            ("0,0", 0),
            ("5,,", 5),
            ("+5,", 5),
            ("+5,000.5", 5000),
            // Point forms (the fixture's convert260 rows).
            ("5.", 5),
            (".5", 0),
            ("1.5", 2),
            ("5.55", 6),
            ("0.", 0),
            ("-.5", 0),
            ("+.5", 0),
            ("5.9", 6),
            ("00.50", 0),
            ("007", 7),
            ("-007", -7),
            // Trim and sign (the fixture's convert260 rows).
            ("\t5", 5),
            ("5\n", 5),
            (" 12 ", 12),
            ("+5", 5),
            ("-0", 0),
            // Fraction digits past the 28th round the 28th: the dropped
            // part is below half here, so both values hold.
            ("1.00000000000000000000000000001", 1),
            ("0.00000000000000000000000000001", 0),
        ];
        for (text, expected) in cases {
            let value = decimal_en_us(text.as_bytes())
                .unwrap_or_else(|error| panic!("{text}: {error:?}"))
                .to_int16()
                .unwrap_or_else(|error| panic!("{text}: {error:?}"));
            assert_eq!(value, *expected, "{text}");
        }
    }

    /// The same conversion on the text that throws: the fixture's
    /// `convert260` rows carry every case here. `Format` is the grammar,
    /// `Overflow` the range — the range set throws through the chain
    /// whether the parse or the `ToInt16` is the throw, and
    /// `the_rounding_rule_matches_the_fixture` pins which is which.
    #[test]
    fn decimal_rejects() {
        let format = [
            ",100",
            "+,100",
            "-,100",
            ",5",
            ",,5",
            "1.000,5",
            "1,000.5,",
            ".,",
            "1.5.5",
            "1.2.3",
            ".",
            "",
            " ",
            "--1",
            "+-1",
            "+",
            "-",
            "1e2",
            "abc",
            // The white outside the .NET parser's set: the fixture's
            // `convert260 int16(decimal …)` rows record `EX:FormatException`
            // on a leading or trailing U+00A0 and U+3000, which `str::trim`
            // would have taken.
            "\u{A0}5",
            "5\u{A0}",
            "\u{3000}5",
        ];
        for text in format {
            assert_eq!(
                decimal_en_us(text.as_bytes()).err(),
                Some(ConversionError::Format),
                "{text}"
            );
        }
        let overflow = [
            "40000",
            "-40000",
            "2147483647",
            "2147483648",
            "99999999999999999999999999999",
            "79228162514264337593543950335",
            "79228162514264337593543950336",
            "12345678901234567890123456789.5",
            "340282350000000000000000000000",
            "1000000,000000",
            "1,000,000",
        ];
        for text in overflow {
            // The parse throws for the runs past 2^96 − 1; the rest parse
            // and the `i16` conversion throws.
            match decimal_en_us(text.as_bytes()) {
                Ok(value) => {
                    assert_eq!(
                        value.to_int16().err(),
                        Some(ConversionError::Overflow),
                        "{text}"
                    );
                }
                Err(error) => assert_eq!(error, ConversionError::Overflow, "{text}"),
            }
        }
    }

    /// The trailing sign, row for row against the fixture's
    /// `convert260 int16(decimal …)` and `convert260 float-decimal` rows
    /// added for it: `NumberStyles.Number` carries `AllowTrailingSign`, so a
    /// sign may follow the mantissa — directly or with the style's white
    /// between — and negate the value when no leading sign was read. The
    /// i16 column is the nested parameter-4 conversion (`1.5-` is −1.5, which
    /// the round takes to −2, the tie to even); `Err` is the throw both
    /// channels record — one sign only, and never beside a leading one.
    #[test]
    fn the_trailing_sign_table_matches_the_fixture() {
        // What the two channels answer on each row: the decimal parse, and the
        // nested `ToInt16(ToDecimal(s))` the fixture's i16 column records.
        type Parsed = Result<Decimal, ConversionError>;
        type Converted = Result<i16, ConversionError>;
        let cases: &[(&str, Parsed, Converted)] = &[
            ("5-", ok_decimal(true, 5, 0), Ok(-5)),
            ("20-", ok_decimal(true, 20, 0), Ok(-20)),
            ("5+", ok_decimal(false, 5, 0), Ok(5)),
            (" 5- ", ok_decimal(true, 5, 0), Ok(-5)),
            ("5 -", ok_decimal(true, 5, 0), Ok(-5)),
            ("5- ", ok_decimal(true, 5, 0), Ok(-5)),
            ("5 - ", ok_decimal(true, 5, 0), Ok(-5)),
            (" 5 -", ok_decimal(true, 5, 0), Ok(-5)),
            ("1.5-", ok_decimal(true, 15, 1), Ok(-2)),
            ("1,000-", ok_decimal(true, 1000, 0), Ok(-1000)),
            ("5.-", ok_decimal(true, 5, 0), Ok(-5)),
            (
                "-5-",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
            (
                "+5+",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
            (
                "5-5",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
            (
                "- 5-",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
            (
                "5--",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
            // The white-then-sign forms: after the mantissa only the style's
            // white may run, then at most one sign, then only white.
            (
                "5 - -",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
            (
                "-5 -",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
            (
                "5 - 5",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
            (
                "5 5",
                Err(ConversionError::Format),
                Err(ConversionError::Format),
            ),
        ];
        for (text, parsed, converted) in cases {
            let value = decimal_en_us(text.as_bytes());
            assert_eq!(&value, parsed, "{text} parse");
            let i16 = match value {
                Ok(decimal) => decimal.to_int16(),
                Err(error) => Err(error),
            };
            assert_eq!(&i16, converted, "{text} i16");
        }
        // The parameter-5 float channel on the same rows: the cast keeps the
        // fraction the i16 column rounds.
        let floats: &[(&str, f32)] = &[
            ("5-", -5.0),
            ("1.5-", -1.5),
            ("5+", 5.0),
            (" 5- ", -5.0),
            ("1,000-", -1000.0),
        ];
        for (text, expected) in floats {
            let value = decimal_en_us(text.as_bytes());
            assert_eq!(value.unwrap().to_f32(), *expected, "{text} f32");
        }
        // The float channel's throw is the parse's: the fixture's
        // `convert260 float-decimal [-5-]` row records `EX:FormatException`.
        assert_eq!(
            decimal_en_us(b"-5-").err(),
            Some(ConversionError::Format),
            "-5- f32"
        );
    }

    /// The parse result a row's coefficient, scale and sign spell out.
    fn ok_decimal(negative: bool, units: i128, scale: u32) -> Result<Decimal, ConversionError> {
        Ok(Decimal {
            negative,
            units,
            scale,
        })
    }

    /// The `i16` boundary set, carried by the fixture's
    /// `convert260 int16(decimal …)` rows: the round comes before the range
    /// check, ties go to the even integer.
    #[test]
    fn decimal_i16_boundaries() {
        let cases: &[(&str, Result<i16, ConversionError>)] = &[
            ("32767", Ok(32767)),
            ("32768", Err(ConversionError::Overflow)),
            ("-32768", Ok(-32768)),
            ("-32769", Err(ConversionError::Overflow)),
            ("32767.6", Err(ConversionError::Overflow)),
            ("32767.5", Err(ConversionError::Overflow)),
            ("32767.4", Ok(32767)),
            ("32767.4999", Ok(32767)),
            ("-32768.5", Ok(-32768)),
            ("-32768.4", Ok(-32768)),
            ("-32768.6", Err(ConversionError::Overflow)),
            ("-32767.5", Ok(-32768)),
            ("32766.6", Ok(32767)),
            ("-32767.6", Ok(-32768)),
        ];
        for (text, expected) in cases {
            let value = decimal_en_us(text.as_bytes())
                .unwrap_or_else(|error| panic!("{text}: {error:?}"))
                .to_int16();
            assert_eq!(&value, expected, "{text}");
        }
    }

    /// The parse's rounding rule, row for row against the fixture's
    /// `convert260 decimal` lines: the digits past the 28th scale or past
    /// the 96-bit coefficient round the last kept digit — above half up,
    /// exactly half to even, below half down — a dropped digit does not
    /// re-enter, and a round-up (or an integer part) past the maximum
    /// throws.
    #[test]
    fn the_rounding_rule_matches_the_fixture() {
        // What the parse keeps: the coefficient and scale, or the throw.
        type Parsed = Result<(i128, u32), ConversionError>;
        let cases: &[(&str, Parsed)] = &[
            // The tie rounds the odd digit up and holds the even one.
            (
                "12345678901234567890123456789.5",
                Ok((12_345_678_901_234_567_890_123_456_790, 0)),
            ),
            (
                "12345678901234567890123456788.5",
                Ok((12_345_678_901_234_567_890_123_456_788, 0)),
            ),
            // One kept fraction digit, then the tie: the kept digit is odd.
            (
                "1234567890123456789012345678.95",
                Ok((12_345_678_901_234_567_890_123_456_790, 1)),
            ),
            // The maximum with a tie rounds up past it: the parse throws.
            (
                "79228162514264337593543950335.5",
                Err(ConversionError::Overflow),
            ),
            (
                "79228162514264337593543950335.4",
                Ok((79_228_162_514_264_337_593_543_950_335, 0)),
            ),
            // The scale cap rounds the 28th digit: up on 6, on the odd tie,
            // and down on the even tie.
            (
                "1.00000000000000000000000000006",
                Ok((10_000_000_000_000_000_000_000_000_001, 28)),
            ),
            (
                "1.49999999999999999999999999995",
                Ok((15_000_000_000_000_000_000_000_000_000, 28)),
            ),
            (
                "1.00000000000000000000000000005000000000",
                Ok((10_000_000_000_000_000_000_000_000_000, 28)),
            ),
            // An integer part past the maximum throws whatever follows.
            (
                "340282350000000000000000000000.5",
                Err(ConversionError::Overflow),
            ),
            // The long fractions: below half holds, above half rounds up,
            // and the dropped part never re-enters through a later smaller
            // digit — the row's 7 starts the dropped part and the 1 that
            // would fit cannot join it back.
            (
                "12345678901234567890123456789.123456789012345678901234567890123456789",
                Ok((12_345_678_901_234_567_890_123_456_789, 0)),
            ),
            (
                "12345678901234567890123456789.59999999999999999999999999999",
                Ok((12_345_678_901_234_567_890_123_456_790, 0)),
            ),
            (
                "79228162514264337593543950335.00000000000000000000000000001",
                Ok((79_228_162_514_264_337_593_543_950_335, 0)),
            ),
            (
                "7922816251426433759354395033.70000000000000000000000000001",
                Ok((7_922_816_251_426_433_759_354_395_034, 0)),
            ),
        ];
        for (text, expected) in cases {
            let value =
                decimal_en_us(text.as_bytes()).map(|decimal| (decimal.units, decimal.scale));
            assert_eq!(&value, expected, "{text}");
        }
    }

    /// `(float)Convert.ToDecimal(s, enUS)`, the fixture's
    /// `convert260 float-decimal` rows. The 2^96 − 1 case lands on 2^96
    /// (the row's `7.9228163E+28`), the largest `f32` power of two below
    /// the overflow; the bits are the assertion, not a re-derived decimal.
    /// The last row carries its decimal's digits at full precision: the
    /// `f32` tuple type rounds them once, the way the conversion under test
    /// rounds them, and a truncated literal would not be the measured row.
    /// The port divides in `f64` first, which double-rounds only past 15
    /// significant digits; every recorded case agrees, the 30-digit
    /// `12345678901234567890123456789.5` included — its `f32` bits are the
    /// correctly-rounded cast's (`0x6E1F_906D`).
    #[test]
    #[allow(clippy::excessive_precision)]
    fn decimal_to_f32_table() {
        let cases: &[(&str, f32)] = &[
            ("1.5", 1.5),
            ("2.0", 2.0),
            ("-0.5", -0.5),
            ("0.1", 0.1),
            ("16777217", 16777216.0),
            ("0.0000001", 1e-7),
            ("1.0000000000000000000000000001", 1.0),
            ("0.30000000000000004", 0.3),
            ("12345678901234567890123456789.5", 1.2345679e28),
            ("12345678901234567890", 1.2345679395506094e19),
        ];
        for (text, expected) in cases {
            let value = decimal_en_us(text.as_bytes())
                .unwrap_or_else(|error| panic!("{text}: {error:?}"))
                .to_f32();
            assert_eq!(value, *expected, "{text}");
        }
        let max = decimal_en_us(b"79228162514264337593543950335")
            .unwrap()
            .to_f32();
        assert_eq!(max.to_bits(), 0x6F80_0000);
        let neg = decimal_en_us(b"-79228162514264337593543950335")
            .unwrap()
            .to_f32();
        assert_eq!(neg.to_bits(), 0xEF80_0000);
        assert_eq!(
            decimal_en_us(b"340282350000000000000000000000").err(),
            Some(ConversionError::Overflow)
        );
    }

    /// `Convert.ToInt16(string)`, the fixture's `convert260 int16` rows:
    /// the trim, the sign, the ASCII-only digit test and the range.
    #[test]
    fn plain_i16_table() {
        let parses: &[(&str, i16)] = &[
            ("20", 20),
            (" 20 ", 20),
            ("+20", 20),
            ("-20", -20),
            ("32767", 32767),
            ("-32768", -32768),
            ("007", 7),
            ("\t5", 5),
            ("5\n", 5),
            ("5 ", 5),
            (" 5", 5),
            // The two white characters of the .NET parser's set the table
            // above does not carry: U+000B and U+000C parse (the fixture's
            // `convert260 int16 [\u000B5]` and `[\u000C5]` rows).
            ("\u{b}5", 5),
            ("\u{c}5", 5),
        ];
        for (text, expected) in parses {
            let value =
                to_int16_plain(text.as_bytes()).unwrap_or_else(|error| panic!("{text}: {error:?}"));
            assert_eq!(value, *expected, "{text}");
        }
        let format = [
            "1,000",
            "0x10",
            "twenty",
            "",
            "   ",
            "5.0",
            ".",
            "-",
            "+",
            "5.9",
            "1e2",
            "１２",
            "٢٠",
            "2０",
            // The trailing sign: `NumberStyles.Integer` carries no
            // `AllowTrailingSign`, and the white outside the parser's set is
            // not white at all to it — the fixture's `convert260 int16` rows
            // record `EX:FormatException` on all six.
            "5-",
            " 5- ",
            "5 -",
            "\u{3000}20",
            "\u{A0}20",
            "\u{2003}20",
        ];
        for text in format {
            assert_eq!(
                to_int16_plain(text.as_bytes()).err(),
                Some(ConversionError::Format),
                "{text}"
            );
        }
        let overflow = [
            "32768",
            "-32769",
            "9223372036854775807",
            "9223372036854775808",
        ];
        for text in overflow {
            assert_eq!(
                to_int16_plain(text.as_bytes()).err(),
                Some(ConversionError::Overflow),
                "{text}"
            );
        }
        // A run past the `i128` digits still throws `Overflow`, as the
        // pinned runtime's digit accumulation does.
        let huge = "1".to_string() + &"0".repeat(40);
        assert_eq!(
            to_int16_plain(huge.as_bytes()).err(),
            Some(ConversionError::Overflow)
        );
    }

    /// The `refreshmapvisibility` method name (LLClientView.cs 11290): the
    /// decoded name is the whole input. The fixture's `method` rows carry
    /// the trailing-NUL forms; the switch is the pin's, exact on the decoded
    /// string, so case, a second NUL and any other byte fall to the
    /// default case (11329-11341), which answers nothing.
    #[test]
    fn refresh_map_visibility_matches_only_its_name() {
        assert!(refresh_map_visibility(&message(
            b"refreshmapvisibility",
            &[]
        )));
        // The case reads no parameter block: none, one or many all match.
        assert!(refresh_map_visibility(&message(
            b"refreshmapvisibility",
            &[b"anything", b"at all"]
        )));
        // One trailing NUL drops (Utils.BytesToString); two do not.
        assert!(refresh_map_visibility(&message(
            b"refreshmapvisibility\0",
            &[]
        )));
        assert!(!refresh_map_visibility(&message(
            b"refreshmapvisibility\0\0",
            &[]
        )));
        // The switch compares the decoded string exactly: case, padding and
        // a prefix are other names.
        for other in [
            "RefreshMapVisibility",
            "refreshmapvisibility ",
            " refreshmapvisibility",
            "refreshmap",
            "refreshmapvisibilit",
            "setregioninfo",
            "getinfo",
            "",
        ] {
            assert!(
                !refresh_map_visibility(&message(other.as_bytes(), &[])),
                "{other:?} is another method"
            );
        }
    }

    /// The fixture's name rows, measured row by row against
    /// `fixtures/map-refresh/cases.txt`: the method hex each row ran is the
    /// decoder's input, and whether the pin answered a datagram is what the
    /// name match has to predict. A method row ran the case exactly when it
    /// answered: its owner passes the gate and the cooldown starts at
    /// `min`, so a matched name regenerates and alerts `Terrain map
    /// generated`, and an unmatched one falls to the default case, which
    /// logs and answers nothing. Every other row carries the plain name —
    /// the gate and module rows matched it before their own refusals — and
    /// matches.
    #[test]
    fn the_fixture_name_rows_match_the_decoder() {
        let recording = include_str!("../../../fixtures/map-refresh/cases.txt");
        let mut rows = 0;
        let mut method_rows = 0;
        for line in recording.lines() {
            let Some(rest) = line.strip_prefix("case ") else {
                continue;
            };
            let name = rest.split_whitespace().next().unwrap_or_default();
            let (method, matched) = match rest
                .split_whitespace()
                .find_map(|word| word.strip_prefix("method="))
            {
                Some(hex) => {
                    method_rows += 1;
                    (unhex(hex), rest.contains("datagrams=1"))
                }
                None => (b"refreshmapvisibility".to_vec(), true),
            };
            assert_eq!(
                refresh_map_visibility(&message(&method, &[])),
                matched,
                "{name}"
            );
            rows += 1;
        }
        assert_eq!(rows, 19, "the fixture's rows");
        assert_eq!(method_rows, 3, "the fixture's method rows");
    }

    /// Uppercase hex, the fixture's spelling, back to bytes.
    fn unhex(hex: &str) -> Vec<u8> {
        assert!(hex.len().is_multiple_of(2), "{hex} is not byte-aligned");
        (0..hex.len() / 2)
            .map(|index| {
                u8::from_str_radix(&hex[2 * index..2 * index + 2], 16)
                    .unwrap_or_else(|error| panic!("{hex}: {error}"))
            })
            .collect()
    }

    /// The nine arguments of `SetEstateFlagsRequest` convert in delegate
    /// order, and parameter 3 carries the `!` of 11034.
    #[test]
    fn set_region_info_converts_all_nine() {
        let message = message(
            b"setregioninfo",
            &[
                b"1", b"yes", b"0", b"Y", b"100", b"1.5", b"20", b"true", b"t",
            ],
        );
        let write = set_region_info(&message).expect("the nine arguments convert");
        assert_eq!(
            write,
            SetRegionInfoMessage {
                block_terraform: true,
                no_fly: true,
                allow_damage: false,
                block_land_resell: false,
                max_agents: 100,
                object_bonus_factor: 1.5,
                mature_level: 20,
                restrict_push_object: true,
                allow_parcel_changes: true,
            }
        );
    }

    /// What posts nothing: another method name, the name with one or two
    /// trailing NULs (only one drops), fewer than nine blocks, and a
    /// conversion that throws. More blocks than nine post the first nine,
    /// as the pin reads them.
    #[test]
    fn set_region_info_rejects() {
        let nine: &[&[u8]] = &[b"1", b"1", b"1", b"1", b"1", b"1", b"1", b"1", b"1"];
        assert!(set_region_info(&message(b"getinfo", nine)).is_none());
        assert!(set_region_info(&message(b"setregioninfo ", nine)).is_none());
        assert!(set_region_info(&message(b"setregioninfo\0", nine)).is_some());
        assert!(set_region_info(&message(b"setregioninfo\0\0", nine)).is_none());
        assert!(set_region_info(&message(b"", nine)).is_none());
        assert!(set_region_info(&message(b"setregioninfo", &nine[..8])).is_none());
        assert!(set_region_info(&message(b"setregioninfo", &[])).is_none());
        assert!(set_region_info(&message(b"setregioninfo", nine)).is_some());
        // Parameter 4 past the `i16` range throws (the fixture's `40000`
        // row carries it).
        let mut overflow = nine.to_vec();
        overflow[4] = b"40000";
        assert!(set_region_info(&message(b"setregioninfo", &overflow)).is_none());
        // Parameter 5 that does not parse throws (the fixture's `abc` row).
        let mut bad_bonus = nine.to_vec();
        bad_bonus[5] = b"abc";
        assert!(set_region_info(&message(b"setregioninfo", &bad_bonus)).is_none());
        // Parameter 6 with a point throws (the fixture's `5.9` row).
        let mut bad_level = nine.to_vec();
        bad_level[6] = b"5.9";
        assert!(set_region_info(&message(b"setregioninfo", &bad_level)).is_none());
        // The cap's symbol words throw on every (260) form, which is what
        // keeps the coercion's symbol retry a cap-only change: the fixture's
        // `convert260` rows carry all three Convert forms throwing on all
        // five symbols, and these are the same five on the same three
        // parameters - 4 the nested pair, 5 the float cast and 6 the
        // single-argument `ToInt16`.
        for symbol in ["\u{221E}", "-\u{221E}", "+\u{221E}", "NaN", "\u{A0}NaN"] {
            for index in [4usize, 5, 6] {
                let mut bad = nine.to_vec();
                bad[index] = symbol.as_bytes();
                assert!(
                    set_region_info(&message(b"setregioninfo", &bad)).is_none(),
                    "parameter {index} carrying {symbol:?} posts nothing"
                );
            }
        }
        // Ten blocks post the first nine.
        let mut ten = nine.to_vec();
        ten.push(b"ignored");
        assert!(set_region_info(&message(b"setregioninfo", &ten)).is_some());
    }

    /// The parser is bounded and safe on garbage: a megabyte of digits
    /// overflows without panicking, and invalid UTF-8 decodes to replacements
    /// that fail the grammar. The circuit's datagram bound keeps packets far
    /// below a megabyte; this proves the conversion itself holds.
    #[test]
    fn set_region_info_holds_on_garbage() {
        // A megabyte of digits in parameter 4 overflows the accumulation
        // without panicking.
        let huge = vec![b'9'; 1 << 20];
        let huge_msg = message(
            b"setregioninfo",
            &[b"1", b"1", b"1", b"1", &huge, b"1", b"1", b"1", b"1"],
        );
        assert!(set_region_info(&huge_msg).is_none());
        let invalid: &[u8] = b"\xff\xfe5";
        let invalid_msg = message(
            b"setregioninfo",
            &[invalid, b"1", b"1", b"1", invalid, b"1", b"1", b"1", b"1"],
        );
        assert!(set_region_info(&invalid_msg).is_none());
        // An empty parameter field is the empty string, which does not parse.
        let empty = message(
            b"setregioninfo",
            &[b"", b"", b"", b"", b"", b"", b"", b"", b""],
        );
        assert!(set_region_info(&empty).is_none());
        // The bool parameters never throw; an empty field is false.
        let mixed = message(
            b"setregioninfo",
            &[b"", b"", b"", b"", b"2", b"0.5", b"13", b"", b""],
        );
        let write = set_region_info(&mixed).expect("the conversions hold");
        assert!(!write.block_terraform);
        assert_eq!(write.max_agents, 2);
        assert_eq!(write.object_bonus_factor, 0.5);
        assert_eq!(write.mature_level, 13);
    }

    /// The `Decimal` value the parse produces keeps the exact digits, so the
    /// conversions read them once: `1,000.50` is 1000.5 over scale 2.
    #[test]
    fn decimal_keeps_exact_digits() {
        let value = decimal_en_us(b" 1,000.50 ").unwrap();
        assert_eq!(
            value,
            Decimal {
                negative: false,
                units: 100050,
                scale: 2,
            }
        );
        // The tie at .5 goes to the even integer: 1000.50 is 1000, as
        // 4.5 is 4 and 1.5 is 2 in the probe run.
        assert_eq!(value.to_int16().unwrap(), 1000);
        let negative = decimal_en_us(b"-12.34").unwrap();
        assert_eq!(negative.to_int16().unwrap(), -12);
        assert_eq!(negative.to_f32(), -12.34);
    }

    /// The `estateaccessdelta` conversion (LLClientView.cs 11148–11152): the
    /// invoice rides along, parameter 1 is `Convert.ToInt16` and parameter 2
    /// the `UUID(string)` constructor. The fixture's `uuid260` rows carry the
    /// constructor's spellings.
    #[test]
    fn estate_access_delta_converts_the_three_read_values() {
        let mut delta = message(
            b"estateaccessdelta",
            &[b"ignored", b"256", b"00000000-0000-0000-0000-00000000002b"],
        );
        delta.method_data.invoice = Uuid::from_u128(7);
        assert_eq!(
            estate_access_delta(&delta),
            Some(EstateAccessDeltaMessage {
                invoice: Uuid::from_u128(7),
                access_type: 256,
                user: Uuid::parse_str("00000000-0000-0000-0000-00000000002b").unwrap(),
            })
        );
        // The one-trailing-NUL method name drops and converts (the fixture's
        // `param260 bytes` rule the `setregioninfo` name row already carries).
        let mut nul = message(
            b"estateaccessdelta\0",
            &[b"x", b"512", b"0000000000000000000000000000002b"],
        );
        nul.method_data.invoice = Uuid::from_u128(8);
        assert_eq!(
            estate_access_delta(&nul),
            Some(EstateAccessDeltaMessage {
                invoice: Uuid::from_u128(8),
                access_type: 512,
                user: Uuid::parse_str("00000000-0000-0000-0000-00000000002b").unwrap(),
            })
        );
    }

    /// What posts nothing: another method name, fewer than three blocks —
    /// the case reads `ParamList[1]` and `ParamList[2]` — an access type the
    /// `i16` conversion refuses, and a user the constructor throws on. More
    /// blocks than three post the first three the case reads.
    #[test]
    fn estate_access_delta_rejects() {
        let three: &[&[u8]] = &[b"ignored", b"256", b"0000000000000000000000000000002b"];
        assert!(estate_access_delta(&message(b"setregioninfo", three)).is_none());
        assert!(estate_access_delta(&message(b"estateaccessdelta ", three)).is_none());
        assert!(estate_access_delta(&message(b"estateaccessdelta\0\0", three)).is_none());
        assert!(estate_access_delta(&message(b"", three)).is_none());
        assert!(estate_access_delta(&message(b"estateaccessdelta", &three[..2])).is_none());
        assert!(estate_access_delta(&message(b"estateaccessdelta", &[])).is_none());
        assert!(estate_access_delta(&message(b"estateaccessdelta", three)).is_some());
        // Parameter 1 past the `i16` range or not a number throws
        // (`convert260 int16`'s rule, the fixture's rows).
        for bad in ["40000", "abc", "", "256.5", "5-"] {
            assert!(
                estate_access_delta(&message(
                    b"estateaccessdelta",
                    &[
                        b"ignored",
                        bad.as_bytes(),
                        b"0000000000000000000000000000002b"
                    ]
                ))
                .is_none(),
                "parameter 1 carrying {bad:?} posts nothing"
            );
        }
        // Parameter 2 the constructor throws on: short, interior space, tab,
        // brace, URN, leading NUL — the fixture's `uuid260` rows.
        for bad in [
            "",
            "00000000-0000-0000-0000-00000000002",
            "00000000 0000-0000-0000-00000000002b",
            "00000000-0000-0000-0000\t00000000002b",
            "{00000000-0000-0000-0000-00000000002b}",
            "urn:uuid:00000000-0000-0000-0000-00000000002b",
            "\u{0}000000000000000000000000000002b",
        ] {
            assert!(
                estate_access_delta(&message(
                    b"estateaccessdelta",
                    &[b"ignored", b"256", bad.as_bytes()]
                ))
                .is_none(),
                "parameter 2 carrying {bad:?} posts nothing"
            );
        }
        // Ten blocks post the first three.
        let mut ten = three.to_vec();
        ten.extend_from_slice(&[b"x", b"y", b"z", b"w", b"v", b"u"]);
        assert!(estate_access_delta(&message(b"estateaccessdelta", &ten)).is_some());
    }

    /// The constructor's spellings, row for row against the fixture's
    /// `uuid260` rows: leading spaces skipped, the hyphenated and flat bodies
    /// read, the tail ignored, and the throws.
    #[test]
    fn uuid_ctor_table() {
        let flat = "0000000000000000000000000000002b";
        let hyphenated = "00000000-0000-0000-0000-00000000002b";
        let expected = Uuid::parse_str(hyphenated).unwrap();
        assert_eq!(omv_uuid_ctor(flat), Some(expected));
        assert_eq!(omv_uuid_ctor(hyphenated), Some(expected));
        // Leading spaces skip; the tail is not read at all (the probe's
        // `"<uuid>\0"`, `"<uuid>\t"`, `"<uuid> garbage"` rows, and the
        // fixture's `uuid260 thirty-three-flat` row: a 33-character flat
        // body constructs, the extra character past the 32 ignored).
        assert_eq!(omv_uuid_ctor(&format!("  {flat}")), Some(expected));
        assert_eq!(
            omv_uuid_ctor("0000000000000000000000000000002b3"),
            Some(expected)
        );
        assert_eq!(omv_uuid_ctor(&format!("{flat} garbage")), Some(expected));
        assert_eq!(omv_uuid_ctor(&format!("{flat}\t")), Some(expected));
        assert_eq!(omv_uuid_ctor(&format!("{hyphenated} tail")), Some(expected));
        // The throws: short bodies, interior white and tabs, non-hex,
        // misplaced dashes, braces and URNs.
        for bad in [
            "",
            flat.strip_suffix('b').unwrap(),
            "00000000-0000-0000-0000-00000000002",
            "0000000000000000000000000 00002b",
            "00000000-0000-0000-0000\t00000000002b",
            "0000000000000000000000000000002g",
            "{00000000-0000-0000-0000-00000000002b}",
            "urn:uuid:00000000-0000-0000-0000-00000000002b",
            "\u{0}000000000000000000000000000002b",
            "00000000-0000_0000-0000-00000000002b",
        ] {
            assert_eq!(omv_uuid_ctor(bad), None, "{bad:?}");
        }
    }
    /// Split a recorded row of the form `<kind> <label> '<text>' ->
    /// <outcome>` into its label, its unescaped text and its outcome. The
    /// escape scanner reads the oracle's `Escape` forms — `\\`, `\'`,
    /// `\0`, `\t` and `\xNN` — so an escaped quote inside the text does
    /// not end it, and the outcome is everything after the closing quote's
    /// ` -> `.
    fn recorded_row(line: &str, kind: &str) -> (String, String, String) {
        let rest = line
            .strip_prefix(&format!("{kind} "))
            .unwrap_or_else(|| panic!("{line} is not a {kind} row"));
        let open = rest
            .find('\'')
            .unwrap_or_else(|| panic!("{line} carries no quote"));
        let label = rest[..open].trim_end().to_owned();
        let chars: Vec<char> = rest[open + 1..].chars().collect();
        let mut text = String::new();
        let mut index = 0;
        let mut close = None;
        while index < chars.len() {
            match chars[index] {
                '\'' => {
                    close = Some(index);
                    break;
                }
                '\\' => {
                    index += 1;
                    let escaped = chars
                        .get(index)
                        .copied()
                        .unwrap_or_else(|| panic!("{line} ends in an escape"));
                    match escaped {
                        '\\' => text.push('\\'),
                        '\'' => text.push('\''),
                        '0' => text.push(char::from(0)),
                        't' => text.push('\t'),
                        'x' => {
                            let hex: String = chars[index + 1..index + 3].iter().collect();
                            let value = u32::from_str_radix(&hex, 16)
                                .unwrap_or_else(|error| panic!("{line}: {error}"));
                            text.push(
                                char::from_u32(value)
                                    .unwrap_or_else(|| panic!("{line} escapes a non-character")),
                            );
                            index += 2;
                        }
                        other => panic!("the row escapes {other:?}"),
                    }
                }
                plain => text.push(plain),
            }
            index += 1;
        }
        let close = close.unwrap_or_else(|| panic!("{line}'s quote never closes"));
        let tail: String = chars[close + 1..].iter().collect();
        let outcome = tail
            .strip_prefix(" -> ")
            .unwrap_or_else(|| panic!("{line} carries no outcome"));
        (label, text, outcome.to_owned())
    }

    /// The recorded conversion rows replay through the two conversions the
    /// `LLClientView` case runs on the parameter fields (11150–11152).
    /// [fixtures/estate-delta](../../../fixtures/estate-delta/README.md)'s
    /// `uuid260` rows measure the `UUID(string)` constructor and the
    /// `convert260 int16` rows `Convert.ToInt16`, on the
    /// `UtopiaSkye.OpenMetaverse` 1.2.9 assemblies the pin links (Q617).
    /// Both tables compare here, so a rule the port reads differently from
    /// the assembly fails the recording.
    #[test]
    fn the_recorded_conversion_rows_replay_through_the_constructors() {
        assert_eq!(
            include_str!("../../../fixtures/estate-delta/revision.txt").trim(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let text = include_str!("../../../fixtures/estate-delta/cases.txt");
        let mut uuid_rows = 0;
        let mut int16_rows = 0;
        for line in text.lines() {
            if line.starts_with("uuid260 ") {
                let (_label, field, outcome) = recorded_row(line, "uuid260");
                let parsed = omv_uuid_ctor(&field).map(|id| id.to_string());
                if outcome == "throws" {
                    assert_eq!(parsed, None, "{line}");
                } else {
                    assert_eq!(parsed.as_deref(), Some(outcome.as_str()), "{line}");
                }
                uuid_rows += 1;
            } else if line.starts_with("convert260 int16 ") {
                let (_label, field, outcome) = recorded_row(line, "convert260 int16");
                let parsed = to_int16_plain(field.as_bytes())
                    .map(|value| value.to_string())
                    .ok();
                if outcome == "throws" {
                    assert_eq!(parsed, None, "{line}");
                } else {
                    assert_eq!(parsed.as_deref(), Some(outcome.as_str()), "{line}");
                }
                int16_rows += 1;
            }
        }
        assert_eq!(uuid_rows, 13, "the fixture's uuid260 rows");
        assert_eq!(int16_rows, 16, "the fixture's convert260 int16 rows");
    }
}
