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
// are in licenses/Halcyon.txt. The row's notice entry records this file's
// ported source.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 13876-13882, 13912-13916, 13930
//     and 13932
//     (osDrawResetTransform at 13876, osDrawRotationTransform at 13878,
//     osDrawScaleTransform at 13880, osDrawTranslationTransform at 13882,
//     osSetFontSize at 13912, osSetFontName at 13914, osSetPenSize at 13916,
//     osSetPenColour at 13930 and osSetPenCap at 13932)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: it keeps the nine bodies' concatenation, their
// trailing-space shapes and the float spellings those sources write, the
// floats through the .NET number rule the tree already probes. Ferroan
// changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! P4.G16.2's (Q523) nine state commands — the four transform calls and the
//! five font, pen-size, pen-colour and pen-cap calls the row adds beside
//! Q432d's three `osSetPenColor` forms, which live in
//! [`super::ossl_pen_color`].
//!
//! The pin's bodies are `LSLSystemAPI.cs` 13876-13882, 13912-13916, 13930
//! and 13932 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Each
//! opens with the bare `OsslCheck()` — the master switch alone
//! (`OsslGate.cs` 115-119), which [`crate::executor::ossl_pure_gate_check`]
//! runs and a denial answers as the pin's throw stop — then builds the
//! answer by string concatenation onto the draw list it is handed:
//!
//! - `osDrawResetTransform` (13876): `drawList + "ResetTransf;"` — no
//!   trailing space, the one transform answer without one.
//! - `osDrawRotationTransform` (13878): `drawList + "RotTransf " + x + ";"`
//!   — the float through its own `ToString()`, .NET's shortest
//!   round-tripping spelling under the harness culture
//!   ([`super::net::float_text`], Q357's probe): `90.0` answers `90`, not
//!   YEngine's `"{0:0.000000}"` fixed six (`OSSL_Api.cs` 1246-1251's
//!   `LSL_Float` formats at `LSL_Types.cs` 3180-3183) and not the pin's
//!   fixed-six LSL rule either — that rule is a different call's
//!   (`ossl_draw.rs`'s polygon elements), and the recording carries a
//!   non-integral case so the two spellings cannot pass alike.
//! - `osDrawScaleTransform` (13880) and `osDrawTranslationTransform`
//!   (13882): the same float rule for the pair, `ScaleTransf x,y;` and
//!   `TransTransf x,y;`, no trailing space, the two sharing one build behind
//!   one gate line as the pin's four sized shapes share theirs.
//! - `osSetFontSize` (13912), `osSetFontName` (13914), `osSetPenSize`
//!   (13916) and `osSetPenColour` (13930): `Keyword value; ` — the value
//!   riding as itself, an integer through C#'s `int.ToString()` and a
//!   string through the transcode the shim hands over, spaces and all, the
//!   pin validating nothing. `osSetPenColour` is the deprecated spelling and
//!   the Phlox body carries no shout for it (unlike YEngine's at
//!   `OSSL_Api.cs` 1452); the recording follows Phlox, and the set's run
//!   fails on any debug-channel line.
//! - `osSetPenCap` (13932): `PenCap direction,type; ` — the two strings
//!   joined by a comma, both riding as themselves.
//!
//! The trailing-space shapes differ per command and the recording pins
//! every one: `ResetTransf;`, `RotTransf 90;`, `ScaleTransf 2,3;` and
//! `TransTransf 4,5;` carry none, while `FontSize 24; `, `FontName Arial; `,
//! `PenSize 3; `, `PenColour Blue; ` and `PenCap both,round; ` carry one.
//!
//! The recording is written by `tools/script-oracle` from the pin's engine
//! (`fixtures/script-oracle/pen-font-transforms.txt`, four sections: the
//! transforms, the font commands, the pen commands with the three
//! `osSetPenColor` forms' own strings, and the row's full chain in the pin's
//! `OsslDrawTests` order), and
//! `crates/ferroan-scripting/tests/pen_font_transforms_replay.rs` replays
//! the sections on the patched engine — the said lines the whole compare —
//! with one gate probe per gate call site these bodies add.

use super::net;
use crate::executor::{Outcome, ossl_pure_gate_check};

/// `osDrawResetTransform` (LSLSystemAPI.cs 13876): the transform reset, the
/// one transform answer carrying no trailing space after its semicolon.
pub(crate) fn os_draw_reset_transform(draw_list: &[u8]) -> Outcome {
    if let Err(text) = ossl_pure_gate_check() {
        return Outcome::Kill(text.into());
    }
    let mut out = draw_list.to_vec();
    out.extend_from_slice(b"ResetTransf;");
    Outcome::Str(out)
}

