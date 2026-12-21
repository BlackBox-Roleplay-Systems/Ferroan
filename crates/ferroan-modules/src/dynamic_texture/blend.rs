/*
 * Copyright (c) Contributors, http://opensimulator.org/
 * See CONTRIBUTORS.TXT for a full list of copyright holders.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *     * Redistributions of source code must retain the above copyright
 *       notice, this list of conditions and the following disclaimer.
 *     * Redistributions in binary form must reproduce the above copyright
 *       notice, this list of conditions and the following disclaimer in the
 *       documentation and/or other materials provided with the distribution.
 *     * Neither the name of the OpenSimulator Project nor the
 *       names of its contributors may be used to endorse or promote products
 *       derived from this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
 * EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
 * DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from
//   Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs
//     (`BlendTextures` 551-612, `MergeBitMaps` 614-644 and `SetAlpha`
//      646-667, behind the `DataReceived` blend arms at 489-521)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The pixel arithmetic `DataReceived`'s blend arms call (P5.60b, Q606):
//! the front image over the back the face already carries, at the request's
//! alpha, encoded as the JPEG the pin stores.
//!
//! The pin's [`BlendTextures`](551-612) decodes the front with
//! `SKBitmap.Decode` (554) and, when a back was handed in, the back with the
//! same call (582); `MergeBitMaps` (614-644) draws the back into a joint the
//! size of the **back**, then the front over it — plainly at alpha 255 or
//! under a white paint at a lower alpha, and not at all at alpha 0 — and
//! `SetAlpha` (646-667) scales a lone front over a transparent joint of the
//! **front's** size. The joint is encoded as JPEG quality 100 (565, 598); a
//! caught encode failure leaves the empty array (561, 594) and the pin's log
//! line stands in for `LogError` here, as the vector render's own encode
//! failure does.
//!
//! Three things the pin's decode does and this port must answer the same way:
//!
//! * **A refused decode throws.** The pin's code shape carries a `null` at
//!   both decodes (555-556, 583-587), and under SkiaSharp 4.157.0's
//!   linux-x64 native asset that shape is unreachable: `SKBitmap.Decode`
//!   throws `System.ArgumentNullException` (`Parameter 'codec'`) for every
//!   body its codec set refuses — Q602's text file, the JPEG 2000 codestream
//!   (TB390), a corrupt PNG under a valid header, and the hand-built WBMP —
//!   recorded on a controlled state for each, front and back side, and for
//!   the non-blend alpha arm (513-514) that runs the same front decode. The
//!   exception leaves `DataReceived` through `ReturnData` to the caller: no
//!   asset stored, no face written, no expiry. [`blend_textures`] answers
//!   [`BlendOutcome::Throw`] for every refusal, front first — an undecodable
//!   front throws before the back is ever read — and Ferroan's decoder set
//!   refuses the same bodies Q602 measured the two sides agreeing on.
//! * **Ferroan's bounds refuse where the pin's decode does not.** The fetched-
//!   bytes and dimension limits under `modules.image-fetched-bytes` and
//!   `modules.image-dimension` answer the same [`BlendOutcome::Throw`], with
//!   the bound's own readout under it: the pin decodes a body past them and
//!   blends, and docs/found/Q606.md records the divergence. Nothing unbounded
//!   is allocated to answer it.
//! * **The paint modulates the premultiplied front.** The white paint at 636
//!   and 658 is `SKColor(255, 255, 255, alpha)` under `SrcOver`, and Skia
//!   composites in premultiplied space: all four of the front's premultiplied
//!   components scale by `alpha/255`, rounded to nearest, and the recording's
//!   own pixels measure it — the mix of blue over red at 128 decodes to
//!   `(127, 0, 129)`, the front's premultiplied blue darkened to 128 with 127
//!   of the red carried under it, and `SetAlpha`'s lone blue decodes to
//!   `(1, 0, 128)`. At alpha 255 the branch at 628 draws with no paint and
//!   the front's own premultiplied pixels stand (recorded `(0, 0, 254)`); at
//!   alpha 0 nothing is drawn and the joint stands as the back (recorded
//!   `(254, 0, 0)`); in [`set_alpha`] a zero alpha leaves the joint
//!   transparent, which the JPEG then stores as black.
//!
//! The pixels are premultiplied on the way in, as Skia holds them and as the
//! crate's decode hands straight-alpha rows for (see [`crate::draw::decode`]),
//! and the encode drops the alpha channel and keeps the premultiplied RGB
//! bytes — JPEG carries no alpha, and the recording's `SetAlpha` pixel proves
//! the premultiplied bytes are what the pin stores: an unpremultiply-then-
//! drop encode would have decoded to full blue, not to the darkened 128. The
//! rounding here is round-to-nearest at every step; Skia's fixed-point steps
//! can differ by one on a fractional pixel, and the row's decoded-pixel
//! metric — the two assets decoded with one decoder, a mean absolute error of
//! at most 3 per channel, section 5 item 1 of the phase 5 plan — is the
//! contract the recording's cases below measure against. The compressed bytes
//! are not compared.
//!
//! Nothing here spawns a thread, task or process, holds no unsafe code, and
//! gates nothing on the platform: every item is portable.

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};

use crate::draw;

/// What the pin's `BlendTextures` (551-612) answers.
///
/// The pin's two `null` returns (556, 586) have no variant here: under the
/// native asset the recording ran on, every refused decode throws before a
/// `null` can answer (TB390, and the four refusal families the recording
/// names), so the observable contract is the bytes and the throw. The
/// caller's raw-copy arm (517-521) belongs to the no-blend decisions around
/// this function — blend off at 255, no face, no old asset — and not to a
/// refused decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlendOutcome {
    /// The encode's bytes (565-568, 598-601): the JPEG quality 100 of the
    /// joint, or the empty array the pin's caught encode failure leaves
    /// (561, 594) — logged here, as the pin's `LogError` logs it.
    Bytes(Vec<u8>),
    /// The pin's throw (TB390): `SKBitmap.Decode` refuses the body — a
    /// family its codec set does not carry, a body the family's decoder
    /// refuses, or a Ferroan bound past `modules.image-fetched-bytes` or
    /// `modules.image-dimension` — and the exception leaves `DataReceived`
    /// to the caller: nothing stored, no face written, no expiry. The caller
    /// answers the zero and logs the operator diagnostic instead of throwing.
    Throw(ThrowWhere),
}

/// Which of the two decodes threw: the front at 554, or the back at 582
/// after the front decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThrowWhere {
    /// The front body (554).
    Front,
    /// The back body (582), the front having decoded.
    Back,
}

/// `BlendTextures` (551-612): the front over the back, at the request's
/// alpha, encoded as the pin encodes it.
///
/// `back` is `None` for the 513-514 arm, which blends against a null back,
/// and `Some` for the 505-511 arm, which blends over the face's old asset.
/// The decodes run front first, in the pin's order: a refused front throws
/// before the back is read, and a refused back throws after the front
/// decoded.
pub fn blend_textures(front: &[u8], back: Option<&[u8]>, alpha: u8) -> BlendOutcome {
    // 554: the front's decode. A refusal here is the pin's throw (555-556's
    // null is unreachable on the recorded native asset), and the caller
    // answers the zero with the operator log.
    let Some(front_image) = decode_premul(front) else {
        return BlendOutcome::Throw(ThrowWhere::Front);
    };
    let Some(back_bytes) = back else {
        // 558-579: the null-back arm — SetAlpha over the front alone.
        let joint = set_alpha(&front_image, alpha);
        return encode_outcome(&joint);
    };
    // 582-587: the back's decode, after the front's.
    let Some(back_image) = decode_premul(back_bytes) else {
        return BlendOutcome::Throw(ThrowWhere::Back);
    };
    // 589-611: the joint, encoded.
    let joint = merge_bitmaps(&front_image, &back_image, alpha);
    encode_outcome(&joint)
}

/// A decoded bitmap in the store Skia composites in: premultiplied RGBA rows.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Image {
    width: u32,
    height: u32,
    premul: Vec<u8>,
}

/// `SKBitmap.Decode` (554, 582) with this crate's bounded decode under it:
/// the straight-alpha rows the `image` crate answers, premultiplied on the
/// way in as `SKImage.FromEncodedData` does for the pin (see
/// [`draw::decode`]). `None` is every refusal — a body the codec set refuses,
/// the family it does not carry, or a body past one of the decode's bounds
/// (`modules.image-fetched-bytes`, `modules.image-dimension`, each reported
/// with its own readout under [`draw::decode`]) — and the caller answers the
/// pin's throw for it, the shape the recording names for all four refusal
/// families.
fn decode_premul(bytes: &[u8]) -> Option<Image> {
    let decoded = draw::decode(bytes).ok()?;
    let mut premul = decoded.data().to_vec();
    for pixel in premul.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha < 255 {
            pixel[0] = mul255(pixel[0], alpha);
            pixel[1] = mul255(pixel[1], alpha);
            pixel[2] = mul255(pixel[2], alpha);
        }
    }
    Some(Image {
        width: decoded.width(),
        height: decoded.height(),
        premul,
    })
}

/// One premultiplied channel scaled by an alpha, rounded to nearest: the
/// modulate the white paint at 636 and 658 applies to all four components,
/// and the straight-to-premultiplied conversion alike. Skia's fixed-point
/// steps can answer one lower or higher on a fractional pixel; the row's
/// decoded-pixel metric carries that. The sum is at most 255*255 + 127 and
/// the quotient at most 255, so the cast is exact.
fn mul255(value: u8, alpha: u8) -> u8 {
    let scaled = u16::from(value) * u16::from(alpha) + 127;
    (scaled / 255) as u8
}

/// `MergeBitMaps` (614-644): the joint the pin joins at.
///
/// The joint takes the **back's** size (616-617) and is zero-filled; the back
/// is drawn at the origin (625), which over a zero-filled joint of the back's
/// own size is the back's pixels exactly, and the front over it (628-640)
/// clipped into the joint's bounds: plainly at alpha 255 (630), under the
/// white paint at a lower alpha (632-639), and not at all at alpha 0 — the
/// joint then stands as the back.
fn merge_bitmaps(front: &Image, back: &Image, alpha: u8) -> Image {
    // 620-625: the joint is the back at the origin over transparent.
    let mut premul = back.premul.clone();
    if alpha > 0 {
        // 628-640: the front over it, in the overlap only. The paint scales
        // all four premultiplied components (636); at 255 no paint runs and
        // the front's own pixels stand.
        let width = front.width.min(back.width);
        let height = front.height.min(back.height);
        for y in 0..height {
            for x in 0..width {
                let joint = ((y * back.width + x) * 4) as usize;
                let source = ((y * front.width + x) * 4) as usize;
                let src_alpha = if alpha == 255 {
                    front.premul[source + 3]
                } else {
                    mul255(front.premul[source + 3], alpha)
                };
                for channel in 0..3 {
                    let scaled = if alpha == 255 {
                        front.premul[source + channel]
                    } else {
                        mul255(front.premul[source + channel], alpha)
                    };
                    premul[joint + channel] = over(scaled, premul[joint + channel], src_alpha);
                }
                premul[joint + 3] = over(src_alpha, premul[joint + 3], src_alpha);
            }
        }
    }
    Image {
        width: back.width,
        height: back.height,
        premul,
    }
}

/// `SetAlpha` (646-667): a lone front under the same white paint, over a
/// joint of the **front's** size. The joint starts transparent and the draw
/// at 656-660 is `SrcOver` over it, so the joint stands as the modulated
/// front: all four premultiplied components scaled by the alpha. At alpha 0
/// the draw never runs and the joint stands transparent — which the JPEG
/// stores as black, the pin's answer for `FrontAlpha = 0` with blending off.
fn set_alpha(front: &Image, alpha: u8) -> Image {
    let mut premul = vec![0u8; front.premul.len()];
    if alpha > 0 {
        for (joint, source) in premul
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(front.premul.as_chunks::<4>().0)
        {
            for channel in 0..4 {
                joint[channel] = mul255(source[channel], alpha);
            }
        }
    }
    Image {
        width: front.width,
        height: front.height,
        premul,
    }
}

/// One premultiplied channel under `SrcOver`: `src + dst * (255 - src_alpha)
/// / 255`, rounded to nearest. Skia's fixed-point steps can answer one lower
/// or higher on a fractional pixel; the row's decoded-pixel metric carries
/// that, and the flat-colour cases the recording holds are exact integers
/// under any rounding.
fn over(src: u8, dst: u8, src_alpha: u8) -> u8 {
    let scaled = u16::from(dst) * u16::from(255 - src_alpha) + 127;
    let total = u16::from(src) + scaled / 255;
    total.min(255) as u8
}

/// The encode at 565 and 598: JPEG quality 100 over the premultiplied joint.
/// JPEG carries no alpha, so the encoder drops the alpha channel and keeps
/// the premultiplied RGB bytes, and a semi-transparent joint lands on the
/// decoder's side as the darkened premultiplied colour — the recording's
/// `front-alpha-blend-off` pixel measures that against the pin's own encode.
/// The compressed bytes are not compared (section 5 item 1 of the phase 5
/// plan).
fn encode_outcome(joint: &Image) -> BlendOutcome {
    match encode_jpeg(joint) {
        Ok(bytes) => BlendOutcome::Bytes(bytes),
        // 570-575, 603-608: the caught failure leaves the empty array the
        // pin's `result` was initialised to, and the pin's log line.
        Err(error) => {
            log::error!("[DYNAMICTEXTUREMODULE]: SkiaSharp Encode Failed. Exception {error}");
            BlendOutcome::Bytes(Vec::new())
        }
    }
}

/// The JPEG encode itself: `resultBmp.Encode(SKEncodedImageFormat.Jpeg, 100)`
/// (565) and `joint.Encode(SKEncodedImageFormat.Jpeg, 100)` (598).
fn encode_jpeg(joint: &Image) -> Result<Vec<u8>, image::ImageError> {
    let mut rgb = Vec::with_capacity(joint.premul.len() / 4 * 3);
    for pixel in joint.premul.as_chunks::<4>().0 {
        rgb.extend_from_slice(&pixel[..3]);
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 100).write_image(
        &rgb,
        joint.width,
        joint.height,
        ExtendedColorType::Rgb8,
    )?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    const FIXTURE: &str = include_str!("../../../../fixtures/dynamic-texture-blend/record.json");

    /// The recording, with its header checked before any of it is believed,
    /// as the reuse recording's reader does.
    fn fixture() -> serde_json::Value {
        let value: serde_json::Value = serde_json::from_str(FIXTURE)
            .expect("fixtures/dynamic-texture-blend/record.json is not the recording");
        let pin = value["pin"]
            .as_str()
            .expect("the recording names no pin it was recorded at");
        assert_eq!(
            pin,
            crate::draw::recordings::pinned_revision(),
            "the recording was made at {pin}, and docs/REFERENCES.md does not pin that for \
             OpenSim-Tranquillity; regenerate it with \
             `cargo xtask dynamic-texture-blend generate`"
        );
        let sources = value["sources"]
            .as_array()
            .expect("the recording names no sources");
        assert!(
            sources
                .iter()
                .any(|source| source.as_str()
                    == Some("Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs")),
            "the recording does not name DynamicTextureModule.cs among its sources, so it is \
             not this module's"
        );
        assert_eq!(
            value["culture"].as_str().expect("a culture"),
            "invariant",
            "the recording did not run under the invariant culture"
        );
        let cases = value["cases"].as_array().expect("the cases array");
        assert_eq!(
            cases.len(),
            21,
            "the recording carries {len} cases, not the twenty-one \
             the oracle runs",
            len = cases.len()
        );
        value
    }

    fn case(name: &str) -> serde_json::Value {
        fixture()["cases"]
            .as_array()
            .expect("the cases array")
            .iter()
            .find(|case| case["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("the recording carries no case {name}"))
            .clone()
    }

    /// A committed input the recording names, under the digest it carries.
    /// The paths in the recording are fixture-relative (the run resolves them
    /// absolute before the build moves the working directory), so the two
    /// sibling folders the refused-format inputs live in resolve as written.
    fn input(name: &str) -> Vec<u8> {
        let fact = &fixture()["inputs"][name];
        let relative = fact["path"].as_str().expect("the input names a path");
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/dynamic-texture-blend")
                .join(relative),
        )
        .unwrap_or_else(|error| panic!("the committed input {name} ({relative}) reads: {error}"));
        let digest = hex(Sha256::digest(&bytes));
        assert_eq!(
            digest,
            fact["sha256"].as_str().expect("a digest"),
            "the committed {name} is not the file the recording names"
        );
        assert_eq!(
            bytes.len() as u64,
            fact["size_bytes"].as_u64().expect("a size"),
            "the committed {name}'s size is not the recorded one"
        );
        bytes
    }

    fn hex(bytes: impl AsRef<[u8]>) -> String {
        bytes
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(
            text.len().is_multiple_of(2),
            "the recorded hex has a half byte"
        );
        (0..text.len() / 2)
            .map(|index| {
                u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).expect("a hex byte")
            })
            .collect()
    }

    /// The pin's recorded JPEG for one case, decoded with this crate's
    /// decoder — the one decoder both assets go through, as section 5 item 1
    /// of the phase 5 plan names.
    fn pin_pixels(name: &str) -> (u32, u32, Vec<u8>) {
        let asset = &case(name)["asset"];
        assert_eq!(
            asset["cached"].as_bool(),
            Some(true),
            "{name}: the pin cached no asset to compare"
        );
        let head = asset["data_head_hex"].as_str().expect("the head");
        assert!(
            head.starts_with("ffd8ff"),
            "{name}: the pin's asset is not the JPEG the blend encodes: {head}"
        );
        let bytes = unhex(asset["data_hex"].as_str().expect("the recorded JPEG"));
        // The recorded bytes are guarded by their digest: a regenerated
        // fixture that is not the pin's answer fails here rather than
        // passing silently.
        assert_eq!(
            hex(Sha256::digest(&bytes)),
            asset["data_sha256"].as_str().expect("the digest"),
            "{name}: the recorded JPEG is not the bytes it names"
        );
        let decoded = draw::decode(&bytes).expect("the pin's JPEG decodes");
        (decoded.width(), decoded.height(), decoded.data().to_vec())
    }

    fn ferroan_pixels(outcome: &BlendOutcome) -> (u32, u32, Vec<u8>) {
        let BlendOutcome::Bytes(bytes) = outcome else {
            panic!("the blend answered {outcome:?}, not bytes");
        };
        let decoded = draw::decode(bytes).expect("the Ferroan JPEG decodes");
        (decoded.width(), decoded.height(), decoded.data().to_vec())
    }

    /// The mean absolute error between two equal-length RGBA buffers, over
    /// the first `channels` channels of every pixel, as the codestream metric
    /// in `crate::draw::codestream` computes it.
    fn mae(a: &[u8], b: &[u8], channels: usize) -> f64 {
        assert_eq!(a.len(), b.len(), "the two decodes are not the same size");
        assert_eq!(a.len() % 4, 0, "the two decodes are not RGBA rows");
        let mut sum = 0u128;
        let mut count = 0u128;
        for (left, right) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
            for channel in 0..channels {
                sum += (left[channel] as i128 - right[channel] as i128).unsigned_abs();
                count += 1;
            }
        }
        assert!(count > 0, "the two decodes are empty");
        sum as f64 / count as f64
    }

    /// The mix at half alpha, the row's core evidence: blue over the red a
    /// previous call left on the default face. The two assets decoded with one
    /// decoder, at most 3 per channel — and the mixed pixel itself, the
    /// literals a wrong alpha, a swapped order, a dropped modulate or a
    /// dropped blend cannot answer.
    #[test]
    fn the_mix_matches_the_pins_pixels_within_the_metric() {
        let red = input("red");
        let blue = input("blue");
        let outcome = blend_textures(&blue, Some(&red), 128);
        let (fw, fh, ferroan) = ferroan_pixels(&outcome);
        let (pw, ph, pin) = pin_pixels("blend-mix-all-sides");
        assert_eq!((fw, fh), (8, 8));
        assert_eq!((fw, fh), (pw, ph));
        let rgb = mae(&pin, &ferroan, 3);
        let all = mae(&pin, &ferroan, 4);
        assert!(rgb <= 3.0, "the colour-channel MAE is {rgb}, past 3");
        assert!(all <= 3.0, "the four-channel MAE is {all}, past 3");
        // The pin's own decode of the pin's JPEG: (127, 0, 129). The mix the
        // arithmetic answers: the front's premultiplied blue darkened to 128
        // under the modulate, SrcOver carrying 255*127/255 = 127 of the red
        // under it.
        for pixel in ferroan.as_chunks::<4>().0 {
            assert!(
                (124..=130).contains(&pixel[0]) && pixel[1] <= 3 && (125..=131).contains(&pixel[2]),
                "the mixed pixel is {pixel:?}, not the mix within 3 of (127, 0, 128)"
            );
        }
    }

    /// The full-alpha branch (628-631): no paint, the front covers, and the
    /// answer is the front's own colour (the pin's decode: (0, 0, 254)).
    #[test]
    fn the_full_alpha_cover_matches_the_pin() {
        let red = input("red");
        let blue = input("blue");
        let outcome = blend_textures(&blue, Some(&red), 255);
        let (_, _, ferroan) = ferroan_pixels(&outcome);
        let (_, _, pin) = pin_pixels("blend-mix-alpha-255");
        assert!(mae(&pin, &ferroan, 3) <= 3.0);
        for pixel in ferroan.as_chunks::<4>().0 {
            assert!(
                pixel[2] >= 250 && pixel[0] <= 5 && pixel[1] <= 5,
                "the cover is {pixel:?}, not the blue front"
            );
        }
    }

    /// The zero-alpha branch (628-640 draws nothing): the joint stands as the
    /// back (the pin's decode: (254, 0, 0)).
    #[test]
    fn the_zero_alpha_keeps_the_back() {
        let red = input("red");
        let blue = input("blue");
        let outcome = blend_textures(&blue, Some(&red), 0);
        let (_, _, ferroan) = ferroan_pixels(&outcome);
        let (_, _, pin) = pin_pixels("blend-mix-alpha-0");
        assert!(mae(&pin, &ferroan, 3) <= 3.0);
        for pixel in ferroan.as_chunks::<4>().0 {
            assert!(
                pixel[0] >= 250 && pixel[2] <= 5 && pixel[1] <= 5,
                "the zero-alpha joint is {pixel:?}, not the red back"
            );
        }
    }

    /// The null-back arm (558-579 through `SetAlpha`): the lone front under
    /// the paint, all four premultiplied components scaled — the pin's decode
    /// is (1, 0, 128), the darkened premultiplied blue, and the encode keeps
    /// those bytes rather than unpremultiplying them. The old asset on the
    /// face was never read.
    #[test]
    fn the_null_back_arm_matches_the_pin() {
        let blue = input("blue");
        let outcome = blend_textures(&blue, None, 128);
        let (_, _, ferroan) = ferroan_pixels(&outcome);
        let (_, _, pin) = pin_pixels("front-alpha-blend-off");
        assert!(mae(&pin, &ferroan, 3) <= 3.0);
        for pixel in ferroan.as_chunks::<4>().0 {
            assert!(
                (125..=131).contains(&pixel[2]) && pixel[0] <= 4 && pixel[1] <= 4,
                "the scaled front is {pixel:?}, not the darkened premultiplied blue (0, 0, 128)"
            );
        }
    }

    /// `MergeBitMaps` takes the back's size (616-617): a 4x4 front over an
    /// 8x8 back joins at 8x8, the front clipped into the top-left corner and
    /// the back standing around it.
    ///
    /// The decoded pixels are not compared over the whole grid here: this
    /// case is the one with an interior edge, and the two JPEG encoders
    /// subsample chroma differently — the pin's libjpeg-turbo records 4:2:0
    /// (its SOF0 carries h2v2 luma over h1v1 chroma, both quantisation tables
    /// at 1 as quality 100 scales them, and its decoder's fancy upsampling
    /// bleeds the red region's chroma across the edge), while the workspace's
    /// encoder writes every component at h1v1 and has no knob to change it
    /// (image 0.25's `JpegEncoder`). The measured whole-grid mean absolute
    /// error is 5.39 per colour channel, all of it in the two-pixel band
    /// around the edge; the interiors agree within 2. The row's evidence
    /// metric — at most 3 per channel on the decoded assets — is carried by
    /// the uniform-region cases above, and docs/found/Q606.md records the
    /// encoder divergence. What this case asserts is the joint's own geometry
    /// and the two regions' identity, at the same ±3 window.
    #[test]
    fn the_joint_takes_the_back_s_size() {
        let red = input("red");
        let blue_small = input("blue-small");
        let outcome = blend_textures(&blue_small, Some(&red), 128);
        let (width, height, ferroan) = ferroan_pixels(&outcome);
        let (pw, ph, pin) = pin_pixels("size-mismatch-joint-is-back");
        assert_eq!((width, height), (8, 8), "the joint is not the back's size");
        assert_eq!(
            (width, height),
            (pw, ph),
            "the pin's joint is not the back's size either"
        );
        let at = |pixels: &[u8], x, y| {
            let index = ((y * 8 + x) * 4) as usize;
            [pixels[index], pixels[index + 1], pixels[index + 2]]
        };
        // The interior of the top-left 4x4 region carries the front: the mix,
        // on both sides of the comparison, within the window.
        for (x, y) in [(0, 0), (2, 0), (0, 2), (2, 2)] {
            let mine = at(&ferroan, x, y);
            let theirs = at(&pin, x, y);
            for channel in 0..3 {
                assert!(
                    mine[channel].abs_diff(theirs[channel]) <= 3,
                    "the interior ({x},{y}) channel {channel} is {:?}, the pin's {:?}",
                    mine[channel],
                    theirs[channel]
                );
            }
        }
        // The interior of the far region stands outside the front: the back.
        for (x, y) in [(7, 7), (5, 7), (7, 5)] {
            let mine = at(&ferroan, x, y);
            let theirs = at(&pin, x, y);
            for channel in 0..3 {
                assert!(
                    mine[channel].abs_diff(theirs[channel]) <= 3,
                    "the outside ({x},{y}) channel {channel} is {:?}, the pin's {:?}",
                    mine[channel],
                    theirs[channel]
                );
            }
            assert!(
                mine[0] >= 250 && mine[2] <= 5,
                "the outside is {mine:?}, not the red back"
            );
        }
        // The interior comparison, over the two uniform regions only: the
        // metric the uniform cases carry, on the part of this joint where the
        // two encoders' subsampling agrees.
        let mut sum = 0u128;
        let mut count = 0u128;
        let mut points = Vec::new();
        for y in 0..3 {
            for x in 0..3 {
                points.push((x, y));
            }
        }
        for y in 5..8 {
            for x in 5..8 {
                points.push((x, y));
            }
        }
        for (x, y) in points {
            let mine = at(&ferroan, x, y);
            let theirs = at(&pin, x, y);
            for channel in 0..3 {
                sum += mine[channel].abs_diff(theirs[channel]) as u128;
                count += 1;
            }
        }
        let region_mae = sum as f64 / count as f64;
        assert!(
            region_mae <= 3.0,
            "the uniform regions' mean absolute error is {region_mae}, past 3"
        );
    }

    /// Every refused body throws where the pin threw, on the side the pin's
    /// decode order puts it: the recording's eight throw cases, each with its
    /// exception named, against the call this module answers for the same
    /// state. The two undecodable-front cases carry the order — the front's
    /// decode at 554 runs first, so the side is `Front` even beside a
    /// codestream back — and `j2k-back-throws` and `corrupt-png-back` carry
    /// the back side, the front having decoded.
    #[test]
    fn every_refused_body_throws_where_the_pin_threw() {
        let red = input("red");
        let blue = input("blue");
        let j2k = input("j2k");
        let text = input("text");
        let corrupt = input("corrupt-png");
        let wbmp = input("wbmp");
        // The recording's side first: each case threw, with the codec-null
        // exception, and stored nothing.
        for name in [
            "j2k-front-throws",
            "undecodable-front-throws",
            "j2k-back-throws",
            "undecodable-front-before-j2k-back",
            "corrupt-png-front",
            "corrupt-png-back",
            "undecodable-front-blend-off",
            "wbmp-front",
        ] {
            let recorded = case(name);
            assert_eq!(recorded["answer"]["kind"].as_str(), Some("threw"), "{name}");
            assert!(
                recorded["answer"]["exception"]
                    .as_str()
                    .expect("the exception")
                    .starts_with("System.ArgumentNullException"),
                "{name}: the pin's exception is not the codec's"
            );
            assert_eq!(
                recorded["asset"]["cached"].as_bool(),
                Some(false),
                "{name}: the pin stored nothing"
            );
        }
        // Then this module's side, on the same bodies.
        assert_eq!(
            blend_textures(&j2k, Some(&red), 128),
            BlendOutcome::Throw(ThrowWhere::Front),
            "the codestream front throws at 554"
        );
        assert_eq!(
            blend_textures(&text, Some(&red), 128),
            BlendOutcome::Throw(ThrowWhere::Front),
            "the text front throws at 554"
        );
        assert_eq!(
            blend_textures(&corrupt, Some(&red), 128),
            BlendOutcome::Throw(ThrowWhere::Front),
            "the corrupt PNG front throws at 554"
        );
        assert_eq!(
            blend_textures(&wbmp, Some(&red), 128),
            BlendOutcome::Throw(ThrowWhere::Front),
            "the WBMP front throws at 554"
        );
        assert_eq!(
            blend_textures(&text, Some(&j2k), 128),
            BlendOutcome::Throw(ThrowWhere::Front),
            "the front's decode runs first: the refused front throws before the back is read"
        );
        assert_eq!(
            blend_textures(&blue, Some(&j2k), 128),
            BlendOutcome::Throw(ThrowWhere::Back),
            "the codestream back throws at 582"
        );
        assert_eq!(
            blend_textures(&blue, Some(&corrupt), 128),
            BlendOutcome::Throw(ThrowWhere::Back),
            "the corrupt PNG back throws at 582"
        );
        assert_eq!(
            blend_textures(&text, None, 128),
            BlendOutcome::Throw(ThrowWhere::Front),
            "the non-blend alpha arm (513-514) runs the same front decode"
        );
    }

    /// The arithmetic the composites rest on, at the boundaries: the modulate
    /// scales to nearest, SrcOver keeps an opaque source exact and a zero
    /// source's destination, `MergeBitMaps` at 0 and 255 keeps the endpoints,
    /// and `SetAlpha`'s zero leaves the joint transparent where any other
    /// alpha scales all four components. The half-alpha vectors are literals
    /// of the pin's arithmetic, not calls to the helpers under test — a
    /// vector built with `over` or `mul255` moves with them when they change
    /// and proves nothing — and one SrcOver witness carries the rounding the
    /// endpoints cannot.
    #[test]
    fn the_arithmetic_rounds_to_nearest_and_keeps_the_endpoints() {
        assert_eq!(mul255(255, 255), 255);
        assert_eq!(mul255(255, 128), 128);
        assert_eq!(mul255(127, 128), 64);
        assert_eq!(mul255(1, 255), 1);
        assert_eq!(mul255(255, 0), 0);
        // SrcOver: an opaque source stands, a transparent source keeps the
        // destination (a premultiplied source carries no colour under a zero
        // alpha), and half an alpha carries half the destination under.
        assert_eq!(over(200, 100, 255), 200);
        assert_eq!(over(0, 200, 0), 200);
        assert_eq!(over(128, 255, 128), 255);
        // The rounding itself needs a witness the three above cannot carry:
        // each of their `dst * (255 - src_alpha)` products is exactly
        // divisible or clamped, so a truncation answers the same. 200*200 is
        // 220 past 156*255, and the round-up step answers 157 where a
        // truncation answers 156.
        assert_eq!(over(0, 200, 55), 157);
        // MergeBitMaps' endpoints: 255 the front covers, 0 the back stands.
        let front = Image {
            width: 2,
            height: 1,
            premul: vec![255, 0, 0, 255, 0, 0, 255, 255],
        };
        let back = Image {
            width: 2,
            height: 1,
            premul: vec![0, 0, 255, 255, 255, 0, 0, 255],
        };
        assert_eq!(
            merge_bitmaps(&front, &back, 255).premul,
            front.premul,
            "alpha 255 covers with the front's own pixels"
        );
        assert_eq!(
            merge_bitmaps(&front, &back, 0).premul,
            back.premul,
            "alpha 0 draws nothing and the back stands"
        );
        // The half-alpha mix, at unit scale: the recording's pixel. Pixel 0
        // is the red front over the blue back, pixel 1 the blue front over
        // the red back — the recording's own pair — and the second pixel is
        // the mix the encoding carries: the front's premultiplied blue
        // darkened to 128 under the modulate, with 127 of the red carried
        // under it. The recording's decoded pin pixel measures (127, 0, 129)
        // against that arithmetic, its last unit the JPEG's own.
        // The expected bytes are the pin's arithmetic as literals: pixel 0 is
        // the modulated red front (128, 0, 0 at alpha 128) over the blue back
        // — 128 of the front's red standing over nothing, 127 of the blue's
        // carried under the front's 127/255 — and pixel 1 the same pair the
        // recording measures, the mix before the JPEG's own rounding adds its
        // unit to the blue.
        assert_eq!(
            merge_bitmaps(&front, &back, 128).premul,
            vec![128u8, 0, 127, 255, 127, 0, 128, 255],
            "the joint is the modulated front over the back"
        );
        assert_eq!(
            merge_bitmaps(&front, &back, 128).premul[6],
            128,
            "the mix darkens the front's premultiplied blue to 128"
        );
        // SetAlpha's endpoints: zero clears, 255 stands, and any alpha in
        // between scales all four components.
        let plain = Image {
            width: 2,
            height: 1,
            premul: vec![10, 20, 30, 200, 40, 50, 60, 100],
        };
        let zeroed = set_alpha(&plain, 0);
        assert!(
            zeroed.premul.iter().all(|byte| *byte == 0),
            "alpha 0 clears the joint"
        );
        let full = set_alpha(&plain, 255);
        assert_eq!(
            full.premul, plain.premul,
            "alpha 255 leaves the front standing"
        );
        let half = set_alpha(&plain, 128);
        assert_eq!(
            half.premul,
            vec![5u8, 10, 15, 100, 20, 25, 30, 50],
            "all four components scale, as the recorded (1, 0, 128) measures"
        );
    }
}
