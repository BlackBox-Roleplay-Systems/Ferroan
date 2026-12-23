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
// Cite LSLSystemAPI.cs 1-7 and the 2015 notice at 9-37; the full Halcyon terms
// are in licenses/Halcyon.txt. NOTICE.md records this file's two trees: the
// Halcyon BSD-3-Clause grant above and the OpenMetaverse BSD-3-Clause notice
// below, licenses/OpenMetaverse-BSD-3-Clause.txt for the latter.
//
// Copyright (c) 2006-2016, openmetaverse.co
// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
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
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite UtilsConversions.cs 2-5 and the notice at 7-26; the full OpenMetaverse
// terms are in licenses/OpenMetaverse-BSD-3-Clause.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 13918-13928
//     (osSetPenColor's colour-name form at 13918, the vector form at 13920
//     and the alpha form at 13923-13928)
//   OpenMetaverse.Types/UtilsConversions.cs 2750-2758 (FloatZeroOneToByte —
//     the build Tranquillity ships as NuGet UtopiaSkye.OpenMetaverse 1.2.9)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// This file was changed: it keeps the three bodies' concatenation, the clamp
// pair and the byte cast those sources write. Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q432d's worked example for need 3 — the three `osSetPenColor` forms of
//! P4.G16.2 (Q523): the colour-name form, the vector form and the vector
//! plus alpha form, and with them the pure path's first float and vector
//! arguments.
//!
//! The pin's bodies are `LSLSystemAPI.cs` 13918-13928 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Every form opens with the
//! bare `OsslCheck()` — the master switch alone (`OsslGate.cs` 115-119),
//! which [`crate::executor::ossl_pure_gate_check`] runs and a denial
//! answers as the pin's throw stop — and the vector form carries no check
//! of its own: it delegates to the alpha form with `1.0f`, so the gate
//! runs once, in the body the delegation lands on.
//!
//! - The colour-name form (13918): `drawList + "PenColor " + color + "; "`.
//!   The pin validates nothing — the colour rides as itself, a name or a
//!   hex string alike, and so does this body.
//! - The vector form (13920): the alpha-1.0 twin, `PenColor FF` + the
//!   colour's own bytes when the colour is `<1, 0, 0>`.
//! - The alpha form (13923-13928): the four components — alpha, then the
//!   colour's X, Y and Z — each through `Utils.FloatZeroOneToByte`, and
//!   each byte through `ToString("X2")`: uppercase hex, two digits, the
//!   alpha first, then `"; "`.
//!
//! `FloatZeroOneToByte` is the OpenMetaverse build Tranquillity ships (the
//! NuGet `UtopiaSkye.OpenMetaverse` 1.2.9; the `libopenmetaverse` checkout
//! [REFERENCES.md](../../../../docs/REFERENCES.md) pins carries it at
//! `OpenMetaverse.Types/UtilsConversions.cs` 2750-2758): `val <= 0` answers
//! 0, `val >= 1.0f` answers 255, and otherwise the byte cast of `255 * val`
//! — a float product truncated toward zero, so `0.5` answers `7F` and
//! `0.3` the `4C` of 76.5, while a NaN — which satisfies neither
//! comparison — reaches the byte cast, which answers 0 on both runtimes.
//! The recording (`fixtures/script-oracle/pen-color.txt`) pins the
//! truncation and the two clamps.
//!
//! The recording is written by `tools/script-oracle` from the pin's engine,
//! and `crates/ferroan-scripting/tests/pen_color_replay.rs` replays the
//! section's script on the patched engine — the said lines the whole
//! compare, every form's own return value spoken beside its name.

use crate::executor::{Outcome, ossl_pure_gate_check};

/// `osSetPenColor`'s colour-name form (LSLSystemAPI.cs 13918): the colour
/// rides as itself, the pin's body validating nothing.
pub(crate) fn os_set_pen_color_name(draw_list: &[u8], color: &[u8]) -> Outcome {
    if let Err(text) = ossl_pure_gate_check() {
        return Outcome::Kill(text.into());
    }
    let mut out = draw_list.to_vec();
    out.extend_from_slice(b"PenColor ");
    out.extend_from_slice(color);
    out.extend_from_slice(b"; ");
    Outcome::Str(out)
}

/// `osSetPenColor`'s vector form (13920): the alpha-1.0 twin. The pin's
/// body delegates, so the gate runs once, inside the twin below.
pub(crate) fn os_set_pen_color_vector(draw_list: &[u8], color: [f32; 3]) -> Outcome {
    os_set_pen_color_alpha(draw_list, color, 1.0)
}

/// `osSetPenColor`'s alpha form (13923-13928): the four components through
/// [`float_zero_one_to_byte`], alpha first, each byte in uppercase hex.
pub(crate) fn os_set_pen_color_alpha(draw_list: &[u8], color: [f32; 3], alpha: f32) -> Outcome {
    if let Err(text) = ossl_pure_gate_check() {
        return Outcome::Kill(text.into());
    }
    let mut out = draw_list.to_vec();
    out.extend_from_slice(b"PenColor ");
    push_hex_byte(&mut out, float_zero_one_to_byte(alpha));
    push_hex_byte(&mut out, float_zero_one_to_byte(color[0]));
    push_hex_byte(&mut out, float_zero_one_to_byte(color[1]));
    push_hex_byte(&mut out, float_zero_one_to_byte(color[2]));
    out.extend_from_slice(b"; ");
    Outcome::Str(out)
}

