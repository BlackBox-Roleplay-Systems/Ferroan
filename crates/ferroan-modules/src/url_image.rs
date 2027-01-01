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
//   Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs
//   Source/OpenSim.Region.CoreModules/Scripting/HttpRequest/HttpRequestModule.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/MapImage/MapImageServiceModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The URL image fetch: `LoadImageURLModule` at Pin10 `7dbaf74dd6`.
//!
//! `DynamicTextureModule.AddDynamicTextureURL` (178–208) registers an updater
//! and calls the "image" render plugin's `AsyncConvertUrl` (204). This is that
//! plugin. `LoadImageURLModule` builds the outbound filter at 108, fetches the
//! URL the script named through it (163–192), decodes what came back with
//! `SKImage.FromEncodedData` (214), resizes it onto the 32-to-1024 ladder
//! (218–247), encodes JPEG at quality 100 (263, 270) and hands the result to
//! `ReturnData` (298–301).
//!
//! `ReturnData` runs on **every** arm, the failures included: 199 initialises
//! the data to an empty array and 200 the size to `(0, 0)`, and no failure arm
//! assigns either. So a URL that answers a 404, a body that is not an image, or
//! a transport that never connected still removes its updater
//! (`DynamicTextureModule.cs` 133–139) and still reaches `DataReceived`'s
//! `data.Length <= 1` arm (477–484), which writes the error chat naming the
//! URL. That is why [`Fetched`] carries the empty bytes and the zero size as an
//! answer and not as an error.
//!
//! The recording is
//! [fixtures/load-image-url/record.json](../../../fixtures/load-image-url/record.json),
//! written by `tools/load-image-url-oracle` against the compiled pin's Skia at
//! the version the pin resolves to. Three things it measures, each a place a
//! plausible port goes wrong:
//!
//! * **The ladder is `&&`, not `||`** (218–247). Both edges have to be under
//!   the rung's bound, so a 2000×10 image falls through every rung to 1024 and
//!   a 63×64 image takes the 64 rung because its width alone fails the 32 one.
//!   The recording holds both, and the four rung-boundary sizes that take the
//!   no-resize arm at 268–272.
//! * **`SKSamplingOptions.Default` on this path is exact nearest-neighbour.**
//!   Skia samples the destination pixel's centre through the forward scale
//!   `dst / src` and floors it, stepping to the pixel on the left at an exact
//!   integer — the rule `crates/ferroan-physics/src/sculpt.rs` 229–296 measured
//!   for `DrawBitmap`, measured again here for `DrawImage` over a surface. The
//!   pre-encode bitmap matches [`resize`] byte for byte on every recorded case,
//!   including a 102× upscale and both extreme aspect ratios. Over the
//!   seventeen resized cases a bilinear resample lands up to 127 per channel
//!   from the pin's bitmap, the worst being `check100`, and an area average up
//!   to 255, the worst being `wide2000`.
//! * **The stored JPEG is encoded from Skia's premultiplied surface.** Skia's
//!   `SKImageInfo(width, height)` at 252 defaults to `Bgra8888`/`Premul`,
//!   `FromEncodedData` premultiplies on the way in, and the snapshot at 261 is
//!   premultiplied — and JPEG carries no alpha. [`encode_jpeg`] therefore
//!   premultiplies before it drops the alpha. Against the pin's own asset for a
//!   source with real alpha that is a mean absolute error of 0.68 per channel;
//!   dropping the straight alpha instead is 83.50, past section 5 item 1's
//!   budget of 3. For an opaque source the two agree, which is every case but
//!   `alpha63`.
//!
//! The outbound filter is [`ferroan_outbound`], the one Q333's request module
//! and Q602's `Image` command already use; this module writes no second filter.
//! The HTTP client is not this module's either: as in [`crate::draw::from_url`],
//! the caller owns the transport and injects it, because this crate is a
//! drawing library and the region binary owns the client. The per-hop redirect
//! check the pin builds at 177–178 is therefore the caller's, and
//! [`ferroan_outbound::allowed_absolute`] is the gate the pin's handler calls
//! at every hop.
//!
//! `[Startup] HttpProxy` and `HttpProxyExceptions` (109–122) are read by
//! [`proxy`] and are **never applied**, because the pin never applies them:
//! `m_proxy` (50) is written at 116 and 120 and read nowhere, and the client at
//! 177–178 is built over `HttpClient.DefaultProxy`. The sibling module
//! `HttpRequestModule.cs` 100–114 does use the proxy it builds (158–166,
//! 199–203), so the key works for `llHTTPRequest` and not here, while
//! `RegionServerDefaults.ini` 342 documents it as "for llHTTPRequest and
//! dynamic texture loading". The defect is
//! [TB398](../../../docs/tranquillity-bugs/tb398-load-image-url-proxy-never-applied.md);
//! applying the proxy in Ferroan would change what an operator's grid sees and
//! is a decision, not a port.
//!
//! # The pin's log lines, three of which this module cannot write
//!
//! `HttpRequestReturn` writes four. 279's conversion failure is written verbatim
//! on every arm that reaches it. 284's `[LOADIMAGEURLMODULE] No data returned`
//! is written on [`Failure::NoData`], which is Ferroan's arm for both the pin's
//! null-stream test at 210 and a stream read that fails — the pin's 209
//! `.Result` would have thrown that one into the catch at 290. The substitution
//! — 284 written where the pin writes 292 on that path — is a recorded decision:
//! [D-Q605-the-read-failure-arm-substitutes-284-for-292](../../../docs/decisions/D-Q605-the-read-failure-arm-substitutes-284-for-292.md).
//!
//! The other two are not written here, and neither is a truncation of them:
//!
//! * **292**, `LogError("[LOADIMAGEURLMODULE]: unexpected exception {0}")`, has
//!   no analogue. It catches what the outer `try` at 202 lets past the inner one
//!   at 212, and every one of those is a structured error in Ferroan rather than
//!   a throw: the task's completion at 204 and the status at 207 are both
//!   [`Failure::NoResponse`], because `open`'s `io::Result` cannot tell them
//!   apart, and the stream read is [`Failure::NoData`]. There is no uncaught
//!   exception left to report.
//! * **295**, `LogDebug("[LOADIMAGEURLMODULE]: Returning {0} bytes of image data
//!   for request {1}")`, carries `state.RequestID` — the `UUID`
//!   `AsyncConvertUrl` (85–88) was handed and `RequestState` (306–318) stores.
//!   This crate holds no UUID type and the id belongs to the caller that owns
//!   the updater, so writing the line here would mean writing it without the one
//!   field that makes it useful. The caller writes it; [`Outcome`] hands it
//!   everything the line needs besides the id, the length and the failure.

