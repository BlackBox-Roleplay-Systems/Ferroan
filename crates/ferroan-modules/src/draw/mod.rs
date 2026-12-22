// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The vector draw list a script hands to `osSetDynamicTextureData`.
//!
//! [`params`] is the extra-parameters walk of
//! `VectorRenderModule.Draw` (294–429 at Pin10): the width, the height, the
//! alpha, the background colour and the delimiter. [`canvas`] is the bitmap
//! `Draw` allocates from them (442–453) and clears. [`image`] is the
//! `Image` command: the outbound filter its URL goes through and the bounded
//! decode of the body that filter let through. [`codestream`] is the JPEG 2000
//! encode `Draw` finishes with (469, configured at 87–94), [`font`] is the
//! typeface `Initialise` resolves (99, 227, 241), and [`text_size`] is the
//! string measurement `GetDrawStringSize` answers (158–175). The rest of `GDIDraw`
//! (558–933) — the transform stack, the shapes, the text and the blit — is a
//! later row.

mod canvas;
mod codestream;
mod colour;
pub(crate) mod dotnet;
mod font;
mod image;
mod named_colours;
mod params;
mod text_size;

#[cfg(test)]
pub(crate) mod recordings;

pub use canvas::Bitmap;
pub use codestream::{EncodeError, encode};
pub use colour::SkColor;
pub use font::{DEFAULT_FONT_FAMILY, FontError, load_font, rasterise};
pub use image::{Decoded, ImageError, URL_BYTES, decode, from_url};
pub use params::{DrawParams, ParamError, parse};
pub use text_size::{TextFont, load_text_font, string_size};
// The measurement threshold the advance rule flips at, named so the recording's
// `beyond` test reads the rule off the constant the code runs on. The re-export
// is gated to the test build because the recording is its only reader: outside
// `text_size` nothing names the constant in a non-test build, and an ungated
// re-export is an unused import there, which `-D warnings` refuses.
#[cfg(test)]
pub(crate) use text_size::HINTED_MAX_SIZE;
