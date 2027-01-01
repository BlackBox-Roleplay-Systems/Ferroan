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

//! The JPEG 2000 codestream a vector draw becomes.
//!
//! `VectorRenderModule.Draw` encodes the bitmap it built with
//! `J2kImage.ToBytes(bitmap, BuildEncoderConfig(width, height))`
//! (`VectorRenderModule.cs` 469 at Pin10 `7dbaf74dd6`), and
//! `BuildEncoderConfig` (87–94) pins the codestream's shape:
//!
//! * one tile whose size is the image's, so the codestream is never multi-tile
//!   (the comment at 55–69 records why: a viewer's decoder derives its geometry
//!   from the tile grid and a tiled texture arrives blank);
//! * the irreversible 9/7 wavelet (`UseIrreversible97`, 91);
//! * 5 decomposition levels (91), the alignment the comment at 71–77 records;
//! * LRCP progression with three quality layers (92);
//! * a raw codestream, not a JP2 file (`WithFileFormat(false)`, 93), because the
//!   viewer's decoder is created for bare codestreams only (79–85).
//!
//! This is that encoder, on `pnj2k`. The compressed bytes are not required to
//! match the pin's: section 5 item 1 of
//! [plans/PHASE5-REGION-FEATURES.md](../../../../docs/plans/PHASE5-REGION-FEATURES.md)
//! compares the two assets decoded with one decoder, at a mean absolute error of
//! at most 3 per channel. The structural shape above is what
//! `the_codestream_carries_the_pins_shape` and the recording compare.

use ferroan_diag::{Kind, VECTOR_CODESTREAM_SAMPLES, refuse};

use pnj2k::encode::{Layer, Tiles};
use pnj2k::{EncodeParams, Encoder, ImageRef, Progression};

/// The route name a codestream refusal readout carries.
const ROUTE: &str = "vector-render.codestream";

/// Decomposition levels, `WithDecompositionLevels(5)` at 91.
pub const DECOMPOSITION_LEVELS: u8 = 5;

/// The most samples one bitmap may hold. `Draw` clamps each edge to
/// [`MAX_EDGE`](super::params::MAX_EDGE) (2048), so a bitmap the parameter walk
/// produced is at most `2048 * 2048` samples and this bound is the canvas
/// ceiling the walk makes unreachable; it is here so a caller that bypasses the
/// walk cannot ask the encoder for an unbounded image. The bound runs before
/// `pnj2k` is handed a single sample and reports
/// `modules.vector-codestream-samples`. A zero edge is refused under the same
/// id before the product is formed, because a product with a zero factor is
/// zero whatever the other edge is and the bound cannot see the image.
pub const MAX_ENCODE_SAMPLES: u64 = 2048 * 2048;

/// Why a bitmap could not be encoded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EncodeError {
    /// The image holds more than [`MAX_ENCODE_SAMPLES`] samples. The pin caps
    /// nothing here; Ferroan refuses before `pnj2k` allocates and reports
    /// `modules.vector-codestream-samples`.
    #[error("the image is {observed} samples, past the {configured} sample limit")]
    TooManySamples { configured: u64, observed: u64 },
    /// One edge of the image is zero. The sample bound multiplies the two
    /// edges, so a zero edge makes the product zero whatever the other edge
    /// is and the bound cannot see the image: `encode(&[], u32::MAX, 0)`
    /// clears it and hands `pnj2k` a declared width of 4,294,967,295, which
    /// refuses the tile and leaves no readout under the limit id. The
    /// parameter walk clamps each edge to 1..=2048
    /// (`VectorRenderModule.cs` 331–338, 349–356), so this is a caller that
    /// bypasses the walk; Ferroan refuses it before the product is formed and
    /// reports `modules.vector-codestream-samples`.
    #[error("the image is {width}x{height}: an edge is zero")]
    ZeroEdge { width: u32, height: u32 },
    /// The pixel slice is not `width * height * 4` bytes, so the caller's
    /// dimensions and its rows disagree. An internal contract, not a bound.
    #[error(
        "the image is {width}x{height} but carries {observed} pixel bytes, expected {expected}"
    )]
    PixelCount {
        width: u32,
        height: u32,
        observed: usize,
        expected: usize,
    },
    /// `pnj2k` refused the parameters or the image. The pin's `Draw` catches the
    /// matching `J2kImage.ToBytes` throw (471–476) and stores an empty codestream;
    /// Ferroan surfaces the refusal to its caller instead.
    #[error("the JPEG 2000 encoder refused the image: {reason}")]
    Encoder { reason: String },
}