use std::io::Read;

use ferroan_diag::{IMAGE_URL_BYTES, Kind, URL_IMAGE_FETCHED_BYTES, refuse};
use ferroan_outbound::{Dns, Filter, allowed_absolute};

use crate::draw::{Decoded, ImageError, URL_BYTES, decode};

/// `LoadImageURLModule.GetContentType` (59–62): the content type this module
/// registers with the dynamic-texture manager at 143, and the key
/// `AddDynamicTextureURL` looks up before it will take a URL request (182).
///
/// No Ferroan code reads it yet, and that is the wiring this row leaves rather
/// than an oversight: the cap handler that dispatches on the content type is
/// P4.G16.4 (Q525), and the scene's URL arm names the string in a comment
/// beside it (`crates/ferroan-scene/src/frame.rs` 26717). It is declared here
/// because the pin declares it and this module is the port of the pin's module,
/// not because a caller inside this crate is waiting on it.
pub const CONTENT_TYPE: &str = "image";

/// The JPEG quality both encode sites name (263 and 270). The map tile upload
/// encodes at 95 (`MapImageServiceModule.cs` 282–289) and the blend at 100
/// (`DynamicTextureModule.cs` 598); this path is 100 at both of its own.
pub const JPEG_QUALITY: u8 = 100;

