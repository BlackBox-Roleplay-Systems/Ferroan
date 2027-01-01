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
//   Source/OpenSim.Region.CoreModules/Scripting/VectorRender/VectorRenderModule.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The string size `GetDrawStringSize` measures.
//!
//! `VectorRenderModule.GetDrawStringSize` (158–175 at Pin10
//! `7dbaf74dd6`) measures a text the way the `Text` command draws it: the
//! widest line's advance, and each line after the first one line spacing
//! lower, both truncated with .NET's `(int)` cast. [`string_size`] is that
//! measurement, and [`text_lines`] is its [`TextLines`] (182–185): a line
//! feed starts a new line and a carriage return does not.
//!
//! The pin measures through SkiaSharp, and three of Skia's answers are not
//! Rust's defaults; each is recorded in
//! [fixtures/vector-render/reuse.json](../../../../fixtures/vector-render/reuse.json)
//! by `tools/dynamic-texture-reuse-oracle`, which measures every case twice — once
//! through the pin's own method and once over the committed font file — and
//! refuses to record when the two disagree:
//!
//! * **The metrics are hhea-derived.** `SKFont.Metrics.Ascent` is negative
//!   and `Descent` positive, and at size 14 on DejaVu Sans they answer
//!   −12.995117 and 3.3017578: the `hhea` ascender 1901 and descender −483
//!   over the 2048 units per em. The `OS/2` typo values this font's
//!   `USE_TYPO_METRICS` bit selects in the parser `ab_glyph` carries would
//!   answer a 14.0 line spacing against the 16.296875 the pin measures — past
//!   the row's 2-pixel budget — so [`TextFont`] reads the `hhea` table through
//!   the parser family `ab_glyph` itself carries. DejaVu Sans's
//!   `usWinAscent`/`usWinDescent` are the same 1901/483, so the recording
//!   cannot tell hhea from the Windows metrics, and this side names hhea.
//!   `SKFont.Spacing` is `Descent − Ascent` exactly, at every recorded size.
//! * **The advances are hinted: two roundings up to size 256, the linear
//!   advance past it.**
//!   `SKFont.MeasureText` at the default hinting answers the sum of per-glyph
//!   grid-fitted advances, which are integers: "Hello" at 14 answers 37 where
//!   the unhinted sum is 35.48535. On the FreeType path a hinted glyph's
//!   advance is the 26.6 value `FT_MulFix` rounds and then Skia's rounding of
//!   that value to a whole pixel; [`hinted_advance`] does both steps, rounding
//!   a half upward at each. The first step is the one a single rounding of
//!   the scaled advance misses: it quantises to a 64th of a pixel before the
//!   pixel rounding, so an advance landing within a 128th below a half pixel
//!   is lifted onto the half and then up. `c` at 10 scales to 5.498046875,
//!   whose 26.6 value is 351.875, which rounds to 352 — exactly 5.5 pixels —
//!   and answers 6, where rounding 5.498046875 once answers 5. Four `c`s at
//!   10 are therefore 24 pixels and not 20, and the four pixels are past the
//!   row's 2-pixel budget; the misses add, so a rule that is a pixel short per
//!   glyph is not a rule that is a pixel short per string. The rule holds to
//!   [`HINTED_MAX_SIZE`] and not past it: the pin takes an `int fontSize` with
//!   no clamp, and the recording's `beyond` section measures that from 257 up
//!   Skia's hinted `MeasureText` answers the unhinted linear advance — eight
//!   `W`s at 300 answer 2373, not the 2376 a rounded 297 each gives — so past
//!   the threshold [`hinted_advance`] rounds nothing and the `(int)` cast
//!   applies to the summed line. The recording's `per_glyph` section measures
//!   every glyph the recorded texts name at all ten sizes the cases use, and
//!   [`string_size`] answers each one exactly.
//! * **No kerning pair carries any.** The recording's `kerning` section holds
//!   the scan: every ordered pair of the 52 letters of DejaVu Sans measured
//!   unhinted at 14, and none whose pair advance differs from the sum of its
//!   halves, so the sum needs no kerning term.
//!
//! The two sizes .NET and Skia make pathological are reproduced as measured:
//! a size at or below zero measures as zero wide and takes its metrics from
//! size 1 (the recording holds −5 and 0 answering x=0, y=1 for one line), and
//! both casts saturate the way .NET 10's do — Rust's `as` conversion is that
//! conversion (NaN to 0, out of range to the far bound), which the recording's
//! size-2000000000 case (x and y both 2147483647) pins.
//!
//! The width is the max over the lines of the summed hinted advances, the
//! height `Descent − Ascent + (lines − 1) × Spacing`, and both the truncated
//! integers the pin's `(int)` casts answer, as integer-valued `f64`s like the
//! pin's `out double` parameters.

