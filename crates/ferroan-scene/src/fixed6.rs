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
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Util/Encoding.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/InWorldz.Phlox/Util/Encoding.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The .NET fixed-point spellings the scene's scripts see in text (Q372).
//!
//! [`format_fixed6`] is the port of the probe the URL row ran for the inbound
//! module's `X-SecondLife-*` headers (`crates/ferroan-region/src/lsl_http.rs`
//! carried it until this row moved it here, because the frame's
//! `AddSimulatorHeaders` port — `LSLSystemAPI.cs` 15303-15328 at Pin10
//! 7dbaf74dd6 — spells the same `0.000000` fields for the outbound
//! simulator headers, and the crate direction — the region depends on the
//! scene, not the other way round — puts the frame out of that file's reach).
//! The region re-exports it, so every caller keeps one implementation.
//!
//! The pin's two spellings of a float's six decimal places are not one
//! function: the headers' `string.Format(inv, "{0:0.000000}", …)` runs this
//! port, and `Util.Encoding.FloatToStringWith6FractionalDigits`
//! (`Encoding.cs` 128-165 — `((double)f).ToString("F6", inv)` with the
//! negative-zero strip) runs the option lists' flag side
//! (`LSLList.GetLSLStringItem`). The probe behind [`format_fixed6`] rounded
//! to 7 significant digits first and the fixtures it was measured against
//! could not tell the two apart; a value with more than 7 significant digits
//! before the decimal point is the open question
//! (`docs/found/Q372.md` records it), and neither spelling is reachable
//! there in a recording.

/// .NET custom format `0.000000` for a `float`.
///
/// A finite value is rounded to 7 significant digits, then to 6 decimal
/// places, half away from zero. Non-finite values use the en-US symbols.
pub fn format_fixed6(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-∞".to_owned()
        } else {
            "∞".to_owned()
        };
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.000000".to_owned()
        } else {
            "0.000000".to_owned()
        };
    }
    let neg = value.is_sign_negative();
    let Some((digits, exponent)) = seven_digits(value.abs()) else {
        return if neg {
            "-0.000000".to_owned()
        } else {
            "0.000000".to_owned()
        };
    };
    place_fixed6(neg, digits, exponent)
}

/// Seven significant digits of a positive finite `f32`, as `{:.6e}` rounds them.
fn seven_digits(abs: f32) -> Option<([u8; 7], i32)> {
    let text = format!("{abs:.6e}");
    let (mantissa, exponent) = text.split_once('e')?;
    let exponent: i32 = exponent.parse().ok()?;
    let bytes = mantissa.as_bytes();
    if bytes.len() != 8 || bytes[1] != b'.' || !bytes[0].is_ascii_digit() {
        return None;
    }
    let mut digits = [0u8; 7];
    digits[0] = bytes[0] - b'0';
    for (slot, byte) in digits[1..].iter_mut().zip(bytes[2..].iter()) {
        if !byte.is_ascii_digit() {
            return None;
        }
        *slot = byte - b'0';
    }
    Some((digits, exponent))
}

fn place_fixed6(neg: bool, digits: [u8; 7], exponent: i32) -> String {
    let (integer, frac) = if exponent >= 6 {
        let mut integer = String::new();
        push_digits(&mut integer, &digits);
        let extra = usize::try_from(exponent - 6).unwrap_or(0);
        for _ in 0..extra {
            integer.push('0');
        }
        (integer, [0u8; 6])
    } else if exponent >= 0 {
        let head = (exponent + 1) as usize;
        let mut integer = String::new();
        push_digits(&mut integer, &digits[..head]);
        let mut frac = [0u8; 6];
        for (slot, digit) in frac.iter_mut().zip(digits[head..].iter()) {
            *slot = *digit;
        }
        (integer, frac)
    } else {
        let lead = usize::try_from(-exponent - 1).unwrap_or(usize::MAX);
        let mut frac = [0u8; 6];
        let mut integer = "0".to_owned();
        if lead < 6 {
            let take = 6 - lead;
            frac[lead..lead + take].copy_from_slice(&digits[..take]);
            if round_away(&digits, take) && bump_frac(&mut frac) {
                integer = "1".to_owned();
            }
        } else if lead == 6 && round_away(&digits, 0) {
            frac[5] = 1;
        }
        (integer, frac)
    };
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&integer);
    out.push('.');
    push_digits(&mut out, &frac);
    out
}

fn push_digits(out: &mut String, digits: &[u8]) {
    for digit in digits {
        out.push(char::from(b'0' + digit));
    }
}

fn round_away(digits: &[u8], at: usize) -> bool {
    digits.get(at).is_some_and(|digit| *digit >= 5)
}

fn bump_frac(frac: &mut [u8; 6]) -> bool {
    for digit in frac.iter_mut().rev() {
        if *digit < 9 {
            *digit += 1;
            return false;
        }
        *digit = 0;
    }
    true
}

/// `string.Format(inv, "({0:0.000000}, {1:0.000000}, {2:0.000000})", …)` —
/// the pin's position and velocity fields, `LSLSystemAPI.cs` 15322-15323.
#[must_use]
pub fn format_vec3(value: [f32; 3]) -> String {
    format!(
        "({}, {}, {})",
        format_fixed6(value[0]),
        format_fixed6(value[1]),
        format_fixed6(value[2])
    )
}

/// The pin's rotation field, `LSLSystemAPI.cs` 15324.
#[must_use]
pub fn format_vec4(value: [f32; 4]) -> String {
    format!(
        "({}, {}, {}, {})",
        format_fixed6(value[0]),
        format_fixed6(value[1]),
        format_fixed6(value[2]),
        format_fixed6(value[3])
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture-verified values the URL row's probe measured
    /// (`crates/ferroan-region/tests/lsl_http_fixtures.rs` reads them from the
    /// recording): the negative zero, the rounding edge and the large value,
    /// plus the two vector spellings.
    #[test]
    fn the_fixed_six_spellings_hold() {
        assert_eq!(format_fixed6(0.0), "0.000000");
        assert_eq!(format_fixed6(-0.0), "-0.000000");
        assert_eq!(format_fixed6(0.1), "0.100000");
        assert_eq!(format_fixed6(16_777_220.0), "16777220.000000");
        assert_eq!(format_fixed6(f32::NAN), "NaN");
        assert_eq!(
            format_vec3([1.0, 2.5, -3.0]),
            "(1.000000, 2.500000, -3.000000)"
        );
        assert_eq!(
            format_vec4([0.0, 0.0, 0.0, 1.0]),
            "(0.000000, 0.000000, 0.000000, 1.000000)"
        );
    }
}