/// The most bytes one fetched body may hold
/// (`modules.url-image-fetched-bytes`).
///
/// The pin caps nothing: 209 reads the response as a stream and hands it to
/// `SKImage.FromEncodedData` at 214, so Skia decodes incrementally and never
/// buffers the body. Ferroan's decoder takes a whole buffer, so the body is
/// read under a bound and a URL answering more is refused rather than buffered.
/// The value is the 16 MiB `asset.remote-body`, `modules.image-fetched-bytes`
/// and `terrain.image-bytes` give the three other bodies this repository reads
/// from outside. It is a row of its own because the call site is a different
/// one and D-Q790 lets a change add its own entry and edit no other.
pub const FETCHED_BYTES: usize = 16 * 1024 * 1024;

/// The route this module's readouts carry.
const ROUTE: &str = "load-image-url";

/// Why the fetch answered nothing, and the pin line that produced it.
///
/// Every variant answers the same [`Fetched`]: empty data and a zero size. The
/// caller's behaviour is identical whatever the variant, because 298–301 calls
/// `ReturnData` on every arm, and the difference between them is the log line
/// the pin writes beside it — three of these write none, and one of those three
/// is Ferroan's own bound — and the reason a test reads back.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    /// 204 and 207, collapsed into one because [`fetch`]'s transport contract
    /// cannot tell them apart. 204 is `task.IsCompletedSuccessfully` being
    /// false — a transport error, a cancellation, or a response the client
    /// never obtained; 207 is a response whose status was not a success.
    /// `open` answers `io::Result`, so both arrive as an `Err` and neither is
    /// distinguishable from the other. The two arms are the same observable in
    /// the pin as well: both fall through to 295 with the empty array and the
    /// zero size, and both write no line. [`crate::draw::image::from_url`]
    /// collapses them the same way, into its `Ok(None)`.
    #[error("the request did not complete")]
    NoResponse,
    /// 210 and 284: the response carried no content stream, which the pin logs
    /// as `[LOADIMAGEURLMODULE] No data returned`. Ferroan's arm covers that
    /// test and a stream read that fails, the latter being what the pin's 209
    /// `.Result` throws into the catch at 290.
    #[error("the response carried no data")]
    NoData,
    /// 215: `SKImage.FromEncodedData` answered null, a body that is not one of
    /// the formats Skia decodes. 215's `if (image != null)` simply does not
    /// run, so the pin writes no line of its own here; 295's still runs, and
    /// that line is the caller's (see the module document).
    #[error("the fetched bytes are not an image")]
    NotAnImage,
    /// 277–280: the conversion threw, which the pin logs as
    /// `[LOADIMAGEURLMODULE]: Image Conversion Failed.  Empty byte data
    /// returned!`. Ferroan's own decode bounds answer this variant too, and
    /// each reports its own id inside [`decode`].
    #[error("image conversion failed")]
    Conversion,
    /// Ferroan's bound on the body length, reported under
    /// `modules.url-image-fetched-bytes`. The pin has no bound here and decodes
    /// whatever the URL answered, so this variant has no log line of the pin's
    /// and no counterpart in it.
    #[error("the fetched image is {observed} bytes, past the {configured} byte limit")]
    BodyTooLong { configured: usize, observed: usize },
}

/// What `HttpRequestReturn` hands `ReturnData` at 298–301: the stored bytes and
/// the size the `DynamicTexture` carries.
///
/// The pin builds `new DynamicTexture(state.Url, null, imageJ2000, newSize,
/// false)` — the URL goes in the `InputCommands` slot, the parameters are null
/// and the texture is **not** reusable, so the manager's reuse store (125–132)
/// never takes a URL texture whatever `[Textures] ReuseDynamicTextures` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// `imageJ2000` (199 — misnamed, the pin stores JPEG here and not JPEG
    /// 2000). Empty on every failure arm, because 199 initialises it to
    /// `Array.Empty<byte>()` and no failure arm assigns it.
    pub data: Vec<u8>,
    /// `newSize.width` (200). Zero on every arm that did not decode an image,
    /// including the arm where the ladder ran and the encode threw: 200
    /// initialises the pair and only a successful decode leaves it set.
    pub width: u32,
    /// `newSize.height` (200).
    pub height: u32,
    /// Why the data is empty, or `None` when the fetch produced bytes.
    pub failure: Option<Failure>,
}

