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
//   Source/Phlox.ScriptEngine/Codecs/HalcyonStringCodec.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// This row (P4.F1.14) carries iwStringCodec's entry point, the ascii arm, the empty
// codec arm and the default arm's alphabets (base16, uuid, base64, base64-safe,
// base4096, base4k) with the CodecUtil bodies they use (HalcyonStringCodec.cs
// 93-155, 371-395, 405-710, 777-799) and the FrameworkText.cs 62-96 escape. The
// source's own port note (HalcyonStringCodec.cs 39-47) records that Halcyon ran on
// .NET Framework 4.7.1 and that the Framework behaviour is reproduced where .NET 10
// differs; the port keeps that, raising each Framework message directly. Q350
// (P4.F1.14b) added the hash arm (HalcyonStringCodec.cs 184-224) and
// CodecUtil.Hash (877-905), so the hash names no longer reach the default arm; the
// hash input's Encoding.UTF8.GetBytes is framework_text.rs's utf8_encode, and the
// null a bad output codec answers is the outcome the engine's kill path speaks.
// Q351 (P4.F1.14c) added the gzip and ascii-zip arms (HalcyonStringCodec.cs
// 156-183, gzipCompress/gzipDecompress 712-724 and the 15-bit bodies 799-875);
// the gzip compressor is the port of FrameworkGzip.cs and ZlibDeflate.cs in
// framework_gzip.rs and zlib_deflate.rs, each with its own notice file, and the
// two arms do not share a compressor. Q352 (P4.F1.14d) added the aes-key and aes
// arms (HalcyonStringCodec.cs 225-370, with AesEncrypt/AesDecrypt/CreateTransform
// 727-775): the key derivation is PBKDF2-HMAC-SHA1 over the password's UTF-8, built
// on the `sha1` above, and the cipher is AES-CBC under PKCS#7 on the `aes` and `cbc`
// this crate already carries for `os*`'s AES functions. `functions/ossl_aes.rs` shares
// the cbc pattern and nothing else — that port is Aes256-only and answers a failed
// padding with a kill message, while this one dispatches the key size the reference
// accepts and answers a failed decrypt with the empty string.
// Ferroan changes: UTF-16 code units stand in for C# chars, the
// throws are CodecError variants whose Display carries the Framework text, and the
// three script.codec bounds are Ferroan refusals the reference does not make.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MIT

//! Phlox's `iwStringCodec` alphabets, validate, gzip, ascii-zip, hashes and AES (P4.F1.14
//! through P4.F1.14d, Q349, Q350, Q351 and Q352).
//!
//! [`iw_string_codec`] is Halcyon's codec entry point (HalcyonStringCodec.cs 93): a
//! length sleep, an optional `input codec` that decodes the string to bytes first, then
//! the `ascii`, gzip, ascii-zip, aes-key, aes, empty, hash and default arms. The default arm's alphabets are `base16`,
//! `uuid`, `base64`, `base64-safe`, `base4096` and `base4k`; an unknown name shouts and
//! returns the empty string. The hash arm (`md5` and the `sha` names, 184-224) runs for
//! every operation, reads an `output codec` (default `base16`) and a `nonce`
//! (`str + ":" + nonce`) from the extra params, and answers [`CodecUtil.Hash`]'s
//! result (877-905): the digest's text, the empty string for a name `Hash`'s own
//! switch does not know — the dashed names, which the arm accepts and `Hash` does not —
//! or `None`, the reference's null, when the output codec is one `Encode` does not know.
//! That null is the one answer the VM refuses to push: the engine's kill path stops the
//! script on it, after the arm's shout has gone out (see [`string_codec_entry`]).
//! The gzip arm (156-178) reads an `output codec` (default `base4096`, first matching
//! pair winning), compresses the source's `Encoding.Unicode` bytes through
//! [`framework_gzip`] and answers the alphabet's text, or inflates a decode's bytes back
//! through it; a bad output codec shouts `Bad codec for gzip compression: ` plus the
//! value verbatim and returns empty, and a null alphabet decode is the
//! `ArgumentNullException` golden 714 records. The ascii-zip arm (179-183) shares no
//! compressor: [`ascii_compress`] and [`ascii_decompress`] are the 15-bit packing of
//! Halcyon's own, the plan's sentence for the row. The aes-key arm (225-285) derives a
//! key from the password: a `salt` (default none), an `output codec` (default `base16`)
//! and `rounds` (default 8, refused outside 1..=1024), then PBKDF2-HMAC-SHA1 over the
//! password's UTF-8 and [`pbkdf2_sha1`]'s own answer, sleeping `max(100, rounds)`. A
//! blank password, a blank salt, a bad output codec and an out-of-range `rounds` shout
//! and return empty; a missing salt, a salt under eight bytes and a `rounds` text
//! `Convert.ToInt32` cannot read leave the call. The aes arm (286-370) encrypts and
//! decrypts under a `key`, a `key codec` (default `base16`), a 32-character hex `vector`
//! and an `output codec` (default `base4096`); a blank key, vector or output codec, a
//! short vector and a bad codec name shout and return empty. A null or wrongly sized key
//! leaves the call on encrypt and answers the empty string on decrypt, the reference's asymmetry;
//! a non-hex vector leaves the call in both directions, its decode outside every catch ([`aes_encrypt`], [`aes_decrypt`]). A throw that leaves the call is a
//! [`CodecError`] whose
//! `Display` is the .NET Framework message the script owner saw when the script stopped;
//! the caught `ascii` decode error instead shouts and returns empty. [`CodecHost`] is
//! Halcyon's `IHost`: `ls_error` shouts on the debug channel and takes the 15 ms chat
//! pause under `[InWorldz.Phlox] ChatThrottle`, `script_sleep` sets the wake a later
//! sleep replaces.
//!
//! The golden vectors (Tests/InWorldz.Phlox.Tests/Golden/iwStringCodec-vectors.jsonl,
//! Halcyon's own code on .NET Framework 4.8.1) are the proof: the five the recording does
//! not reach are in `fixtures/codec-golden/cases.txt`, Q351's 272 in `gzip-cases.txt` and
//! Q352's 248 in `aes-cases.txt`, each in the recording's own line format, and the
//! recording comparison runs against `fixtures/script-oracle/stringcodec.txt`.

use std::cell::Cell;

// The five digest primitives `CodecUtil.Hash` names (HalcyonStringCodec.cs
// 884-902 at Pin10). All five crates are already in this crate's dependency list
// and in the workspace lock with one `digest` 0.10 behind them, so the same
// `Digest` trait serves all five and no crate enters the build graph here (the
// note `functions/rsa.rs`'s dependency comment carries).
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest as _, Sha256, Sha384, Sha512};

// The cipher `CodecUtil.AesEncrypt` and `AesDecrypt` (HalcyonStringCodec.cs 727-766)
// run: CBC under PKCS#7, on the `aes` and `cbc` this crate already carries for `os*`'s
// AES functions. `functions/ossl_aes.rs` 372 and 430 use the same two constructors for
// the one key size Aes256 gives; the codec arm dispatches the three the reference
// accepts (771-773).
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7};

use ferroan_diag::{
    Kind, SCRIPT_CODEC_DECODE_UNITS, SCRIPT_CODEC_INFLATE_BYTES, SCRIPT_CODEC_LIST_ENTRIES,
    SCRIPT_CODEC_NAME_UNITS, SCRIPT_CODEC_RESULT_UNITS, SCRIPT_CODEC_SOURCE_UNITS, refuse,
};

use crate::framework_gzip;
use crate::framework_text::{self, UriEscapeError};
use crate::functions::{lsl_float_text, lsl_rotation_text, lsl_vector_text};
use crate::scene::ListValue;

/// The bounds (the docs/LIMITS.md rows `script.codec-*`). The default script heap
/// is 1024 KiB (`XMREngine.cs` 219) and a heap string costs 2 bytes per UTF-16 unit
/// (`XMRHeapTracker.cs` 300-303), so 524,288 units is the largest string the heap holds
/// whole; a list entry costs 8 heap bytes (`LSL_Types.cs` 825), so 131,072 entries. Phlox
/// caps none of these and would exhaust the heap first; Ferroan refuses and reports
/// through ferroan-diag at the `script.codec` route. The refusals are not part of the
/// recording.
const CODEC_SOURCE_UNITS: u64 = 524_288;
/// See [`CODEC_SOURCE_UNITS`]; the codec name, which `lower` copies and the unknown-codec
/// shout echoes verbatim.
const CODEC_NAME_UNITS: u64 = 524_288;
/// See [`CODEC_SOURCE_UNITS`].
const CODEC_LIST_ENTRIES: u64 = 131_072;
/// See [`CODEC_SOURCE_UNITS`]; the result the codec builds, which the base4096 and
/// base16 encoders grow past the source.
const CODEC_RESULT_UNITS: u64 = 524_288;
/// The source units one call decodes across every matching `input codec` pair, which is
/// eight full passes of [`CODEC_SOURCE_UNITS`]. The scan re-decodes the whole input once
/// per pair and keeps only the last result (`HalcyonStringCodec.cs` 103-122), so the work
/// is the pair count times the source length and neither bound above limits the product:
/// 65,536 pairs of a 524,288-unit input is 3.4e10 code-unit conversions on the one script
/// thread. The pin's heap cannot hold both maxima at once (a pair costs 8 bytes per slot
/// plus 2 bytes per character of its key and value, `LSL_Types.cs` 825, 836-837 and
/// 848-849), but it still admits 11,397 pairs of a 262,144-unit input, about 3e9
/// conversions. This cap bounds the work one call can spend to about one drive's script
/// time, as `script.quanta-resumes` bounds a quanta test; the scan keeps the pin's order,
/// its last-result-wins answer and an earlier pair's throw, and the largest recorded
/// input-codec case decodes 10 units.
const CODEC_DECODE_UNITS: u64 = 4_194_304;
/// Bytes the gzip decode's stream may inflate before [`over_budget`] refuses it. The
/// reference bounds none of it: `FrameworkGzip.Decompress` copies into a `MemoryStream`
/// with no cap (`FrameworkGzip.cs` 108-138), so a small gzip stream can name gigabytes.
/// The cap is the result bound in bytes — [`CODEC_RESULT_UNITS`] UTF-16 units at two
/// bytes per unit, the size the inflated text would hold — so the decode answers exactly
/// what a result at the cap can carry and no more is ever materialised. The largest
/// decoded gzip output in the pin's golden vectors is 70,000 UTF-16 units, 140,000
/// bytes (golden 757, the `gzipc:big-member` stream), and the `size` and `deflate`
/// groups' 65,536-unit inputs decode to 131,072 bytes; both sit far inside the cap, so
/// the bound refuses no vector. The pin has no such refusal, so the recording does not
/// carry it.
const CODEC_INFLATE_BYTES: u64 = 1_048_576;

/// The route every `script.codec` bound reports on, refusal or cut: the unit,
/// entry and inflate bounds refuse through [`over_budget`], and the parked
/// shout's buffer cut reports through `ferroan_codec_shout_take` in
/// `executor.rs`, which reads this route from here so one string names the
/// codec's readouts.
pub(crate) const ROUTE: &str = "script.codec";

/// The CRLF Framework puts between a message and its parameter name
/// (FrameworkText.cs 43).
const CRLF: &str = "\r\n";

/// Halcyon's `IHost` (HalcyonStringCodec.cs 65-69), as the engine adapts it
/// (LSLSystemAPI.cs 15776-15782). `ls_error` is Halcyon's `LSLError`: the adapter
/// shouts `LSL Runtime Error: ` plus the text on the debug channel and takes the 15 ms
/// chat pause the engine's `ChatThrottle` switch admits, and the call goes on.
/// `script_sleep` is Halcyon's `ScriptSleep`: a later sleep replaces an earlier one, so
/// the last wake before the script runs on counts.
pub trait CodecHost {
    /// The message text, without the `LSL Runtime Error: ` prefix the adapter adds.
    fn ls_error(&mut self, message: &[u16]);
    /// The delay in milliseconds.
    fn script_sleep(&mut self, delay: i32);
}

/// One item of the `extraParams` list, as the engine's list walk hands it over and
/// `GetLSLStringItem` renders it: the six item types the pin's own branch list names
/// (`InWorldz.Phlox/Types/LSLList.cs` 437-464 at Pin10 `7dbaf74dd6`) — a string is its
/// own text, a float, a vector and a rotation go through the three fixed-six-digit
/// wrappers, a key is its canonical UUID text, an integer is its decimal text — and an
/// index past the end is the empty string.
///
/// The pin's last arm is `_members[index].ToString()`, which for a nested list reaches
/// `LSLList.ToString` (the same file at 212-224) and so renders each member with .NET's
/// own `object` formatting rather than with the six rules above. That grammar is not
/// ported here and the recording does not carry it: `list_item_param` refuses a nested
/// list and a null element instead, the shape `ossl_draw.rs`'s point walk refuses the
/// same way. An LSL list holds no null (`scene.rs`'s `RawElement::Null` says so itself),
/// so only a nested list reaches that refusal from a script.
#[derive(Clone, Debug, PartialEq)]
pub enum CodecParam {
    /// A string item, as UTF-16 code units.
    Str(Vec<u16>),
    /// An integer item, rendered as its decimal text.
    Int(i64),
    /// A float item, rendered through `FloatToStringWith6FractionalDigits`
    /// (`InWorldz.Phlox/Util/Encoding.cs` 162-165, the port `functions/ossl_draw.rs`
    /// keeps at 240).
    Float(f32),
    /// A key item, as the canonical UUID text's bytes. The pin stores an LSL key as its
    /// own text, so this arm is the `else` branch's `ToString()` and not a wrapper.
    Key(Vec<u8>),
    /// A vector item, rendered through `Vector3ToStringWith6FractionalDigits`
    /// (`Encoding.cs` 151-154): `<x, y, z>`.
    Vector([f32; 3]),
    /// A rotation item, rendered through `QuaternionToStringWith6FractionalDigits`
    /// (`Encoding.cs` 156-159): `<x, y, z, w>`.
    Rotation([f32; 4]),
}

impl CodecParam {
    /// The item as a string of UTF-16 units.
    fn as_units(&self) -> Vec<u16> {
        match self {
            Self::Str(units) => units.clone(),
            Self::Int(n) => n.to_string().encode_utf16().collect(),
            Self::Float(value) => lsl_float_text(*value).encode_utf16().collect(),
            Self::Key(bytes) => strict_units(bytes),
            Self::Vector(components) => lsl_vector_text(components).encode_utf16().collect(),
            Self::Rotation(components) => lsl_rotation_text(components).encode_utf16().collect(),
        }
    }

    /// The item's text length in UTF-16 units, the same count [`Self::as_units`] would
    /// copy, without copying it. The `script.codec-name-units` bound is charged on the
    /// resident item through this, so an over-cap entry is refused before the clone the
    /// bound exists to prevent.
    ///
    /// The three wrapper arms render to count. That costs no work the bound exists to
    /// prevent: a float, a vector and a rotation each render to a text whose length is
    /// fixed by the format and not by anything the script supplied, so the count is the
    /// same O(1) work the render is, and the text it builds is dropped. The string, key
    /// and integer arms keep counting without rendering, as they did before.
    fn text_len(&self) -> u64 {
        match self {
            Self::Str(units) => units.len() as u64,
            Self::Int(n) => decimal_units(*n),
            Self::Key(bytes) => strict_units(bytes).len() as u64,
            Self::Float(value) => lsl_float_text(*value).encode_utf16().count() as u64,
            Self::Vector(components) => lsl_vector_text(components).encode_utf16().count() as u64,
            Self::Rotation(components) => {
                lsl_rotation_text(components).encode_utf16().count() as u64
            }
        }
    }
}

/// The UTF-16 units a key's bytes hold. The walk carries a key as its canonical UUID
/// text, which is ASCII, so the two counts agree; the conversion is the same one the
/// string arms take, so a key that is not ASCII is read the way an LSL string of those
/// bytes is and not silently shortened.
fn strict_units(bytes: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(bytes).encode_utf16().collect()
}

/// The UTF-16 units `n.to_string()` holds: the decimal digits, plus one for a minus sign.
/// `i64::MIN` is 20 units. Counted without building the text, so charging the bound costs
/// no allocation of its own.
fn decimal_units(n: i64) -> u64 {
    let magnitude = n.unsigned_abs();
    let digits = if magnitude == 0 {
        1
    } else {
        u64::from(magnitude.ilog10()) + 1
    };
    digits + u64::from(n < 0)
}

/// `GetLSLStringItem` at index `i`: the item's text, or the empty string past the end.
fn get_lsl_string_item(extra: &[CodecParam], i: usize) -> Vec<u16> {
    match extra.get(i) {
        Some(param) => param.as_units(),
        None => Vec::new(),
    }
}

/// The text length `GetLSLStringItem` at index `i` would copy, or 0 past the end, where
/// the reference reads the empty string.
fn param_text_len(extra: &[CodecParam], i: usize) -> u64 {
    extra.get(i).map_or(0, CodecParam::text_len)
}

/// A throw that leaves `iwStringCodec`, or a Ferroan refusal. Each variant's `Display`
/// is the .NET Framework 4.x message text the script owner saw when the call stopped the
/// script (the golden vectors record that text), except [`CodecError::OverBudget`] and
/// [`CodecError::Untranscodable`], which are Ferroan's own refusals and carry no
/// Framework message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodecError {
    /// `Convert.ToByte` on a pair whose first character is a minus sign, base 16.
    MinusSignNotBase10,
    /// `Convert.ToByte` whose first character is not a hex digit.
    NoRecognizableDigits,
    /// `Convert.ToByte` with a hex digit then a character that is not.
    NonParsableAtEnd,
    /// `int.Parse` on the four characters after an `ascii` decode's `\u`.
    InputNotCorrectFormat,
    /// A `FrameworkGzip` raise the pin's outer catch carries as the Framework
    /// wording (82-89): the gzip decode's corrupt-stream family, each message a
    /// `Messages` const ([`framework_gzip`]'s `InflateError::Invalid`).
    InvalidData(&'static str),
    /// Halcyon's `new MemoryStream(null)` when the gzip decode's alphabet decode
    /// answers null (`HalcyonStringCodec.cs` 722): the pin raises
    /// `ArgumentNullException("buffer", "Buffer cannot be null.")`, the text
    /// golden vector 714 records.
    BufferNull,
    /// `Convert.ToByte` past 255; unreachable from the two-character pairs
    /// `DecodeBase16` reads, carried for the reference's completeness.
    OverflowByte,
    /// `Convert.ToInt32` on the `aes-key` arm's `rounds` past `Int32`'s range
    /// (HalcyonStringCodec.cs 261); golden 1007's `2147483648`.
    Int32Overflow,
    /// Halcyon's `ArgumentNullException("value")` when the `aes-key` arm reaches the
    /// derivation with no salt (277). The pin's own comment there (274-276) records
    /// that Framework checked the salt in `Rfc2898DeriveBytes`'s constructor and named
    /// the parameter `value`, which is the text golden 1016 holds.
    SaltMissing,
    /// Halcyon's `ArgumentException("Salt is not at least eight bytes.")` (279-280), the
    /// other half of that Framework check, and the one throw here with no parameter
    /// name; golden 1017's three-byte and 1018's seven-byte salts.
    SaltTooShort,
    /// `CreateTransform`'s `ArgumentNullException("key")` (769-770), which
    /// [`aes_encrypt`] leaves the call with when the key decode answered null
    /// (golden 1219). [`aes_decrypt`] catches the same throw into the empty string, so
    /// the variant never reaches a decrypt.
    KeyNull,
    /// `CreateTransform`'s `ArgumentException` on a key that is not 16, 24 or 32 bytes
    /// (771-773), which [`aes_encrypt`] leaves the call with (golden 1208) and
    /// [`aes_decrypt`] catches into the empty string.
    KeySizeInvalid,
    /// `pad_dashes` slicing a decoded string shorter than 32 characters.
    IndexOrLengthOutOfRange,
    /// A `StringBuilder.Length` set below zero, the base4096 decode trimming past its
    /// start when the trailing `=` count exceeds what it appended.
    LengthNegative,
    /// Encoding the null bytes a failed `input codec` left.
    NullReference,
    /// `Uri.EscapeDataString` on 65520 or more characters.
    UriTooLong,
    /// `Uri.EscapeDataString` on a run that ends in a high surrogate with no low half.
    UriBadString,
    /// A Ferroan refusal: the id from docs/LIMITS.md and the observed count.
    OverBudget { id: &'static str, observed: u64 },
    /// A Ferroan refusal: the engine handed the binding bytes that are neither
    /// valid UTF-8 nor the surrogate three-byte form its string conversions
    /// produce. The pin never sees the shape — its side holds UTF-16
    /// throughout — so no Framework message names it, as for
    /// [`Self::OverBudget`], and the binding answers it as its own throw.
    Untranscodable,
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MinusSignNotBase10 => write!(
                f,
                "String cannot contain a minus sign if the base is not 10."
            ),
            Self::NoRecognizableDigits => write!(f, "Could not find any recognizable digits."),
            Self::NonParsableAtEnd => {
                write!(
                    f,
                    "Additional non-parsable characters are at the end of the string."
                )
            }
            Self::InputNotCorrectFormat => write!(f, "Input string was not in a correct format."),
            Self::InvalidData(message) => write!(f, "{message}"),
            Self::BufferNull => {
                write!(f, "Buffer cannot be null.{CRLF}Parameter name: buffer")
            }
            Self::OverflowByte => {
                write!(
                    f,
                    "Value was either too large or too small for an unsigned byte."
                )
            }
            Self::Int32Overflow => {
                write!(f, "Value was either too large or too small for an Int32.")
            }
            Self::SaltMissing => write!(f, "Value cannot be null.{CRLF}Parameter name: value"),
            Self::SaltTooShort => write!(f, "Salt is not at least eight bytes."),
            Self::KeyNull => write!(f, "Value cannot be null.{CRLF}Parameter name: key"),
            Self::KeySizeInvalid => write!(
                f,
                "The specified key is not a valid size for this algorithm.{CRLF}Parameter name: key"
            ),
            Self::IndexOrLengthOutOfRange => write!(
                f,
                "Index and length must refer to a location within the string.{CRLF}Parameter name: length"
            ),
            Self::LengthNegative => {
                write!(
                    f,
                    "Length cannot be less than zero.{CRLF}Parameter name: value"
                )
            }
            Self::NullReference => {
                write!(f, "Object reference not set to an instance of an object.")
            }
            Self::UriTooLong => write!(f, "{}", framework_text::URI_TOO_LONG),
            Self::UriBadString => write!(f, "{}", framework_text::URI_BAD_STRING),
            Self::OverBudget { id, observed } => {
                write!(f, "the call was refused: {id} observed {observed}")
            }
            Self::Untranscodable => write!(f, "{}", CODEC_UNTRANSCODABLE),
        }
    }
}

impl std::error::Error for CodecError {}
/// Report a refusal through ferroan-diag and build the error the call returns.
fn over_budget(id: &'static str, cap: u64, observed: u64) -> CodecError {
    refuse(id, Kind::Hard, cap, observed, ROUTE);
    CodecError::OverBudget { id, observed }
}

/// The source bound, before any copy (HalcyonStringCodec.cs 93 reads `str.Length`).
fn check_source_units(input: &[u16]) -> Result<(), CodecError> {
    let units = input.len() as u64;
    if units > CODEC_SOURCE_UNITS {
        return Err(over_budget(
            SCRIPT_CODEC_SOURCE_UNITS,
            CODEC_SOURCE_UNITS,
            units,
        ));
    }
    Ok(())
}