use super::font::{FontError, load_font};
use ab_glyph::{Font, FontArc};

/// The font a [`string_size`] measures with: the rasteriser's typeface and
/// the two `hhea` numbers Skia's metrics are built from.
#[derive(Clone, Debug)]
pub struct TextFont {
    font: FontArc,
    hhea_ascender: i16,
    hhea_descender: i16,
    units_per_em: f32,
}

/// Load the font [`string_size`] measures with, from the one file both sides
/// name — the committed DejaVu Sans the recording hashes, as
/// [`load_font`](super::font::load_font) loads it for the rasteriser.
///
/// # Errors
///
/// [`FontError::Invalid`] when the bytes are not a font the parsers read, when
/// they carry no `hhea` table (Skia's metrics are hhea-derived and a font
/// without one is not the font this measures), or when the `head` table names
/// no positive units-per-em to scale by.
pub fn load_text_font(bytes: &[u8]) -> Result<TextFont, FontError> {
    let font = load_font(bytes)?;
    // ttf-parser's `Face::parse` reads the face and requires the `head`,
    // `hhea` and `maxp` tables (ttf-parser 0.25.1 lib.rs:1088–1092), so a font
    // without an `hhea` errors here instead of at the field read below. The
    // borrowed `Face` owns nothing; `owned_ttf_parser`'s re-export of
    // `ttf_parser::*` is what makes it reachable without a new dependency.
    //
    // No input reaches the three refusals below, which is read off the parsers
    // and not argued, so no test drives them; the reason therefore names the
    // parse and carries the parser's own error, and not a table this code did
    // not check:
    //
    // * `load_font` above has parsed these same bytes with the same crate:
    //   ab_glyph 0.2.33's `FontVec::try_from_vec_and_index` calls
    //   `owned_ttf_parser::OwnedFace::from_vec` (its ttfp.rs:140–143), so a
    //   font that reaches this line parsed. Garbage and truncation fail at
    //   `load_font`, which
    //   `font::tests::bytes_that_are_not_a_font_are_refused` drives.
    // * `Font::units_per_em` never answers `None`: ab_glyph answers
    //   `Some(self.0.as_face_ref().units_per_em().into())` (ttfp.rs:186–188)
    //   over the u16 the parser holds (ttf-parser 0.25.1 lib.rs:1680).
    // * That u16 is validated into `16..=16384` while parsing (ttf-parser
    //   0.25.1 tables/head.rs:45 and 57), so the `f32` is finite and at least
    //   16, and a font naming zero units per em is refused at `load_font` and
    //   not by the guard.
    let face = owned_ttf_parser::Face::parse(bytes, 0).map_err(|error| FontError::Invalid {
        reason: format!("the face does not parse, so its hhea metrics cannot be read: {error}"),
    })?;
    let units_per_em = font.units_per_em().ok_or_else(|| FontError::Invalid {
        reason: "the font names no units per em".to_string(),
    })?;
    if !units_per_em.is_finite() || units_per_em <= 0.0 {
        return Err(FontError::Invalid {
            reason: format!("the font names {units_per_em} units per em"),
        });
    }
    Ok(TextFont {
        font,
        hhea_ascender: face.tables().hhea.ascender,
        hhea_descender: face.tables().hhea.descender,
        units_per_em,
    })
}

impl TextFont {
    /// The three hhea-derived numbers [`string_size`] builds its height from,
    /// at `size`: Skia's Ascent, Descent and Spacing — Ascent negative and
    /// Descent positive as Skia answers them, Spacing `Descent − Ascent`
    /// exactly, and at a size at or below zero the size-1 values, as the
    /// recording holds. Each is `(hhea value) × size / units_per_em`, which
    /// is exact in `f32` for every integer size this font's table reaches
    /// (the recording's 1, 14, 24, 32 and 48 all land on representable
    /// values), and linear in the size at every size.
    #[must_use]
    pub fn line_metrics(&self, size: f32) -> (f32, f32, f32) {
        let metric_size = if size <= 0.0 { 1.0f32 } else { size };
        let ascent = -((self.hhea_ascender as f32) * metric_size / self.units_per_em);
        let descent = -((self.hhea_descender as f32) * metric_size / self.units_per_em);
        let spacing = descent - ascent;
        (ascent, descent, spacing)
    }
}