impl Fetched {
    /// Whether the fetch produced a stored image.
    pub fn is_image(&self) -> bool {
        self.failure.is_none()
    }
}

/// What [`fetch`] answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// 172–173: `m_outboundUrlFilter.CheckAllowed(uri)` was false. The method
    /// returns before the handler at 177 is built, so nothing is fetched and
    /// `ReturnData` is never called and the updater stays registered, as
    /// `AddDynamicTextureURL` 204–205 leaves it. Ferroan's URL bound answers
    /// this the same way, because it runs before the filter and has no
    /// `ReturnData` counterpart in the pin.
    Refused,
    /// 298–301 ran and `ReturnData` was called with these bytes and this size.
    Returned(Fetched),
}

/// The proxy `[Startup] HttpProxy` names, with its exceptions (109–122).
///
/// Carried and never applied, as the pin's `m_proxy` is. See the module
/// document and [TB398](../../../docs/tranquillity-bugs/tb398-load-image-url-proxy-never-applied.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    /// `proxyurl` (109).
    pub url: String,
    /// `elist` — `HttpProxyExceptions` split on `;` (112–115), or `None` when
    /// that key is empty or absent and the pin takes the two-argument `WebProxy`
    /// at 120.
    pub exceptions: Option<Vec<String>>,
}

/// Read the two `[Startup]` keys (109–122). `None` is the pin's
/// `string.IsNullOrEmpty(proxyurl)` arm at 110, which leaves `m_proxy` null —
/// with one addition the pin does not make: **both keys are trimmed**, so a
/// whitespace-only value is absent here where 110 and 113 would take it as a
/// value and construct a `WebProxy` over it. The trim is this repository's
/// convention for a configuration list rather than a liberty, since
/// `ferroan_outbound`'s `parse_config_list`
/// (`crates/ferroan-outbound/src/lib.rs` 905–914) splits, trims each entry and
/// re-tests it; it is applied to the whole key and not to each split entry,
/// which is the one place the two differ.
///
/// The pin's `new WebProxy(proxyurl, true)` (116, 120) throws over a value that
/// is not a URI, and the throw leaves `Initialise` and so fails the module's
/// load. Ferroan carries the string unvalidated: there is no `WebProxy` for a
/// Ferroan caller to hand it to, and the throw's only observable is the failed
/// load, which a Ferroan region does not have because nothing here reads the
/// keys. [D-Q605](../../../docs/decisions/D-Q605-the-url-image-proxy-reading-diverges.md)
/// records all three divergences and why none of them is observable today, and
/// docs/found/Q605.md carries the reading that found them.
pub fn proxy(http_proxy: Option<&str>, http_proxy_exceptions: Option<&str>) -> Option<Proxy> {
    let url = http_proxy?.trim();
    if url.is_empty() {
        return None;
    }
    let exceptions = http_proxy_exceptions
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.split(';').map(str::to_owned).collect());
    Some(Proxy {
        url: url.to_owned(),
        exceptions,
    })
}