/// The codec-name bound, before the first `lower(codec)` copies it: the name is equally
/// script-supplied, is lowered into every codec match and is echoed verbatim into the
/// unknown-codec shout, so an arbitrarily long name would allocate and be spoken uncapped.
fn check_name_units(codec: &[u16]) -> Result<(), CodecError> {
    check_name_unit_count(codec.len() as u64)
}

/// The same bound on a count already read, so a caller can charge it on text it has not
/// copied yet (`CodecParam::text_len`).
fn check_name_unit_count(units: u64) -> Result<(), CodecError> {
    if units > CODEC_NAME_UNITS {
        return Err(over_budget(
            SCRIPT_CODEC_NAME_UNITS,
            CODEC_NAME_UNITS,
            units,
        ));
    }
    Ok(())
}

/// The cumulative decode bound, charged on the units the call has decoded plus the source
/// the next `input codec` pair would decode, before that decode runs. The scan answers
/// with the last pair's bytes only, so every earlier decode is work the script thread
/// spends and nothing bounds the pair count against the source length on its own.
fn check_decode_units(decoded: u64, next: usize) -> Result<(), CodecError> {
    let total = decoded.saturating_add(next as u64);
    if total > CODEC_DECODE_UNITS {
        return Err(over_budget(
            SCRIPT_CODEC_DECODE_UNITS,
            CODEC_DECODE_UNITS,
            total,
        ));
    }
    Ok(())
}

/// The `extraParams` entry bound, before the input-codec loop builds any text.
fn check_list_entries(extra: &[CodecParam]) -> Result<(), CodecError> {
    let entries = extra.len() as u64;
    if entries > CODEC_LIST_ENTRIES {
        return Err(over_budget(
            SCRIPT_CODEC_LIST_ENTRIES,
            CODEC_LIST_ENTRIES,
            entries,
        ));
    }
    Ok(())
}

/// The result bound: the string the encoders build, which base16 and base4096 grow past
/// the source. Checked on the units the result holds.
fn check_result_units(units: usize) -> Result<(), CodecError> {
    let units = units as u64;
    if units > CODEC_RESULT_UNITS {
        return Err(over_budget(
            SCRIPT_CODEC_RESULT_UNITS,
            CODEC_RESULT_UNITS,
            units,
        ));
    }
    Ok(())
}

/// The running-length half of the result bound, called from inside an encoder's build
/// loop: once the text already built passes `CODEC_RESULT_UNITS` the encoder stops and
/// the call is refused, instead of building the whole text and checking it afterwards.
/// The growing alphabets (base16 doubles, base64 grows by four thirds, ascii by up to
/// six, base4k by about twelve) all refuse here, so a source under the source cap never
/// materialises a result far past the cap before the refusal; each encoder's initial
/// reservation is clamped to the same cap, so no call reserves more than the result the
/// bound models. The post-loop `check_result_units` keeps the returned result strictly
/// inside the cap: the in-loop check stops one growth step past it, and the refusal the
/// caller sees never carries an over-cap string.
fn ensure_result_room(built: usize) -> Result<(), CodecError> {
    if built as u64 > CODEC_RESULT_UNITS {
        return Err(over_budget(
            SCRIPT_CODEC_RESULT_UNITS,
            CODEC_RESULT_UNITS,
            built as u64,
        ));
    }
    Ok(())
}

/// The code points where .NET's `ToLowerInvariant` keeps the character but Rust's
/// `to_lowercase` changes it (docs/found/Q349.md). The invariant map is the identity on
/// each of them, so they are returned as they are; a codec name carrying one is lowered
/// to the same text the pin's shouts carry.
const INVARIANT_KEEPS: [u32; 21] = [
    0x0130, 0x0A7DD, 0x0A7E2, 0x0AB6C, 0x0AB6D, 0x1DF40, 0x1DF48, 0x1DF4A, 0x1DF4D, 0x1DF51,
    0x1DF68, 0x1DF6A, 0x1DF6C, 0x1DF6E, 0x1DF72, 0x1DF74, 0x1DF76, 0x1DF78, 0x1DF7A, 0x1DF7C,
    0x1DF7E,
];

fn push_lowered(out: &mut Vec<u16>, c: char) {
    if INVARIANT_KEEPS.contains(&(c as u32)) {
        let mut buf = [0u16; 2];
        out.extend_from_slice(c.encode_utf16(&mut buf));
        return;
    }
    for lower in c.to_lowercase() {
        let mut buf = [0u16; 2];
        out.extend_from_slice(lower.encode_utf16(&mut buf));
    }
}

/// Halcyon's `Lower` (HalcyonStringCodec.cs 400-402): `string.ToLowerInvariant` over
/// UTF-16 code units. Halcyon ran en-US, where that matches the invariant culture. The
/// codec names and input-codec keys this row lowers are ASCII in every recorded and
/// vector case, where Rust's mapping equals the invariant one. A lowered name is echoed
/// into the "Invalid input codec: " shout (HalcyonStringCodec.cs 116), so the 21 code
/// points where the invariant culture keeps a character Rust's `to_lowercase` would
/// change (U+0130, U+0A7DD, U+0A7E2, U+0AB6C..U+0AB6D and the U+1DF40..U+1DF7E series,
/// docs/found/Q349.md) are returned as they are in `push_lowered`, not mapped. A lone
/// surrogate unit is not a character and is kept as it is.
fn lower(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        if (0xD800..0xDC00).contains(&unit)
            && i + 1 < units.len()
            && (0xDC00..0xE000).contains(&units[i + 1])
        {
            let cp = 0x10000 + ((unit as u32 - 0xD800) << 10) + (units[i + 1] as u32 - 0xDC00);
            match char::from_u32(cp) {
                Some(c) => push_lowered(&mut out, c),
                None => {
                    out.push(unit);
                    out.push(units[i + 1]);
                }
            }
            i += 2;
        } else {
            match char::from_u32(unit as u32) {
                Some(c) => push_lowered(&mut out, c),
                None => out.push(unit),
            }
            i += 1;
        }
    }
    out
}

/// `Encoding.Unicode.GetBytes` (HalcyonStringCodec.cs 424): each UTF-16 code unit as two
/// little-endian bytes. A matched high+low surrogate pair stays the two units it is; an
/// unpaired surrogate is the replacement character U+FFFD, the fallback .NET's UTF-16
/// encoder uses for a lone high or low surrogate (golden vector 15 and its five encode
/// siblings 56, 97, 138, 179 and 220).
fn unicode_get_bytes(units: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len() * 2);
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        let paired = (0xD800..=0xDBFF).contains(&unit)
            && i + 1 < units.len()
            && (0xDC00..=0xDFFF).contains(&units[i + 1]);
        if paired {
            out.extend_from_slice(&unit.to_le_bytes());
            out.extend_from_slice(&units[i + 1].to_le_bytes());
            i += 2;
        } else {
            if (0xD800..=0xDFFF).contains(&unit) {
                out.extend_from_slice(&0xFFFD_u16.to_le_bytes());
            } else {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            i += 1;
        }
    }
    out
}

/// `Encoding.Unicode.GetString` (HalcyonStringCodec.cs 435, 441): little-endian UTF-16
/// back to code units. An odd trailing byte is one U+FFFD (the golden vectors 257, 273
/// and 277), a surrogate pair stays a pair, and a lone surrogate is U+FFFD, the
/// replacement fallback .NET's UTF-16 decoder uses.
fn unicode_get_string(bytes: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(bytes.len() / 2 + 1);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let unit = (bytes[i] as u16) | ((bytes[i + 1] as u16) << 8);
        i += 2;
        if (0xD800..0xDC00).contains(&unit) {
            let paired = i + 1 < bytes.len()
                && (0xDC00..0xE000).contains(&((bytes[i] as u16) | ((bytes[i + 1] as u16) << 8)));
            if paired {
                out.push(unit);
                out.push((bytes[i] as u16) | ((bytes[i + 1] as u16) << 8));
                i += 2;
                continue;
            }
            out.push(0xFFFD);
        } else if (0xDC00..0xE000).contains(&unit) {
            out.push(0xFFFD);
        } else {
            out.push(unit);
        }
    }
    if i < bytes.len() {
        out.push(0xFFFD);
    }
    out
}

// ASCII code units, used as match-pattern bounds and in the hex and base64 arithmetic. A
// `const` is a valid pattern; an `as u16` cast is not, so the bounds live here.
const U_0: u16 = b'0' as u16;
const U_9: u16 = b'9' as u16;
const U_A_LOWER: u16 = b'a' as u16;
const U_F_LOWER: u16 = b'f' as u16;
const U_Z_LOWER: u16 = b'z' as u16;
const U_A_UPPER: u16 = b'A' as u16;
const U_F_UPPER: u16 = b'F' as u16;
const U_Z_UPPER: u16 = b'Z' as u16;
const U_PLUS: u16 = b'+' as u16;
const U_SLASH: u16 = b'/' as u16;

fn hex_value(unit: u16) -> Option<u8> {
    match unit {
        U_0..=U_9 => Some((unit - U_0) as u8),
        U_A_LOWER..=U_F_LOWER => Some((unit - U_A_LOWER + 10) as u8),
        U_A_UPPER..=U_F_UPPER => Some((unit - U_A_UPPER + 10) as u8),
        _ => None,
    }
}

/// `Convert.ToByte(s, 16)` as .NET Framework ran it (the two characters
/// `DecodeBase16` reads, HalcyonStringCodec.cs 558). A leading minus is refused for a
/// base other than ten; an optional plus and, for base sixteen, an optional `0x` are
/// taken; then the hex digits. The first character not a hex digit is `Could not find
/// any recognizable digits.`, one after a digit is `Additional non-parsable characters
/// are at the end of the string.`, and a value past 255 is the overflow (which the
/// two-character pairs never reach). Whitespace is not skipped.
fn convert_to_byte(s: &[u16]) -> Result<u8, CodecError> {
    let mut i = 0;
    if i < s.len() && s[i] == b'-' as u16 {
        return Err(CodecError::MinusSignNotBase10);
    }
    if i < s.len() && s[i] == b'+' as u16 {
        i += 1;
    }
    if i + 1 < s.len()
        && s[i] == b'0' as u16
        && (s[i + 1] == b'x' as u16 || s[i + 1] == b'X' as u16)
    {
        i += 2;
    }
    let mut value: u32 = 0;
    let mut started = false;
    while i < s.len() {
        match hex_value(s[i]) {
            Some(digit) => {
                value = value * 16 + digit as u32;
                if value > 255 {
                    return Err(CodecError::OverflowByte);
                }
                started = true;
                i += 1;
            }
            None => {
                return Err(if started {
                    CodecError::NonParsableAtEnd
                } else {
                    CodecError::NoRecognizableDigits
                });
            }
        }
    }
    if !started {
        return Err(CodecError::NoRecognizableDigits);
    }
    Ok(value as u8)
}

const BASE64_ALPHA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_value(unit: u16) -> Option<u8> {
    match unit {
        U_A_UPPER..=U_Z_UPPER => Some((unit - U_A_UPPER) as u8),
        U_A_LOWER..=U_Z_LOWER => Some((unit - U_A_LOWER + 26) as u8),
        U_0..=U_9 => Some((unit - U_0 + 52) as u8),
        U_PLUS => Some(62),
        U_SLASH => Some(63),
        _ => None,
    }
}

/// `Convert.ToBase64String` (HalcyonStringCodec.cs 459): the standard alphabet, padded
/// to a multiple of four with `=`.
fn to_base64_string(bytes: &[u8]) -> Result<Vec<u16>, CodecError> {
    // Clamped like `encode_base16`: the four-per-three reservation never passes the
    // result bound, and a call inside the bound reserves exactly what it builds.
    let mut out =
        Vec::with_capacity((bytes.len().div_ceil(3) * 4).min(CODEC_RESULT_UNITS as usize));
    let mut i = 0;
    while i + 2 < bytes.len() {
        ensure_result_room(out.len())?;
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(BASE64_ALPHA[(n >> 18) as usize & 63] as u16);
        out.push(BASE64_ALPHA[(n >> 12) as usize & 63] as u16);
        out.push(BASE64_ALPHA[(n >> 6) as usize & 63] as u16);
        out.push(BASE64_ALPHA[n as usize & 63] as u16);
        i += 3;
    }
    match bytes.len() - i {
        1 => {
            ensure_result_room(out.len())?;
            let n = (bytes[i] as u32) << 16;
            out.push(BASE64_ALPHA[(n >> 18) as usize & 63] as u16);
            out.push(BASE64_ALPHA[(n >> 12) as usize & 63] as u16);
            out.push(b'=' as u16);
            out.push(b'=' as u16);
        }
        2 => {
            ensure_result_room(out.len())?;
            let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
            out.push(BASE64_ALPHA[(n >> 18) as usize & 63] as u16);
            out.push(BASE64_ALPHA[(n >> 12) as usize & 63] as u16);
            out.push(BASE64_ALPHA[(n >> 6) as usize & 63] as u16);
            out.push(b'=' as u16);
        }
        _ => {}
    }
    Ok(out)
}

/// `Convert.FromBase64String` (HalcyonStringCodec.cs 493, 502): spaces, tabs and the two
/// newlines are skipped; what remains must be a multiple of four from the alphabet with
/// at most two trailing `=` and no data character after one. The trailing bits of a
/// partial group are not checked (`yYy=` decodes to `C9 8C`); a single data character is
/// refused. Any failure is `None`, which the codec's catch turns into a null result.
fn from_base64_string(s: &[u16]) -> Option<Vec<u8>> {
    let mut data: Vec<u8> = Vec::new();
    let mut pad = 0;
    let mut after_pad = false;
    for &unit in s {
        if matches!(unit, 0x20 | 0x09 | 0x0A | 0x0D) {
            continue;
        }
        if unit == b'=' as u16 {
            after_pad = true;
            pad += 1;
            if pad > 2 {
                return None;
            }
            continue;
        }
        if after_pad {
            return None;
        }
        data.push(base64_value(unit)?);
    }
    if !(data.len() + pad).is_multiple_of(4) {
        return None;
    }
    match (data.len() % 4, pad) {
        (0, 0) | (3, 1) | (2, 2) => {}
        _ => return None,
    }
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let mut i = 0;
    while i + 3 < data.len() {
        let n = ((data[i] as u32) << 18)
            | ((data[i + 1] as u32) << 12)
            | ((data[i + 2] as u32) << 6)
            | (data[i + 3] as u32);
        out.push((n >> 16) as u8);
        out.push((n >> 8) as u8);
        out.push(n as u8);
        i += 4;
    }
    match data.len() - i {
        3 => {
            let n = ((data[i] as u32) << 18)
                | ((data[i + 1] as u32) << 12)
                | ((data[i + 2] as u32) << 6);
            out.push((n >> 16) as u8);
            out.push((n >> 8) as u8);
        }
        2 => {
            let n = ((data[i] as u32) << 18) | ((data[i + 1] as u32) << 12);
            out.push((n >> 16) as u8);
        }
        _ => {}
    }
    Some(out)
}
const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

/// `CodecUtil.HasCodec` (HalcyonStringCodec.cs 407-420): the six default-arm names,
/// matched after `Lower`.
fn has_codec(codec: &[u16]) -> bool {
    let c = lower(codec);
    eq_ascii(&c, b"base16")
        || eq_ascii(&c, b"uuid")
        || eq_ascii(&c, b"base64")
        || eq_ascii(&c, b"base64-safe")
        || eq_ascii(&c, b"base4096")
        || eq_ascii(&c, b"base4k")
}

fn eq_ascii(units: &[u16], s: &[u8]) -> bool {
    units.len() == s.len() && units.iter().zip(s).all(|(u, b)| *u == *b as u16)
}

fn ascii_units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn is_ascii_alnum(unit: u16) -> bool {
    matches!(unit, U_0..=U_9 | U_A_LOWER..=U_Z_LOWER | U_A_UPPER..=U_Z_UPPER)
}

/// `CodecUtil.Encode(string, codec)` (422-425): the UTF-16 bytes, then the byte encoder.
fn encode_str(input: &[u16], codec: &[u16]) -> Result<Option<Vec<u16>>, CodecError> {
    let bytes = unicode_get_bytes(input);
    encode_bytes(Some(&bytes), codec)
}

/// The null bytes a failed `input codec` leaves: `EncodeBase16` and `EncodeBase4k` read
/// `.Length` on them and throw the null reference (golden vector 468), while the base64
/// arm's `Convert.ToBase64String(null)` is caught and answers null.
fn null_or(bytes: Option<&[u8]>) -> Result<&[u8], CodecError> {
    bytes.ok_or(CodecError::NullReference)
}

fn base64_safe(s: &[u16]) -> Vec<u16> {
    s.iter()
        .map(|&u| {
            if u == U_PLUS {
                b'-' as u16
            } else if u == U_SLASH {
                b'_' as u16
            } else {
                u
            }
        })
        .collect()
}

fn base64_safe_decode(s: &[u16]) -> Vec<u16> {
    s.iter()
        .map(|&u| {
            if u == b'-' as u16 {
                U_PLUS
            } else if u == b'_' as u16 {
                U_SLASH
            } else {
                u
            }
        })
        .collect()
}

/// `CodecUtil.Encode(byte[], codec)` (446-480): the encoded text, `None` for a null the
/// reference answers (a base64 arm over null bytes, an unknown codec), or the throw. The
/// result bound is checked on the units the encoder built.
fn encode_bytes(bytes: Option<&[u8]>, codec: &[u16]) -> Result<Option<Vec<u16>>, CodecError> {
    let c = lower(codec);
    let result = if eq_ascii(&c, b"base16") {
        Some(encode_base16(null_or(bytes)?)?)
    } else if eq_ascii(&c, b"uuid") {
        let text = encode_base16(null_or(bytes)?)?;
        if text.len() == 32 {
            Some(pad_dashes(&text)?)
        } else {
            Some(text)
        }
    } else if eq_ascii(&c, b"base64") {
        bytes.map(to_base64_string).transpose()?
    } else if eq_ascii(&c, b"base64-safe") {
        bytes
            .map(|b| to_base64_string(b).map(|t| base64_safe(&t)))
            .transpose()?
    } else if eq_ascii(&c, b"base4k") || eq_ascii(&c, b"base4096") {
        Some(encode_base4k(null_or(bytes)?)?)
    } else {
        None
    };
    if let Some(r) = &result {
        check_result_units(r.len())?;
    }
    Ok(result)
}

/// `CodecUtil.Decode(string, codec)` (482-514): the bytes, `None` for a null the
/// reference answers (a base64 arm whose decode threw, an unknown codec), or the throw.
fn decode(s: &[u16], codec: &[u16]) -> Result<Option<Vec<u8>>, CodecError> {
    let c = lower(codec);
    if eq_ascii(&c, b"base16") {
        Ok(Some(decode_base16(s)?))
    } else if eq_ascii(&c, b"uuid") {
        let stripped: Vec<u16> = s.iter().copied().filter(|&u| u != b'-' as u16).collect();
        Ok(Some(decode_base16(&stripped)?))
    } else if eq_ascii(&c, b"base64") {
        Ok(from_base64_string(s))
    } else if eq_ascii(&c, b"base64-safe") {
        Ok(from_base64_string(&base64_safe_decode(s)))
    } else if eq_ascii(&c, b"base4k") || eq_ascii(&c, b"base4096") {
        Ok(Some(decode_base4k(s)?))
    } else {
        Ok(None)
    }
}

/// `CodecUtil.DecodeToString(string, codec)` (427-444). The `uuid` arm decodes through
/// `base16` WITHOUT stripping dashes (433), so a dashed key throws the minus-sign
/// argument error (golden vector 54) before `pad_dashes` ever runs; its null check is
/// unreachable because `DecodeBase16` answers bytes or throws.
fn decode_to_string(s: &[u16], codec: &[u16]) -> Result<Option<Vec<u16>>, CodecError> {
    let c = lower(codec);
    if eq_ascii(&c, b"uuid") {
        let bytes = decode_base16(s)?;
        Ok(Some(pad_dashes(&unicode_get_string(&bytes))?))
    } else {
        match decode(s, &c)? {
            Some(b) => Ok(Some(unicode_get_string(&b))),
            None => Ok(None),
        }
    }
}

/// `CodecUtil.Validate(string, codec)` (516-537): 1 valid, 0 invalid, -1 an unknown
/// alphabet (the default arm answers `INVALID CODEC`).
fn validate(s: &[u16], codec: &[u16]) -> i32 {
    let c = lower(codec);
    if eq_ascii(&c, b"base16") {
        validate_base16(s)
    } else if eq_ascii(&c, b"uuid") {
        validate_uuid(s)
    } else if eq_ascii(&c, b"base64") {
        validate_base64(s, b'+' as u16, b'/' as u16)
    } else if eq_ascii(&c, b"base64-safe") {
        validate_base64(s, b'-' as u16, b'_' as u16)
    } else if eq_ascii(&c, b"base4k") || eq_ascii(&c, b"base4096") {
        validate_base4k()
    } else {
        -1
    }
}

/// `pad_dashes` (539-548): 8-4-4-4-12 with dashes. A string shorter than 32 characters
/// throws the Framework `ArgumentOutOfRangeException` whose parameter is `length`, the
/// first `Substring` whose start plus width passes the end (golden vector 287).
fn pad_dashes(s: &[u16]) -> Result<Vec<u16>, CodecError> {
    if s.len() < 32 {
        return Err(CodecError::IndexOrLengthOutOfRange);
    }
    let mut out = Vec::with_capacity(36);
    out.extend_from_slice(&s[0..8]);
    out.push(b'-' as u16);
    out.extend_from_slice(&s[8..12]);
    out.push(b'-' as u16);
    out.extend_from_slice(&s[12..16]);
    out.push(b'-' as u16);
    out.extend_from_slice(&s[16..20]);
    out.push(b'-' as u16);
    out.extend_from_slice(&s[20..32]);
    Ok(out)
}

/// `DecodeBase16` (550-562): two characters per byte, the odd trailing character dropped
/// by the truncating length. Each pair is `Convert.ToByte(pair, 16)`.
fn decode_base16(s: &[u16]) -> Result<Vec<u8>, CodecError> {
    let len = s.len() / 2;
    let mut bytes = Vec::with_capacity(len);
    for i in 0..len {
        bytes.push(convert_to_byte(&s[2 * i..2 * i + 2])?);
    }
    Ok(bytes)
}

/// `EncodeBase16` (564-572): `{0:X2}` per byte then `ToLowerInvariant`, so lower-case
/// hex.
fn encode_base16(bytes: &[u8]) -> Result<Vec<u16>, CodecError> {
    // The reservation is clamped to the result bound: a source whose doubled text passes
    // the bound is refused in the loop below, so no call reserves more than
    // `script.codec-result-units` models, and a call inside the bound reserves exactly
    // what it builds.
    let mut out = Vec::with_capacity((bytes.len() * 2).min(CODEC_RESULT_UNITS as usize));
    for &b in bytes {
        ensure_result_room(out.len())?;
        out.push(HEX_LOWER[(b >> 4) as usize] as u16);
        out.push(HEX_LOWER[(b & 0xF) as usize] as u16);
    }
    Ok(out)
}

