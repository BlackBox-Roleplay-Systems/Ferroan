// Copyright (c) 2026 Ferroan contributors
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
//! * **The advances are hinted, and for this font hinted means rounded.**
//!   `SKFont.MeasureText` at the default hinting answers the sum of per-glyph
//!   grid-fitted advances, which are integers: "Hello" at 14 answers 37 where
//!   the unhinted sum is 35.48535. The recording's `per_glyph` section
//!   measures every glyph the recorded texts name at 14, 24, 32 and 48, and
//!   at every one the fitted advance is the rounded unhinted one, so
//!   [`string_size`] rounds each glyph's scaled advance and sums; a font or size where FreeType's
//!   grid-fitting moves an advance somewhere other than the nearest integer
//!   would part from that rule by at most a pixel per glyph, inside the 2-pixel
//!   budget the row's 27 November 2026 tolerance names.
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
//! The width is the max over the lines of the summed rounded advances, the
//! height `Descent − Ascent + (lines − 1) × Spacing`, and both the truncated
//! integers the pin's `(int)` casts answer, as integer-valued `f64`s like the
//! pin's `out double` parameters.

use ab_glyph::{Font, FontArc};
use super::font::{FontError, load_font};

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
    let face = owned_ttf_parser::Face::parse(bytes, 0).map_err(|error| {
        FontError::Invalid {
            reason: format!("the font has no hhea table to measure with: {error}"),
        }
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

/// `GetDrawStringSize` (158–175): `(x, y)`, the widest line's advance and the
/// block height, each the truncated integer the pin's `(int)` casts answer.
///
/// `size` is the pixel size the pin's `int fontSize` parameter becomes; a size
/// at or below zero measures as zero wide and takes its metrics from size 1,
/// as the recording holds. The text is [`text_lines`]' split first, and the
/// width is the max over the lines of the summed per-glyph rounded scaled
/// advances — the module doc carries what the recording pins about each of
/// those three rules.
pub fn string_size(font: &TextFont, text: &str, size: f32) -> (f64, f64) {
    let lines = text_lines(text);
    let line_count = lines.len() as f32;

    // The width: Skia's hinted per-glyph advances, which for this font and
    // every recorded size are the rounded unhinted ones. A size at or below
    // zero measures as zero wide (the recording's negative-size and zero-size
    // cases), so the sum runs only above it.
    let width = if size <= 0.0 {
        0.0f32
    } else {
        let scale = size / font.units_per_em;
        let mut widest = 0.0f32;
        for line in &lines {
            let mut sum = 0.0f32;
            for ch in line.chars() {
                let advance = font.font.h_advance_unscaled(font.font.glyph_id(ch));
                sum += (advance * scale).round();
            }
            widest = widest.max(sum);
        }
        widest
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
        text.split('\n')
            .map(std::borrow::Cow::Borrowed)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed font file the recording names, read the way
    /// `font::tests::committed_font` reads it, so this measures the one file
    /// both sides name rather than a copy.
    fn committed_font() -> TextFont {
        let recording: serde_json::Value =
            serde_json::from_str(include_str!("../../../../fixtures/vector-render/draw.json"))
                .expect("draw.json parses");
        let path = recording["font"]["path"]
            .as_str()
            .expect("the recording names a font file");
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/vector-render")
                .join(path),
        )
        .expect("the committed font file reads");
        load_text_font(&bytes).expect("the committed font loads as a text font")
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
        let spacing_at_14 =
            ((483.0f32 * 14.0 / 2048.0) + (1901.0f32 * 14.0 / 2048.0)) as f64;
        assert!((spacing_at_14 - 16.296875).abs() < 1e-9, "{spacing_at_14}");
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