/// `MakeHttpRequest` (163–192) and `HttpRequestReturn` (194–302) over a body
/// the caller's transport answered.
///
/// `open` is the transport: called once with the URL, it answers the response's
/// content stream, or an error when the transport failed or the response was
/// not a success status. The pin's own client follows redirects through the
/// filtering handler at 177–178, so a caller that follows them has to ask
/// [`allowed_absolute`] at each hop; this function sees one URL and never
/// learns what `open` connected to, exactly as [`crate::draw::from_url`]
/// does.
///
/// The URL bound runs before the filter, because the filter is what copies the
/// URL: `parse_absolute_url` builds the absolute form over the whole string.
pub fn fetch<R, F>(url: &str, filter: &mut Filter, now_seconds: i64, dns: &Dns, open: F) -> Outcome
where
    R: Read,
    F: FnOnce(&str) -> std::io::Result<R>,
{
    // 171, and Ferroan's bound over it.
    if url.len() > URL_BYTES {
        refuse(
            IMAGE_URL_BYTES,
            Kind::Hard,
            URL_BYTES as u64,
            url.len() as u64,
            ROUTE,
        );
        return Outcome::Refused;
    }
    // 172-173: a refused URL is not fetched and nothing is returned.
    if !matches!(allowed_absolute(filter, url, now_seconds, dns), Some(true)) {
        return Outcome::Refused;
    }
    let opened = match open(url) {
        Ok(reader) => reader,
        // 204: a transport failure is a task that did not complete
        // successfully, and that arm falls through to 295 with the empty array.
        Err(_) => {
            return Outcome::Returned(Fetched {
                data: Vec::new(),
                width: 0,
                height: 0,
                failure: Some(Failure::NoResponse),
            });
        }
    };
    // 209, read under the bound. `Take` stops the reader at the bound plus the
    // one byte that tells an exact fit from an overflow, so the buffer cannot
    // grow past it.
    let mut bytes = Vec::new();
    if opened
        .take(FETCHED_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        // 284. The pin warns here when `content` at 210 was null; a stream that
        // fails partway is the same arm in Ferroan, the pin's 209 `.Result`
        // having thrown into the catch at 290.
        log::warn!("[LOADIMAGEURLMODULE] No data returned");
        return Outcome::Returned(Fetched {
            data: Vec::new(),
            width: 0,
            height: 0,
            failure: Some(Failure::NoData),
        });
    }
    if bytes.len() > FETCHED_BYTES {
        refuse(
            URL_IMAGE_FETCHED_BYTES,
            Kind::Hard,
            FETCHED_BYTES as u64,
            bytes.len() as u64,
            ROUTE,
        );
        return Outcome::Returned(Fetched {
            data: Vec::new(),
            width: 0,
            height: 0,
            failure: Some(Failure::BodyTooLong {
                configured: FETCHED_BYTES,
                observed: bytes.len(),
            }),
        });
    }
    Outcome::Returned(from_body(&bytes))
}

/// `HttpRequestReturn` from 214 onward over a body already in hand: decode,
/// ladder, resize or encode, and the size the `DynamicTexture` carries.
///
/// The response's own arms — the success-status test at 207 and the null-stream
/// test at 210 — belong to the caller's transport, which is why [`Failure`]
/// names them and this function does not raise them.
pub fn from_body(bytes: &[u8]) -> Fetched {
    // 214. A body that is not one of the formats Skia decodes answers null, and
    // 215's `if (image != null)` simply does not run: no log line, and the
    // empty array and the zero size stand.
    let decoded = match decode(bytes) {
        Ok(decoded) => decoded,
        // 277-280 catches everything the decode, the ladder, the resize and the
        // encode throw. A decoder refusal that is not "not an image" is the
        // caught throw as far as the pin is concerned, and the bound inside
        // `decode` has already reported its own id.
        Err(ImageError::NotAnImage) => {
            // No line of the pin's is written here: 215's `if (image != null)`
            // simply does not run, and 295's belongs to the caller.
            return Fetched {
                data: Vec::new(),
                width: 0,
                height: 0,
                failure: Some(Failure::NotAnImage),
            };
        }
        Err(_) => {
            log::error!(
                "[LOADIMAGEURLMODULE]: Image Conversion Failed.  Empty byte data returned!"
            );
            return Fetched {
                data: Vec::new(),
                width: 0,
                height: 0,
                failure: Some(Failure::Conversion),
            };
        }
    };
    stored(&decoded)
}