/// `ValidateBase16` (576-591): an optional lower-case `0x` prefix, an even length, and
/// every remaining character a Framework digit that is not `a`..`f`. A letter anywhere
/// fails, so a Unicode digit (the Arabic-Indic `٠`, a fullwidth `０`) passes and an
/// upper-case hex letter does not.
fn validate_base16(s: &[u16]) -> i32 {
    let mut i = 0;
    if s.len() >= 2 && s[0] == b'0' as u16 && s[1] == b'x' as u16 {
        i = 2;
    }
    let len = s.len();
    if len % 2 == 1 {
        return 0;
    }
    for &c in &s[i..] {
        if !framework_text::is_digit(c) || (b'a' as u16..=b'f' as u16).contains(&c) {
            return 0;
        }
    }
    1
}

/// `ValidateBase64` (594-606): the lenient scan. A character that is neither a Framework
/// letter-or-digit nor one of the two tokens fails only when the length is not a multiple
/// of four, the character sits at the last or next-to-last position and it is not `=`.
fn validate_base64(s: &[u16], token1: u16, token2: u16) -> i32 {
    let len = s.len();
    for (i, &c) in s.iter().enumerate() {
        if !framework_text::is_letter_or_digit(c)
            && c != token1
            && c != token2
            && !len.is_multiple_of(4)
            && (i == len - 1 || i == len - 2)
            && c != b'=' as u16
        {
            return 0;
        }
    }
    1
}

/// `ValidateBase4k` (707-710): Halcyon left it a TODO; it always answers -1, so the
/// default arm answers `INVALID CODEC` for base4096 and base4k.
fn validate_base4k() -> i32 {
    -1
}

/// `StringToAscii` (777-786): each code unit above 127 becomes `\u` and its four lower-
/// case hex digits, every other unit stays. A surrogate pair becomes two escapes, its
/// halves in order.
fn string_to_ascii(s: &[u16]) -> Result<Vec<u16>, CodecError> {
    let mut out = Vec::with_capacity(s.len());
    for &c in s {
        ensure_result_room(out.len())?;
        if c > 127 {
            out.push(92);
            out.push(b'u' as u16);
            out.push(HEX_LOWER[(c >> 12) as usize & 0xF] as u16);
            out.push(HEX_LOWER[(c >> 8) as usize & 0xF] as u16);
            out.push(HEX_LOWER[(c >> 4) as usize & 0xF] as u16);
            out.push(HEX_LOWER[c as usize & 0xF] as u16);
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

/// `int.Parse(value, NumberStyles.HexNumber)` over the four characters the `ascii`
/// decode's `\u` match carries: a character that is not a hex digit is the Framework
/// `FormatException` (golden vectors 516 and 530).
fn parse_hex4(value: &[u16]) -> Result<u32, CodecError> {
    let mut cp: u32 = 0;
    for &c in value {
        match hex_value(c) {
            Some(digit) => cp = cp * 16 + digit as u32,
            None => return Err(CodecError::InputNotCorrectFormat),
        }
    }
    Ok(cp)
}

/// `AsciiToString` (788-797): `Regex.Replace` over `\\u[a-zA-Z0-9]{4}`, each match the
/// `(char)` of its four characters parsed as hex. The pattern is a fixed literal and a
/// character class, so the scan reproduces it without a regex engine: the leftmost match
/// wins and the four characters must all be ASCII alphanumerics. A code unit above
/// 0xFFFF is not reachable from four hex digits, so the result is the unit itself (a
/// surrogate value included, as C#'s `(char)` allows).
fn ascii_to_string(s: &[u16]) -> Result<Vec<u16>, CodecError> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if i + 6 <= s.len()
            && s[i] == 92
            && s[i + 1] == b'u' as u16
            && s[i + 2..i + 6].iter().all(|&c| is_ascii_alnum(c))
        {
            let cp = parse_hex4(&s[i + 2..i + 6])?;
            out.push(cp as u16);
            i += 6;
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    Ok(out)
}
const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";

fn push_hex_upper(out: &mut Vec<u16>, value: u8) {
    out.push(HEX_UPPER[(value & 0xF) as usize] as u16);
}

/// `Uri.UnescapeDataString` (HalcyonStringCodec.cs 665): each `%XX` becomes its byte and
/// the bytes are decoded as UTF-8, so `EncodeBase4k`'s `%E4%B8%B6` is U+4E36 (golden
/// vector 462). The encoder's output is every character an escape and always valid UTF-8
/// (the leading nibble is never 0, D or F, so no sequence is overlong or a surrogate);
/// a stray `%` without two hex digits is copied as it is, which the encoder never emits.
fn unescape_data_string(s: &[u16]) -> Vec<u16> {
    let mut bytes: Vec<u8> = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'%' as u16
            && i + 2 < s.len()
            && let (Some(hi), Some(lo)) = (hex_value(s[i + 1]), hex_value(s[i + 2]))
        {
            bytes.push(hi * 16 + lo);
            i += 3;
            continue;
        }
        bytes.push(s[i] as u8);
        i += 1;
    }
    utf8_decode(&bytes)
}

/// UTF-8 bytes back to UTF-16 code units, .NET's replacement fallback: a valid sequence
/// becomes its code point's units, an invalid one U+FFFD.
fn utf8_decode(bytes: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let (cp, width) = decode_one_utf8(bytes, i);
        match char::from_u32(cp) {
            Some(c) => {
                let mut buf = [0u16; 2];
                out.extend_from_slice(c.encode_utf16(&mut buf));
            }
            None => out.push(0xFFFD),
        }
        i += width;
    }
    out
}

fn decode_one_utf8(bytes: &[u8], i: usize) -> (u32, usize) {
    let b = bytes[i];
    let (need, first) = if b < 0x80 {
        (0usize, b as u32)
    } else if b >> 5 == 0x6 {
        (1, (b & 0x1F) as u32)
    } else if b >> 4 == 0xE {
        (2, (b & 0xF) as u32)
    } else if b >> 3 == 0x1E {
        (3, (b & 0x7) as u32)
    } else {
        return (0xFFFD, 1);
    };
    if i + need >= bytes.len() {
        return (0xFFFD, 1);
    }
    let mut cp = first;
    for k in 1..=need {
        let cont = bytes[i + k];
        if cont >> 6 != 0x2 {
            return (0xFFFD, 1);
        }
        cp = (cp << 6) | (cont & 0x3F) as u32;
    }
    let min = match need {
        0 => 0,
        1 => 0x80,
        2 => 0x800,
        _ => 0x10000,
    };
    if cp < min || (0xD800..=0xDFFF).contains(&cp) || cp > 0x10FFFF {
        return (0xFFFD, 1);
    }
    (cp, need + 1)
}

/// `EncodeBase4k` (HalcyonStringCodec.cs 610-666), adapted by Halcyon from public domain
/// code (Wozniak and Zemlja): each byte becomes two nibbles, the nibbles are taken in
/// groups of three, and each group emits `%E{A}%{D}{B}%B{C}` with A remapped (0, D and F
/// become E, carrying 8, 9 and A in D) and a trailing group padding `%3D`. The result is
/// `Uri.UnescapeDataString` of that text. This is the one alphabet whose escaped text grows
/// about twelve times the input, so the loop refuses once the running length passes
/// `CODEC_RESULT_UNITS` instead of building the whole text and checking it afterwards; a
/// source under the source cap can still build a result past the result cap here.
fn encode_base4k(in_bytes: &[u8]) -> Result<Vec<u16>, CodecError> {
    let mut nibbles: Vec<u8> = Vec::with_capacity(in_bytes.len() * 2);
    for &b in in_bytes {
        nibbles.push((b & 0xf0) >> 4);
        nibbles.push(b & 0xf);
    }
    let len = nibbles.len();
    let mut ret: Vec<u16> = Vec::new();
    let mut extra: u8 = 0;
    let mut i = 0;
    while i < len {
        if ret.len() as u64 > CODEC_RESULT_UNITS {
            return Err(over_budget(
                SCRIPT_CODEC_RESULT_UNITS,
                CODEC_RESULT_UNITS,
                ret.len() as u64,
            ));
        }
        let first = nibbles[i];
        let mut second: u8 = 0;
        let mut third: u8 = 0;
        if i + 1 < len {
            second = nibbles[i + 1];
            if i + 2 < len {
                third = nibbles[i + 2];
            } else {
                extra = 1;
            }
        } else {
            extra = 2;
        }
        let mut a = first;
        let mut d: u8 = 0xB;
        if a == 0 {
            a = 0xE;
            d = 8;
        } else if a == 0xD {
            a = 0xE;
            d = 9;
        } else if a == 0xF {
            a = 0xE;
            d = 0xA;
        }
        ret.push(b'%' as u16);
        ret.push(b'E' as u16);
        push_hex_upper(&mut ret, a);
        ret.push(b'%' as u16);
        push_hex_upper(&mut ret, d);
        push_hex_upper(&mut ret, second);
        ret.push(b'%' as u16);
        ret.push(b'B' as u16);
        push_hex_upper(&mut ret, third);
        i += 3;
    }
    if extra >= 1 {
        ret.push(b'%' as u16);
        ret.push(b'3' as u16);
        ret.push(b'D' as u16);
    }
    if extra == 2 {
        ret.push(b'%' as u16);
        ret.push(b'3' as u16);
        ret.push(b'D' as u16);
    }
    let text = unescape_data_string(&ret);
    check_result_units(text.len())?;
    Ok(text)
}

/// `DecodeBase4k` (HalcyonStringCodec.cs 669-704): the trailing `=` count, the string
/// escaped with Framework's `Uri.EscapeDataString` and `%`-stripped, decoded as base16 to
/// bytes, split into nibbles, and taken six at a time back to A, B and C (D carrying the
/// remap back). Trimming the trailing `=` count past what was appended is the Framework
/// `Length cannot be less than zero` (golden vector 436).
fn decode_base4k(s: &[u16]) -> Result<Vec<u8>, CodecError> {
    let eq = b'=' as u16;
    let mut extra: usize = 0;
    if s.ends_with(&[eq, eq]) {
        extra = 2;
    } else if s.ends_with(&[eq]) {
        extra = 1;
    }
    let stripped: Vec<u16> = s.iter().copied().filter(|&u| u != eq).collect();
    let escaped = framework_text::escape_data_string(&stripped).map_err(uri_escape_error)?;
    let no_percent: Vec<u16> = escaped
        .iter()
        .copied()
        .filter(|&u| u != b'%' as u16)
        .collect();
    let in_bytes = decode_base16(&no_percent)?;
    let mut nibbles: Vec<u8> = Vec::with_capacity(in_bytes.len() * 2);
    for &b in &in_bytes {
        nibbles.push((b >> 4) & 0xF);
        nibbles.push(b & 0xF);
    }
    let len = nibbles.len();
    let mut ret: Vec<u16> = Vec::new();
    let mut i = 0;
    while i + 5 < len {
        let mut a = nibbles[i + 1];
        let b = nibbles[i + 3];
        let c = nibbles[i + 5];
        let d = nibbles[i + 2];
        if d == 0x8 {
            a = 0;
        } else if d == 0x9 {
            a = 0xD;
        } else if d == 0xA {
            a = 0xF;
        }
        push_hex_upper(&mut ret, a);
        push_hex_upper(&mut ret, b);
        push_hex_upper(&mut ret, c);
        i += 6;
    }
    if extra > 0 {
        if extra > ret.len() {
            return Err(CodecError::LengthNegative);
        }
        ret.truncate(ret.len() - extra);
    }
    decode_base16(&ret)
}

fn uri_escape_error(error: UriEscapeError) -> CodecError {
    match error {
        UriEscapeError::TooLong => CodecError::UriTooLong,
        UriEscapeError::BadString => CodecError::UriBadString,
    }
}

/// The `uuid` validate arm (HalcyonStringCodec.cs 522-526): Halcyon's LibreMetaverse
/// `UUID.TryParse` took only 32 or 36 characters and then parsed them as a `Guid`, so the
/// gate is the length and the form is `Guid.TryParse`'s.
fn validate_uuid(s: &[u16]) -> i32 {
    if (s.len() == 32 || s.len() == 36) && guid_form_ok(s) {
        1
    } else {
        0
    }
}

/// `Guid.TryParse` restricted to the two lengths the gate admits. The 32-character form
/// is ASCII hex throughout (an `0X` prefix fails, golden vector 335). The 36-character
/// form has dashes at 8, 13, 18 and 23 and each group takes an optional `0x`, `0X` or `+`
/// prefix then ASCII hex — the permissive group parse the golden vectors 336-340 record,
/// which is `Convert.ToByte`-style hex acceptance rather than a `NumberStyles` parse
/// (`AllowLeadingSign` cannot combine with `AllowHexSpecifier`). A minus sign, whitespace,
/// a brace or any other length is refused.
fn guid_form_ok(s: &[u16]) -> bool {
    if s.len() == 32 {
        return s.iter().all(|&c| hex_value(c).is_some());
    }
    if s[8] != b'-' as u16 || s[13] != b'-' as u16 || s[18] != b'-' as u16 || s[23] != b'-' as u16 {
        return false;
    }
    guid_group_ok(&s[0..8])
        && guid_group_ok(&s[9..13])
        && guid_group_ok(&s[14..18])
        && guid_group_ok(&s[19..23])
        && guid_group_ok(&s[24..36])
}

fn guid_group_ok(group: &[u16]) -> bool {
    let mut i = 0;
    if group.len() >= 2
        && group[0] == b'0' as u16
        && (group[1] == b'x' as u16 || group[1] == b'X' as u16)
    {
        i = 2;
    } else if group[0] == b'+' as u16 {
        i = 1;
    }
    i < group.len() && group[i..].iter().all(|&c| hex_value(c).is_some())
}
/// `iwStringCodec` (HalcyonStringCodec.cs 93-398), the script-facing entry point
/// (LSLSystemAPI.cs 15773-15774). `input` is the string, `codec` the codec name,
/// `operation` 0 decode, 1 encode or 2 validate, and `extra` the `extraParams` list.
///
/// The length sleeps come first (99-101): at least 16000 characters sleeps
/// `(len / 100) * 20`, at least 8000 `(len / 100) * 10`, at least 1000 `(len / 100) * 5`.
/// Then an `input codec` parameter decodes the string to bytes for the encode arm. Then
/// the arm for the lowered codec name: `ascii`, gzip, ascii-zip, the hash names, aes-key,
/// aes, the empty codec, or the default arm's alphabets. A throw that leaves the call is a
/// [`CodecError`]; the caught `ascii` decode error
/// shouts instead and returns the empty string (138-141, 397).
///
/// The `Option` of the answer is the reference's null (75-76): the hash arm with an
/// output codec `Encode` does not know returns `None`, which the VM refuses to push and
/// the script dies on after the arm's shout (Interpreter.Actions.cs 28-31, through
/// [`string_codec_entry`]). Every other arm answers `Some`, the empty string included.
pub fn iw_string_codec(
    host: &mut impl CodecHost,
    input: &[u16],
    codec: &[u16],
    operation: i32,
    extra: &[CodecParam],
) -> Result<Option<Vec<u16>>, CodecError> {
    const OP_DECODE: i32 = 0;
    const OP_ENCODE: i32 = 1;
    const OP_VALIDATE: i32 = 2;

    check_source_units(input)?;
    check_name_units(codec)?;

    // 99-101: the length sleep, before the work. A later sleep replaces an earlier one,
    // so the shout's 15 ms chat pause overwrites a length sleep that came before it.
    let len = input.len();
    if len >= 16000 {
        host.script_sleep(((len / 100) * 20) as i32);
    } else if len >= 8000 {
        host.script_sleep(((len / 100) * 10) as i32);
    } else if len >= 1000 {
        host.script_sleep(((len / 100) * 5) as i32);
    }

    check_list_entries(extra)?;

    // 103-122: the optional `input codec`. Its key and value are lowered (111); a name
    // HasCodec does not know shouts and returns empty (116-117); otherwise the string is
    // decoded to bytes for the encode arm (119-120). An index past the end reads empty,
    // and a number reads as its text (GetLSLStringItem).
    let p_len = extra.len();
    let mut c_bytes: Option<Vec<u8>> = None;
    let mut use_bytes = false;
    let mut decoded: u64 = 0;
    let codec = lower(codec);
    let mut i = 0;
    while i < p_len {
        // The key and value are script-supplied and the value is echoed verbatim into the
        // "Invalid input codec: " shout, so each is bounded like the codec name before it
        // is lowered or copied into the shout. The bound is charged on the resident item
        // first, because `get_lsl_string_item` copies it and that copy is what the bound
        // exists to prevent: an over-cap entry is refused before the copy runs.
        check_name_unit_count(param_text_len(extra, i))?;
        check_name_unit_count(param_text_len(extra, i + 1))?;
        let key = get_lsl_string_item(extra, i);
        let value = get_lsl_string_item(extra, i + 1);
        let k = lower(&key);
        let v = lower(&value);
        if eq_ascii(&k, b"input codec") {
            if !has_codec(&v) {
                let mut message = ascii_units("Invalid input codec: ");
                message.extend_from_slice(&v);
                host.ls_error(&message);
                return Ok(Some(Vec::new()));
            }
            // 119: the scan decodes the whole input once per matching pair and keeps only
            // the last result, so the work is the pair count times the source length.
            // Charge the source against the cumulative cap before the decode runs, so one
            // call cannot repeat an O(source) decode per list entry.
            check_decode_units(decoded, input.len())?;
            decoded = decoded.saturating_add(input.len() as u64);
            c_bytes = decode(input, &v)?;
            use_bytes = true;
        }
        i += 2;
    }

    // 124-396: the switch on the lowered codec name. The eight cases are the pin's own,
    // in the order its source carries them; the names are distinct, so the order decides
    // nothing and the arm bodies below read in the switch's line order.
    if eq_ascii(&codec, b"ascii") {
        // 126-155
        if input.is_empty() {
            return Ok(Some(input.to_vec()));
        }
        if operation == OP_ENCODE {
            let text = string_to_ascii(input)?;
            check_result_units(text.len())?;
            return Ok(Some(text));
        } else if operation == OP_DECODE {
            match ascii_to_string(input) {
                Ok(text) => return Ok(Some(text)),
                Err(error) => {
                    // 140: shout the Framework text, then fall out of the catch to the
                    // empty return at 397. The call goes on.
                    let mut message = ascii_units("Error in ascii decoding: ");
                    message.extend(error.to_string().encode_utf16());
                    host.ls_error(&message);
                }
            }
        } else if operation == OP_VALIDATE {
            // 143-153: VALID when the decode succeeds, INVALID when it throws.
            return Ok(Some(ascii_units(if ascii_to_string(input).is_ok() {
                "VALID"
            } else {
                "INVALID"
            })));
        }
        Ok(Some(Vec::new()))
    } else if eq_ascii(&codec, b"gzip") {
        // 156-178: the gzip arm. An empty string returns as it is before the codec
        // scan runs, so an empty input with a bad output codec answers empty with no
        // shout.
        if input.is_empty() {
            return Ok(Some(input.to_vec()));
        }
        let mut out_codec = ascii_units("base4096");
        if extra.len() >= 2 && extra.len().is_multiple_of(2) {
            let mut j = 0;
            while j < extra.len() {
                // The key and value are script-supplied and the value is echoed verbatim
                // into the shout below, so both are bounded before the copy — the same
                // charge the entry's input-codec scan made for every item of this list
                // before the switch ran, which is why this re-read needs no bound of its
                // own: it copies items already charged.
                let key = get_lsl_string_item(extra, j);
                let k = lower(&key);
                if eq_ascii(&k, b"output codec") {
                    out_codec = get_lsl_string_item(extra, j + 1);
                    // The first matching pair wins: the loop breaks (167), where the
                    // hash arm's does not. Golden vector 716 holds the difference —
                    // ["Output Codec","base64","output codec","base16"] answers base64.
                    break;
                }
                j += 2;
            }
        }
        if !has_codec(&out_codec) {
            // 171-174: the shout names the value verbatim, not lowered — the scan
            // lowered the key only.
            let mut message = ascii_units("Bad codec for gzip compression: ");
            message.extend_from_slice(&out_codec);
            host.ls_error(&message);
            return Ok(Some(Vec::new()));
        }
        if operation == OP_ENCODE {
            gzip_compress(input, &out_codec)
        } else if operation == OP_DECODE {
            gzip_decompress(input, &out_codec).map(Some)
        } else {
            // 176-178: no other operation is named, so the arm falls out of the
            // switch to the empty return at 397, as the ascii arm's does.
            Ok(Some(Vec::new()))
        }
    } else if eq_ascii(&codec, b"ascii-zip") {
        // 179-183: the ascii-zip arm. An empty string returns as it is (180); every
        // other operation than encode and decode falls out of the switch to the empty
        // return at 397 — validate (golden vector 850) included, the arm having no
        // branch for it.
        if input.is_empty() {
            return Ok(Some(input.to_vec()));
        }
        if operation == OP_ENCODE {
            let text = ascii_compress(input)?;
            return Ok(Some(text));
        } else if operation == OP_DECODE {
            return Ok(Some(ascii_decompress(input)?));
        }
        Ok(Some(Vec::new()))
    } else if is_hash_name(&codec) {
        // 184-224: the hash names. The arm reads neither `operation` nor the `input
        // codec` bytes the scan above decoded — `Hash` takes `str` itself (224) — and
        // runs for every operation the switch's other arms gate on. It reads an
        // `output codec` (default `base16`, 197) and a `nonce` (default empty, 198)
        // from the extra params: the key lowered and the value not (204-205), the last
        // matching pair winning because the loop does not break (206-217), and the scan
        // itself only on an even list (199).
        let mut out_codec = ascii_units("base16");
        let mut nonce: Vec<u16> = Vec::new();
        if extra.len().is_multiple_of(2) {
            let mut j = 0;
            while j < extra.len() {
                // The key and value are script-supplied and the value is echoed verbatim
                // into the shout below, so both are bounded before the copy — the same
                // charge the input-codec scan made for every item of this list before
                // the switch ran (its `check_name_unit_count` pair above), which is why
                // this re-read needs no bound of its own: it copies items already
                // charged, and the concatenation [`hash`] builds is bounded by the
                // source and name caps those charges answer to.
                let key = get_lsl_string_item(extra, j);
                let value = get_lsl_string_item(extra, j + 1);
                let k = lower(&key);
                if eq_ascii(&k, b"output codec") {
                    out_codec = value;
                } else if eq_ascii(&k, b"nonce") {
                    nonce = value;
                }
                j += 2;
            }
        }
        if !has_codec(&out_codec) {
            // 219-222: the shout names the lowered codec and the value verbatim, and
            // the value is bounded like every echoed script text above.
            let mut message = ascii_units("Error: invalid codec for ");
            message.extend_from_slice(&codec);
            message.extend_from_slice(&ascii_units(" hash: "));
            message.extend_from_slice(&out_codec);
            host.ls_error(&message);
        }
        // 223-224: Halcyon goes on after the error — `Hash` still runs, and answers
        // the digest's text, the empty string for a name `Hash`'s own switch does not
        // know (the dashed names, 901-902), or null for an output codec `Encode` does
        // not know (477-478). The null is the reference's, and the VM refuses to push
        // it: [`string_codec_entry`] turns it into the engine's kill, after this
        // arm's shout has gone out.
        hash(input, &nonce, &codec, &out_codec)
    } else if eq_ascii(&codec, b"aes-key") {
        // 225-285: the key derivation. A blank password is refused before anything else
        // and takes no PBKDF sleep (226-230). The scan runs on every list — its own
        // `extraParams.Length >= 0` test (233) is true of every list, an odd length
        // included — with the key lowered and the value not, the last matching pair
        // winning because the loop does not break, and an index past the end reading the
        // empty string (`LSLList.cs` 437-441), which is golden 1023's `rounds` with no
        // value and golden 1026's integer salt rendered by its own `ToString`.
        if input.is_empty() {
            host.ls_error(&ascii_units(
                "Error: using a blank password to generate an AES encryption key is not allowed.",
            ));
            return Ok(Some(Vec::new()));
        }
        let mut salt: Option<Vec<u8>> = None;
        let mut out_codec = ascii_units("base16");
        let mut rounds: i32 = 8;
        let mut j = 0;
        while j < extra.len() {
            // The key and the value are script-supplied and the value is echoed verbatim
            // into the bad-codec shout below, so both are bounded before the copy — the
            // same charge the input-codec scan made for every item of this list before the
            // switch ran, which is why this re-read needs no bound of its own: it copies
            // items already charged.
            let key = get_lsl_string_item(extra, j);
            let value = get_lsl_string_item(extra, j + 1);
            let k = lower(&key);
            if eq_ascii(&k, b"salt") {
                if value.is_empty() {
                    host.ls_error(&ascii_units("Salt for AES encryption key cannot be blank."));
                    return Ok(Some(Vec::new()));
                }
                // 249: `Encoding.UTF8.GetBytes`, the replacement fallback
                // [`framework_text::utf8_encode`] carries — golden 1021's lone surrogate
                // is the three replacement bytes .NET writes for it, and golden 1019's
                // four `é` are the eight bytes that clear the length check below.
                salt = Some(framework_text::utf8_encode(&value));
            } else if eq_ascii(&k, b"output codec") {
                if !has_codec(&value) {
                    // 254-258: the shout names the value verbatim, not lowered, and the
                    // arm returns before any derivation.
                    let mut message = ascii_units("Error: invalid codec for AES encryption key: ");
                    message.extend_from_slice(&value);
                    host.ls_error(&message);
                    return Ok(Some(Vec::new()));
                }
                out_codec = value;
            } else if eq_ascii(&k, b"rounds") {
                // 261-267: `Convert.ToInt32`, then the range the arm refuses. A text it
                // cannot read leaves the call, and a refusal here parks no sleep.
                let parsed = convert_to_int32(&value)?;
                if !(1..=1024).contains(&parsed) {
                    host.ls_error(&ascii_units(
                        "Rounds for AES encryption key cannot be more than 1024 or less than 1",
                    ));
                    return Ok(Some(Vec::new()));
                }
                rounds = parsed;
            }
            j += 2;
        }
        // 277-280: the salt check Framework ran in `Rfc2898DeriveBytes`'s constructor and
        // Halcyon raises here instead. Both throws leave the call, and the pin's own
        // comment (274-276) records that .NET 10's constructor would name the parameter
        // `salt` and accept a short one; the port follows the Framework text.
        let Some(salt) = salt else {
            return Err(CodecError::SaltMissing);
        };
        if salt.len() < 8 {
            return Err(CodecError::SaltTooShort);
        }
        // 281-282: PBKDF2-HMAC-SHA1 over the password's UTF-8, 32 bytes.
        let derived = pbkdf2_sha1(&framework_text::utf8_encode(input), &salt, rounds, 32);
        // 283: `CodecUtil.Encode`'s text. The arm has proved the name one `HasCodec`
        // knows (253-259) and `Encode`'s switch answers all six (446-480), so its null is
        // unreachable here and the `Option` is carried as the port's structure, as
        // [`gzip_compress`]'s is.
        let text = encode_bytes(Some(&derived), &out_codec)?;
        // 284: `Math.Max(100, _aesKeyIter)`, the wake the plan's oracle cases carry. It
        // follows the encode, so a refusal above parks no sleep at all.
        host.script_sleep(rounds.max(100));
        Ok(text)
    } else if eq_ascii(&codec, b"aes") {
        // 286-370: the cipher. An empty string returns as it is before the scan runs
        // (287), so an empty input with a blank key answers empty with no shout. The scan
        // has the aes-key arm's shape and reads a `key` (default empty), a `vector` whose
        // dashes are removed when the value is not empty (307-310, so a later blank pair
        // does not clear an earlier one), a `key codec` (default `base16`) and an
        // `output codec` (default `base4096`).
        if input.is_empty() {
            return Ok(Some(input.to_vec()));
        }
        let mut out_codec = ascii_units("base4096");
        let mut key_codec = ascii_units("base16");
        let mut key: Vec<u16> = Vec::new();
        let mut vector: Vec<u16> = Vec::new();
        let mut j = 0;
        while j < extra.len() {
            // Under the same charge as above: the input-codec scan charged every item of
            // this list before the switch ran, and the two codec shouts below echo a value
            // verbatim.
            let k = lower(&get_lsl_string_item(extra, j));
            let value = get_lsl_string_item(extra, j + 1);
            if eq_ascii(&k, b"key") {
                key = value;
            } else if eq_ascii(&k, b"vector") {
                if !value.is_empty() {
                    vector = value
                        .iter()
                        .copied()
                        .filter(|&u| u != b'-' as u16)
                        .collect();
                }
            } else if eq_ascii(&k, b"key codec") {
                key_codec = value;
            } else if eq_ascii(&k, b"output codec") {
                out_codec = value;
            }
            j += 2;
        }
        // 319-338: the four refusals that shout and return empty, in the pin's order.
        if key.is_empty() || vector.is_empty() || out_codec.is_empty() {
            host.ls_error(&ascii_units(
                "Error: some parameters for AES encryption are blank or missing!",
            ));
            return Ok(Some(Vec::new()));
        }
        if vector.len() != 32 {
            host.ls_error(&ascii_units(
                "AES vectors require a 32-character hexadecimal string.",
            ));
            return Ok(Some(Vec::new()));
        }
        if !has_codec(&out_codec) {
            // 329-333: the shout names the value verbatim, not lowered.
            let mut message = ascii_units("Error: invalid codec for AES encryption: ");
            message.extend_from_slice(&out_codec);
            host.ls_error(&message);
            return Ok(Some(Vec::new()));
        }
        if !has_codec(&key_codec) {
            let mut message = ascii_units("Error: invalid input codec for AES encryption key: ");
            message.extend_from_slice(&key_codec);
            host.ls_error(&message);
            return Ok(Some(Vec::new()));
        }
        // 339: the key's bytes. A null the alphabet answers is `CreateTransform`'s
        // `ArgumentNullException` on encrypt and the empty string on decrypt, and a text
        // it cannot read throws out of here in both directions.
        let key_bytes = decode(&key, &key_codec)?;
        if operation == OP_ENCODE {
            // 341-357: `Encoding.Unicode`'s bytes, or the `input codec`'s. A null the scan
            // left is `valueBytes.Length` on a null, which leaves the call.
            let plain = if use_bytes {
                c_bytes.clone().ok_or(CodecError::NullReference)?
            } else {
                unicode_get_bytes(input)
            };
            let cipher = aes_encrypt(&plain, key_bytes.as_deref(), &vector)?;
            return encode_bytes(Some(&cipher), &out_codec);
        } else if operation == OP_DECODE {
            // 358-369: the payload's bytes first, so a decode that throws leaves the call
            // as it does in the pin's own argument, then the decrypt, whose answer is the
            // text and never the reference's null.
            let cipher_text = if use_bytes {
                c_bytes.clone()
            } else {
                decode(input, &out_codec)?
            };
            let text = aes_decrypt(cipher_text.as_deref(), key_bytes.as_deref(), &vector)?;
            return Ok(Some(text));
        }
        // 370: `break` out of the switch. Any other operation — validate (golden 1221)
        // and an operation the entry point does not name (1222) included — falls to the
        // empty return at 397 with no shout and no sleep.
        Ok(Some(Vec::new()))
    } else if codec.is_empty() {
        // 371-373: the empty codec always shouts, even for an empty string.
        host.ls_error(&ascii_units("Error: No codec specified for iwStringCodec!"));
        Ok(Some(Vec::new()))
    } else {
        // 374-395: the default arm's alphabets.
        if input.is_empty() {
            return Ok(Some(input.to_vec()));
        }
        let ret: Option<Vec<u16>> = if operation == OP_ENCODE {
            if !use_bytes {
                encode_str(input, &codec)?
            } else {
                encode_bytes(c_bytes.as_deref(), &codec)?
            }
        } else if operation == OP_DECODE {
            decode_to_string(input, &codec)?
        } else if operation == OP_VALIDATE {
            let v = validate(input, &codec);
            return Ok(Some(ascii_units(if v == 1 {
                "PASS"
            } else if v == 0 {
                "FAIL"
            } else {
                "INVALID CODEC"
            })));
        } else {
            None
        };
        match ret {
            Some(text) => Ok(Some(text)),
            // 390-393: a null result (a failed decode, or a codec the alphabets do not
            // know) shouts the lowered name and returns empty.
            None => {
                let mut message = ascii_units("Error: \"");
                message.extend_from_slice(&codec);
                message
                    .extend_from_slice(&ascii_units("\" is not a valid codec for iwStringCodec!"));
                host.ls_error(&message);
                Ok(Some(Vec::new()))
            }
        }
    }
}

/// The hash arm's case labels (HalcyonStringCodec.cs 184-196): the thirteen names,
/// matched after the entry's lowering (106). The dashed forms are arm names
/// `CodecUtil.Hash` does not know — its switch (884-902) carries only the undashed
/// ones — so they reach `Hash`'s default and answer the empty string (901-902),
/// which the recording holds for them; the plan's alias claim for the dashed forms
/// is not what the pin answers (`docs/found/Q350.md`).
fn is_hash_name(codec: &[u16]) -> bool {
    eq_ascii(codec, b"md5")
        || eq_ascii(codec, b"sha1")
        || eq_ascii(codec, b"sha-1")
        || eq_ascii(codec, b"sha128")
        || eq_ascii(codec, b"sha-128")
        || eq_ascii(codec, b"sha2")
        || eq_ascii(codec, b"sha-2")
        || eq_ascii(codec, b"sha256")
        || eq_ascii(codec, b"sha-256")
        || eq_ascii(codec, b"sha384")
        || eq_ascii(codec, b"sha-384")
        || eq_ascii(codec, b"sha512")
        || eq_ascii(codec, b"sha-512")
}

/// `CodecUtil.Hash` (HalcyonStringCodec.cs 877-905): a present nonce appended as
/// `str + ":" + nonce` (879), then the standard UTF-8 of the result (881) —
/// `Encoding.UTF8.GetBytes`, the replacement fallback [`framework_text::utf8_encode`]
/// carries, where the alphabets' encode reads `Encoding.Unicode` instead — and the
/// digest the name selects (882-903): `sha1` and `sha128` hash as SHA-1, `sha2` and
/// `sha256` as SHA-256, and a name the switch does not know answers the empty string
/// (901-902), which is where the arm's dashed names land. The digest's text is
/// `Encode`'s (904): `None`, the reference's null, for an output codec it does not
/// know (477-478) — the one answer [`string_codec_entry`] turns into the engine's
/// kill, because the VM refuses to push it (Interpreter.Actions.cs 28-31).
///
/// The work is one pass over the source plus the nonce, both already bounded — the
/// source by [`check_source_units`] at the entry and the nonce by the param scan's
/// charge before this arm's copy — so at most `script.codec-source-units` plus
/// `script.codec-name-units` UTF-16 units go in, the UTF-8 the digest reads is at
/// most three bytes per unit, and no new bound is needed. The digests are
/// fixed-size and [`encode_bytes`] checks its own result bound.
fn hash(
    source: &[u16],
    nonce: &[u16],
    in_codec: &[u16],
    out_codec: &[u16],
) -> Result<Option<Vec<u16>>, CodecError> {
    let mut text = Vec::with_capacity(source.len() + nonce.len() + 1);
    text.extend_from_slice(source);
    if !nonce.is_empty() {
        text.push(b':' as u16);
        text.extend_from_slice(nonce);
    }
    let in_bytes = framework_text::utf8_encode(&text);
    let digest: Vec<u8> = if eq_ascii(in_codec, b"md5") {
        Md5::digest(&in_bytes).to_vec()
    } else if eq_ascii(in_codec, b"sha1") || eq_ascii(in_codec, b"sha128") {
        Sha1::digest(&in_bytes).to_vec()
    } else if eq_ascii(in_codec, b"sha2") || eq_ascii(in_codec, b"sha256") {
        Sha256::digest(&in_bytes).to_vec()
    } else if eq_ascii(in_codec, b"sha384") {
        Sha384::digest(&in_bytes).to_vec()
    } else if eq_ascii(in_codec, b"sha512") {
        Sha512::digest(&in_bytes).to_vec()
    } else {
        // 901-902: a name the switch does not know answers String.Empty, and the
        // empty string is an answer, not the null: the script lives.
        return Ok(Some(Vec::new()));
    };
    encode_bytes(Some(&digest), out_codec)
}

/// `Char.IsWhiteSpace`, which `Number.ParseString` reads for `Convert.ToInt32`'s
/// `AllowLeadingWhite` and `AllowTrailingWhite` (HalcyonStringCodec.cs 261). Only
/// `U+0020` is witnessed, by golden 1002's `' 16'`; the rest of the White_Space property
/// is carried so a script-supplied tab trims the way .NET trims it. Rust's
/// `char::is_whitespace` and .NET's own table answer alike at all nineteen code points
/// `docs/found/Q352.md` probed, including the three — `U+180E`, `U+200B`, `U+200C` —
/// where .NET says false and a Unicode-category reading would say true. No vector and no
/// recording case reaches a white beyond `U+0020`.
fn is_dotnet_white(unit: u16) -> bool {
    match char::from_u32(unit as u32) {
        Some(c) => c.is_whitespace(),
        // A lone surrogate is not a character, so .NET's `Char.IsWhiteSpace` on one is
        // false and this port answers the same.
        None => false,
    }
}

/// `Convert.ToInt32(string)` as .NET Framework ran it: `Int32.Parse(s,
/// NumberStyles.Integer, NumberFormatInfo.CurrentInfo)` under the process culture
/// en-US (`OpenSim/Framework/Culture.cs` 36, the pin's own note at 400-401). So leading
/// and trailing white, an optional `+` or `-`, then ASCII digits — and no decimal point,
/// no thousands separator, no exponent and no `0x`, each of which `NumberStyles.Integer`
/// leaves out. A text with no digit, or with a character that is none of those, is the
/// `FormatException` golden 1001 (`abc`), 1004 (`16.5`), 1005 (empty), 1006 (`0x10`) and
/// 1023 (a `rounds` whose value the list rendered empty) hold; a magnitude past `Int32`
/// is the `OverflowException` golden 1007's `2147483648` holds.
///
/// The accumulator is a `u64` that refuses one past the largest magnitude `Int32`
/// carries, so a run of digits neither wraps nor grows: `saturating_mul` keeps a
/// script-supplied thousand-digit text inside the same refusal the first ten digits
/// reach. Only ASCII digits are read, and that is what .NET does rather than a narrowing
/// of it: measured on net10.0, the runtime the oracle harness itself runs on, every
/// non-ASCII decimal digit probed throws `FormatException` through both
/// `Convert.ToInt32` and `int.Parse` under the invariant culture. The samples and the
/// measurement are in `docs/found/Q352.md`.
fn convert_to_int32(text: &[u16]) -> Result<i32, CodecError> {
    let mut start = 0;
    let mut end = text.len();
    while start < end && is_dotnet_white(text[start]) {
        start += 1;
    }
    while end > start && is_dotnet_white(text[end - 1]) {
        end -= 1;
    }
    let body = &text[start..end];
    let (negative, digits) = match body.first() {
        Some(&unit) if unit == b'-' as u16 => (true, &body[1..]),
        Some(&unit) if unit == b'+' as u16 => (false, &body[1..]),
        _ => (false, body),
    };
    if digits.is_empty() {
        return Err(CodecError::InputNotCorrectFormat);
    }
    // 2147483648 is the largest magnitude `Int32` carries, negative or not; the loop
    // refuses one past it, so the accumulator never grows past eleven digits.
    let mut magnitude: u64 = 0;
    for &unit in digits {
        if !matches!(unit, U_0..=U_9) {
            return Err(CodecError::InputNotCorrectFormat);
        }
        magnitude = magnitude
            .saturating_mul(10)
            .saturating_add((unit - U_0) as u64);
        if magnitude > 2_147_483_649 {
            return Err(CodecError::Int32Overflow);
        }
    }
    if !negative && magnitude > i32::MAX as u64 {
        return Err(CodecError::Int32Overflow);
    }
    // The negative end carries one more unit than the positive: `-2147483648` is
    // `Int32.MinValue` and `-2147483649` throws, as `2147483648` does on the other side
    // (golden 1007). `Int32.Parse` refuses a magnitude past the range either way.
    if negative && magnitude > (i32::MAX as u64) + 1 {
        return Err(CodecError::Int32Overflow);
    }
    let signed = if negative {
        -(magnitude as i64)
    } else {
        magnitude as i64
    };
    // The two checks above bounded the magnitude to the range, so this cannot fail;
    // `try_from` states that bound instead of casting, which would wrap in silence.
    i32::try_from(signed).map_err(|_| CodecError::Int32Overflow)
}

/// SHA-1's block size in bytes, the length RFC 2104 §2 pads a key to.
const HMAC_BLOCK: usize = 64;
/// SHA-1's digest length in bytes, PBKDF2's `hLen` (RFC 2898 §5.2 step 1).
const HMAC_DIGEST: usize = 20;
/// RFC 2104 §2's inner and outer pad bytes.
const IPAD: u8 = 0x36;
const OPAD: u8 = 0x5c;

/// RFC 2104's HMAC over SHA-1 — `H(K ⊕ opad || H(K ⊕ ipad || m))`, the key zero-padded
/// to one block and hashed first when it is longer than the block.
///
/// The port builds this on the `sha1` already in the manifest rather than adding a
/// crate: PBKDF2's own loop is hand-written either way, since no `pbkdf2` crate is a
/// `[[package]]` entry of the workspace lock, and HMAC is the only other piece of the
/// construction. `hmac` 0.12.1 is in the lock, MIT OR Apache-2.0 and would have fitted,
/// but its `KeyInit::new_from_slice` answers a `Result` its `SimpleHmac` never returns an
/// error from — one this enum carries no Framework message for — and RFC 2104 is twenty
/// lines over a digest already here. `the_hmac_and_pbkdf2_vectors_match_the_rfc` below
/// checks both against RFC 2202 and RFC 6070, and the pin's forty-three `aes-key` golden
/// vectors carry PBKDF2's own outputs.
fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; HMAC_DIGEST] {
    // The padded key is built once and each pad block is taken from it, so the outer one
    // is `K' ⊕ opad` and not `K' ⊕ ipad ⊕ opad`.
    let mut padded = [0u8; HMAC_BLOCK];
    if key.len() > HMAC_BLOCK {
        let hashed = Sha1::digest(key);
        padded[..HMAC_DIGEST].copy_from_slice(&hashed[..]);
    } else {
        padded[..key.len()].copy_from_slice(key);
    }
    let mut inner_key = padded;
    for byte in inner_key.iter_mut() {
        *byte ^= IPAD;
    }
    let mut inner = Sha1::new();
    inner.update(inner_key);
    inner.update(message);
    let inside = inner.finalize();
    let mut outer_key = padded;
    for byte in outer_key.iter_mut() {
        *byte ^= OPAD;
    }
    let mut outer = Sha1::new();
    outer.update(outer_key);
    outer.update(inside);
    let mut out = [0u8; HMAC_DIGEST];
    out.copy_from_slice(&outer.finalize()[..]);
    out
}