/// Encode one RGBA bitmap to a raw JPEG 2000 codestream.
///
/// `pixels` are the bitmap's rows in RGBA order, `width * 4` bytes a row, as
/// [`Bitmap::data`](super::Bitmap::data) gives them and as the pin's
/// `SKBitmap(Rgba8888)` holds. The result is the bare codestream: it starts at
/// the start-of-codestream marker, with no JP2 signature box.
///
/// # Errors
///
/// [`EncodeError::ZeroEdge`] when an edge is zero,
/// [`EncodeError::TooManySamples`] past [`MAX_ENCODE_SAMPLES`],
/// [`EncodeError::PixelCount`] when the rows and the dimensions disagree, and
/// [`EncodeError::Encoder`] when `pnj2k` refuses the image.
pub fn encode(pixels: &[u8], width: u32, height: u32) -> Result<Vec<u8>, EncodeError> {
    // A zero edge makes the product below zero whatever the other edge is, so
    // the sample bound cannot see this image and `pnj2k` would be handed the
    // declared dimensions. The parameter walk clamps each edge to 1..=2048
    // (`VectorRenderModule.cs` 331–338, 349–356); a caller that bypasses the
    // walk is refused here, before the product is formed, under the same limit
    // id. The observed value is the zero sample count the image presents.
    if width == 0 || height == 0 {
        refuse(
            VECTOR_CODESTREAM_SAMPLES,
            Kind::Hard,
            MAX_ENCODE_SAMPLES,
            0,
            ROUTE,
        );
        return Err(EncodeError::ZeroEdge { width, height });
    }
    let samples = u64::from(width) * u64::from(height);
    if samples > MAX_ENCODE_SAMPLES {
        refuse(
            VECTOR_CODESTREAM_SAMPLES,
            Kind::Hard,
            MAX_ENCODE_SAMPLES,
            samples,
            ROUTE,
        );
        return Err(EncodeError::TooManySamples {
            configured: MAX_ENCODE_SAMPLES,
            observed: samples,
        });
    }
    // `samples` is at most 2048 * 2048 here, so it and `samples * 4` fit a
    // `usize` on any target this builds for; the checked forms answer a refusal
    // rather than wrap on a narrower one.
    let expected = usize::try_from(samples)
        .ok()
        .and_then(|count| count.checked_mul(4))
        .ok_or(EncodeError::TooManySamples {
            configured: MAX_ENCODE_SAMPLES,
            observed: samples,
        })?;
    if pixels.len() != expected {
        return Err(EncodeError::PixelCount {
            width,
            height,
            observed: pixels.len(),
            expected,
        });
    }

    // BuildEncoderConfig (87–94), one clause at a time. The tile is pinned to
    // the image so the codestream is a single tile whatever `pnj2k`'s default
    // becomes, the 91 line's irreversible 9/7 at 5 levels, the 92 line's LRCP
    // with three quality layers, and no JP2 wrapping (the default; `jp2` is
    // left unset).
    let params = EncodeParams::builder()
        .tiles(Tiles::new(width, height))
        .reversible(false)
        .levels(DECOMPOSITION_LEVELS)
        .progression(Progression::Lrcp)
        .layers(QUALITY_LAYERS)
        .build()
        .map_err(|error| EncodeError::Encoder {
            reason: error.to_string(),
        })?;
    // `width` is at most `samples` (height is at least one for a non-empty
    // image), so `width * 4` is at most 16 MiB and cannot overflow a `usize`
    // here; the checked form keeps a degenerate caller from wrapping.
    let stride = (width as usize)
        .checked_mul(4)
        .ok_or(EncodeError::PixelCount {
            width,
            height,
            observed: pixels.len(),
            expected,
        })?;
    let image = ImageRef::new(pixels, width, height, stride, 4);
    Encoder::new(params)
        .encode(&image)
        .map_err(|error| EncodeError::Encoder {
            reason: error.to_string(),
        })
}