/// The largest integral font size at which the pin's hinted advance is the
/// two-step rounding below. `VectorRenderModule.cs:158` takes an `int
/// fontSize` with no clamp, and the recording's `beyond` section measures
/// that SkiaSharp's hinted `MeasureText` stops grid-fitting past it: from 257
/// up the hinted answer is the unhinted linear advance, so the only rounding
/// past the threshold is the pin's `(int)` cast on the summed line (172),
/// which [`string_size`] applies and not a per-glyph one. The review of 15
/// December 2026 found the two-step rule stated for every integral size;
/// these are the sizes that corrected it.
pub(crate) const HINTED_MAX_SIZE: f32 = 256.0;

/// The pin's hinted advance for one glyph: the two-step rounding at or below
/// [`HINTED_MAX_SIZE`], and the unhinted linear advance past it.
///
/// Skia's hinted `MeasureText` at or below the threshold sums per-glyph
/// grid-fitted advances, and on the FreeType path a hinted glyph's advance is
/// the 26.6 value `FT_MulFix` rounds
/// and then Skia's rounding of that value to a whole pixel. Both steps round a
/// half upward, which is also half away from zero here, because nothing
/// negative reaches them: the advance is the font's `hmtx` `advanceWidth`, a
/// `uint16` the OpenType spec defines and `ttf-parser` types `u16` —
/// `Face::glyph_hor_advance` answers `Option<u16>` with or without its
/// `variable-fonts` feature — which `ab_glyph` converts with
/// `unwrap_or_default`, so it answers `0.0` through `65535.0` and is never
/// negative and never NaN; the size is positive by [`string_size`]'s guard; and
/// `units_per_em` is checked positive in [`load_text_font`]. The measurement
/// behind the rule is over that whole domain rather than a positive subset of
/// it:
///
/// ```text
/// fixed  = round_half_up(advance × size × 64 / units_per_em)
/// pixels = round_half_up(fixed / 64)
/// ```
///
/// The first step is the one a single rounding of the scaled advance misses:
/// quantising to a 64th of a pixel first lifts an advance that lands within a
/// 128th below a half pixel onto the half, which the second step then rounds
/// up. `c` at 10 scales to 5.498046875, whose 26.6 value is 351.875, which
/// rounds to 352 — exactly 5.5 pixels — and answers 6, where 5.498046875
/// rounded once answers 5.
///
/// The two steps are exact in `f64` for every integral size at or below
/// [`HINTED_MAX_SIZE`] whose `advance × size × 64` is representable, which is
/// every size the pin's `fontSize` parameter at `VectorRenderModule.cs:158` —
/// an `int` — carries up to there for an advance this font's `hmtx` table
/// holds. A scaled value landing exactly on a half is then representable too
/// and rounds up rather than to even, and one merely near a half is at least
/// `1 / (2 × units_per_em)` away from it, a gap no rounding of the division
/// crosses.
///
/// Past the threshold there is no rounding to do, and doing it anyway is what
/// the review measured: the per-glyph gap stays under a pixel but the gaps
/// add, so eight `W`s at 300 answer 2373 from the linear sum against 2376 from
/// a rounded 297 each, and sixteen at 512 answer 8100 against 8096 — three and
/// four pixels past the row's budget. The recording's `beyond` section holds
/// the per-glyph columns either side of it, hinted equal to unhinted at 257,
/// 300 and 512, so this returns the scaled advance itself and leaves the
/// truncation to [`string_size`]'s `(int)` cast on the summed line, which is
/// where the pin applies it (172).
///
/// A fractional size is outside the pin's domain and outside the recording,
/// and measured, Skia's hinted advance there does not follow these two
/// roundings; the threshold comparison is this code's, and a fractional size
/// above it takes the linear branch. A size at or below zero, and a
/// non-finite one, never reach this: [`string_size`] measures zero wide for
/// both.
fn hinted_advance(advance: f32, size: f32, units_per_em: f32) -> f64 {
    if size > HINTED_MAX_SIZE {
        // Past the threshold the pin's hinted measurement is the unhinted
        // linear advance: no 26.6 step, no pixel step, and the pin's `(int)`
        // cast applies to the summed line in `string_size`, as at 172.
        return f64::from(advance) * f64::from(size) / f64::from(units_per_em);
    }
    let scaled = f64::from(advance) * f64::from(size) * 64.0 / f64::from(units_per_em);
    let fixed = (scaled + 0.5).floor();
    (fixed / 64.0 + 0.5).floor()
}

