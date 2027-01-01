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
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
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
use ferroan_diag::{Kind, VECTOR_GLYPH_SAMPLES, refuse};
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// The route name a font refusal readout carries.
const ROUTE: &str = "vector-render.font";

/// The family `VectorRenderModule` draws text in before `[VectorRender]
/// font_name` says otherwise (`VectorRenderModule.cs` 99). The row draws with
/// DejaVu Sans, set on the pin's side through the key at 227; this is the
/// default the key overrides.
pub const DEFAULT_FONT_FAMILY: &str = "Arial";

/// The most pixels one glyph's coverage pixmap may hold. `Draw` clamps each
/// canvas edge to [`MAX_EDGE`](super::params::MAX_EDGE) (2048), so the largest
/// canvas a draw can build is `2048 * 2048` pixels and a glyph raster larger
/// than that can never be shown in full; the bound is that canvas ceiling, the
/// same one [`MAX_ENCODE_SAMPLES`](super::codestream::MAX_ENCODE_SAMPLES) gives
/// the encode input, and it is here so a caller that bypasses the parameter
/// walk cannot ask the rasteriser for an unbounded pixmap. The pin clamps no
/// font size — `FontSize` takes `Convert.ToSingle` as it comes (790–797) — so
/// this is Ferroan's bound, not the pin's. It runs before either allocation
/// (`Pixmap::new`'s zeroed buffer and `ab_glyph`'s rasteriser coverage plane)
/// and reports `modules.vector-glyph-samples`.
pub const MAX_GLYPH_SAMPLES: u64 = 2048 * 2048;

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
    /// The glyph's pixel bounds hold more than [`MAX_GLYPH_SAMPLES`] pixels.
    /// The pin caps no font size — `FontSize` takes `Convert.ToSingle` with no
    /// clamp (`VectorRenderModule.cs` 790–797) — so Ferroan refuses before
    /// either allocation and reports `modules.vector-glyph-samples`.
    #[error("the glyph raster is {observed} pixels, past the {configured} pixel limit")]
    TooManySamples { configured: u64, observed: u64 },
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
/// the colour channels left at zero so a later row can tint the coverage.
/// `Ok(None)` is a character with no outline to draw (a space, or a code point
/// the font has no glyph for) or a size that bounds to nothing — zero,
/// negative, or non-finite, where the outline's extent leaves the pixel bounds
/// without a size to allocate.
///
/// # Errors
///
/// [`FontError::TooManySamples`] when the glyph's pixel bounds hold more than
/// [`MAX_GLYPH_SAMPLES`] pixels. The bound runs before either allocation — the
/// `tiny_skia::Pixmap` this fills and the coverage plane `ab_glyph`'s
/// rasteriser allocates — so a size from outside, which the later `Text` row
/// will be driven with and which the pin clamps nowhere, cannot ask for an
/// unbounded one; the refusal reports `modules.vector-glyph-samples`.
pub fn rasterise(font: &FontArc, ch: char, size: f32) -> Result<Option<Pixmap>, FontError> {
    let glyph = Glyph {
        id: font.glyph_id(ch),
        scale: PxScale::from(size),
        position: point(0.0, 0.0),
    };
    let Some(outlined) = font.outline_glyph(glyph) else {
        return Ok(None);
    };
    // The rasteriser `OutlinedGlyph::draw` runs is bounded by these same pixel
    // bounds, truncated the same way, so the callback's coordinates land inside
    // the pixmap; `get_mut` below keeps a bounds disagreement from panicking.
    let bounds = outlined.px_bounds();
    // The bound runs before either allocation. `as u64` saturates, so a
    // non-finite bound reads 0 — which bounds to nothing and answers `Ok(None)`
    // below, where `Pixmap::new` refuses the zero dimensions anyway — and an
    // infinite one reads `u64::MAX`, which the product refuses; the saturating
    // multiplication keeps a pair of large finite bounds from wrapping.
    let width = bounds.width() as u64;
    let height = bounds.height() as u64;
    let samples = width.saturating_mul(height);
    if samples > MAX_GLYPH_SAMPLES {
        refuse(
            VECTOR_GLYPH_SAMPLES,
            Kind::Hard,
            MAX_GLYPH_SAMPLES,
            samples,
            ROUTE,
        );
        return Err(FontError::TooManySamples {
            configured: MAX_GLYPH_SAMPLES,
            observed: samples,
        });
    }
    // The bound leaves each dimension at most 4,194,304 pixels, inside a
    // `u32`; a dimension outside it can only arrive with the other at zero,
    // which bounds to nothing, so the checked casts answer `Ok(None)` rather
    // than wrapping.
    let Ok(width) = u32::try_from(width) else {
        return Ok(None);
    };
    let Ok(height) = u32::try_from(height) else {
        return Ok(None);
    };
    let Some(mut pixmap) = Pixmap::new(width, height) else {
        return Ok(None);
    };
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
    Ok(Some(pixmap))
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
        // not empty. The size is the pin's own default order (14 at 582) and
        // far inside the bound, so this is the accept path the refusal tests
        // below must not break.
        let glyph = rasterise(&font, 'A', 32.0)
            .expect("32px is inside the bound")
            .expect("'A' has an outline");
        assert!(glyph.width() > 0 && glyph.height() > 0);
        let covered = glyph
            .pixels()
            .iter()
            .filter(|pixel| pixel.alpha() > 0)
            .count();
        assert!(covered > 0, "'A' at 32px covered no pixel");
    }

    #[test]
    fn a_glyph_past_the_sample_bound_is_refused_before_it_is_allocated() {
        // The size the later `Text` row will be driven with is a draw-list
        // number, and the pin clamps none — `FontSize` takes `Convert.ToSingle`
        // as it comes (`VectorRenderModule.cs` 790–797) — so this is the size
        // that must not reach an allocation. The refusal carries the limit's
        // configured and observed values and reports the id.
        let font = load_font(&committed_font()).expect("DejaVu Sans loads");
        let error = rasterise(&font, 'A', 100_000.0).expect_err("past the bound");
        let FontError::TooManySamples {
            configured,
            observed,
        } = error
        else {
            panic!("the refusal is not the bound's: {error:?}");
        };
        assert_eq!(configured, MAX_GLYPH_SAMPLES);
        assert!(
            observed > MAX_GLYPH_SAMPLES,
            "the observed {observed} is inside the bound {MAX_GLYPH_SAMPLES}"
        );
        assert!(
            ferroan_diag::metrics().contains(VECTOR_GLYPH_SAMPLES),
            "the refusal left no readout under {VECTOR_GLYPH_SAMPLES}"
        );
    }

    #[test]
    fn a_size_that_bounds_to_nothing_rasterises_no_glyph() {
        // A zero, negative or non-finite size leaves the pixel bounds without
        // an extent to allocate: the rasteriser answers `Ok(None)` and neither
        // allocation runs, where the pin's `SKFont` would take whatever
        // `Convert.ToSingle` answered (790–797). An infinite size is the one
        // non-finite size that can bound to an extent — the outline's extent
        // times an infinite scale is infinite on one axis — and it is refused
        // like any raster past the ceiling; which of the two arms an
        // infinite size answers depends on the outline's extent, so the
        // assertion is the safe pair, and neither arm allocates.
        let font = load_font(&committed_font()).expect("DejaVu Sans loads");
        assert!(rasterise(&font, 'A', 0.0).expect("0px answers").is_none());
        assert!(
            rasterise(&font, 'A', -14.0)
                .expect("-14px answers")
                .is_none()
        );
        assert!(
            rasterise(&font, 'A', f32::NAN)
                .expect("NaN answers")
                .is_none()
        );
        let infinite = rasterise(&font, 'A', f32::INFINITY);
        assert!(
            matches!(infinite, Ok(None) | Err(FontError::TooManySamples { .. })),
            "an infinite size answered something else"
        );
    }

    #[test]
    fn bytes_that_are_not_a_font_are_refused() {
        let error = load_font(b"not a font").expect_err("not a font");
        assert!(matches!(error, FontError::Invalid { .. }));
    }
}