/// 218–272: the ladder, the resize or the direct encode, and the bytes and size
/// that go to `ReturnData`.
fn stored(decoded: &Decoded) -> Fetched {
    let (width, height) = ladder(decoded.width(), decoded.height());
    // 249: resize only when the ladder's size differs from the image's. The
    // equal case encodes the decoded image itself (270) and never builds a
    // surface, which is the difference the recording holds.
    let pixels = if width != decoded.width() || height != decoded.height() {
        match resize(decoded, width, height) {
            Some(pixels) => pixels,
            None => {
                // 277-280: a resample the pin would have thrown on. Unreachable
                // for a decoded image, whose edges are inside the ladder's, and
                // answered as the pin's caught failure rather than a panic.
                log::error!(
                    "[LOADIMAGEURLMODULE]: Image Conversion Failed.  Empty byte data returned!"
                );
                return Fetched {
                    data: Vec::new(),
                    width: 0,
                    height: 0,
                    failure: Some(Failure::Conversion),
                };
            }
        }
    } else {
        decoded.data().to_vec()
    };
    match encode_jpeg(&pixels, width, height) {
        Ok(data) => Fetched {
            // 295-296's line is the caller's: it carries `state.RequestID`,
            // which this crate does not hold. `data.len()` and `failure` are
            // the two fields it needs besides the id.
            data,
            width,
            height,
            failure: None,
        },
        Err(_) => {
            log::error!(
                "[LOADIMAGEURLMODULE]: Image Conversion Failed.  Empty byte data returned!"
            );
            Fetched {
                data: Vec::new(),
                width: 0,
                height: 0,
                failure: Some(Failure::Conversion),
            }
        }
    }
}

/// 218–247, verbatim: a rung is taken only when **both** edges are under its
/// bound. A 2000×10 image fails every rung and takes the 1024 one, and a 63×64
/// image fails the 32 rung on its width and takes the 64 one.
pub fn ladder(width: u32, height: u32) -> (u32, u32) {
    if height < 64 && width < 64 {
        (32, 32)
    } else if height < 128 && width < 128 {
        (64, 64)
    } else if height < 256 && width < 256 {
        (128, 128)
    } else if height < 512 && width < 512 {
        (256, 256)
    } else if height < 1024 && width < 1024 {
        (512, 512)
    } else {
        (1024, 1024)
    }
}

/// 252–261: the source drawn into a surface the ladder's size, sampled at the
/// destination pixel's centre.
///
/// Skia's `SKSamplingOptions.Default` resolves here to nearest-neighbour with no
/// mipmap, measured byte for byte against the recording on every case. The
/// forward scale is `dst / src` and the source coordinate is
/// `(dst + 0.5) / forward`; an exact integer is the shared edge between two
/// pixels and Skia steps to the one on the left. Dividing by the destination
/// instead is a different rounding, and the rule is `sculpt.rs` 269–296's.
///
/// The rows come back straight alpha, the order [`Decoded`] and
/// [`crate::Bitmap`] hold. [`premultiplied_bgra`] is the conversion to the
/// layout the pin's surface holds, which is what the recording's row digest is
/// taken over.
pub fn resize(source: &Decoded, width: u32, height: u32) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let (sw, sh) = (source.width(), source.height());
    if sw == 0 || sh == 0 {
        return None;
    }
    let count = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    let mut out = vec![0u8; count];
    for y in 0..height {
        let sy = nearest_index(y, sh, height)?;
        for x in 0..width {
            let sx = nearest_index(x, sw, width)?;
            let from = (sy as usize * sw as usize + sx as usize) * 4;
            let to = (y as usize * width as usize + x as usize) * 4;
            out[to..to + 4].copy_from_slice(&source.data()[from..from + 4]);
        }
    }
    Some(out)
}

/// The source pixel one destination pixel samples, on one axis.
fn nearest_index(dst: u32, src_len: u32, dst_len: u32) -> Option<u32> {
    if dst_len == 0 || src_len == 0 || dst >= dst_len {
        return None;
    }
    // Both edges are inside the decode bound, so the `u32` to `f32` cast is
    // exact and `f32` is wide enough for the quotient and for the reciprocal
    // the product below takes instead of dividing by the quotient.
    let forward = dst_len as f32 / src_len as f32;
    let mapped = (dst as f32 + 0.5) * (1.0 / forward);
    if !mapped.is_finite() {
        return None;
    }
    let index = if mapped > 0.0 && mapped == mapped.floor() {
        mapped - 1.0
    } else {
        mapped.floor()
    };
    if index < 0.0 || index >= src_len as f32 {
        return None;
    }
    u32::try_from(index as u64).ok()
}