/// RFC 2898 §5.2's PBKDF2 over [`hmac_sha1`]: `out_len` bytes from `password` and `salt`
/// over `rounds` iterations. For each block `i`, `T_i` is `U_1` XORed through `U_c`,
/// where `U_1` is the HMAC of `salt || BE32(i)` and every later `U` is the HMAC of the
/// one before it. `Rfc2898DeriveBytes.Pbkdf2` (HalcyonStringCodec.cs 281-282) asks for
/// 32 bytes with `HashAlgorithmName.SHA1`, so two blocks: the first is all twenty bytes
/// of `T_1` and the second's twelve are the `truncate` below.
///
/// `rounds` is the arm's own, already refused outside 1..=1024 (263-267), and the work
/// needs no bound of its own: the password is the HMAC key, so the rounds re-hash each
/// other's twenty bytes and never the password or the salt — one pass over the salt for
/// `U_1`, then `rounds - 1` HMACs of a block. The entry's bounds cap the salt at
/// [`CODEC_NAME_UNITS`] and the password at [`CODEC_SOURCE_UNITS`] UTF-16 units, so one
/// call compresses the salt's UTF-8, three bytes a unit, plus about a thousand
/// eighty-four-byte blocks: a few megabytes of SHA-1 on the script thread, the same
/// order as [`hash`]'s single pass over its source and nonce.
fn pbkdf2_sha1(password: &[u8], salt: &[u8], rounds: i32, out_len: usize) -> Vec<u8> {
    let blocks = out_len.div_ceil(HMAC_DIGEST);
    let mut out = Vec::with_capacity(out_len);
    for index in 1..=blocks as u32 {
        let mut seed = Vec::with_capacity(salt.len() + 4);
        seed.extend_from_slice(salt);
        seed.extend_from_slice(&index.to_be_bytes());
        let mut block = hmac_sha1(password, &seed);
        let mut block_sum = block;
        for _ in 2..=rounds {
            block = hmac_sha1(password, &block);
            for (summed, next) in block_sum.iter_mut().zip(block) {
                *summed ^= next;
            }
        }
        out.extend_from_slice(&block_sum);
    }
    out.truncate(out_len);
    out
}

/// `CodecUtil.AesEncrypt` (HalcyonStringCodec.cs 727-739): the vector's base16 decode
/// first, then CBC under PKCS#7. The reference has no catch here, so every failure
/// leaves the call and kills the script with the Framework text — a vector that is not
/// base16 (`Could not find any recognizable digits.`, golden 1212), a key decode that
/// answered null (`Value cannot be null.`, 1219) and a key that is not 16, 24 or 32 bytes
/// (`The specified key is not a valid size for this algorithm.`, 1208). A null payload is
/// the same — `valueBytes.Length` on a null — and the arm answers it before the call.
fn aes_encrypt(plain: &[u8], key: Option<&[u8]>, vector: &[u16]) -> Result<Vec<u8>, CodecError> {
    let iv = decode_base16(vector)?;
    let key = key.ok_or(CodecError::KeyNull)?;
    // The three key sizes `CreateTransform` accepts (771-773), each giving the cipher
    // `Aes.Create()`'s `CreateEncryptor` runs (774). The vector is sixteen bytes by the
    // arm's own 32-character check (329-333), so the `_` arm is the key's and
    // `new_from_slices`'s own length check cannot fire; the `None` it would answer is
    // folded into that refusal, as `functions/ossl_aes.rs` 373 folds it into
    // `AesFailure::Internal` for the same impossible length.
    let cipher = match (key.len(), iv.len()) {
        (16, 16) => cbc::Encryptor::<aes::Aes128>::new_from_slices(key, &iv)
            .ok()
            .map(|encryptor| encryptor.encrypt_padded_vec::<Pkcs7>(plain)),
        (24, 16) => cbc::Encryptor::<aes::Aes192>::new_from_slices(key, &iv)
            .ok()
            .map(|encryptor| encryptor.encrypt_padded_vec::<Pkcs7>(plain)),
        (32, 16) => cbc::Encryptor::<aes::Aes256>::new_from_slices(key, &iv)
            .ok()
            .map(|encryptor| encryptor.encrypt_padded_vec::<Pkcs7>(plain)),
        _ => None,
    };
    cipher.ok_or(CodecError::KeySizeInvalid)
}