/// `osDrawRotationTransform` (13878): the rotation's own degree text through
/// the .NET float rule, no trailing space.
pub(crate) fn os_draw_rotation_transform(draw_list: &[u8], x: f32) -> Outcome {
    if let Err(text) = ossl_pure_gate_check() {
        return Outcome::Kill(text.into());
    }
    let mut out = draw_list.to_vec();
    out.extend_from_slice(b"RotTransf ");
    push_float(&mut out, x);
    out.push(b';');
    Outcome::Str(out)
}

/// The scale and translation build (13880, 13882): one keyword, two floats
/// through the .NET rule, a comma between and no trailing space — the two
/// bodies share it behind one gate line, as the pin's four sized shapes
/// share theirs.
fn ossl_two_float_transform(draw_list: &[u8], keyword: &[u8], x: f32, y: f32) -> Outcome {
    if let Err(text) = ossl_pure_gate_check() {
        return Outcome::Kill(text.into());
    }
    let mut out = draw_list.to_vec();
    out.extend_from_slice(keyword);
    out.push(b' ');
    push_float(&mut out, x);
    out.push(b',');
    push_float(&mut out, y);
    out.push(b';');
    Outcome::Str(out)
}

/// `osDrawScaleTransform` (13880).
pub(crate) fn os_draw_scale_transform(draw_list: &[u8], x: f32, y: f32) -> Outcome {
    ossl_two_float_transform(draw_list, b"ScaleTransf", x, y)
}

/// `osDrawTranslationTransform` (13882).
pub(crate) fn os_draw_translation_transform(draw_list: &[u8], x: f32, y: f32) -> Outcome {
    ossl_two_float_transform(draw_list, b"TransTransf", x, y)
}

/// The five state commands' shared build (13912-13916, 13930, 13932):
/// `Keyword value; ` — the value pre-rendered by the caller, the keyword and
/// the trailing space the build's own.
fn ossl_state_command(draw_list: &[u8], keyword: &[u8], value: &[u8]) -> Outcome {
    if let Err(text) = ossl_pure_gate_check() {
        return Outcome::Kill(text.into());
    }
    let mut out = draw_list.to_vec();
    out.extend_from_slice(keyword);
    out.push(b' ');
    out.extend_from_slice(value);
    out.extend_from_slice(b"; ");
    Outcome::Str(out)
}

/// `osSetFontSize` (13912): the integer through C#'s `int.ToString()`, the
/// pin validating nothing.
pub(crate) fn os_set_font_size(draw_list: &[u8], font_size: i32) -> Outcome {
    let value = font_size.to_string();
    ossl_state_command(draw_list, b"FontSize", value.as_bytes())
}

/// `osSetFontName` (13914): the name riding as itself, spaces and all.
pub(crate) fn os_set_font_name(draw_list: &[u8], font_name: &[u8]) -> Outcome {
    ossl_state_command(draw_list, b"FontName", font_name)
}

/// `osSetPenSize` (13916): the integer through C#'s `int.ToString()`.
pub(crate) fn os_set_pen_size(draw_list: &[u8], pen_size: i32) -> Outcome {
    let value = pen_size.to_string();
    ossl_state_command(draw_list, b"PenSize", value.as_bytes())
}

/// `osSetPenColour` (13930): the deprecated spelling, the Phlox body
/// carrying no shout for it.
pub(crate) fn os_set_pen_colour(draw_list: &[u8], colour: &[u8]) -> Outcome {
    ossl_state_command(draw_list, b"PenColour", colour)
}

/// `osSetPenCap` (13932): the two strings joined by a comma.
pub(crate) fn os_set_pen_cap(draw_list: &[u8], direction: &[u8], cap_type: &[u8]) -> Outcome {
    let mut value = Vec::with_capacity(direction.len() + 1 + cap_type.len());
    value.extend_from_slice(direction);
    value.push(b',');
    value.extend_from_slice(cap_type);
    ossl_state_command(draw_list, b"PenCap", &value)
}