/// The three quality layers of 92's `WithQualityLayers(0.1f, 0.5f, 1.0f)`.
///
/// `pnj2k` takes a layer's target as bytes, a rate-distortion slope or a PSNR,
/// not as the quality factor CoreJ2K's call uses, and the compressed bytes are
/// not required to match (section 5 item 1). What the row fixes is the count:
/// three quality layers, the last carrying every pass, so the full codestream
/// decodes to the whole image. The two PSNR targets before it are a quality
/// progression in the same spirit as 0.1 and 0.5.
const QUALITY_LAYERS: &[Layer] = &[Layer::Psnr(30.0), Layer::Psnr(45.0), Layer::All];

#[cfg(test)]
mod tests {
    use super::*;

    /// A detailed, fully opaque, deterministic input: a high-frequency gradient,
    /// a hard-edged checkerboard and one solid contrasting block. Q602's
    /// recorded draw bitmaps are solid clears (`GDIDraw`'s shapes and text are
    /// later rows), and a solid input decodes to the same colour under any
    /// codestream, so it cannot tell a correct one from a wrong one; this can.
    fn pattern(width: u32, height: u32) -> Vec<u8> {
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        let bx = (3 * width) / 4;
        let by = (3 * height) / 4;
        let bw = width / 8;
        let bh = height / 8;
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                let mut r = (x * 7 + y * 13) % 256;
                let mut g = (x * 13 + y * 7 + 100) % 256;
                let mut b = (x * 29 + y * 17) % 256;
                if ((x / 8) + (y / 8)) % 2 == 0 {
                    r ^= 0xFF;
                    g ^= 0xFF;
                    b ^= 0xFF;
                }
                if x >= bx && x < bx + bw && y >= by && y < by + bh {
                    r = 255;
                    g = 255;
                    b = 0;
                }
                rgba[i] = r as u8;
                rgba[i + 1] = g as u8;
                rgba[i + 2] = b as u8;
                rgba[i + 3] = 255;
            }
        }
        rgba
    }

    #[test]
    fn the_codestream_carries_the_pins_shape() {
        // The pin's default draw size (Draw 294-295) and a size either side of
        // it. Every one is one tile, the irreversible 9/7, 5 levels, LRCP, three
        // layers and a raw codestream.
        for &(width, height) in &[(64u32, 64u32), (128, 128), (256, 256)] {
            let pixels = pattern(width, height);
            let bytes = encode(&pixels, width, height).expect("the image encodes");
            // A raw codestream starts at the start-of-codestream marker, not at
            // a JP2 signature box (79-85).
            assert_eq!(
                &bytes[..2],
                &[0xFF, 0x4F],
                "{width}x{height}: the codestream is not raw"
            );
            let info = pnj2k::probe(&bytes).expect("the codestream probes");
            assert_eq!(info.tiles, 1, "{width}x{height}: not one tile");
            assert_eq!(
                (info.tile_width, info.tile_height),
                (width, height),
                "{width}x{height}: the tile is not the image"
            );
            assert!(!info.reversible, "{width}x{height}: not the 9/7");
            assert_eq!(info.levels, 5, "{width}x{height}: not 5 levels");
            assert_eq!(
                info.progression,
                Progression::Lrcp,
                "{width}x{height}: not LRCP"
            );
            assert_eq!(info.layers, 3, "{width}x{height}: not 3 layers");
            assert_eq!(info.components, 4, "{width}x{height}: not RGBA");
        }
    }

    #[test]
    fn the_shape_check_can_see_a_wrong_wavelet() {
        // The structural check above has to be able to fail. A reversible (5/3)
        // encode is a different codestream from the pin's irreversible 9/7, and
        // `the_codestream_carries_the_pins_shape`'s `!info.reversible` is the
        // assertion that tells them apart; this pins that the probe reads the
        // two differently, so that assertion is not vacuous.
        let pixels = pattern(64, 64);
        let irreversible = encode(&pixels, 64, 64).expect("encodes");
        let params = EncodeParams::builder()
            .tiles(Tiles::new(64, 64))
            .reversible(true)
            .levels(DECOMPOSITION_LEVELS)
            .progression(Progression::Lrcp)
            .layers(QUALITY_LAYERS)
            .build()
            .expect("params");
        let reversible = Encoder::new(params)
            .encode(&ImageRef::new(&pixels, 64, 64, 256, 4))
            .expect("reversible encodes");
        assert!(!pnj2k::probe(&irreversible).expect("probes").reversible);
        assert!(pnj2k::probe(&reversible).expect("probes").reversible);
    }

    /// The counter `ferroan_diag::metrics()` carries for one limit id, or 0 when
    /// no row carries it. `refuse` keys the counter by `(id, action)` and this id
    /// has only the refuse action, so the first row is the one.
    fn limit_hits(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\"");
        for line in ferroan_diag::metrics().lines() {
            if let Some(rest) = line.strip_prefix(&prefix) {
                let (_, count) = rest.split_once("} ").expect("a metrics row");
                return count.parse().expect("a metrics count");
            }
        }
        0
    }

    /// The guard the two tests that raise `modules.vector-codestream-samples`
    /// take in turn.
    ///
    /// `limit_hits` reads a counter `ferroan_diag` carries for the whole process,
    /// and cargo runs one binary's tests on parallel threads, so an exact delta is
    /// sound only where no other test raises the id between the two reads. Two
    /// tests raise it and they are the only two in the crate that do: the one that
    /// refuses an image past the bound on its declared size, and the one that
    /// refuses a zero edge the product cannot see.
    ///
    /// The pattern is the synchronous form of the shared-resource guard
    /// `crates/ferroan-region/src/groups.rs` uses for its column bytes, and the
    /// one `textured.rs` takes for `maptile.texture-samples`.
    static CODESTREAM_SAMPLE_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Take the guard above, recovering one a panic in the test that held it left
    /// poisoned, so a failing assertion cannot wedge the other.
    fn serialise_sample_refusals() -> std::sync::MutexGuard<'static, ()> {
        match CODESTREAM_SAMPLE_SERIAL.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    #[test]
    fn an_image_past_the_sample_bound_is_refused_before_it_is_encoded() {
        // The bound is the canvas ceiling. A width past it is refused on the
        // declared size alone, before a pixel is read, and the refusal reports
        // the limit id: the readout is asserted here too, as a counter delta of
        // one taken under the guard, so a bound that refused without reporting
        // leaves this test red rather than leaning on the other refusing test's
        // readout.
        let _serial = serialise_sample_refusals();
        let before = limit_hits(VECTOR_CODESTREAM_SAMPLES);
        let error = encode(&[], 2049, 2048).expect_err("past the bound");
        assert_eq!(
            error,
            EncodeError::TooManySamples {
                configured: MAX_ENCODE_SAMPLES,
                observed: 2049u64 * 2048
            }
        );
        // A delta of one is sound because the guard is held across both reads and
        // these are the only two tests in the crate that raise this id. Cargo runs
        // one binary's tests on parallel threads, so without the guard the other
        // test's two refusals could land between them.
        assert_eq!(
            limit_hits(VECTOR_CODESTREAM_SAMPLES) - before,
            1,
            "a limit hit has to leave a readout"
        );
    }

    #[test]
    fn rows_that_disagree_with_the_dimensions_are_refused() {
        let pixels = pattern(8, 8);
        let error = encode(&pixels[..pixels.len() - 4], 8, 8).expect_err("short rows");
        assert!(matches!(error, EncodeError::PixelCount { .. }));
    }

    #[test]
    fn a_zero_edge_is_refused_before_the_product_is_formed() {
        // The sample bound multiplies the two edges, so a zero edge makes the
        // product zero whatever the other is and the bound cannot see the image.
        // Measured on the unfixed code, `encode(&[], u32::MAX, 0)` cleared it and
        // reached `pnj2k`, which refused the tile with "invalid parameter: tiles
        // of 4294967295x0" and left no readout under the limit id. Both orders are
        // refused here, before the product is formed, and each refusal moves the
        // counter by exactly one under the guard, so this path's own reporting is
        // asserted rather than the other refusing test's.
        let _serial = serialise_sample_refusals();
        for (width, height) in [(u32::MAX, 0u32), (0, u32::MAX)] {
            let before = limit_hits(VECTOR_CODESTREAM_SAMPLES);
            let error = encode(&[], width, height).expect_err("a zero edge is refused");
            assert_eq!(
                error,
                EncodeError::ZeroEdge { width, height },
                "{width}x{height} was not refused as a zero edge"
            );
            // A delta of one per call is sound because the guard is held across
            // both reads and these are the only two tests in the crate that raise
            // this id; without the guard the other test's refusal could land
            // between the two reads.
            assert_eq!(
                limit_hits(VECTOR_CODESTREAM_SAMPLES) - before,
                1,
                "the refusal at {width}x{height} left no readout under {VECTOR_CODESTREAM_SAMPLES}"
            );
        }
    }

    /// Decode a codestream to its RGBA rows with `pnj2k`, the one decoder both
    /// assets go through.
    fn decode_to_rgba(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        use pnj2k::decode::PixelFormat;
        use pnj2k::{Codestream, DecodeRequest, Decoder, Limits, Mode};
        let info = pnj2k::probe(bytes).expect("the codestream probes");
        let limits = Limits::default()
            .max_width(info.width)
            .max_height(info.height)
            .max_area(u64::from(info.width) * u64::from(info.height));
        let codestream =
            Codestream::parse_with_limits(bytes, Mode::Lenient, limits).expect("it parses");
        let mut decoder = Decoder::new();
        let request = DecodeRequest::new().format(PixelFormat::Rgba8);
        let image = decoder
            .decode(&codestream, bytes, &request)
            .expect("it decodes");
        let pixels = image.as_u8().expect("8-bit pixels").to_vec();
        (image.width(), image.height(), pixels)
    }

    /// The mean absolute error between two equal-length RGBA buffers, over all
    /// four channels and over the three colour channels alone.
    fn mae(a: &[u8], b: &[u8], channels: usize) -> f64 {
        assert_eq!(a.len(), b.len(), "the two decodes are not the same size");
        let mut sum = 0u128;
        let mut count = 0u128;
        // `as_chunks` splits off the remainder, which both buffers have the same
        // length of (asserted above), so the full RGBA chunks zip one-to-one.
        let (left, _) = a.as_chunks::<4>();
        let (right, _) = b.as_chunks::<4>();
        for (left, right) in left.iter().zip(right.iter()) {
            for channel in 0..channels {
                sum += (left[channel] as i128 - right[channel] as i128).unsigned_abs();
                count += 1;
            }
        }
        assert!(count > 0);
        sum as f64 / count as f64
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The encoding metric of section 5 item 1: the pin's asset and the Ferroan
    /// asset, each decoded with the one decoder, agree to a mean absolute error
    /// of at most 3 per channel. The compressed bytes are not compared.
    ///
    /// The pin's asset is `fixtures/vector-render/codestream/pin-256.j2k`, the
    /// codestream CoreJ2K.Skia 2.4.2.112 — the version
    /// `OpenSim.Region.CoreModules.csproj` 41-42 names — writes for the input
    /// below under `BuildEncoderConfig` (`VectorRenderModule.cs` 87–94) at the
    /// pin's default draw size. The Ferroan asset is this crate's `encode` over
    /// the same input. The input is the deterministic pattern above; its digest
    /// is the one the reference encoder ran over, so the two assets start from
    /// one bitmap and only the encoder differs.
    #[test]
    fn the_pin_and_ferroan_codestreams_decode_within_the_metric() {
        const WIDTH: u32 = 256;
        const HEIGHT: u32 = 256;
        // The SHA-256 of the input the reference encoder ran over, and of the
        // codestream it wrote. Both are recorded so a regenerated fixture that
        // is not the pin's answer fails here rather than passing silently.
        const INPUT_SHA256: &str =
            "5e7cc18dc852de03f31ab712422aac6836ada0ab265da55b671ea069c497869a";
        const PIN_CODESTREAM_SHA256: &str =
            "ee0e614ae784e5ba861d6fb3de272f4c93fa4664cfa640fb98c87f1895673239";

        let input = pattern(WIDTH, HEIGHT);
        assert_eq!(
            sha256_hex(&input),
            INPUT_SHA256,
            "the test input is not the bitmap the pin's codestream was made from"
        );

        let pin = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/vector-render/codestream/pin-256.j2k"),
        )
        .expect("the pin's codestream fixture reads");
        assert_eq!(
            sha256_hex(&pin),
            PIN_CODESTREAM_SHA256,
            "the committed codestream is not the one the pin's encoder wrote"
        );

        // The Ferroan asset: this crate's encoder over the same input.
        let ferroan = encode(&input, WIDTH, HEIGHT).expect("the Ferroan encode");

        // One decoder for both assets.
        let (pin_w, pin_h, pin_pixels) = decode_to_rgba(&pin);
        let (ferroan_w, ferroan_h, ferroan_pixels) = decode_to_rgba(&ferroan);
        assert_eq!((pin_w, pin_h), (WIDTH, HEIGHT));
        assert_eq!((ferroan_w, ferroan_h), (WIDTH, HEIGHT));

        // The fixture is itself a `BuildEncoderConfig` codestream: one tile the
        // size of the image, the irreversible 9/7, 5 levels, LRCP and three
        // quality layers at this size, raw. This is the pin's side of the
        // comparison carrying the row's shape, so the metric below is between
        // two codestreams that both mean the configuration at 87–94.
        let pin_info = pnj2k::probe(&pin).expect("the pin's codestream probes");
        assert_eq!(
            (pin_info.tiles, pin_info.levels, pin_info.layers),
            (1, 5, 3),
            "the pin's codestream is not the row's shape"
        );
        // The two remaining halves of "one tile the size of the image" and the
        // four components, read off the committed pin asset itself: without
        // them the tile-size and component-count claims rest only on
        // Ferroan's own codestream, probed with the crate that wrote it.
        assert_eq!(
            (pin_info.tile_width, pin_info.tile_height),
            (WIDTH, HEIGHT),
            "the pin's codestream tile is not the image"
        );
        assert_eq!(pin_info.components, 4, "the pin's codestream is not RGBA");
        assert!(!pin_info.reversible, "the pin's codestream is not 9/7");
        assert_eq!(pin_info.progression, pnj2k::Progression::Lrcp);
        assert_eq!(&pin[..2], &[0xFF, 0x4F], "the pin's codestream is not raw");

        // The metric: at most 3 per channel, over the colour channels and over
        // all four together.
        let rgb = mae(&pin_pixels, &ferroan_pixels, 3);
        let all = mae(&pin_pixels, &ferroan_pixels, 4);
        assert!(rgb <= 3.0, "the colour-channel MAE is {rgb}, past 3");
        assert!(all <= 3.0, "the four-channel MAE is {all}, past 3");

        // The decoder is faithful on the pin's own asset: decoding the pin's
        // codestream lands near the input it was made from, so the comparison
        // above is not an artefact of one decoder preferring one encoder.
        let pin_to_input = mae(&pin_pixels, &input, 3);
        assert!(
            pin_to_input <= 3.0,
            "the pin's codestream decodes {pin_to_input} from its own input"
        );

        // And the Ferroan codestream carries the pin's shape (the structural
        // half of the row), checked here too so this one test is the whole
        // metric.
        let info = pnj2k::probe(&ferroan).expect("the Ferroan codestream probes");
        assert_eq!((info.tiles, info.levels, info.layers), (1, 5, 3));
        assert!(!info.reversible);
        assert_eq!(info.progression, pnj2k::Progression::Lrcp);
        assert_eq!(&ferroan[..2], &[0xFF, 0x4F], "not a raw codestream");
    }
}
