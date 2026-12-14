// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The typeface a vector draw's text uses.
//!
//! `VectorRenderModule` holds a font *family name*, `m_fontName`, defaulting to
//! `Arial` (`VectorRenderModule.cs` 99 at Pin10 `7dbaf74dd6`), reads it from
//! `[VectorRender] font_name` in `Initialise` (227), and builds a typeface from
//! it (241). The manager settled on 10 December 2026 that both sides draw with
//! **DejaVu Sans**, the pin's side set through that configuration key, and the
//! one file both name — `fixtures/vector-render/fonts/DejaVuSans.ttf`, with its
//! SHA-256 — is recorded in
//! [fixtures/vector-render/draw.json](../../../../fixtures/vector-render/draw.json)
//! under `font`. Q602's recording test already proves the committed file is the
//! one the pin resolves; this is the rasterising side D187 names for this row.
//!
//! `ab_glyph` (D187) loads an OpenType font, scales and positions a glyph and
//! calls back with the coverage of each pixel of its outline, so a glyph reaches
//! a `tiny_skia::Pixmap` by filling the pixels the callback names. tiny-skia 0.12
//! carries no text of its own. Drawing a `Text` command with this typeface is a
//! later row; this is the typeface it will draw with.

use ab_glyph::{Font, FontArc, Glyph, PxScale, point};
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// The family `VectorRenderModule` draws text in before `[VectorRender]
/// font_name` says otherwise (`VectorRenderModule.cs` 99). The row draws with
/// DejaVu Sans, set on the pin's side through the key at 227; this is the
/// default the key overrides.
pub const DEFAULT_FONT_FAMILY: &str = "Arial";

/// Why a font could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FontError {
    /// The bytes are not a font `ab_glyph` reads. The pin's
    /// `SKTypeface.FromFamilyName` answers a fallback typeface rather than
    /// throwing when a family is missing; Ferroan names one file and refuses a
    /// body that is not it, so a bad font surfaces instead of drawing with a
    /// surprise.
    #[error("the font file is not a font ab_glyph reads: {reason}")]
    Invalid { reason: String },
}

/// Load a font from its file bytes.
///
/// This is the rasteriser's entry point: the bytes are one font file, and the
/// result is the typeface [`rasterise`] draws glyphs from.
///
/// # Errors
///
/// [`FontError::Invalid`] when the bytes are not a font `ab_glyph` reads.
pub fn load_font(bytes: &[u8]) -> Result<FontArc, FontError> {
    FontArc::try_from_vec(bytes.to_vec()).map_err(|error| FontError::Invalid {
        reason: error.to_string(),
    })
}

/// Rasterise one character's outline at `size` pixels into a coverage pixmap.
///
/// The pixmap is the glyph's own pixel bounds; each pixel's alpha is the
/// fraction of it the outline covers, as `ab_glyph`'s callback reports it, with
/// the colour channels left at zero so a later row can tint the coverage. `None`
/// is a character with no outline to draw (a space, or a code point the font
/// has no glyph for) or a size too small to bound.
pub fn rasterise(font: &FontArc, ch: char, size: f32) -> Option<Pixmap> {
    let glyph = Glyph {
        id: font.glyph_id(ch),
        scale: PxScale::from(size),
        position: point(0.0, 0.0),
    };
    let outlined = font.outline_glyph(glyph)?;
    // The rasteriser `OutlinedGlyph::draw` runs is bounded by these same pixel
    // bounds, truncated the same way, so the callback's coordinates land inside
    // the pixmap; `get_mut` below keeps a bounds disagreement from panicking.
    let bounds = outlined.px_bounds();
    let width = bounds.width() as u32;
    let height = bounds.height() as u32;
    let mut pixmap = Pixmap::new(width, height)?;
    let stride = pixmap.width() as usize;
    outlined.draw(|x, y, coverage| {
        let alpha = (coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
        let index = y as usize * stride + x as usize;
        if let (Some(pixel), Some(color)) = (
            pixmap.pixels_mut().get_mut(index),
            PremultipliedColorU8::from_rgba(0, 0, 0, alpha),
        ) {
            *pixel = color;
        }
    });
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// The committed font file the recording names, read the way
    /// `recordings::the_font_is_the_one_file_both_sides_name` reads it, so this
    /// test rasterises the one file both sides name rather than a copy.
    fn committed_font() -> Vec<u8> {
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

    #[test]
    fn the_default_family_is_the_pins() {
        assert_eq!(DEFAULT_FONT_FAMILY, "Arial");
    }

    #[test]
    fn the_committed_font_loads_and_is_the_recorded_file() {
        let bytes = committed_font();
        // The same digest the recording carries, so this rasterises the file the
        // pin resolved and not a different one.
        let digest = Sha256::digest(&bytes);
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let recording: serde_json::Value =
            serde_json::from_str(include_str!("../../../../fixtures/vector-render/draw.json"))
                .expect("draw.json parses");
        assert_eq!(
            hex,
            recording["font"]["sha256"].as_str().expect("a digest"),
            "the committed font is not the file the recording names"
        );
        // ab_glyph reads it: the rasterising side can load the one file. The
        // family the file reports is the pin's side of the comparison, settled
        // by `recordings::the_font_is_the_one_file_both_sides_name`; what this
        // side proves is that the file at the recorded path, under the recorded
        // digest, is one ab_glyph accepts.
        assert!(load_font(&bytes).is_ok(), "DejaVu Sans does not load");
    }

    #[test]
    fn a_glyph_rasterises_to_coverage() {
        let font = load_font(&committed_font()).expect("DejaVu Sans loads");
        // A letter has an outline; at a size with room for it the coverage is
        // not empty.
        let glyph = rasterise(&font, 'A', 32.0).expect("'A' has an outline");
        assert!(glyph.width() > 0 && glyph.height() > 0);
        let covered = glyph
            .pixels()
            .iter()
            .filter(|pixel| pixel.alpha() > 0)
            .count();
        assert!(covered > 0, "'A' at 32px covered no pixel");
    }

    #[test]
    fn bytes_that_are_not_a_font_are_refused() {
        let error = load_font(b"not a font").expect_err("not a font");
        assert!(matches!(error, FontError::Invalid { .. }));
    }
}