/// The pin's surface layout: `Bgra8888`, premultiplied, row-major.
///
/// `SKImageInfo(width, height)` at 252 defaults to that colour type and alpha
/// type, `SKImage.FromEncodedData` premultiplies on the way in, and the
/// snapshot at 261 is premultiplied — which is why the stored JPEG carries the
/// premultiplied colour for a source with real alpha. This is the layout the
/// recording's row digest is taken over.
pub fn premultiplied_bgra(rgba: &[u8]) -> Option<Vec<u8>> {
    if !rgba.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(rgba.len());
    for pixel in rgba.chunks(4) {
        let alpha = pixel[3] as u32;
        out.push(mul_div255_round(pixel[2], alpha));
        out.push(mul_div255_round(pixel[1], alpha));
        out.push(mul_div255_round(pixel[0], alpha));
        out.push(pixel[3]);
    }
    Some(out)
}

/// `SkMulDiv255Round`, the rounding Skia's premultiply uses.
fn mul_div255_round(value: u8, alpha: u32) -> u8 {
    ((u32::from(value) * alpha + 127) / 255) as u8
}

/// Why the encode could not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the pixels could not be encoded as JPEG")]
pub struct EncodeError;

/// 263 and 270: JPEG at [`JPEG_QUALITY`].
///
/// The alpha is premultiplied first and then dropped, because the pin encodes
/// from a premultiplied surface and JPEG carries no alpha channel. The
/// premultiplication is the difference between a stored image that matches the
/// pin's and one that does not: 0.68 mean absolute error per channel against
/// the pin's own asset for a source with alpha, 83.50 without it.
pub fn encode_jpeg(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, EncodeError> {
    use image::ExtendedColorType;
    use image::codecs::jpeg::JpegEncoder;

    let pixels = usize::try_from(width).map_err(|_| EncodeError)?;
    let rows = usize::try_from(height).map_err(|_| EncodeError)?;
    // Checked, as `resize`'s is: this is a public entry point taking a
    // caller's width and height, and `width * height * 4` overflows `usize`
    // for a pair near 2^32 pixels — panicking under overflow checks and
    // wrapping without them — before the comparison could refuse it.
    let expected = pixels
        .checked_mul(rows)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(EncodeError)?;
    if rgba.len() != expected {
        return Err(EncodeError);
    }
    // Bgra8888 stores blue first and JPEG's order is red, green, blue, so the
    // swap and the alpha drop are one pass over the premultiplied rows.
    let mut rgb = Vec::with_capacity(expected / 4 * 3);
    for pixel in premultiplied_bgra(rgba).ok_or(EncodeError)?.chunks(4) {
        rgb.push(pixel[2]);
        rgb.push(pixel[1]);
        rgb.push(pixel[0]);
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode(&rgb, width, height, ExtendedColorType::Rgb8)
        .map_err(|_| EncodeError)?;
    Ok(out)
}

#[cfg(test)]
mod recordings;

#[cfg(test)]
mod tests {
    use super::*;

    /// The ladder table over the sizes the recording holds, the four rung
    /// boundaries that take the no-resize arm, and the `&&` predicate's
    /// fall-throughs.
    const LADDER: [((u32, u32), (u32, u32)); 24] = [
        ((63, 63), (32, 32)),
        ((64, 64), (64, 64)),
        ((100, 100), (64, 64)),
        ((127, 128), (128, 128)),
        ((128, 127), (128, 128)),
        ((128, 128), (128, 128)),
        ((200, 150), (128, 128)),
        ((255, 256), (256, 256)),
        ((256, 256), (256, 256)),
        ((300, 300), (256, 256)),
        ((512, 512), (512, 512)),
        ((600, 400), (512, 512)),
        ((1000, 1000), (512, 512)),
        ((1023, 1024), (1024, 1024)),
        ((1024, 1024), (1024, 1024)),
        ((2000, 10), (1024, 1024)),
        ((10, 2000), (1024, 1024)),
        ((63, 64), (64, 64)),
        ((64, 63), (64, 64)),
        ((64, 100), (64, 64)),
        ((100, 64), (64, 64)),
        ((1024, 10), (1024, 1024)),
        ((10, 1024), (1024, 1024)),
        ((1, 1), (32, 32)),
    ];

    #[test]
    fn the_ladder_takes_a_rung_only_when_both_edges_are_under_it() {
        for ((width, height), want) in LADDER {
            assert_eq!(
                ladder(width, height),
                want,
                "{width}x{height} took the wrong rung"
            );
        }
    }

    #[test]
    fn an_or_instead_of_an_and_puts_the_fall_through_cases_on_the_wrong_rung() {
        // The mutation this exists for. `||` at any of the six tests sends a
        // 2000x10 image to the 32 rung, a 10x2000 image to the 32 rung, and a
        // 63x64 image to the 64 rung for the wrong reason.
        assert_eq!(ladder(2000, 10), (1024, 1024));
        assert_eq!(ladder(10, 2000), (1024, 1024));
        assert_eq!(
            ladder(1024, 10),
            (1024, 1024),
            "the width alone fails the 32 rung"
        );
        assert_eq!(
            ladder(10, 1024),
            (1024, 1024),
            "the height alone fails the 32 rung"
        );
        assert_eq!(
            ladder(1023, 1024),
            (1024, 1024),
            "the height alone fails the 512 rung"
        );
        assert_eq!(
            ladder(1024, 1023),
            (1024, 1024),
            "the width alone fails the 512 rung"
        );
    }

    #[test]
    fn the_proxy_reads_the_pins_two_keys_with_a_trim_the_pin_does_not_make() {
        assert_eq!(proxy(None, None), None);
        assert_eq!(proxy(Some(""), None), None, "110's IsNullOrEmpty arm");
        assert_eq!(
            proxy(Some("   "), None),
            None,
            "Ferroan trims both keys, and 110's IsNullOrEmpty would not: \
             the pin constructs a WebProxy over the whitespace and throws"
        );
        let read = proxy(Some("http://proxy.example:8080"), None).expect("a proxy");
        assert_eq!(read.url, "http://proxy.example:8080");
        assert_eq!(read.exceptions, None, "120's two-argument WebProxy");
        let listed = proxy(
            Some("http://proxy.example:8080"),
            Some(".example.com;localhost"),
        )
        .expect("a proxy");
        assert_eq!(
            listed.exceptions,
            Some(vec![".example.com".to_owned(), "localhost".to_owned()]),
            "115's Split(';')"
        );
        assert_eq!(
            proxy(Some("http://proxy.example:8080"), Some(""))
                .expect("a proxy")
                .exceptions,
            None,
            "113's IsNullOrEmpty arm"
        );
    }

    /// The step-left clause the committed set cannot exercise: none of the 22
    /// recorded inputs lands an exact integer on an axis, so a floor-only
    /// implementation would match every committed digest
    /// (`docs/found/Q605.md`). The clause is reachable in production — a
    /// 2048-wide axis falls through every rung to 1024 and all 1024 of its
    /// destination pixels map to exact odd integers — and the rule it
    /// implements is the compiled pin's Skia measurement at
    /// `fixtures/jolt-file/sculpt`, the pin evidence `resize`'s document
    /// carries. This test is not a new measurement: it pins the code to that
    /// rule where the recording cannot, so deleting the clause reddens it.
    /// Both shapes have power-of-two scales, where the division form and the
    /// code's reciprocal form are bit-identical and the expected indices are
    /// derivable without the recording.
    #[test]
    fn the_step_left_clause_fires_on_an_exact_integer_and_floors_otherwise() {
        // 2048->1024: forward is exactly 0.5, so every mapped coordinate is
        // the exact odd integer 2*dst+1, the shared edge between two source
        // pixels, which steps left to 2*dst.
        for dst in 0..1024 {
            assert_eq!(
                nearest_index(dst, 2048, 1024),
                Some(2 * dst),
                "2048->1024 column {dst}: an exact mapped coordinate must step left"
            );
        }
        // 16->32: forward is exactly 2 and the mapped coordinate dst/2 + 0.25
        // is never an integer, so the else branch floors it.
        for dst in 0..32 {
            assert_eq!(
                nearest_index(dst, 16, 32),
                Some(dst / 2),
                "16->32 column {dst}: a non-integer coordinate must floor"
            );
        }
    }
}