/// `CodecUtil.AesDecrypt` (743-766): the same vector decode, outside the try, and then
/// the whole transform inside it. The reference's own comment there records the answer:
/// "Any failure (bad key size, bad padding, no input bytes) gives "" as in Halcyon." So
/// a null or wrongly sized key, a payload that is not a whole number of blocks and
/// padding that is not padding all answer the empty string, and only the vector's base16
/// decode escapes — which is why golden 1212 and 1213 kill the script on a non-hex vector
/// in both directions. The plaintext is `Encoding.Unicode.GetString` (765).
fn aes_decrypt(
    cipher_text: Option<&[u8]>,
    key: Option<&[u8]>,
    vector: &[u16],
) -> Result<Vec<u16>, CodecError> {
    let iv = decode_base16(vector)?;
    let Some(bytes) = cipher_text else {
        // 748: `ArgumentNullException("buffer")`, inside the try and so caught.
        return Ok(Vec::new());
    };
    if bytes.is_empty() {
        // 749: `Read(buffer, 0, 0)` decrypted nothing.
        return Ok(Vec::new());
    }
    let Some(key) = key else {
        return Ok(Vec::new());
    };
    let plain = match (key.len(), iv.len()) {
        (16, 16) => cbc::Decryptor::<aes::Aes128>::new_from_slices(key, &iv)
            .ok()
            .and_then(|decryptor| decryptor.decrypt_padded_vec::<Pkcs7>(bytes).ok()),
        (24, 16) => cbc::Decryptor::<aes::Aes192>::new_from_slices(key, &iv)
            .ok()
            .and_then(|decryptor| decryptor.decrypt_padded_vec::<Pkcs7>(bytes).ok()),
        (32, 16) => cbc::Decryptor::<aes::Aes256>::new_from_slices(key, &iv)
            .ok()
            .and_then(|decryptor| decryptor.decrypt_padded_vec::<Pkcs7>(bytes).ok()),
        _ => None,
    };
    match plain {
        Some(plain) => Ok(unicode_get_string(&plain)),
        // A null or wrongly sized key, an impossible cipher length, a payload that is not
        // a whole number of blocks and padding that is not padding all land here, which
        // is where the reference's own catch puts them (761-764).
        None => Ok(Vec::new()),
    }
}

/// `CodecUtil.gzipCompress` (HalcyonStringCodec.cs 713-717): the source's
/// `Encoding.Unicode` bytes — a lone surrogate the replacement U+FFFD, as
/// [`unicode_get_bytes`] carries (golden vector 549's family, and the
/// substitution `fixtures/codec-golden/README.md` records for golden 138) —
/// through [`framework_gzip::compress`], then `CodecUtil.Encode`'s text. The
/// answer is the reference's own `Option`: `Encode` answers null only for an
/// output codec its switch does not know (477-478), which the arm's `HasCodec`
/// test rules out, so the `None` here is the port's structure and not a state
/// the recording reaches; the engine's null-kill path would carry one.
///
/// The work is bounded twice over and needs no bound of its own: the source is
/// at [`CODEC_SOURCE_UNITS`], so the input to the compressor is at most twice
/// that in bytes, and [`encode_bytes`] checks the text it builds against
/// [`CODEC_RESULT_UNITS`] inside its own loops.
fn gzip_compress(source: &[u16], out_codec: &[u16]) -> Result<Option<Vec<u16>>, CodecError> {
    let bytes = unicode_get_bytes(source);
    let compressed = framework_gzip::compress(&bytes);
    encode_bytes(Some(&compressed), out_codec)
}

/// `CodecUtil.gzipDecompress` (719-724): the alphabet decode first — a null
/// answer is Halcyon's `new MemoryStream(null)`, which the pin raises as
/// `ArgumentNullException("buffer", "Buffer cannot be null.")` (722, golden
/// vector 714) and the outer catch carries as the Framework text (82-89) —
/// then [`framework_gzip::decompress`], whose output is
/// `Encoding.Unicode.GetString`. The inflated bytes are the one outside size
/// this arm materialises before any result bound could see them, so
/// [`CODEC_INFLATE_BYTES`] bounds them and the refusal reports through
/// ferroan-diag; a corrupt stream's message is [`CodecError::InvalidData`].
fn gzip_decompress(source: &[u16], out_codec: &[u16]) -> Result<Vec<u16>, CodecError> {
    let bytes = match decode(source, out_codec)? {
        Some(b) => b,
        None => return Err(CodecError::BufferNull),
    };
    let inflated =
        framework_gzip::decompress(&bytes, CODEC_INFLATE_BYTES as usize).map_err(|error| {
            match error {
                framework_gzip::InflateError::Invalid(message) => CodecError::InvalidData(message),
                framework_gzip::InflateError::OverBudget(observed) => over_budget(
                    SCRIPT_CODEC_INFLATE_BYTES,
                    CODEC_INFLATE_BYTES,
                    observed as u64,
                ),
            }
        })?;
    Ok(unicode_get_string(&inflated))
}

/// `CodecUtil.AsciiCompress` (829-853): the source through [`string_to_ascii`]
/// (`StringToAscii`, 777-786 — every character above 127 becomes its `\uXXXX`
/// text, a lone surrogate included, so no unit is ever lost to a replacement
/// and golden vector 863's `lone \ud800 surrogate` encodes the six escape
/// characters), a trailing space when the text is odd, then each pair of
/// characters packed as `c1 << 7 | c2` into one [`encode_15bits_to_char`], and
/// the `=` the odd text leaves appended last (851).
///
/// No bound is needed here, and the arithmetic says so: [`string_to_ascii`]
/// answers a text at most [`CODEC_RESULT_UNITS`] plus the six units its last
/// unchecked character push can add, and this loop halves it and appends at
/// most the one `=` — at most half the result cap plus four, inside the cap
/// whatever the source holds. The reservation is the whole answer, so nothing
/// grows past it.
///
/// This arm shares nothing with `gzip`: the 15-bit packing is Halcyon's own
/// (adapted from public-domain code by Becky Pippen, 799-800) and the plan's
/// own sentence for the row — the two operations do not share a compressor.
fn ascii_compress(source: &[u16]) -> Result<Vec<u16>, CodecError> {
    if source.is_empty() {
        return Ok(source.to_vec());
    }
    let mut text = string_to_ascii(source)?;
    let mut empty_end = false;
    if text.len() % 2 == 1 {
        text.push(b' ' as u16);
        empty_end = true;
    }
    let mut encoded: Vec<u16> = Vec::with_capacity(text.len() / 2 + 1);
    let mut i = 0;
    while i < text.len() {
        let num = char_to_int(&text, i as i32) << 7 | char_to_int(&text, (i + 1) as i32);
        encoded.extend_from_slice(&encode_15bits_to_char(num));
        i += 2;
    }
    if empty_end {
        encoded.push(b'=' as u16);
    }
    Ok(encoded)
}

/// `CodecUtil.AsciiDecompress` (855-875): every character through
/// [`decode_char_to_15bits`] back to the two characters `(char)(cInt15 >> 7)`
/// and `(char)(cInt15 & 0x7f)` — an arithmetic shift and a truncating cast, so
/// a character the encode never wrote decodes to the units above, as golden
/// vectors 885 to 895 record. The final `=` drops the last character the odd
/// text's padding wrote (862-866); a lone `=` drops from an empty result,
/// which `StringBuilder.Length--` raises as the Framework
/// `ArgumentOutOfRangeException` [`CodecError::LengthNegative`] carries (golden
/// vector 884). The reservation is clamped to the result cap the way the
/// encoders' are, and the doubling is charged against [`CODEC_RESULT_UNITS`]:
/// this is the one decode arm whose result grows past its source — two units
/// per source unit — so the bound the encoders answer to is the bound this
/// answers to too. The in-loop [`ensure_result_room`] stops the build inside
/// the cap and the post-loop [`check_result_units`] keeps the answer strictly
/// inside it, the pair the encoders carry: the largest ascii-zip decode the pin's
/// golden vectors hold is 174,761 units (golden 1527, the `size` group), inside the
/// cap, so the bound refuses no vector.
fn ascii_decompress(source: &[u16]) -> Result<Vec<u16>, CodecError> {
    if source.is_empty() {
        return Ok(source.to_vec());
    }
    let len = source.len();
    let reserve = (len * 2).min(CODEC_RESULT_UNITS as usize + 1);
    let mut result: Vec<u16> = Vec::with_capacity(reserve);
    let mut i = 0;
    while i < len {
        if i == len - 1 && source[i..] == [b'=' as u16] {
            match result.pop() {
                Some(_) => {}
                None => return Err(CodecError::LengthNegative),
            }
            break;
        }
        ensure_result_room(result.len())?;
        let c_int15 = decode_char_to_15bits(source[i]);
        result.push((c_int15 >> 7) as u16);
        result.push((c_int15 & 0x7f) as u16);
        i += 1;
    }
    check_result_units(result.len())?;
    Ok(result)
}

/// `encode15BitsToChar` (801-811): the packed pair as one character, the pair
/// plus 0x1000 (806) being the code point the escapes carry. The `%XX%XX%XX`
/// form is that code point's UTF-8 written as three escapes — the leads run
/// 0xE1-0xE8 over a code point of 0x1000-0x8FFF, always BMP, always one unit —
/// and [`unescape_data_string`] decodes it the way `Uri.UnescapeDataString`
/// does, so the character is that code point's. The out-of-range answer is the
/// U+FFFD the literal at 803 holds; [`ascii_compress`]'s escaped text never
/// reaches it (its characters are all at or below 127, so `num` never passes
/// 0x3FFF), and the branch is carried as the reference carries it.
fn encode_15bits_to_char(num: i32) -> Vec<u16> {
    if !(0..0x8000).contains(&num) {
        return vec![0xFFFD];
    }
    let num = num + 0x1000;
    let mut escaped = Vec::with_capacity(9);
    push_percent_hex(&mut escaped, (0xE0 + (num >> 12)) as u8);
    push_percent_hex(&mut escaped, (0x80 + ((num >> 6) & 0x3F)) as u8);
    push_percent_hex(&mut escaped, (0x80 + (num & 0x3F)) as u8);
    unescape_data_string(&escaped)
}

/// One `%XX` escape of `value`, the `ToString("X")` form (806-809).
fn push_percent_hex(out: &mut Vec<u16>, value: u8) {
    out.push(b'%' as u16);
    out.push(HEX_UPPER[(value >> 4) as usize] as u16);
    out.push(HEX_UPPER[(value & 0xF) as usize] as u16);
}

/// `charToInt` (813-819): the character at an index, a negative index counted
/// from the end, and an index at or past either end the 0. [`ascii_compress`]
/// only ever passes its own loop's in-range pair, so the wrap and the 0 are
/// carried as the reference carries them and no call site reaches them.
fn char_to_int(src: &[u16], index: i32) -> i32 {
    let mut index = index;
    if index < 0 {
        index += src.len() as i32;
    }
    if index.abs() >= src.len() as i32 {
        return 0;
    }
    src[index as usize] as i32
}

/// `decodeCharTo15Bits` (821-827): the three six-bit fields of one character
/// back to the packed pair, less 0x1000. `Convert.ToChar(ch)` over the
/// one-character string the decode slices reads that character's code unit —
/// the golden vectors settle it on both runtimes: 885's `A` reads 65 and 888's
/// lone high surrogate reads 0xD800. A character the encode never wrote
/// answers a negative pair, and the caller's casts are what golden 885 to 895
/// record.
fn decode_char_to_15bits(unit: u16) -> i32 {
    let t = unit as i32;
    ((((t >> 12) & 0xFF) & 0x1F) << 12) + ((((t >> 6) & 0xFF) & 0x3F) << 6) + ((t & 0xFF) & 0x3F)
        - 0x1000
}

// ── The engine binding (Q349's review FIX) ───────────────────────────────────
//
// The port above is the codec; this is the call a script makes. The review's
// FIX named four things and they are the four pieces below: the entry the
// generated dispatch calls, the host that answers the pin's shout and sleep,
// the list conversion `GetLSLStringItem` gives, and the crossing the engine's
// string boundary needs in both directions.

/// No sleep written: what [`codec_sleep_take`] answers when the call wrote none.
const CODEC_NO_SLEEP: i32 = -1;

/// The pin's `ChatSleep`: 15 ms after a shout on DEBUG_CHANNEL, and only while
/// the engine's chat throttle is on (`LSLSystemAPI.cs` 258-261 at Pin10
/// `7dbaf74dd6`), the switch `EngineHost::ls_error` reads off the script thread
/// before writing the number. The recording runs with the throttle on, as the
/// pin's own golden tests do — `Tests/InWorldz.Phlox.Tests/IwStringCodecGoldenTests.cs`
/// 191 builds its rig with no key off — so the number is the one a region
/// records. The pin's own codec golden test holds the switch-off face too: the
/// same unknown-codec call answers 0 ms with the throttle off, and a 1,000-unit
/// input's 50 ms size sleep stays (256-267).
const CHAT_SLEEP_MS: i32 = 15;

/// The text of [`CodecError::Untranscodable`], the one refusal the binding
/// raises that names no Framework message.
const CODEC_UNTRANSCODABLE: &str = "Cannot transcode the script's text to UTF-8.";

/// The text the binding refuses an `extraParams` item it does not convert with.
const CODEC_ITEM_UNSUPPORTED: &str =
    "iwStringCodec was handed an extraParams item this port does not convert";

// The milliseconds the last `iwStringCodec` call wrote, or `CODEC_NO_SLEEP`.
// A line comment and not a doc comment: rustdoc generates no documentation for
// an item a macro produces, so a doc comment here is an unused one.
//
// The pure path's contract carries a result, a shout and a kill and no sleep,
// so the sleep travels the way `llXorBase64Strings`'s 300 ms travels
// (`bindings/xor_base64_strings.cpp`): the trampoline reads it off this thread
// and writes it onto the run's record, and the wake itself is P4.23's table.
// A thread local and not a field of the host, because the host is a value the
// call owns and the trampoline is C++ on the same thread; the script thread is
// the only writer and the only reader.
thread_local! {
    static LAST_SLEEP_MS: Cell<i32> = const { Cell::new(CODEC_NO_SLEEP) };
}

/// Clear the sleep the last call wrote.
///
/// The trampoline calls this before the call, so a call the generated arm
/// refuses on its argument count — one that never reaches the body — cannot
/// leave the previous call's number for this one to read.
pub(crate) fn codec_sleep_clear() {
    LAST_SLEEP_MS.with(|cell| cell.set(CODEC_NO_SLEEP));
}

/// The sleep the last call wrote in milliseconds, or [`CODEC_NO_SLEEP`], and
/// clear it for the next call.
pub(crate) fn codec_sleep_take() -> i32 {
    LAST_SLEEP_MS.with(|cell| cell.replace(CODEC_NO_SLEEP))
}

/// The pin's VM refusal of a null result, its first line: `SafeOperandsPush`
/// throws `VMException("Attempt to push null operand.\n" + DumpState())`
/// (`InWorldz.Phlox/VM/Interpreter.Actions.cs` 28-31 at Pin10), and the
/// scheduler stops the script with that message (`PhloxExecutionScheduler.cs`
/// 3452-3476). The `DumpState` that follows the line is Phlox VM state — the
/// instruction pointer, the top frame and its locals, the running event —
/// which Ferroan's executor does not hold and cannot reproduce; the kill text
/// Ferroan carries is this line, and `docs/found/Q350.md` records the
/// divergence with its pin lines.
const NULL_PUSH: &str = "Attempt to push null operand.";

// The shout a killed `iwStringCodec` call parked, for the engine's kill path
// to speak before it stops the script. The pin's hash arm with a bad output
// codec shouts through `LSLError` and then answers the null the VM refuses to
// push (HalcyonStringCodec.cs 219-224, Interpreter.Actions.cs 28-31), so the
// chat carries the shout line before the stop's own line; a single call answers
// one outcome, and the kill outcome's text is the stop's, not the shout's. The
// shout therefore travels the way the call's sleep does — a thread local the
// C++ kill path reads through `ferroan_codec_shout_take` in `executor.rs` —
// and only [`string_codec_entry`]'s null arm parks one, so a kill from any
// other bound finds the channel empty and is unchanged. A thread local and not
// a field of the host, as the sleep's is: the host is a value the call owns and
// the reader is C++ on the same thread; the script thread is the only writer
// and the only reader.
thread_local! {
    static LAST_SHOUT: Cell<Option<String>> = const { Cell::new(None) };
}

/// Clear the shout a previous call parked.
///
/// The trampoline calls this before the call, the way it clears the sleep, so
/// a call that never reaches the body cannot leave the previous call's shout
/// for this one's kill path to speak.
pub(crate) fn codec_shout_clear() {
    LAST_SHOUT.with(|cell| cell.set(None));
}

/// Park the shout text a killed call must speak before the stop.
pub(crate) fn codec_shout_park(text: String) {
    LAST_SHOUT.with(|cell| cell.set(Some(text)));
}

/// The shout the last call parked, and clear it for the next call.
pub(crate) fn codec_shout_take() -> Option<String> {
    LAST_SHOUT.with(|cell| cell.take())
}

/// The engine's host for one call, mirroring `LSLSystemAPI`'s `CodecHost`
/// (`LSLSystemAPI.cs` 15776-15782 at Pin10).
///
/// `ls_error` is Halcyon's `LSLError`, which the pin answers with
/// `ScriptShoutError("LSL Runtime Error: " + msg)` (275-279): the text on
/// DEBUG_CHANNEL behind `Script error: ` (`ShoutError` 658-662) and then
/// `ChatSleep`, which calls `ScriptSleep(15)` only while the engine's
/// `ChatThrottle` is on (258-261) and does nothing without it, so with the
/// switch off the sleep an earlier call already wrote stands. `script_sleep` is
/// the pin's `ScriptSleep` (241-250), which ignores a delay of 0 or less and
/// whose later call replaces an earlier one, so the number left here is the one
/// the run records.
///
/// The codec shouts at most once per call: the `ls_error` sites in
/// [`iw_string_codec`] are the caught `ascii` decode error, the bad `input
/// codec`, the unknown or empty codec, and the hash arm's bad output codec —
/// each the last shout its call can write, the `ascii` decode error falling out
/// of its catch to the arm's empty return rather than returning from the site
/// itself. The hash arm's shout is the one that is not the arm's last act: the
/// arm goes on to [`hash`] after it (223-224), and a null answer parks the
/// shout for the kill path instead of pushing it. One shout is therefore all
/// the answer carries, and `crates/ferroan-scripting/tests/codec_binding.rs`
/// holds that over the recording's own cases — it compares every DEBUG_CHANNEL
/// line the engine produced against the one the pin recorded for each shouting
/// case, and counts them — rather than this comment asserting it from reading.
#[derive(Default)]
struct EngineHost {
    shout: Option<Vec<u16>>,
}

impl CodecHost for EngineHost {
    fn ls_error(&mut self, message: &[u16]) {
        if self.shout.is_none() {
            let mut full = ascii_units("Script error: LSL Runtime Error: ");
            full.extend_from_slice(message);
            self.shout = Some(full);
        }
        // The pause is `ChatSleep`, and `ChatSleep` writes its 15 ms only while
        // the engine's chat throttle is on (`LSLSystemAPI.cs` 258-261 at Pin10
        // `7dbaf74dd6`): the shout above goes out either way, and with the
        // switch off this reads the cell and leaves the sleep the call already
        // wrote — a length sleep from 99-101, or none at all — standing. The
        // same gate the format walk's over-limit shout applies
        // (`functions/formatstrings.rs` 321-336), and the cell the script thread
        // carries from the region's `[InWorldz.Phlox]` booleans.
        if crate::executor::chat_throttle() {
            self.script_sleep(CHAT_SLEEP_MS);
        }
    }

    fn script_sleep(&mut self, delay: i32) {
        if delay <= 0 {
            return;
        }
        LAST_SLEEP_MS.with(|cell| cell.set(delay));
    }
}

/// One `extraParams` item as the engine's list walk hands it, through
/// `GetLSLStringItem`'s six branches (`InWorldz.Phlox/Types/LSLList.cs`
/// 437-464 at Pin10): the string as itself, the float and the two composites
/// through the three fixed-six-digit wrappers `functions/ossl_draw.rs` keeps,
/// the key as its canonical UUID text and the integer as its decimal.
///
/// `Ok(None)` is the pin's last arm, `_members[index].ToString()`, over a
/// member this row does not render: a nested list, whose text is
/// `LSLList.ToString`'s (212-224) and so each member's own .NET `object`
/// formatting rather than the six rules above, and the null an LSL list cannot
/// hold (`scene.rs`'s `RawElement::Null` says so itself). The pin answers both;
/// Ferroan refuses both, the way `ossl_draw.rs`'s point walk refuses a nested
/// list, and `docs/found/Q349.md` records the departure with its pin lines.
fn list_item_param(value: &ListValue) -> Result<Option<CodecParam>, CodecError> {
    Ok(match value {
        ListValue::Text(bytes) => Some(CodecParam::Str(engine_units(bytes)?)),
        ListValue::Int(int) => Some(CodecParam::Int(i64::from(*int))),
        ListValue::Float(float) => Some(CodecParam::Float(*float)),
        ListValue::Key(key) => Some(CodecParam::Key(key.clone())),
        ListValue::Vector(components) => Some(CodecParam::Vector(*components)),
        ListValue::Rotation(components) => Some(CodecParam::Rotation(*components)),
        ListValue::List(_) | ListValue::Null => None,
    })
}

/// The engine's bytes back to the UTF-16 units the pin's string holds.
///
/// The shim crosses an LSL string as UTF-8 and writes a lone unit as the
/// surrogate three-byte sequence `ED [A0-BF] [80-BF]`, the way the pure string
/// functions hand one on. The codec counts, lowers and rewrites units, so the
/// crossing is undone unit for unit and not through `String::from_utf8_lossy`,
/// which would answer U+FFFD for a lone unit and so change both the length the
/// pin's length sleeps read and the text the alphabets answer. Bytes that are
/// neither valid UTF-8 nor that form are [`CodecError::Untranscodable`]: the
/// pin never sees them, its side holding UTF-16 throughout.
fn engine_units(bytes: &[u8]) -> Result<Vec<u16>, CodecError> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok(text.encode_utf16().collect());
    }
    let mut units = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let (width, surrogate) =
            crate::json::sequence_at(bytes, index).map_err(|_| CodecError::Untranscodable)?;
        match surrogate {
            Some(unit) => units.push(unit),
            None => {
                let slice = bytes
                    .get(index..index + width)
                    .ok_or(CodecError::Untranscodable)?;
                let text = std::str::from_utf8(slice).map_err(|_| CodecError::Untranscodable)?;
                units.extend(text.encode_utf16());
            }
        }
        index += width;
    }
    Ok(units)
}