/// `GetDrawStringSize` (158–175): `(x, y)`, the widest line's advance and the
/// block height, each the truncated integer the pin's `(int)` casts answer.
///
/// `size` is the pixel size the pin's `int fontSize` parameter becomes; a size
/// at or below zero measures as zero wide and takes its metrics from size 1,
/// as the recording holds. The text is [`text_lines`]' split first, and the
/// width is the max over the lines of the summed per-glyph hinted advances —
/// the module doc carries what the recording pins about each of those three
/// rules.
///
/// The text is the script string `osGetDrawStringSize` carries (`OSSL_Api.cs`
/// 1474–1486) once the wiring row Q524 (P4.G16.3) binds the function; this row
/// binds no OSSL function and no script string reaches it yet. What this
/// function allocates from that string is the line list and nothing more —
/// borrowed slices in the common case, and the normalised copy [`text_lines`]
/// documents when the text carries `\r\n`, which is the pin's own
/// normalisation (`VectorRenderModule.cs` 181–184, where `TextLines` copies
/// the text into a `string[]` at every call) — so the byte bound on the
/// argument is the caller's, and Q524 owns it, named in the
/// `modules.dynamic-texture-cache-entries` row of docs/LIMITS.md the same way
/// the draw-list bound is delegated there.
pub fn string_size(font: &TextFont, text: &str, size: f32) -> (f64, f64) {
    let lines = text_lines(text);
    let line_count = lines.len() as f32;

    // The width: Skia's hinted per-glyph advances, [`hinted_advance`]' two
    // roundings of the scaled advance up to [`HINTED_MAX_SIZE`] and the linear
    // advance past it, summed per line and truncated here the way the pin's
    // `(int)` cast truncates the widest line's measured width (172). The test
    // is `size > 0.0` rather than `!(size <= 0.0)` so a non-finite size takes
    // this same zero-width path instead of reaching the sum; the recording's
    // negative-size and zero-size cases answer zero wide.
    let width = if size > 0.0 {
        let mut widest = 0.0f64;
        for line in &lines {
            let mut sum = 0.0f64;
            for ch in line.chars() {
                let advance = font.font.h_advance_unscaled(font.font.glyph_id(ch));
                sum += hinted_advance(advance, size, font.units_per_em);
            }
            widest = widest.max(sum);
        }
        widest
    } else {
        0.0f64
    };

    // The metrics: [`TextFont::line_metrics`], hhea-derived and linear in the
    // size, with the at-or-below-zero clamp inside.
    let (_ascent, descent, spacing) = font.line_metrics(size);

    // 173: `(int)(Descent - Ascent + (lines.Length - 1) * Spacing)`, and 172's
    // `(int)width`. The casts saturate the way .NET 10's do, which is Rust's
    // `as`; the huge-size case (2147483647 on both) is in the recording.
    let height = (descent - _ascent) + (line_count - 1.0) * spacing;
    (width as i32 as f64, height as i32 as f64)
}