/// `Utils.FloatZeroOneToByte` (`UtilsConversions.cs` 2750-2758): the clamp
/// pair, then the byte cast of the float product. The cast truncates toward
/// zero on both runtimes, and a NaN — which satisfies neither comparison —
/// reaches the cast and answers its 0 on both, so no arm of its own is
/// needed.
fn float_zero_one_to_byte(value: f32) -> u8 {
    if value <= 0.0 {
        return 0;
    }
    if value >= 1.0 {
        return 255;
    }
    (255.0 * value) as u8
}

/// One component's `ToString("X2")`: uppercase hex, two digits,
/// zero-padded.
fn push_hex_byte(out: &mut Vec<u8>, value: u8) {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    out.push(DIGITS[usize::from(value >> 4)]);
    out.push(DIGITS[usize::from(value & 0xf)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour-name form carries the colour as itself and the draw list
    /// through (13918). What this test holds is the body's own shape and not
    /// the engine's: the pin's body is the one expression
    /// `drawList + "PenColor " + color + "; "`, with no arm that reads the
    /// colour, so a name and a hex string answer alike there and here, and the
    /// engine's own witness for the form is the recording's `name` case, whose
    /// colour is a name — no recorded case carries a hex or an unknown colour.
    /// The second case below is what a body that validated or translated the
    /// string fails; neither holds a colour the pin refuses, because the pin
    /// refuses none.
    #[test]
    fn the_name_form_carries_the_colour_as_itself() {
        match os_set_pen_color_name(b"base ", b"Red") {
            Outcome::Str(text) => assert_eq!(text, b"base PenColor Red; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_pen_color_name(b"", b"FFFF0000") {
            Outcome::Str(text) => assert_eq!(text, b"PenColor FFFF0000; "),
            _ => panic!("the answer is not the text this body builds"),
        }
    }

    /// The vector form is the alpha-1.0 twin: the pin's own test answers
    /// `PenColor FFFF0000; ` for `<1, 0, 0>` (OverloadByTypeTests).
    #[test]
    fn the_vector_form_delegates_with_alpha_one() {
        match os_set_pen_color_vector(b"v ", [1.0, 0.0, 0.0]) {
            Outcome::Str(text) => assert_eq!(text, b"v PenColor FFFF0000; "),
            _ => panic!("the answer is not the text this body builds"),
        }
    }

    /// The alpha form's bytes: alpha first, each component truncated, the
    /// clamps at both ends. The `0.3`/`0.7` pair pins the float product's
    /// truncation — 76.5 and 178.5 answer `4C` and `B2` — and the huge and
    /// negative components pin the clamps.
    #[test]
    fn the_alpha_form_truncates_and_clamps() {
        match os_set_pen_color_alpha(b"a ", [0.5, 0.25, 0.0], 0.5) {
            Outcome::Str(text) => assert_eq!(text, b"a PenColor 7F7F3F00; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_pen_color_alpha(b"t ", [0.3, 0.7, 1.0], 1.0) {
            Outcome::Str(text) => assert_eq!(text, b"t PenColor FF4CB2FF; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_pen_color_alpha(b"", [-0.5, 0.0, 0.0], -0.2) {
            Outcome::Str(text) => assert_eq!(text, b"PenColor 00000000; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_pen_color_alpha(b"", [2.0, 1.0, 0.0], 1.5) {
            Outcome::Str(text) => assert_eq!(text, b"PenColor FFFFFF00; "),
            _ => panic!("the answer is not the text this body builds"),
        }
    }

    /// The NaN's byte: neither comparison catches it, so the cast answers
    /// 0 on both runtimes — the host probe and the saturating cast agree.
    #[test]
    fn the_nan_component_answers_the_casts_zero() {
        match os_set_pen_color_alpha(b"", [f32::NAN, 0.0, 0.0], f32::NAN) {
            Outcome::Str(text) => assert_eq!(text, b"PenColor 00000000; "),
            _ => panic!("the answer is not the text this body builds"),
        }
    }

    /// The clamp's own edges: zero stays zero, the exact steps truncate to
    /// their bytes — `1/128`'s product 1.9921875 to 01 — and the largest
    /// float below 1 truncates to FE, its product rounding to the float
    /// just under 255 and never to 255 itself.
    #[test]
    fn the_byte_rule_holds_its_edges() {
        assert_eq!(float_zero_one_to_byte(0.0), 0x00);
        assert_eq!(float_zero_one_to_byte(-0.0), 0x00);
        assert_eq!(float_zero_one_to_byte(1.0 / 128.0), 0x01);
        assert_eq!(float_zero_one_to_byte(0.5), 0x7F);
        assert_eq!(float_zero_one_to_byte(f32::from_bits(0x3F7F_FFFF)), 0xFE);
        assert_eq!(float_zero_one_to_byte(1.0), 0xFF);
        let mut out = Vec::new();
        push_hex_byte(&mut out, 0x0a);
        push_hex_byte(&mut out, 0xff);
        assert_eq!(out, b"0AFF");
    }
}