/// The units back to the bytes the shim hands the VM, the inverse of
/// [`engine_units`]: a surrogate pair becomes its astral code point's four
/// bytes and a lone unit stays the three-byte sequence the pin's own string
/// holds, not the U+FFFD `Encoding.UTF8.GetBytes` writes. The strict-UTF-8
/// interfaces — the say and print records, the chat cut, the digest inputs —
/// are where that replacement happens, and a pure function's answer is not one
/// of them.
fn engine_bytes(units: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len());
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        if (0xD800..0xDC00).contains(&unit)
            && index + 1 < units.len()
            && (0xDC00..0xE000).contains(&units[index + 1])
        {
            let point = 0x10000
                + ((u32::from(unit) - 0xD800) << 10)
                + (u32::from(units[index + 1]) - 0xDC00);
            push_utf8(&mut out, point);
            index += 2;
        } else {
            push_utf8(&mut out, u32::from(unit));
            index += 1;
        }
    }
    out
}

/// Standard UTF-8 of one code point, the encoder [`engine_bytes`] needs and
/// `framework_text.rs`'s `utf8_encode` does not carry, that one being
/// `Encoding.UTF8.GetBytes`, which replaces a lone surrogate.
fn push_utf8(out: &mut Vec<u8>, point: u32) {
    if point < 0x80 {
        out.push(point as u8);
    } else if point < 0x800 {
        out.push(0xC0 | (point >> 6) as u8);
        out.push(0x80 | (point & 0x3F) as u8);
    } else if point < 0x10000 {
        out.push(0xE0 | (point >> 12) as u8);
        out.push(0x80 | ((point >> 6) & 0x3F) as u8);
        out.push(0x80 | (point & 0x3F) as u8);
    } else {
        out.push(0xF0 | (point >> 18) as u8);
        out.push(0x80 | ((point >> 12) & 0x3F) as u8);
        out.push(0x80 | ((point >> 6) & 0x3F) as u8);
        out.push(0x80 | (point & 0x3F) as u8);
    }
}

/// The `iwStringCodec` binding entry the generated dispatch calls (Q432b):
/// [`iw_string_codec`] mapped onto the pin's outcome, with the host effects and
/// the list conversion above.
///
/// The answer is the pin's own, branch by branch. A shout carries the text the
/// shim speaks on DEBUG_CHANNEL and pushes the empty string, as `Outcome::Shout`
/// does; an exception that leaves the codec is the pin's `TerminateWithError`
/// and so a kill carrying the Framework message; the two refusals this row adds
/// — a bound and the untranscodable bytes — are Ferroan's own and stop the
/// script as a throw, their readouts already reported inside [`iw_string_codec`].
/// Q350 adds the hash arm's null: the pin's VM refuses to push it
/// (`Interpreter.Actions.cs` 28-31) and the script dies after the arm's shout,
/// so the answer is a kill carrying [`NULL_PUSH`]'s first line, with the shout
/// parked for the kill path to speak before the stop.
pub(crate) fn string_codec_entry(
    input: &[u8],
    codec: &[u8],
    operation: i32,
    extra: &[ListValue],
) -> crate::executor::Outcome {
    let mut params = Vec::with_capacity(extra.len());
    for value in extra {
        match list_item_param(value) {
            Ok(Some(param)) => params.push(param),
            Ok(None) => return crate::executor::Outcome::Throw(CODEC_ITEM_UNSUPPORTED.into()),
            Err(error) => return throw(error),
        }
    }
    let input = match engine_units(input) {
        Ok(units) => units,
        Err(error) => return throw(error),
    };
    let codec = match engine_units(codec) {
        Ok(units) => units,
        Err(error) => return throw(error),
    };
    let mut host = EngineHost::default();
    match iw_string_codec(&mut host, &input, &codec, operation, &params) {
        Ok(Some(result)) => match host.shout {
            // Every shout site in the codec returns the empty string, so the
            // shout and the empty answer are one outcome and not two.
            Some(text) => crate::executor::Outcome::Shout(shout_text(&text)),
            None => crate::executor::Outcome::Str(engine_bytes(&result)),
        },
        Ok(None) => {
            // Q350's null (HalcyonStringCodec.cs 477-478 through 224): the
            // hash arm with an output codec `Encode` does not know. The arm
            // shouts first — `HasCodec` false is the same test that makes
            // `Encode` answer null, so the shout is always there to park — and
            // the pin's VM then refuses to push the null
            // (`Interpreter.Actions.cs` 28-31): the script dies with the VM's
            // message after the shout, which is this kill plus the parked shout
            // the engine's kill path speaks first (`executor.cpp`'s
            // `FERROAN_PURE_KILL` arm).
            if let Some(text) = host.shout {
                codec_shout_park(shout_text(&text).into_owned());
            }
            crate::executor::Outcome::Kill(NULL_PUSH.into())
        }
        Err(error) => {
            let text: std::borrow::Cow<'static, str> = error.to_string().into();
            match error {
                CodecError::OverBudget { .. } | CodecError::Untranscodable => {
                    crate::executor::Outcome::Throw(text)
                }
                _ => crate::executor::Outcome::Kill(text),
            }
        }
    }
}

/// A Ferroan refusal stops the script as a throw: it is not a Framework
/// exception, so it is not the pin's kill, and the readout it reported inside
/// [`iw_string_codec`] is what leaves the trail.
fn throw(error: CodecError) -> crate::executor::Outcome {
    crate::executor::Outcome::Throw(error.to_string().into())
}