/// [`TextLines`] (182–185): `text.Replace("\r\n", "\n").Split('\n')` — a line
/// feed starts a new line and a carriage return does not, so a lone `\r` stays
/// inside its line and a trailing line feed ends the block with an empty one.
/// The normalized copy is borrowed only when the text holds no `\r\n`, the
/// common case; a text with one owns its normalized lines.
fn text_lines(text: &str) -> Vec<std::borrow::Cow<'_, str>> {
    if text.contains("\r\n") {
        text.replace("\r\n", "\n")
            .split('\n')
            .map(str::to_string)
            .map(std::borrow::Cow::Owned)
            .collect()
    } else {
        text.split('\n').map(std::borrow::Cow::Borrowed).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed font file the recording names, read the way
    /// `font::tests::committed_font` reads it, so this measures the one file
    /// both sides name rather than a copy.
    fn committed_font_bytes() -> Vec<u8> {
        let recording: serde_json::Value =
            serde_json::from_str(include_str!("../../../../fixtures/vector-render/draw.json"))
                .expect("draw.json parses");
        let path = recording["font"]["path"]
            .as_str()
            .expect("the recording names a font file");
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/vector-render")
                .join(path),
        )
        .expect("the committed font file reads")
    }

    fn committed_font() -> TextFont {
        load_text_font(&committed_font_bytes()).expect("the committed font loads as a text font")
    }

    #[test]
    fn bytes_that_are_not_a_font_are_refused_at_this_boundary() {
        // The refusal this drives is `load_font`'s, reached through this
        // function. The parse arm and the two units-per-em arms cannot be
        // driven: no input reaches them, which the comment on `load_text_font`
        // reads off ab_glyph and ttf-parser. What the test holds is the
        // contract this function's own `# Errors` section states - a body that
        // is not a font is answered with `FontError::Invalid` and not unwrapped
        // - which the font module's test cannot see, because it calls
        // `load_font` directly and so is blind to a refusal turned into a
        // panic here.
        let whole = committed_font_bytes();
        let cases: [(&str, Vec<u8>); 3] = [
            ("not a font", b"not a font".to_vec()),
            ("empty", Vec::new()),
            ("truncated to half", whole[..whole.len() / 2].to_vec()),
        ];
        for (name, bytes) in cases {
            let error = load_text_font(&bytes).expect_err(&format!("{name} is not a font"));
            assert!(
                matches!(error, FontError::Invalid { .. }),
                "{name} was refused with {error:?}, not FontError::Invalid"
            );
        }
    }

    #[test]
    fn the_line_split_is_the_pins() {
        // TextLines 182-185: \r\n is one separator, a lone \r is not a
        // separator at all, and a trailing \n ends with an empty line.
        assert_eq!(text_lines("a\r\nb"), vec!["a", "b"]);
        assert_eq!(text_lines("a\rb"), vec!["a\rb"]);
        assert_eq!(text_lines("ab\n"), vec!["ab", ""]);
        assert_eq!(text_lines("\na"), vec!["", "a"]);
        assert_eq!(text_lines("a\n\nb"), vec!["a", "", "b"]);
        assert_eq!(text_lines(""), vec![""]);
        assert_eq!(text_lines("Hello"), vec!["Hello"]);
    }

    #[test]
    fn the_metrics_are_hhea_derived_and_linear() {
        let font = committed_font();
        // The recording's metrics at 14: Ascent −12.9951171875 and Descent
        // 3.3017578125 are the hhea 1901/−483 over 2048 units at 14 pixels,
        // and the typo values (1556/−492, what ab_glyph's Font trait would
        // answer) are not — the difference is over the row's budget.
        assert_eq!(font.hhea_ascender, 1901);
        assert_eq!(font.hhea_descender, -483);
        assert_eq!(font.units_per_em, 2048.0);
        let spacing_at_14 = ((483.0f32 * 14.0 / 2048.0) + (1901.0f32 * 14.0 / 2048.0)) as f64;
        assert!((spacing_at_14 - 16.296875).abs() < 1e-9, "{spacing_at_14}");
    }

    #[test]
    fn the_hinted_advance_is_two_roundings_and_not_one() {
        // The rule's own arithmetic, on the seven glyphs the recording's
        // repeated-glyph runs name. Each scaled advance lands within a 64th of
        // a pixel below a half pixel, so the 26.6 step lifts it onto the half
        // and the pixel step rounds it up; rounding the scaled advance once
        // answers a pixel less, and the runs' four glyphs each carry that one
        // pixel into the sum.
        //
        // `c` at 10: 1126 × 10 / 2048 = 5.498046875, × 64 = 351.875 → 352,
        // 352 / 64 = 5.5 → 6. One rounding of 5.498046875 answers 5.
        assert_eq!(hinted_advance(1126.0, 10.0, 2048.0), 6.0);
        // `U` at 28: 1499 × 28 / 2048 = 20.494140625, × 64 = 1311.625 → 1312,
        // 1312 / 64 = 20.5 → 21.
        assert_eq!(hinted_advance(1499.0, 28.0, 2048.0), 21.0);
        // `?` at 16: 1087 × 16 / 2048 = 8.4921875 → 543.5, itself a tie the
        // 26.6 step resolves up to 544 → 8.5 → 9.
        assert_eq!(hinted_advance(1087.0, 16.0, 2048.0), 9.0);
        // `-` at 18: 739 × 18 / 2048 = 6.4951171875 → 415.6875 → 416 → 6.5 → 7.
        assert_eq!(hinted_advance(739.0, 18.0, 2048.0), 7.0);
        // `'` at 20: 563 × 20 / 2048 = 5.498046875 → 351.875 → 352 → 5.5 → 6.
        assert_eq!(hinted_advance(563.0, 20.0, 2048.0), 6.0);
        // `E` at 72: 1294 × 72 / 2048 = 45.4921875 → 2911.5 → 2912 → 45.5 → 46.
        assert_eq!(hinted_advance(1294.0, 72.0, 2048.0), 46.0);
        // Where the two roundings agree the rule is the ordinary one: `A` at
        // 14 is 9.5771484375 → 612.9375 → 613 → 9.578125 → 10.
        assert_eq!(hinted_advance(1401.0, 14.0, 2048.0), 10.0);
        // The second step rounds a half upward, not half to even: `*` at
        // 1 is 0.5 → 32 → 0.5 → 1, where rounding 0.5 to even answers 0.
        assert_eq!(hinted_advance(1024.0, 1.0, 2048.0), 1.0);
        // And it is neither a ceiling nor a floor. `O` at 14 is 11.01953125,
        // whose ceiling is 12 and whose two-step answer is 11; `H` at 14 is
        // 10.52734375, whose floor is 10 and whose two-step answer is 11.
        assert_eq!(hinted_advance(1612.0, 14.0, 2048.0), 11.0);
        assert_eq!(hinted_advance(1540.0, 14.0, 2048.0), 11.0);
    }

    #[test]
    fn the_advance_past_the_threshold_is_the_linear_one() {
        // The rule holds to [`HINTED_MAX_SIZE`] and not past it. `W`'s 2025-unit
        // advance is the glyph the review's wide rows are built from, and these
        // three sizes are the two sides of the threshold and a size further out:
        // a threshold that moved either way, or a linear branch that were
        // dropped, fails here on the same glyph.
        // 256 is the threshold itself and still rounds: 253.125 scales to the
        // 26.6 value 16200, which is exactly 253.125 pixels and rounds to 253.
        assert_eq!(hinted_advance(2025.0, 256.0, 2048.0), 253.0);
        // 257 is the first size past it and answers the linear advance itself,
        // 520425/2048, not the 254 a per-glyph rounding would give.
        assert_eq!(hinted_advance(2025.0, 257.0, 2048.0), 254.11376953125);
        // 300 is the review's eight-`W` row: linear 151875/512 against the 297 a
        // rounding gives, the pixel each glyph drops and eight of which add to
        // the three past the pin's `(int)` cast.
        assert_eq!(hinted_advance(2025.0, 300.0, 2048.0), 296.630859375);
    }

    #[test]
    fn a_size_at_or_below_zero_takes_the_size_one_metrics_and_no_width() {
        let font = committed_font();
        // The recording's negative-size and zero-size cases: x 0, and y the
        // size-1 spacing truncated — 1.1640625 for one line at DejaVu's
        // hhea values, so 1 for any line count of one.
        let (x, y) = string_size(&font, "Hello", -5.0);
        assert_eq!(x, 0.0);
        assert_eq!(y, 1.0);
        let (x, y) = string_size(&font, "Hello", 0.0);
        assert_eq!((x, y), (0.0, 1.0));
        // Two lines at a clamped size: the spacing counts twice, 2.328125
        // truncated to 2.
        let (_, y) = string_size(&font, "a\r\nb", -1.0);
        assert_eq!(y, 2.0);
    }

    #[test]
    fn the_casts_saturate_the_way_net_tens_do() {
        let font = committed_font();
        // The recording's huge-size case: the width past the int range
        // answers int.MaxValue, not the 0x80000000 an x64 cvtsd2si would,
        // because .NET 10's conversion saturates — which Rust's `as` is.
        let (x, y) = string_size(&font, "Hello", 2_000_000_000.0);
        assert_eq!(x, i32::MAX as f64);
        assert_eq!(y, i32::MAX as f64);
    }
}