/// One float as C#'s `Single.ToString()` answers under the harness culture:
/// the shared .NET rule [`net::float_text`], Q357's probe.
fn push_float(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(net::float_text(value).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reset's own text and the carried draw list (13876): no trailing
    /// space — a body that added one fails the recording's chain case, which
    /// composes the reset with the three transforms the pin's own test
    /// asserts (`OsslDrawTests.cs` 94-97).
    #[test]
    fn the_reset_carries_no_trailing_space() {
        match os_draw_reset_transform(b"") {
            Outcome::Str(text) => assert_eq!(text, b"ResetTransf;"),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_draw_reset_transform(b"base ") {
            Outcome::Str(text) => assert_eq!(text, b"base ResetTransf;"),
            _ => panic!("the answer is not the text this body builds"),
        }
    }

    /// The rotation's float spellings (13878): the integral value the pin's
    /// own test answers (`90`, never `90.000000`), a fraction, a negative,
    /// the scientific switch at exponent nine and the narrowed infinity —
    /// the four arms [`net::float_text`] answers, each through this body's
    /// concatenation.
    #[test]
    fn the_rotation_spells_its_float_as_the_pin_does() {
        for (x, want) in [
            (90.0f32, "RotTransf 90;"),
            (2.5, "RotTransf 2.5;"),
            (-1.25, "RotTransf -1.25;"),
            (1e9, "RotTransf 1E+09;"),
            // The narrowed infinity the shim's `narrow_to_float` answers for
            // a double past the float range. The recording cannot carry the
            // narrowing itself: the pin's compiler refuses a `1e300` literal
            // with "Undefined references: Infinity" (docs/found/Q523.md), so
            // the line is held here and by pen_color_replay.rs's measured
            // Convert.ToSingle probe instead.
            (f32::INFINITY, "RotTransf \u{221e};"),
            (-0.0, "RotTransf -0;"),
        ] {
            match os_draw_rotation_transform(b"", x) {
                Outcome::Str(text) => assert_eq!(
                    text,
                    want.as_bytes(),
                    "the float {x} did not build the pin's text"
                ),
                _ => panic!("the answer is not the text this body builds"),
            }
        }
        match os_draw_rotation_transform(b"r ", 45.0) {
            Outcome::Str(text) => assert_eq!(text, b"r RotTransf 45;"),
            _ => panic!("the answer is not the text this body builds"),
        }
    }

    /// The two-float builds (13880, 13882): the keyword each, the comma
    /// between, no trailing space — the pin's own chain values (`ScaleTransf
    /// 2,3;TransTransf 4,5;`) among them.
    #[test]
    fn the_two_float_transforms_build_their_keywords() {
        match os_draw_scale_transform(b"s ", 2.0, 3.0) {
            Outcome::Str(text) => assert_eq!(text, b"s ScaleTransf 2,3;"),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_draw_scale_transform(b"", 0.5, 1.25) {
            Outcome::Str(text) => assert_eq!(text, b"ScaleTransf 0.5,1.25;"),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_draw_translation_transform(b"t ", 4.0, 5.0) {
            Outcome::Str(text) => assert_eq!(text, b"t TransTransf 4,5;"),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_draw_translation_transform(b"", -2.5, 7.0) {
            Outcome::Str(text) => assert_eq!(text, b"TransTransf -2.5,7;"),
            _ => panic!("the answer is not the text this body builds"),
        }
    }

    /// The five state commands' texts and trailing spaces (13912-13916,
    /// 13930, 13932): the integer through C#'s `int.ToString()` at the
    /// range's ends, the strings riding as themselves, the cap's comma.
    #[test]
    fn the_state_commands_build_their_texts() {
        match os_set_font_size(b"f ", 24) {
            Outcome::Str(text) => assert_eq!(text, b"f FontSize 24; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_font_size(b"", -1) {
            Outcome::Str(text) => assert_eq!(text, b"FontSize -1; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_font_size(b"", i32::MAX) {
            Outcome::Str(text) => assert_eq!(text, b"FontSize 2147483647; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_font_name(b"n ", b"Arial") {
            Outcome::Str(text) => assert_eq!(text, b"n FontName Arial; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_font_name(b"", b"My Font") {
            Outcome::Str(text) => assert_eq!(text, b"FontName My Font; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_pen_size(b"p ", 3) {
            Outcome::Str(text) => assert_eq!(text, b"p PenSize 3; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_pen_size(b"", i32::MIN) {
            Outcome::Str(text) => assert_eq!(text, b"PenSize -2147483648; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_pen_colour(b"k ", b"Blue") {
            Outcome::Str(text) => assert_eq!(text, b"k PenColour Blue; "),
            _ => panic!("the answer is not the text this body builds"),
        }
        match os_set_pen_cap(b"b ", b"both", b"round") {
            Outcome::Str(text) => assert_eq!(text, b"b PenCap both,round; "),
            _ => panic!("the answer is not the text this body builds"),
        }
    }
}