/// A shout's text as the `Outcome` carries it: the units encoded the way the
/// engine's own crossing writes them, then read as UTF-8 with the replacement
/// the chat path applies.
///
/// The shout is a say, and a say is one of the strict-UTF-8 interfaces: the
/// shim's `strict_utf8_text` turns a lone unit into U+FFFD and joins a surrogate
/// pair into the one code point .NET's encoder writes, so the bytes the record
/// and the wire carry are those and not the three-byte form a pure function's
/// *answer* keeps. Encoding here and replacing on the read gives the same text
/// the pin's chat path gives for every unit, including the two surrogate cases.
fn shout_text(units: &[u16]) -> std::borrow::Cow<'static, str> {
    String::from_utf8_lossy(&engine_bytes(units))
        .into_owned()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    /// The recording's host, mirroring `LSLSystemAPI`'s `CodecHost`: an `ls_error` is spoken on
    /// DEBUG_CHANNEL behind the prefix the API adds and takes the 15 ms chat pause (ChatThrottle
    /// on), and a `script_sleep` parks the script. The effective sleep is the last one written,
    /// because a later sleep replaces an earlier one.
    #[derive(Default)]
    struct RecordingHost {
        errors: Vec<Vec<u16>>,
        sleeps: Vec<i32>,
    }

    impl CodecHost for RecordingHost {
        fn ls_error(&mut self, message: &[u16]) {
            let mut full = ascii_units("Script error: LSL Runtime Error: ");
            full.extend_from_slice(message);
            self.errors.push(full);
            self.script_sleep(15);
        }
        fn script_sleep(&mut self, delay: i32) {
            self.sleeps.push(delay);
        }
    }

    /// One recorded call and everything the engine answered for it.
    struct Case {
        n: i64,
        name: String,
        codec: Vec<u16>,
        op: i32,
        input: Vec<u16>,
        params: Vec<CodecParam>,
        ret: Option<Vec<u16>>,
        ret_digest: Option<(usize, String)>,
        /// Q350's `ret null`: the hash arm with an output codec `HasCodec` does not
        /// know answers the reference's null, which the VM refuses to push.
        ret_null: bool,
        exception: Option<(String, Vec<u16>)>,
        errors: Vec<Vec<u16>>,
        sleep: i32,
    }

    fn fixture_text() -> String {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/script-oracle/stringcodec.txt");
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
    }

    /// The recording's hex is UTF-16LE; `-` is the empty string.
    fn units(hex: &str) -> Vec<u16> {
        if hex == "-" {
            return Vec::new();
        }
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect()
    }

    /// The generator's `ascii` text (Golden/generator/Harness.cs Gen), rebuilt here.
    fn gen_ascii(n: usize) -> Vec<u16> {
        const PAT: &str = "The quick brown fox jumps over the lazy dog 0123456789. ";
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            out.extend(PAT.encode_utf16());
        }
        out.truncate(n);
        out
    }

    /// SHA-256 of the UTF-16LE bytes, lower-case hex, as the recording's `retsha` holds.
    fn sha256_utf16le(units: &[u16]) -> String {
        let bytes: Vec<u8> = units.iter().flat_map(|&u| u.to_le_bytes()).collect();
        format!("{:x}", Sha256::digest(bytes))
    }

    /// The Framework exception type each throw answers; the recording holds that name.
    fn framework_type(err: &CodecError) -> &'static str {
        match err {
            CodecError::MinusSignNotBase10
            | CodecError::SaltTooShort
            | CodecError::KeySizeInvalid => "System.ArgumentException",
            CodecError::NoRecognizableDigits
            | CodecError::NonParsableAtEnd
            | CodecError::InputNotCorrectFormat => "System.FormatException",
            CodecError::OverflowByte | CodecError::Int32Overflow => "System.OverflowException",
            CodecError::IndexOrLengthOutOfRange | CodecError::LengthNegative => {
                "System.ArgumentOutOfRangeException"
            }
            CodecError::NullReference => "System.NullReferenceException",
            CodecError::InvalidData(_) => "System.IO.InvalidDataException",
            CodecError::BufferNull | CodecError::SaltMissing | CodecError::KeyNull => {
                "System.ArgumentNullException"
            }
            CodecError::UriTooLong | CodecError::UriBadString => "System.UriFormatException",
            CodecError::OverBudget { .. } | CodecError::Untranscodable => "Ferroan refusal",
        }
    }

    fn parse_recording(text: &str) -> Vec<Case> {
        let mut cases: Vec<Case> = Vec::new();
        for line in text.lines() {
            let mut t = line.split_whitespace();
            if t.next() != Some("case") {
                continue;
            }
            let n: i64 = t
                .next()
                .unwrap_or_else(|| panic!("case number in {line}"))
                .parse()
                .unwrap();
            let head = t.next();
            let field = matches!(
                head,
                Some("in")
                    | Some("ret")
                    | Some("retlen")
                    | Some("exc")
                    | Some("err")
                    | Some("sleep")
            );
            if !field {
                let name = head
                    .unwrap_or_else(|| panic!("case name in {line}"))
                    .to_string();
                cases.push(Case {
                    n,
                    name,
                    codec: Vec::new(),
                    op: 0,
                    input: Vec::new(),
                    params: Vec::new(),
                    ret: None,
                    ret_digest: None,
                    ret_null: false,
                    exception: None,
                    errors: Vec::new(),
                    sleep: 0,
                });
                continue;
            }
            let case = cases
                .last_mut()
                .unwrap_or_else(|| panic!("data line before its name: {line}"));
            assert_eq!(case.n, n, "case numbers out of order at {line}");
            match head.unwrap() {
                "in" => {
                    while let Some(key) = t.next() {
                        match key {
                            "codec" => case.codec = units(t.next().unwrap()),
                            "op" => case.op = t.next().unwrap().parse().unwrap(),
                            "input" => {
                                let tok = t.next().unwrap();
                                if tok == "gen" {
                                    let kind = t.next().unwrap();
                                    let count: usize = t.next().unwrap().parse().unwrap();
                                    assert_eq!(
                                        kind, "ascii",
                                        "only the ascii generator is recorded"
                                    );
                                    case.input = gen_ascii(count);
                                } else {
                                    case.input = units(tok);
                                }
                            }
                            "params" => {
                                let count: usize = t.next().unwrap().parse().unwrap();
                                for slot in 0..count {
                                    // A string param is its UTF-16LE hex; an integer param is
                                    // marked "int" and carries its decimal text, as the pin's
                                    // GetLSLStringItem renders it (.ToString()); and a float
                                    // param is marked "float" and carries its own repr, which
                                    // `CodecParam::Float` renders through the wrapper the
                                    // pin's list walk uses. `fixtures/codec-golden/aes-cases.txt`'s
                                    // header names the two golden vectors that carry one.
                                    // The recorder writes a string param with its own hex and
                                    // dashes no field, so an empty one leaves the line ending
                                    // with an empty field: the line then carries fewer fields
                                    // than its own count says, and the last slot is that empty
                                    // string. Only the last slot may be one — a field missing
                                    // before the end would shift every param after it.
                                    match t.next() {
                                        None if slot + 1 == count => {
                                            case.params.push(CodecParam::Str(Vec::new()));
                                        }
                                        None => panic!(
                                            "case {} owes {count} params and its line carries fewer",
                                            case.n
                                        ),
                                        Some("int") => {
                                            let n: i64 = t.next().unwrap().parse().unwrap();
                                            case.params.push(CodecParam::Int(n));
                                        }
                                        Some("float") => {
                                            let value: f32 = t.next().unwrap().parse().unwrap();
                                            case.params.push(CodecParam::Float(value));
                                        }
                                        Some(hex) => case.params.push(CodecParam::Str(units(hex))),
                                    }
                                }
                            }
                            other => panic!("unknown input field {other}"),
                        }
                    }
                }
                "ret" => {
                    let tok = t.next().unwrap();
                    if tok == "null" {
                        // Q350's null: the hash arm's bad output codec, the answer
                        // the VM refuses to push. It is its own face, not the empty
                        // string's `-`, and the walk below compares it as `Ok(None)`.
                        assert!(
                            case.ret.is_none() && !case.ret_null,
                            "case {} carries two answers",
                            case.n
                        );
                        case.ret_null = true;
                    } else {
                        case.ret = Some(units(tok));
                    }
                }
                "retlen" => {
                    let len: usize = t.next().unwrap().parse().unwrap();
                    assert_eq!(t.next(), Some("retsha"));
                    case.ret_digest = Some((len, t.next().unwrap().to_string()));
                }
                "exc" => {
                    let ty = t.next().unwrap().to_string();
                    case.exception = Some((ty, units(t.next().unwrap())));
                }
                "err" => case.errors.push(units(t.next().unwrap())),
                "sleep" => case.sleep = t.next().unwrap().parse().unwrap(),
                _ => unreachable!(),
            }
        }
        cases
    }

    /// P4.F1.14's, P4.F1.14b's, P4.F1.14c's and P4.F1.14d's recording against the Phlox
    /// engine (Q349, Q350, Q351, Q352). Every `in` line is the call the tool made; the
    /// `ret` (or `retlen`/`retsha`, or Q350's `ret null`), `exc`, `err` and `sleep` lines are
    /// what the engine answered. The Rust walk must reproduce all of it, and the case count is
    /// asserted below so a dropped or extra line cannot thin the walk silently.
    #[test]
    fn the_codec_cases_match_the_phlox_recording() {
        let text = fixture_text();
        // The recording is named for the pin and the engine it was captured on, so the
        // header is checked before any case: a recording from another pin or engine would
        // otherwise compare green. The revision is the Pin10 row of docs/REFERENCES.md.
        let mut pin = None;
        let mut engine = None;
        for line in text.lines() {
            let mut w = line.split_whitespace();
            match (w.next(), w.next()) {
                (Some("pin"), Some(rev)) => pin = Some(rev),
                (Some("engine"), Some(name)) => engine = Some(name),
                _ => {}
            }
        }
        assert_eq!(
            pin,
            Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
            "the recording was captured on Pin10"
        );
        assert_eq!(
            engine,
            Some("InWorldz.Phlox"),
            "the recording was captured on the Phlox engine"
        );
        let cases = parse_recording(&text);
        assert_eq!(cases.len(), 126, "the recording carries the row's cases");
        for case in &cases {
            let mut host = RecordingHost::default();
            let result =
                iw_string_codec(&mut host, &case.input, &case.codec, case.op, &case.params);
            match &case.exception {
                Some((ty, message)) => {
                    let err = match result {
                        Ok(ret) => panic!(
                            "case {} {} returned {ret:?}, the engine threw {ty}",
                            case.n, case.name
                        ),
                        Err(err) => err,
                    };
                    assert_eq!(
                        framework_type(&err),
                        ty.as_str(),
                        "case {} {} type",
                        case.n,
                        case.name
                    );
                    let got: Vec<u16> = err.to_string().encode_utf16().collect();
                    assert_eq!(got, *message, "case {} {} message", case.n, case.name);
                }
                None if case.ret_null => match result {
                    // Q350's null: the hash arm with an output codec `HasCodec` does
                    // not know answers the reference's null — the answer the VM refuses
                    // to push and the script dies on. The shout and the sleep that
                    // came with it are compared below, as every case's are.
                    Ok(None) => {}
                    Ok(Some(ret)) => panic!(
                        "case {} {} answered {ret:?}, the engine answered null",
                        case.n, case.name
                    ),
                    Err(err) => panic!(
                        "case {} {} threw {err}, the engine answered null",
                        case.n, case.name
                    ),
                },
                None => {
                    let ret = match result {
                        Ok(Some(ret)) => ret,
                        Ok(None) => panic!(
                            "case {} {} answered null, the engine answered a string",
                            case.n, case.name
                        ),
                        Err(err) => panic!(
                            "case {} {} threw {err}, the engine answered a string",
                            case.n, case.name
                        ),
                    };
                    match &case.ret_digest {
                        Some((len, sha)) => {
                            assert_eq!(ret.len(), *len, "case {} {} length", case.n, case.name);
                            assert_eq!(
                                sha256_utf16le(&ret),
                                sha.as_str(),
                                "case {} {} digest",
                                case.n,
                                case.name
                            );
                        }
                        None => {
                            let want = case
                                .ret
                                .as_ref()
                                .unwrap_or_else(|| panic!("case {} has no result", case.n));
                            assert_eq!(ret, *want, "case {} {}", case.n, case.name);
                        }
                    }
                }
            }
            assert_eq!(
                host.errors, case.errors,
                "case {} {} errors",
                case.n, case.name
            );
            let sleep = host.sleeps.last().copied().unwrap_or(0);
            assert_eq!(sleep, case.sleep, "case {} {} sleep", case.n, case.name);
        }
    }

    /// Q350: the hash arm's null answer is the engine's kill, and the shout the arm
    /// wrote before it parks for the kill path to speak; a healthy hash answers its
    /// text and parks nothing. The recording's cases 45 and 60 hold the same two
    /// calls at the API level (`ret <hex>` and `ret null` with the shout and the
    /// 15 ms); this holds the entry's mapping the walk above does not reach, and the
    /// digests are the recording's own, so a wrong algorithm or a dropped park is red
    /// here as well as there.
    #[test]
    fn the_null_answer_kills_after_parking_the_shout() {
        codec_shout_clear();
        let params = [
            ListValue::Text(b"output codec".to_vec()),
            ListValue::Text(b"rot13".to_vec()),
        ];
        match string_codec_entry(b"Hello, World!", b"md5", 1, &params) {
            crate::executor::Outcome::Kill(text) => {
                assert_eq!(
                    text, NULL_PUSH,
                    "the kill text is not the VM's refusal first line"
                );
            }
            other => {
                let _ = other;
                panic!("the bad output codec did not kill the script")
            }
        }
        assert_eq!(
            codec_shout_take().as_deref(),
            Some("Script error: LSL Runtime Error: Error: invalid codec for md5 hash: rot13"),
            "the shout the kill path must speak before the stop is not the arm's"
        );
        assert_eq!(codec_shout_take(), None, "the take left a shout behind");

        // The healthy face: the digest's text, no shout, nothing parked. The hex is
        // the recording's case 45 answer.
        match string_codec_entry(b"Hello, World!", b"md5", 1, &[]) {
            crate::executor::Outcome::Str(bytes) => {
                assert_eq!(bytes, b"65a8e27d8879283831b664bd8b7f0ad4");
            }
            other => {
                let _ = other;
                panic!("md5 did not answer its digest's text")
            }
        }
        assert_eq!(codec_shout_take(), None, "a healthy call parked a shout");
    }

    /// Q350's second bad-output-codec face, the one the plan's prose misses: a dashed
    /// name shouts too — the arm's `HasCodec` check runs before `Hash` — but `Hash`'s
    /// own switch does not know the name and answers the empty string before `Encode`
    /// ever sees the codec, so the entry answers `Shout` with the empty text and parks
    /// nothing: the script lives. The recording's case 61 holds the same call
    /// (`ret -`, the shout, the 15 ms, no null); this holds the entry's mapping.
    #[test]
    fn the_dashed_name_lives_after_its_shout() {
        codec_shout_clear();
        let params = [
            ListValue::Text(b"output codec".to_vec()),
            ListValue::Text(b"rot13".to_vec()),
        ];
        match string_codec_entry(b"Hello, World!", b"sha-1", 1, &params) {
            crate::executor::Outcome::Shout(text) => {
                assert_eq!(
                    text,
                    "Script error: LSL Runtime Error: Error: invalid codec for sha-1 hash: rot13",
                    "the shout is not the arm's"
                );
            }
            other => {
                let _ = other;
                panic!("the dashed name with a bad output codec did not shout and go on")
            }
        }
        assert_eq!(
            codec_shout_take(),
            None,
            "a shout the call went on from parked nothing"
        );
    }

    /// Each bound refuses one count past its cap and takes the cap itself, reported through
    /// ferroan-diag under the id docs/LIMITS.md lists.
    #[test]
    fn the_bounds_refuse_one_past_the_cap() {
        let big = vec![0x61u16; CODEC_SOURCE_UNITS as usize + 1];
        match iw_string_codec(
            &mut RecordingHost::default(),
            &big,
            &ascii_units("base16"),
            2,
            &[],
        ) {
            Err(CodecError::OverBudget { id, observed }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_SOURCE_UNITS);
                assert_eq!(observed, CODEC_SOURCE_UNITS + 1);
            }
            other => panic!("the source over the cap answered {other:?}"),
        }
        let cap = vec![0x61u16; CODEC_SOURCE_UNITS as usize];
        let mut host = RecordingHost::default();
        let _ = iw_string_codec(&mut host, &cap, &ascii_units("base16"), 2, &[]);
        assert!(host.errors.is_empty(), "the source at the cap was refused");

        // The codec name is equally script-supplied: one unit past its cap is refused, and
        // the cap itself is taken.
        let name = vec![0x61u16; CODEC_NAME_UNITS as usize + 1];
        match iw_string_codec(
            &mut RecordingHost::default(),
            &ascii_units("a"),
            &name,
            2,
            &[],
        ) {
            Err(CodecError::OverBudget { id, observed }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_NAME_UNITS);
                assert_eq!(observed, CODEC_NAME_UNITS + 1);
            }
            other => panic!("the codec name over the cap answered {other:?}"),
        }
        let name = vec![0x61u16; CODEC_NAME_UNITS as usize];
        // At the cap the name is taken, not refused for length: the call answers (the
        // unknown codec validates to INVALID CODEC), never an over-budget refusal.
        let got = iw_string_codec(
            &mut RecordingHost::default(),
            &ascii_units("a"),
            &name,
            2,
            &[],
        );
        assert!(
            got.is_ok(),
            "the codec name at the cap was refused for length: {got:?}"
        );

        // An `input codec` value is echoed into its own shout, so it is bounded too: one
        // unit past the cap is refused before the value is lowered.
        let long = vec![0x61u16; CODEC_NAME_UNITS as usize + 1];
        match iw_string_codec(
            &mut RecordingHost::default(),
            &ascii_units("a"),
            &ascii_units("base64"),
            1,
            &[
                CodecParam::Str(ascii_units("input codec")),
                CodecParam::Str(long),
            ],
        ) {
            Err(CodecError::OverBudget { id, observed }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_NAME_UNITS);
                assert_eq!(observed, CODEC_NAME_UNITS + 1);
            }
            other => panic!("the input codec value over the cap answered {other:?}"),
        }

        // The key is charged on the resident item the same way, before the scan copies
        // either item: an over-cap key is refused under the same id with a value that is
        // itself in bounds, so the charge cannot have come from the value.
        let long = vec![0x61u16; CODEC_NAME_UNITS as usize + 1];
        match iw_string_codec(
            &mut RecordingHost::default(),
            &ascii_units("a"),
            &ascii_units("base64"),
            1,
            &[
                CodecParam::Str(long),
                CodecParam::Str(ascii_units("base16")),
            ],
        ) {
            Err(CodecError::OverBudget { id, observed }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_NAME_UNITS);
                assert_eq!(observed, CODEC_NAME_UNITS + 1);
            }
            other => panic!("the input codec key over the cap answered {other:?}"),
        }

        let params: Vec<CodecParam> = (0..=CODEC_LIST_ENTRIES)
            .map(|_| CodecParam::Str(Vec::new()))
            .collect();
        match iw_string_codec(
            &mut RecordingHost::default(),
            &ascii_units("a"),
            &ascii_units("base16"),
            2,
            &params,
        ) {
            Err(CodecError::OverBudget { id, observed }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_LIST_ENTRIES);
                assert_eq!(observed, CODEC_LIST_ENTRIES + 1);
            }
            other => panic!("the list over the cap answered {other:?}"),
        }

        // base16 encode doubles the units, so a source under the source cap still builds a
        // result past the result cap.
        let src = vec![0x61u16; (CODEC_RESULT_UNITS / 2) as usize + 1];
        match iw_string_codec(
            &mut RecordingHost::default(),
            &src,
            &ascii_units("base16"),
            1,
            &[],
        ) {
            Err(CodecError::OverBudget { id, .. }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_RESULT_UNITS);
            }
            other => panic!("the result over the cap answered {other:?}"),
        }

        // base64 encode grows by four thirds, so a source at the source cap builds a
        // result past the result cap; the ascii encode grows each unit above 127 to six
        // units, so a source of such units does too. Every growing encoder refuses inside
        // its loop, not after building the text.
        let src = vec![0x61u16; CODEC_SOURCE_UNITS as usize];
        match iw_string_codec(
            &mut RecordingHost::default(),
            &src,
            &ascii_units("base64"),
            1,
            &[],
        ) {
            Err(CodecError::OverBudget { id, .. }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_RESULT_UNITS);
            }
            other => panic!("the base64 result over the cap answered {other:?}"),
        }
        let src = vec![0x0100u16; CODEC_SOURCE_UNITS as usize];
        match iw_string_codec(
            &mut RecordingHost::default(),
            &src,
            &ascii_units("ascii"),
            1,
            &[],
        ) {
            Err(CodecError::OverBudget { id, .. }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_RESULT_UNITS);
            }
            other => panic!("the ascii result over the cap answered {other:?}"),
        }
    }

    #[test]
    fn each_growing_encoder_refuses_inside_its_loop() {
        // base16, base64 and ascii build their result unit for unit with no unescaping, so
        // each refuses once the text it has built passes the result cap and never
        // materialises more than one iteration past it. Each is called directly with the
        // smallest input whose result passes the cap; removing the in-loop check would let
        // the encoder build the whole text and only the caller's post-check would refuse,
        // so these calls would answer Ok here. base4k escapes to three units per
        // unescaped unit, so its in-loop check bounds the escaped build while its
        // post-check bounds the result: an input past the cap on the escaped text
        // unescapes to under it, so only the in-loop check refuses, and removing it
        // would let encode_base4k answer Ok here.
        let cap = CODEC_RESULT_UNITS as usize;
        // base16 doubles per byte; one iteration past the cap is cap/2 + 2 bytes.
        let src = vec![0x61u8; cap / 2 + 2];
        match encode_base16(&src) {
            Err(CodecError::OverBudget { id, .. }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_RESULT_UNITS);
            }
            other => panic!("encode_base16 over the cap answered {other:?}"),
        }
        // base64 grows by four thirds, three bytes per group.
        let src = vec![0x61u8; 3 * (cap / 4 + 2)];
        match to_base64_string(&src) {
            Err(CodecError::OverBudget { id, .. }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_RESULT_UNITS);
            }
            other => panic!("to_base64_string over the cap answered {other:?}"),
        }
        // ascii grows each unit above 127 to six units.
        let src = vec![0x0100u16; cap / 6 + 2];
        match string_to_ascii(&src) {
            Err(CodecError::OverBudget { id, .. }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_RESULT_UNITS);
            }
            other => panic!("string_to_ascii over the cap answered {other:?}"),
        }
        // base4k escapes to three units per unescaped unit, so this input's escaped build
        // passes the cap while its unescaped result stays under it and only the in-loop
        // check refuses.
        let src = vec![0x61u8; cap / 6 + 2];
        match encode_base4k(&src) {
            Err(CodecError::OverBudget { id, .. }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_RESULT_UNITS);
            }
            other => panic!("encode_base4k over the cap answered {other:?}"),
        }
    }

    /// The bound is charged on the resident item and the copy happens after it, so the two
    /// counts must be the same one: [`CodecParam::text_len`] is what
    /// [`CodecParam::as_units`] copies, for every shape an `extraParams` item takes. An
    /// integer renders as its decimal text, and `i64::MIN` is the widest at 20 units, so no
    /// integer can reach the name cap; the strings do. A wrong count here would charge the
    /// bound on a length the call never copies, refusing a resident item that is in bounds.
    #[test]
    fn the_charged_length_is_the_copied_length() {
        let ints = [
            0,
            1,
            -1,
            9,
            10,
            -10,
            99,
            100,
            -99,
            1_000_000_000,
            -1_000_000_000,
            i64::MAX,
            i64::MIN,
            i64::MIN + 1,
            -9_223_372_036_854_775_807,
        ];
        for n in ints {
            let param = CodecParam::Int(n);
            let one = std::slice::from_ref(&param);
            let charged = param_text_len(one, 0);
            let copied = get_lsl_string_item(one, 0).len() as u64;
            assert_eq!(
                charged, copied,
                "the integer {n} was charged {charged} units"
            );
            assert_eq!(charged, decimal_units(n), "decimal_units is wrong for {n}");
        }
        assert_eq!(decimal_units(0), 1);
        assert_eq!(decimal_units(-1), 2);
        assert_eq!(decimal_units(i64::MIN), 20);
        // An index past the end reads the empty string, and is charged nothing.
        assert_eq!(param_text_len(&[], 0), 0);
        assert!(get_lsl_string_item(&[], 0).is_empty());
        // A string is its own text, charged as it copies.
        let param = CodecParam::Str(ascii_units("input codec"));
        let one = std::slice::from_ref(&param);
        assert_eq!(param_text_len(one, 0), 11);
        assert_eq!(get_lsl_string_item(one, 0).len(), 11);
    }

    /// The `input codec` scan re-decodes the whole input once per matching pair and keeps
    /// only the last result, so one call's work is the pair count times the source length.
    /// Neither `script.codec-list-entries` nor `script.codec-source-units` limits that
    /// product, so the scan charges each decode against its own cap before it runs. These
    /// calls drive the real scan through the public entry point: a list of pairs that would
    /// decode past the cap is refused at the pair that crosses it, under its own id and the
    /// cumulative count, and the same list one pair shorter is taken.
    #[test]
    fn the_input_codec_scan_bounds_its_cumulative_decode() {
        // A source of 8,192 units takes 512 pairs to reach the cap exactly.
        let per_pair = 8_192u64;
        let pairs_at_cap = (CODEC_DECODE_UNITS / per_pair) as usize;
        assert_eq!(
            pairs_at_cap * per_pair as usize,
            CODEC_DECODE_UNITS as usize,
            "the cap is not a whole number of pairs"
        );
        // Valid base16 text, so every pair's decode succeeds and the scan really decodes.
        let input = vec![0x30u16; per_pair as usize];
        let params = |pairs: usize| -> Vec<CodecParam> {
            let mut list = Vec::with_capacity(pairs * 2);
            for _ in 0..pairs {
                list.push(CodecParam::Str(ascii_units("input codec")));
                list.push(CodecParam::Str(ascii_units("base16")));
            }
            list
        };

        // At the cap the 512 pairs decode exactly the cap and the call answers.
        let got = iw_string_codec(
            &mut RecordingHost::default(),
            &input,
            &ascii_units("base16"),
            2,
            &params(pairs_at_cap),
        );
        assert!(
            got.is_ok(),
            "the scan at the decode cap was refused: {got:?}"
        );

        // One pair past, the 513th decode would take the total past the cap and is refused
        // before it runs, reporting what the call asked to decode.
        match iw_string_codec(
            &mut RecordingHost::default(),
            &input,
            &ascii_units("base16"),
            2,
            &params(pairs_at_cap + 1),
        ) {
            Err(CodecError::OverBudget { id, observed }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_DECODE_UNITS);
                assert_eq!(observed, CODEC_DECODE_UNITS + per_pair);
            }
            other => panic!("the scan one pair past the cap answered {other:?}"),
        }

        // The scan still keeps the pin's last-result-wins answer, which the cap must not
        // disturb: each pair's decode replaces the last, so a two-pair list answers what the
        // pair that came last answers on its own, and not what the first one answers. Each
        // expected value here is a one-pair call through the same entry point, so the
        // comparison is between two real answers and no literal is hand-computed. An
        // implementation that kept the first pair, or that skipped a re-decode because the
        // source had not changed, answers the other value and goes red.
        let input = ascii_units("0000");
        let pair = |value: &str| -> Vec<CodecParam> {
            vec![
                CodecParam::Str(ascii_units("input codec")),
                CodecParam::Str(ascii_units(value)),
            ]
        };
        let call = |params: &[CodecParam]| {
            iw_string_codec(
                &mut RecordingHost::default(),
                &input,
                &ascii_units("base16"),
                1,
                params,
            )
            .expect("the input codec call threw")
        };
        let b16 = call(&pair("base16"));
        let b64 = call(&pair("base64"));
        assert_ne!(
            b16, b64,
            "the two input codec values answered the same, so the order test proves nothing"
        );
        let mut base64_first = pair("base64");
        base64_first.extend(pair("base16"));
        assert_eq!(
            call(&base64_first),
            b16,
            "the scan did not keep the last input codec pair"
        );
        let mut base16_first = pair("base16");
        base16_first.extend(pair("base64"));
        assert_eq!(
            call(&base16_first),
            b64,
            "the scan did not keep the last input codec pair"
        );
    }

    /// The five pin golden vectors the committed recording does not reach: `base64-safe`'s
    /// alphabet mapping and a real surrogate pair. `fixtures/script-oracle/stringcodec.txt`
    /// records `base64-safe` from `"Hello, World!"`, whose base64 holds neither `+` nor `/`,
    /// so both mapping arms run as the identity in every recorded case, and its inputs are
    /// all BMP or ASCII, so neither surrogate-pair arm is taken. Each expected answer here is
    /// the pin's own, from Halcyon's code on .NET Framework 4.8.1, not this port's, so
    /// neutering either mapping arm of `base64_safe` or `base64_safe_decode`, or either
    /// surrogate-pair arm, turns this red where the recording stays green. Each line also
    /// asserts the host heard nothing and slept nothing, which is what lets the fixture
    /// carry no empty error or sleep fields.
    #[test]
    fn the_golden_vectors_the_recording_does_not_reach_match_the_pin() {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/codec-golden/cases.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let mut checked = 0;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split_whitespace().collect();
            assert_eq!(f.len(), 6, "a cases.txt line is not six fields: {line}");
            assert_eq!(
                f[0], "case",
                "a cases.txt line does not open with case: {line}"
            );
            let id = f[1];
            let codec = units(f[2]);
            let op: i32 = f[3]
                .parse()
                .unwrap_or_else(|e| panic!("golden vector {id} op {:?}: {e}", f[3]));
            let input = units(f[4]);
            let want = units(f[5]);
            let mut host = RecordingHost::default();
            let got = iw_string_codec(&mut host, &input, &codec, op, &[]);
            assert_eq!(
                got.ok().flatten(),
                Some(want),
                "golden vector {id} answered differently"
            );
            assert!(
                host.errors.is_empty(),
                "golden vector {id} shouted {:?}, the pin said nothing",
                host.errors
            );
            assert!(
                host.sleeps.is_empty(),
                "golden vector {id} slept {:?}, the pin slept nothing",
                host.sleeps
            );
            checked += 1;
        }
        // A dropped or extra line would silently thin the coverage this fixture exists for.
        assert_eq!(
            checked, 5,
            "cases.txt read {checked} vectors, the fixture holds five"
        );
    }

    /// Q351: the pin's own golden vectors for this row's two arms — every vector of
    /// the `gzip`, `gzipx`, `gzipc:*` and `azip` groups with a literal input, which
    /// is all 272 of them — committed as `fixtures/codec-golden/gzip-cases.txt` in
    /// the recording's own line format, so the recording's reader parses them and
    /// the comparison below is the walk's. Each expected answer is Halcyon's code
    /// on .NET Framework 4.8.1's, not this port's: the gzip arm's first-match-wins
    /// codec scan and the odd-length skip, the lone surrogate's substitution before
    /// the compressor (golden 549), the corrupt-stream messages, the null-decode
    /// kill text (714), the first-member-only and truncated-stream answers (the
    /// gzipx group), the ascii-zip 15-bit packing, its astral pair (860) and its
    /// lone `=` throw (884), and the shout and the 15 ms a bad output codec takes
    /// (707, 708). A compressor that wrote different bytes, a scan that kept the
    /// last pair or ran on an odd list, or a substitution that replaced or passed
    /// the surrogate through answers differently and goes red here. The count is
    /// asserted so a dropped or extra line cannot thin the coverage silently.
    #[test]
    fn the_gzip_and_ascii_zip_golden_vectors_match_the_pin() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/codec-golden/gzip-cases.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let cases = parse_recording(&text);
        assert_eq!(
            cases.len(),
            272,
            "the fixture read {} cases, the gzip and ascii-zip groups hold 272",
            cases.len()
        );
        for case in &cases {
            let mut host = RecordingHost::default();
            let result =
                iw_string_codec(&mut host, &case.input, &case.codec, case.op, &case.params);
            match &case.exception {
                Some((ty, message)) => {
                    let err = match result {
                        Ok(ret) => panic!(
                            "golden {} {} returned {ret:?}, the pin threw {ty}",
                            case.n, case.name
                        ),
                        Err(err) => err,
                    };
                    assert_eq!(
                        framework_type(&err),
                        ty.as_str(),
                        "golden {} {} type",
                        case.n,
                        case.name
                    );
                    let got: Vec<u16> = err.to_string().encode_utf16().collect();
                    assert_eq!(got, *message, "golden {} {} message", case.n, case.name);
                }
                None => {
                    assert!(!case.ret_null, "golden {} carries a null answer", case.n);
                    let ret = match result {
                        Ok(Some(ret)) => ret,
                        Ok(None) => panic!(
                            "golden {} {} answered null, the pin answered a string",
                            case.n, case.name
                        ),
                        Err(err) => panic!(
                            "golden {} {} threw {err}, the pin answered a string",
                            case.n, case.name
                        ),
                    };
                    match &case.ret_digest {
                        Some((len, sha)) => {
                            assert_eq!(ret.len(), *len, "golden {} {} length", case.n, case.name);
                            assert_eq!(
                                sha256_utf16le(&ret),
                                sha.as_str(),
                                "golden {} {} digest",
                                case.n,
                                case.name
                            );
                        }
                        None => {
                            let want = case
                                .ret
                                .as_ref()
                                .unwrap_or_else(|| panic!("golden {} has no result", case.n));
                            assert_eq!(ret, *want, "golden {} {}", case.n, case.name);
                        }
                    }
                }
            }
            assert_eq!(
                host.errors, case.errors,
                "golden {} {} errors",
                case.n, case.name
            );
            let sleep = host.sleeps.last().copied().unwrap_or(0);
            assert_eq!(sleep, case.sleep, "golden {} {} sleep", case.n, case.name);
        }
    }

    /// Q352: the pin's own golden vectors for this row's two arms — every vector of the
    /// `aeskey` and `aes` groups, which is all 248 of them, neither holding a generated
    /// input — committed as `fixtures/codec-golden/aes-cases.txt` in the recording's own
    /// line format. Each expected answer is Halcyon's code on .NET Framework 4.8.1's,
    /// not this port's. What the fixture carries: the PBKDF2-HMAC-SHA1 key twenty-six
    /// successful derivations answer, twenty-three at the default eight rounds and one each
    /// at 101, 500 and 1024, whose sleeps are `Math.Max(100, rounds)`; a password holding a
    /// lone surrogate (1021) and a salt that is a float rendered to six fractional digits
    /// (1027); the seven `rounds` throws, six `FormatException` and the `OverflowException`
    /// of 1007; the three salt throws, a missing salt (1016) and a three- and a seven-byte
    /// one (1017, 1018); the sixteen shout-and-empty refusals with their 15 ms and no
    /// derivation, in both arms' own order; the three key sizes the cipher accepts,
    /// thirty-two bytes in 193 cases and twenty-four and sixteen in three; the six `aes`
    /// throws, a bad key size (1208), a vector that is not base16 on encode and on validate
    /// (1212, 1213), and a null or unreadable key (1219, 1220, 1237); the two operations
    /// the arm does not name (1221, 1222); the lowered codec, key and vector names (1225);
    /// the `input codec` path (1233, 1234, 1236); and the decrypt answers, the empty string
    /// where the key, the padding or the payload refused (1224, 1227, 1229-1232) and the
    /// two the reference answered as text instead (1228, 1234). A derivation over the wrong
    /// encoding, an outer pad taken from the inner block, a key size the port refused, a
    /// decrypt that let a failure escape, a scan that checked the salt after the rounds, or
    /// a refusal that parked the sleep answers differently and goes red here. The count is
    /// asserted so a dropped or extra line cannot thin the coverage silently.
    #[test]
    fn the_aes_golden_vectors_match_the_pin() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/codec-golden/aes-cases.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let cases = parse_recording(&text);
        assert_eq!(
            cases.len(),
            248,
            "the fixture read {} cases, the aes-key and aes groups hold 248",
            cases.len()
        );
        for case in &cases {
            let mut host = RecordingHost::default();
            let result =
                iw_string_codec(&mut host, &case.input, &case.codec, case.op, &case.params);
            match &case.exception {
                Some((ty, message)) => {
                    let err = match result {
                        Ok(ret) => panic!(
                            "golden {} {} returned {ret:?}, the pin threw {ty}",
                            case.n, case.name
                        ),
                        Err(err) => err,
                    };
                    assert_eq!(
                        framework_type(&err),
                        ty.as_str(),
                        "golden {} {} type",
                        case.n,
                        case.name
                    );
                    let got: Vec<u16> = err.to_string().encode_utf16().collect();
                    assert_eq!(got, *message, "golden {} {} message", case.n, case.name);
                }
                None => {
                    let ret = match result {
                        Ok(Some(ret)) => ret,
                        Ok(None) => panic!(
                            "golden {} {} answered null, the pin answered a string",
                            case.n, case.name
                        ),
                        Err(err) => panic!(
                            "golden {} {} threw {err}, the pin answered a string",
                            case.n, case.name
                        ),
                    };
                    let want = case
                        .ret
                        .as_ref()
                        .unwrap_or_else(|| panic!("golden {} has no result", case.n));
                    assert_eq!(ret, *want, "golden {} {}", case.n, case.name);
                }
            }
            assert_eq!(
                host.errors, case.errors,
                "golden {} {} errors",
                case.n, case.name
            );
            let sleep = host.sleeps.last().copied().unwrap_or(0);
            assert_eq!(sleep, case.sleep, "golden {} {} sleep", case.n, case.name);
        }
    }

    /// The hand-rolled HMAC and PBKDF2 against RFC 2202's and RFC 6070's own vectors,
    /// because the fixture above derives every one of its keys from a short ASCII password
    /// and from eight rounds up: RFC 2202's eighty-byte-key case, whose key is hashed
    /// before it is used, reaches an arm no golden case does, and RFC 6070's iteration
    /// counts reach the chain at lengths no golden case does. A pad byte, a block size, an
    /// endianness or an off-by-one in the chain goes red here. The last case is the port's
    /// own derivation of golden 988's key at the length the arm asks for — thirty-two
    /// bytes, two blocks — which the RFCs do not carry.
    ///
    /// The eight digests below are the ones two implementations on this host produce and
    /// agree on — Python's stdlib `hmac` and `hashlib`, and OpenSSL 4.1.1's `dgst -mac
    /// HMAC` and `kdf` — and not a recollection of the RFC text. The first draft carried
    /// five digests written from memory and the test went red against a correct port: one
    /// was HMAC-SHA256 of its own key and message, one was that same digest with three of
    /// its sixty-four characters missing, two were neither the SHA-1, the SHA-256 nor the
    /// MD5 of their own pair, and the RFC 6070 `c=4096` value held the correct fourteen
    /// bytes and then six that were not. `docs/found/Q352.md` carries the measurement.
    #[test]
    fn the_hmac_and_pbkdf2_vectors_match_the_rfc() {
        fn hex(bytes: &[u8]) -> String {
            bytes.iter().map(|byte| format!("{byte:02x}")).collect()
        }
        let filled = |byte: u8, len: usize| vec![byte; len];
        let hmac_cases: &[(&[u8], &[u8], &str)] = &[
            (
                &filled(0x0b, 20),
                b"Hi There",
                "b617318655057264e28bc0b6fb378c8ef146be00",
            ),
            (
                b"Jefe",
                b"what do ya want for nothing?",
                "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79",
            ),
            (
                &filled(0xaa, 20),
                &filled(0xdd, 50),
                "125d7342b9ac11cd91a39af48aa17b4f63f175d3",
            ),
            (
                &filled(0xaa, 80),
                b"Test Using Larger Than Block-Size Key - Hash Key First",
                "aa4ae5e15272d00e95705637ce8a3b55ed402112",
            ),
            (
                &filled(0xaa, 80),
                b"This is a test using a larger than block-size key and a larger than block-size \
data. The key needs to be hashed before being used by the HMAC algorithm.",
                "ee8089bab17872f013f572dba60ef38e32573f15",
            ),
        ];
        for (key, message, want) in hmac_cases {
            assert_eq!(
                hex(&hmac_sha1(key, message)),
                *want,
                "HMAC-SHA1 of a {}-byte key over {} bytes",
                key.len(),
                message.len()
            );
        }
        // RFC 6070's PBKDF2-HMAC-SHA1 cases, over "password" and "salt" at twenty bytes.
        let rfc6070: &[(i32, &str)] = &[
            (1, "0c60c80f961f0e71f3a9b524af6012062fe037a6"),
            (2, "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957"),
            (4096, "4b007901b765489abead49d926f721d065a429c1"),
        ];
        for (rounds, want) in rfc6070 {
            assert_eq!(
                hex(&pbkdf2_sha1(b"password", b"salt", *rounds, 20)),
                *want,
                "PBKDF2-HMAC-SHA1 over {rounds} rounds"
            );
        }
        // The arm's own call: golden 988 derives "password" with the salt "saltsalt" over
        // eight rounds to the key the pin's AES vectors then encrypt with.
        assert_eq!(
            hex(&pbkdf2_sha1(b"password", b"saltsalt", 8, 32)),
            "465a78ac43f54af013fbb9a7f6bd150a402367233e65d4df971ffbf93a4bd125",
            "PBKDF2 over thirty-two bytes, the two-block path"
        );
    }

    /// `Convert.ToInt32`'s spellings the golden fixture does not reach: the negative
    /// bound, the largest positive one, a tab and a trailing white, a sign with no digit
    /// and a run of digits past `Int32`. The fixture's own eight (1001-1007, 1023) are
    /// the pin's; these are the port's reading of .NET's rule for the edges, and
    /// `docs/found/Q352.md` records the measurement behind the two groups no vector and
    /// no recording case witnesses at all — a white beyond `U+0020`, and a non-ASCII
    /// decimal digit, which .NET 10 refuses exactly as this port does.
    #[test]
    fn the_int32_conversion_edges_match_the_framework_rule() {
        let accepted: &[(&str, i32)] = &[
            ("2147483647", i32::MAX),
            ("-2147483648", i32::MIN),
            ("0", 0),
            ("-0", 0),
            ("\t16\n", 16),
            ("  16  ", 16),
            ("+1024", 1024),
            ("00016", 16),
            // Measured on net10.0: each of these trims and then parses, so the port's
            // white must be .NET's table and not the ASCII space alone.
            ("\u{a0}16", 16),
            ("\u{2007}16", 16),
            ("\u{202f}16", 16),
            ("\u{85}16", 16),
            ("\u{2028}16", 16),
            ("\u{2029}16", 16),
            ("\u{3000}16", 16),
            ("\u{1680}16", 16),
        ];
        for (text, want) in accepted {
            assert_eq!(
                convert_to_int32(&text.encode_utf16().collect::<Vec<u16>>()),
                Ok(*want),
                "Convert.ToInt32({text:?})"
            );
        }
        let refused: &[(&str, CodecError)] = &[
            ("2147483648", CodecError::Int32Overflow),
            ("-2147483649", CodecError::Int32Overflow),
            ("99999999999999999999", CodecError::Int32Overflow),
            ("", CodecError::InputNotCorrectFormat),
            ("   ", CodecError::InputNotCorrectFormat),
            ("-", CodecError::InputNotCorrectFormat),
            ("+16.5", CodecError::InputNotCorrectFormat),
            ("1_000", CodecError::InputNotCorrectFormat),
            ("1e3", CodecError::InputNotCorrectFormat),
            ("(16)", CodecError::InputNotCorrectFormat),
            // Measured on net10.0: `Char.IsDigit` is true for these and
            // `Convert.ToInt32` still throws, so a port that read the digit property
            // instead of the ASCII range goes red here and nowhere else.
            ("\u{661}\u{662}", CodecError::InputNotCorrectFormat),
            ("\u{6f1}\u{6f2}", CodecError::InputNotCorrectFormat),
            ("\u{967}\u{968}", CodecError::InputNotCorrectFormat),
            ("\u{ff11}\u{ff12}", CodecError::InputNotCorrectFormat),
            ("\u{660}", CodecError::InputNotCorrectFormat),
            ("\u{bd}", CodecError::InputNotCorrectFormat),
            // Where .NET's own white table says false, the port must say false too.
            ("\u{200b}16", CodecError::InputNotCorrectFormat),
            ("\u{200c}16", CodecError::InputNotCorrectFormat),
            ("\u{180e}16", CodecError::InputNotCorrectFormat),
        ];
        for (text, want) in refused {
            assert_eq!(
                convert_to_int32(&text.encode_utf16().collect::<Vec<u16>>()),
                Err(want.clone()),
                "Convert.ToInt32({text:?})"
            );
        }
    }

    /// The `aes` arm's empty-input return (`HalcyonStringCodec.cs` 287), the one face of
    /// the arm no recorded case and no golden vector reaches: every aes case in the
    /// recording and every aes vector in the pin's golden file carries a non-empty
    /// input, so the return the pin makes before its parameter scan runs would have no
    /// witness. Driven through the arm rather than through a new recording case, as
    /// `the_answer_crossing_writes_surrogates_the_way_the_pin_holds_them` drives the
    /// binding for vectors the recording's fixture cannot hold. Both operations are tried,
    /// because the return precedes the operation branch: without it the scan runs, the
    /// blank `key` it then reads trips the arm's own blank-key shout, and the call answers
    /// empty with a shout and that shout's 15 ms pause the pin does not make.
    #[test]
    fn an_empty_input_answers_itself_before_the_aes_arm_scans_its_parameters() {
        let params = [
            CodecParam::Str(ascii_units("key")),
            CodecParam::Str(ascii_units("")),
        ];
        for (op, name) in [(1, "encode"), (0, "decode")] {
            let mut host = RecordingHost::default();
            let result = iw_string_codec(&mut host, &[], &ascii_units("aes"), op, &params);
            assert_eq!(
                result,
                Ok(Some(Vec::new())),
                "the {name} operation did not answer the empty input as it is"
            );
            assert!(
                host.errors.is_empty(),
                "the {name} operation shouted for an empty input: {:?}",
                host.errors
            );
            assert!(
                host.sleeps.is_empty(),
                "the {name} operation slept for an empty input: {:?}",
                host.sleeps
            );
        }
    }

    /// Q351's inflate bound: the reference decompresses with no cap
    /// (`FrameworkGzip.cs` 108-138 copies into a `MemoryStream`), so a small
    /// stream can name gigabytes, and the gzip decode materialises the whole
    /// answer before any result bound could see it. A stream of 2 MiB of zeros
    /// compresses to a few KiB and is refused past the cap with the cap's id;
    /// the control under the cap answers its text whole, so the bound refuses
    /// past the cap and not at it. Removing the cap's check answers `Ok` for
    /// both and the first half goes red; halving the cap reddens the control.
    #[test]
    fn the_inflate_bound_refuses_a_stream_past_the_cap() {
        let params = [
            CodecParam::Str(ascii_units("output codec")),
            CodecParam::Str(ascii_units("base16")),
        ];
        let decode = |input: &[u16]| {
            let mut host = RecordingHost::default();
            let result = iw_string_codec(
                &mut host,
                input,
                &ascii_units("gzip"),
                0, /* OP_DECODE */
                &params,
            );
            (result, host)
        };

        let over = vec![0u8; CODEC_INFLATE_BYTES as usize + 4096];
        let compressed = framework_gzip::compress(&over);
        let text = encode_base16(&compressed).expect("base16 of a compressible stream");
        assert!(
            compressed.len() < 16 * 1024,
            "the {}-byte stream did not compress small, the test proves nothing",
            compressed.len()
        );
        let (result, host) = decode(&text);
        match result {
            Err(CodecError::OverBudget { id, observed }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_INFLATE_BYTES);
                assert!(
                    observed <= CODEC_INFLATE_BYTES,
                    "the refusal observed {observed}, past the cap it reports on"
                );
            }
            other => panic!(
                "the {}-MiB stream answered {other:?}, the cap should refuse it",
                CODEC_INFLATE_BYTES / (1024 * 1024)
            ),
        }
        assert!(host.errors.is_empty(), "a refusal is not a shout");

        let under = vec![0u8; CODEC_INFLATE_BYTES as usize - 4096];
        let compressed = framework_gzip::compress(&under);
        let text = encode_base16(&compressed).expect("base16 of a compressible stream");
        let (result, _host) = decode(&text);
        let got = result
            .expect("the under-cap stream threw")
            .expect("the under-cap stream answered null");
        assert_eq!(
            got.len(),
            under.len() / 2,
            "the under-cap stream did not answer its text whole"
        );
    }

    /// Q351's result bound on the one decode arm whose answer doubles its
    /// source: [`ascii_decompress`] writes two units per source unit, so a
    /// source one unit past half the cap answers a result one unit past the cap
    /// and is refused under the result id, while a source under it answers
    /// whole. What this test pins is the post-loop [`check_result_units`]:
    /// removing it answers `Ok` for the edge and goes red. The in-loop
    /// [`ensure_result_room`] is the memory guard the encoders' loops carry —
    /// it stops the build inside the cap on a source far past this edge, and
    /// its removal is not observable through an answer, both checks refusing
    /// it; the edge is what only the post-check catches. The largest ascii-zip decode
    /// the pin's vectors hold (174,761 units) is far inside the cap.
    #[test]
    fn the_ascii_zip_decode_charges_the_result_bound() {
        let codec = ascii_units("ascii-zip");
        let over = vec![b'a' as u16; (CODEC_RESULT_UNITS as usize) / 2 + 1];
        let mut host = RecordingHost::default();
        let result = iw_string_codec(&mut host, &over, &codec, 0, &[]);
        match result {
            Err(CodecError::OverBudget { id, .. }) => {
                assert_eq!(id, ferroan_diag::SCRIPT_CODEC_RESULT_UNITS);
            }
            other => panic!("the past-cap decode answered {other:?}"),
        }
        assert!(host.errors.is_empty(), "a refusal is not a shout");

        let under = vec![b'a' as u16; (CODEC_RESULT_UNITS as usize) / 2 - 1];
        let mut host = RecordingHost::default();
        let got = iw_string_codec(&mut host, &under, &codec, 0, &[])
            .expect("the under-cap decode threw")
            .expect("the under-cap decode answered null");
        assert_eq!(got.len(), CODEC_RESULT_UNITS as usize - 2);
    }

    /// The dev-time full comparison (docs/found/Q349.md). Every simple in-scope golden vector —
    /// a literal input and no `extraParams`, which is all of the enc, b16, uuid, uuidv, b64,
    /// b64v, b4k and ascii groups — runs through the walk and is compared with the pin's own
    /// capture. The vectors are read from `FERROAN_CODEC_VECTORS`, a UTF-16LE-hex
    /// preprocessing of the pin's `iwStringCodec-vectors.jsonl` whose format
    /// `docs/found/Q349.md`'s 2026-12-18 bullet writes down; no step in the tree produces
    /// the file, and the test returns without comparing when that variable is unset, so it
    /// never runs where the pin and the preprocessing are absent. The length-sleep and input-codec groups
    /// need a generated input or a parameter list and `the_codec_cases_match_the_phlox_recording`
    /// covers those instead.
    #[test]
    fn the_inscope_vectors_match_the_pin() {
        let Ok(path) = std::env::var("FERROAN_CODEC_VECTORS") else {
            return;
        };
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        let prefix = ascii_units("Script error: ");
        let mut checked = 0;
        for line in text.lines() {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let id = v["id"].as_i64().unwrap();
            let input = units(v["input"].as_str().unwrap());
            let codec = units(v["codec"].as_str().unwrap());
            let op = v["op"].as_i64().unwrap() as i32;
            let mut host = RecordingHost::default();
            let result = iw_string_codec(&mut host, &input, &codec, op, &[]);
            match v.get("exc").and_then(|e| e.as_str()) {
                Some(exc) => {
                    let err = match result {
                        Ok(ret) => panic!("vector {id} returned {ret:?}, the pin threw {exc}"),
                        Err(err) => err,
                    };
                    assert_eq!(framework_type(&err), exc, "vector {id} exception type");
                    let want = units(v["excMsg"].as_str().unwrap());
                    let got: Vec<u16> = err.to_string().encode_utf16().collect();
                    assert_eq!(got, want, "vector {id} exception message");
                }
                None => {
                    let ret = match result {
                        Ok(Some(ret)) => ret,
                        // The in-scope groups are the alphabets, which never answer the
                        // reference's null; only Q350's hash arm can, and no vector here
                        // carries a hash name.
                        Ok(None) => panic!("vector {id} answered null, the pin answered a string"),
                        Err(err) => panic!("vector {id} threw {err}, the pin answered a string"),
                    };
                    if let Some(len) = v.get("retLen").and_then(|n| n.as_u64()) {
                        assert_eq!(ret.len() as u64, len, "vector {id} result length");
                        assert_eq!(
                            sha256_utf16le(&ret),
                            v["retSha"].as_str().unwrap(),
                            "vector {id} digest"
                        );
                    } else {
                        match v.get("ret").and_then(|r| r.as_str()) {
                            Some(hex) => assert_eq!(ret, units(hex), "vector {id} result"),
                            None => assert!(ret.is_empty(), "vector {id} has no result"),
                        }
                    }
                }
            }
            let want_errors: Vec<Vec<u16>> = v["errors"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    let mut full = prefix.clone();
                    full.extend(units(e.as_str().unwrap()));
                    full
                })
                .collect();
            assert_eq!(host.errors, want_errors, "vector {id} errors");
            let sleeps: Vec<i32> = v["sleeps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_i64().unwrap() as i32)
                .collect();
            let want_sleep = sleeps.last().copied().unwrap_or(0);
            let got_sleep = host.sleeps.last().copied().unwrap_or(0);
            assert_eq!(got_sleep, want_sleep, "vector {id} sleep");
            checked += 1;
        }
        assert!(checked >= 500, "only {checked} in-scope vectors compared");
    }

    /// An unpaired surrogate in an encode input becomes U+FFFD, the replacement .NET's
    /// `Encoding.Unicode.GetBytes` emits for a lone surrogate. Golden vector 15 is the pin's
    /// base16 encode of `"lone \u{D800} surrogate"`; its five encode siblings (56, 97, 138,
    /// 179, 220) carry the same substitution through uuid, base64, base64-safe, base4096 and
    /// base4k. A `unicode_get_bytes` that passes the surrogate through reads `00d8` here and
    /// fails, so this stays red in the default suite rather than only in the opt-in sweep.
    #[test]
    fn an_unpaired_surrogate_encodes_as_replacement() {
        let mut input: Vec<u16> = "lone ".encode_utf16().collect();
        input.push(0xD800);
        input.extend(" surrogate".encode_utf16());
        let mut host = RecordingHost::default();
        let codec: Vec<u16> = "base16".encode_utf16().collect();
        // operation 1 is OP_ENCODE.
        let got = iw_string_codec(&mut host, &input, &codec, 1, &[])
            .unwrap_or_else(|e| panic!("the encode threw {e}"))
            .unwrap_or_else(|| panic!("the encode answered null"));
        // the pin's answer: the base16 of "lone \u{FFFD} surrogate", as golden vector 15 holds it
        let want: Vec<u16> = "6c006f006e0065002000fdff200073007500720072006f006700610074006500"
            .encode_utf16()
            .collect();
        assert_eq!(got, want, "vector 15 base16 encode of a lone surrogate");
        assert!(
            host.errors.is_empty(),
            "encoding a surrogate does not shout"
        );
    }

    #[test]
    fn an_invariant_kept_character_is_not_lowered() {
        // .NET's ToLowerInvariant keeps U+0130 (LATIN CAPITAL LETTER I WITH DOT ABOVE);
        // Rust's to_lowercase would map it to "i" + U+0307. The lowered name is echoed
        // into the unknown-codec shout, so the walk must keep it. An unknown codec name
        // carrying U+0130 forces that shout.
        let input: Vec<u16> = "a".encode_utf16().collect();
        let codec: Vec<u16> = "\u{0130}base16".encode_utf16().collect();
        let mut host = RecordingHost::default();
        // operation 1 is OP_ENCODE; the codec is unknown, so the call shouts and returns empty.
        let got = iw_string_codec(&mut host, &input, &codec, 1, &[]);
        assert!(got.is_ok(), "the unknown codec does not throw");
        assert_eq!(
            got.unwrap(),
            Some(Vec::<u16>::new()),
            "an unknown codec returns empty"
        );
        // The shout carries the lowered name. The pin's invariant lowering keeps U+0130,
        // so the echoed name is U+0130 followed by "base16", not "i" + U+0307 + "base16".
        let want: Vec<u16> =
            "Script error: LSL Runtime Error: Error: \"\u{0130}base16\" is not a valid codec for iwStringCodec!"
                .encode_utf16()
                .collect();
        assert_eq!(
            host.errors,
            vec![want],
            "the echoed codec name keeps U+0130 as the invariant culture does"
        );
        // And the 21 kept code points are exactly the invariant-identity set.
        assert_eq!(INVARIANT_KEEPS.len(), 21);
        assert!(INVARIANT_KEEPS.contains(&0x0130));
        assert!(INVARIANT_KEEPS.contains(&0x1DF7E));
    }

    #[test]
    fn the_invariant_keeps_table_matches_the_pin() {
        // The pin's Phlox engine lowers every code point with string.ToLowerInvariant
        // (HalcyonStringCodec.cs 400-402). The 21 code points where that keeps the
        // character but Rust's to_lowercase changes it are committed as
        // fixtures/framework-lowering/kept.txt; INVARIANT_KEEPS must be exactly that set,
        // so a missing or extra code point goes red in the default suite.
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/framework-lowering/kept.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let mut kept: Vec<u32> = Vec::new();
        let mut count = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut words = line.split_whitespace();
            let head = (words.next(), words.next());
            match head {
                (Some("kept"), Some(n)) => {
                    assert!(words.next().is_none(), "a kept line carries only its count");
                    count = Some(n.parse().unwrap());
                }
                (Some("keep"), Some(cp)) => {
                    let cp = u32::from_str_radix(cp, 16).unwrap();
                    // The rest of the line is the UTF-16 code units ToLowerInvariant answers
                    // for it: one for a BMP code point, a high and a low surrogate for an
                    // astral one. The pin keeps the character, so they re-form it.
                    let units: Vec<u16> =
                        words.map(|w| u16::from_str_radix(w, 16).unwrap()).collect();
                    let reformed = match units.as_slice() {
                        [u] => *u as u32,
                        [hi, lo]
                            if (0xD800..=0xDBFF).contains(hi) && (0xDC00..=0xDFFF).contains(lo) =>
                        {
                            0x10000 + ((*hi as u32 - 0xD800) << 10) + (*lo as u32 - 0xDC00)
                        }
                        _ => panic!("U+{cp:05X} lowers to the unexpected units {units:?}"),
                    };
                    assert_eq!(
                        reformed, cp,
                        "the pin lowers U+{cp:05X} to {units:?}, not to itself"
                    );
                    kept.push(cp);
                }
                _ => panic!("unrecognised line in kept.txt: {line}"),
            }
        }
        kept.sort_unstable();
        let mut table = INVARIANT_KEEPS.to_vec();
        table.sort_unstable();
        assert_eq!(
            count,
            Some(kept.len()),
            "the kept count header matches its lines"
        );
        assert_eq!(
            table, kept,
            "INVARIANT_KEEPS is exactly the code points the pin's ToLowerInvariant keeps"
        );
    }

    /// The two `extraParams` items D-Q349 refuses, held through the entry the
    /// generated dispatch calls.
    ///
    /// `crates/ferroan-scripting/tests/codec_binding.rs` holds the six the pin
    /// renders, through the engine, as the six `param-*` cases of
    /// `codec-binding.txt`. These two have no route from LSL — a list literal
    /// cannot nest and an LSL list holds no null, which `scene.rs`'s
    /// `RawElement::Null` says itself — so no recording reaches them and the
    /// engine test cannot hold them. What they carry is the row's one departure
    /// from the pin: `GetLSLStringItem`'s last arm renders both through .NET's
    /// `object.ToString()`, and this port refuses instead, so the script stops
    /// as a throw and not as the pin's kill. Dropping the `Ok(None)` arm of
    /// `list_item_param`, or the throw that reads it at `string_codec_entry`,
    /// leaves nothing red without this test.
    #[test]
    fn the_refused_items_stop_the_script_as_a_throw() {
        let refused = [
            ListValue::List(vec![ListValue::Int(1), ListValue::Text(b"nested".to_vec())]),
            ListValue::List(vec![]),
            ListValue::Null,
        ];
        for value in &refused {
            let outcome = string_codec_entry(b"x", b"base16", 1, std::slice::from_ref(value));
            let thrown = match &outcome {
                crate::executor::Outcome::Throw(text) => Some(text.as_ref()),
                _ => None,
            };
            assert_eq!(
                thrown,
                Some(CODEC_ITEM_UNSUPPORTED),
                "a refused extraParams item did not stop the script with the refusal's text"
            );
        }

        // The refusal is the refused item's and not its neighbour's. An integer
        // the pin renders, on its own, answers what the recording's integer case
        // answers; the same integer beside a null stops the script for the null.
        let alone = string_codec_entry(b"48656c6c6f", b"base64", 1, &[ListValue::Int(7)]);
        assert!(
            matches!(alone, crate::executor::Outcome::Str(_)),
            "an integer item on its own did not answer a string"
        );
        let beside = string_codec_entry(
            b"48656c6c6f",
            b"base64",
            1,
            &[ListValue::Int(7), ListValue::Null],
        );
        assert!(
            matches!(beside, crate::executor::Outcome::Throw(_)),
            "an item the pin renders beside a refused one did not stop the script"
        );
    }

    /// The two non-ASCII arms of [`engine_bytes`], through the binding's own
    /// answer crossing and against the pin's own expected answers — so neither
    /// arm is held only by the inverse of itself, which is what
    /// `crate::json`'s tests hold for [`engine_units`] and which is not the
    /// same direction of travel.
    ///
    /// The expected bytes are the pin's, read from
    /// `Tests/InWorldz.Phlox.Tests/Golden/iwStringCodec-vectors.jsonl` at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and each vector's `errors`
    /// and `sleeps` are empty, so no shout and no pause is expected beside
    /// them. Vector 13 is the pin's base16 decode of the emoji's hex and
    /// answers U+1F600 followed by " emoji": the crossing writes the pair as
    /// the code point's four bytes and not as two three-byte forms. Vector 526
    /// is the pin's `ascii` decode of the six characters `\ud800` and answers
    /// the lone unit, which the crossing writes as `ED A0 80` and not as the
    /// U+FFFD `Encoding.UTF8.GetBytes` would replace it with — that replacement
    /// is the strict-UTF-8 interfaces' and not a pure function's answer form.
    /// Vector 492 is the same unit inside a longer answer, so the arm is not an
    /// accident of a one-unit result.
    ///
    /// `fixtures/script-oracle/codec-binding.txt` cannot hold any of the three:
    /// all fifteen of its cases answer ASCII, and a case whose answer holds a
    /// surrogate changes its digest and this row's bound tests with it. Driving
    /// the entry directly needs no regeneration, which is why the gap this
    /// closes needed deferring no longer.
    #[test]
    fn the_answer_crossing_writes_surrogates_the_way_the_pin_holds_them() {
        fn answer(outcome: crate::executor::Outcome, vector: &str) -> Vec<u8> {
            match outcome {
                crate::executor::Outcome::Str(bytes) => bytes,
                _ => panic!("the pin's vector {vector} answers a string and the crossing did not"),
            }
        }

        // Vector 13: the astral pair's four bytes.
        let astral = string_codec_entry(b"3dd800de200065006d006f006a006900", b"base16", 0, &[]);
        assert_eq!(
            answer(astral, "13"),
            b"\xF0\x9F\x98\x80 emoji".to_vec(),
            "the crossing did not write the pin's U+1F600 as its four UTF-8 bytes"
        );

        // Vector 526: the lone unit's three-byte form.
        let lone = string_codec_entry(b"\\ud800", b"ascii", 0, &[]);
        assert_eq!(
            answer(lone, "526"),
            vec![0xED, 0xA0, 0x80],
            "the crossing replaced the pin's lone unit instead of holding its three-byte form"
        );

        // Vector 492: the same unit inside a longer answer.
        let mut inside = b"lone ".to_vec();
        inside.extend_from_slice(&[0xED, 0xA0, 0x80]);
        inside.extend_from_slice(b" surrogate");
        let longer = string_codec_entry(b"lone \\ud800 surrogate", b"ascii", 0, &[]);
        assert_eq!(
            answer(longer, "492"),
            inside,
            "the lone unit did not keep its three-byte form inside a longer answer"
        );
    }
}
