// Copyright (c) 2006-2016, openmetaverse.co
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
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
// Written for Ferroan from the C# sources
//   OpenMetaverse/_Packets_.cs (Header frequencies and numbers, the field
//     encodings of the generated blocks)
//   OpenMetaverse.Types/Quaternion.cs (ToBytes, FromBytes, LengthSquared)
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The one block the template adds, ImprovedInstantMessage's EstateBlock,
// follows OpenSim-NGC/OpenSim-Tranquillity
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   (SendInstantMessage) @ 7dbaf74dd6 (Pin10).
// This file is a clean rewrite for the MIT relicense (Q406) and contains no
// Aurora Viewer code. Since Q409 nothing in the crate comes from the Second
// Life viewer template.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! LLUDP messages generated from libopenmetaverse's template, plus the
//! `EstateBlock` Tranquillity writes at the end of `ImprovedInstantMessage`.
//!
//! `build.rs` turns `message_template.msg` into one struct per message
//! ([`msgs`]). This file holds what the generated code calls: the body
//! [`Reader`] and [`Writer`], the [`Msg`] trait, quaternion packing, and the
//! functions that pick a message by number. Framing and zero-coding are in
//! [`packet`]. See `docs/PROTOCOL.md`.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use glam::{DVec3, Quat, Vec3, Vec4};
use uuid::Uuid;

pub mod packet;
pub mod reliability;
pub mod split;

pub use packet::{IncomingPacket, PacketFlags, build_packet, parse_packet};

/// A message number with its frequency.
///
/// A template `Fixed` number (`0xFFFFFFFB`) is `Low` with its low 16 bits:
/// it has the same four wire bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MsgId {
    High(u8),
    Medium(u8),
    Low(u16),
}

impl MsgId {
    /// Append the wire form: one byte, `FF` and one byte, or `FF FF` and a
    /// big-endian `u16` (`Header.ToBytes`).
    pub fn encode(self, w: &mut Vec<u8>) {
        match self {
            MsgId::High(n) => w.push(n),
            MsgId::Medium(n) => w.extend_from_slice(&[0xFF, n]),
            MsgId::Low(n) => {
                w.extend_from_slice(&[0xFF, 0xFF]);
                w.extend_from_slice(&n.to_be_bytes());
            }
        }
    }

    /// Decode a message number; returns the id and its encoded length.
    pub fn decode(b: &[u8]) -> Result<(MsgId, usize), DecodeError> {
        match b {
            [] => Err(DecodeError::Eof),
            [0xFF, 0xFF, hi, lo, ..] => Ok((MsgId::Low(u16::from_be_bytes([*hi, *lo])), 4)),
            [0xFF, 0xFF, ..] => Err(DecodeError::Eof),
            [0xFF, n, ..] => Ok((MsgId::Medium(*n), 2)),
            [0xFF] => Err(DecodeError::Eof),
            [n, ..] => Ok((MsgId::High(*n), 1)),
        }
    }
}

/// Template facts about one message.
#[derive(Debug, Clone, Copy)]
pub struct MsgInfo {
    pub name: &'static str,
    pub zerocoded: bool,
    pub trusted: bool,
    /// The template header carries `Deprecated`. `UDPDeprecated` (the viewer
    /// sends it over a capability instead) does not count.
    pub deprecated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("unexpected end of message")]
    Eof,
    #[error("malformed packet: {0}")]
    Malformed(&'static str),
}

/// A typed template message.
pub trait Msg: Sized {
    const NAME: &'static str;
    const ID: MsgId;
    const ZEROCODED: bool;
    const TRUSTED: bool;
    fn encode_body(&self, w: &mut Writer);
    fn decode_body(r: &mut Reader) -> Result<Self, DecodeError>;

    /// The datagrams the pin writes for this message
    /// (`LLUDPServer.SendPacket`): one while it stays under the trigger
    /// (`Length + 20 <= MTU`), otherwise the `Packet.ToBytesMultiple`
    /// packing ([`crate::split::pack`]). The default answers the single
    /// datagram — what the pin's trivial overrides send, and the most a
    /// message without a packet class can get — and refuses a variable
    /// block list past the 255 count byte instead of cutting it silently.
    /// `build.rs` overrides this for the messages the pin splits.
    fn split_datagrams(&self) -> Result<Vec<Vec<u8>>, split::SplitError> {
        let mut w = Writer::new();
        Self::ID.encode(&mut w.buf);
        self.encode_body(&mut w);
        if let Some((field, count)) = w.cut() {
            return Err(split::SplitError::ListTooLong { field, count });
        }
        Ok(vec![w.buf])
    }

    /// Decode from a body slice (after the message number, zero-decoded).
    fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        Self::decode_body(&mut Reader::new(body))
    }
}

/// What the generator knows about a message beyond [`Msg`].
pub(crate) trait Template: Msg {
    const DEPRECATED: bool;
    const ID_CHECK: Option<IdCheck>;
    /// The generated `scrub`.
    fn redact(&mut self);
}

/// Work done with a message type picked by number (`msgs::dispatch`).
pub(crate) trait Visit {
    type Output;
    fn visit<M: Template>(self) -> Self::Output;
}

/// Zeroes handed out for a fixed field that starts exactly at the end.
const ZEROS: [u8; 64] = [0; 64];

/// Little-endian body reader.
pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, at: 0 }
    }

    #[inline]
    pub fn remaining(&self) -> usize {
        self.data.len() - self.at
    }

    /// Take `n` bytes.
    ///
    /// A short read is [`DecodeError::Eof`] and leaves the position where it
    /// was. One case is not short: when nothing is left and `n` is at most
    /// 64, the result is `n` zeroes and the position again does not move.
    /// That is how a field missing from the end of a body reads, as the
    /// viewer's template reader fills it. The generated decoders stop at the
    /// first error and read a bounded number of fields, so the zero case
    /// cannot repeat without end.
    #[inline]
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let rest = &self.data[self.at..];
        if let Some(bytes) = rest.get(..n) {
            self.at += n;
            Ok(bytes)
        } else if rest.is_empty() && n <= ZEROS.len() {
            Ok(&ZEROS[..n])
        } else {
            Err(DecodeError::Eof)
        }
    }

    #[inline]
    fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    #[inline]
    pub fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.array::<1>()?[0])
    }

    #[inline]
    pub fn i8(&mut self) -> Result<i8, DecodeError> {
        Ok(i8::from_le_bytes(self.array()?))
    }

    #[inline]
    pub fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    #[inline]
    pub fn i16(&mut self) -> Result<i16, DecodeError> {
        Ok(i16::from_le_bytes(self.array()?))
    }

    #[inline]
    pub fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    #[inline]
    pub fn i32(&mut self) -> Result<i32, DecodeError> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    #[inline]
    pub fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    #[inline]
    pub fn i64(&mut self) -> Result<i64, DecodeError> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    #[inline]
    pub fn f32(&mut self) -> Result<f32, DecodeError> {
        Ok(f32::from_le_bytes(self.array()?))
    }

    #[inline]
    pub fn f64(&mut self) -> Result<f64, DecodeError> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    /// One byte; anything but zero is true.
    #[inline]
    pub fn bool(&mut self) -> Result<bool, DecodeError> {
        Ok(self.u8()? != 0)
    }

    /// Three `f32`s. Each component is its own read, so the zero rule of
    /// [`Reader::take`] applies per component.
    #[inline]
    pub fn vec3(&mut self) -> Result<Vec3, DecodeError> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }

    /// Three `f64`s, read one by one.
    #[inline]
    pub fn dvec3(&mut self) -> Result<DVec3, DecodeError> {
        Ok(DVec3::new(self.f64()?, self.f64()?, self.f64()?))
    }

    /// Four `f32`s, read one by one.
    #[inline]
    pub fn vec4(&mut self) -> Result<Vec4, DecodeError> {
        Ok(Vec4::new(
            self.f32()?,
            self.f32()?,
            self.f32()?,
            self.f32()?,
        ))
    }

    /// Packed LLQuaternion: x, y, z, with w reconstructed.
    ///
    /// OpenMetaverse `Quaternion.FromBytes(..., normalized: true)` uses
    /// `1 - x² - y² - z² > 1e-6`.
    #[inline]
    pub fn quat(&mut self) -> Result<Quat, DecodeError> {
        Ok(unpack_quat(self.vec3()?))
    }

    /// Sixteen bytes in network order.
    #[inline]
    pub fn uuid(&mut self) -> Result<Uuid, DecodeError> {
        Ok(Uuid::from_bytes(self.array()?))
    }

    /// The four wire bytes, unchanged.
    #[inline]
    pub fn ipaddr(&mut self) -> Result<[u8; 4], DecodeError> {
        self.array()
    }

    /// Ports are transported in network byte order.
    #[inline]
    pub fn ipport(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub fn fixed(&mut self, n: usize) -> Result<Vec<u8>, DecodeError> {
        Ok(self.take(n)?.to_vec())
    }

    /// A variable field with a one-byte length.
    pub fn var1(&mut self) -> Result<Vec<u8>, DecodeError> {
        let len = usize::from(self.u8()?);
        Ok(self.take(len)?.to_vec())
    }

    /// A variable field with a little-endian `u16` length.
    ///
    /// With exactly one byte left the length cannot be read: that is
    /// [`DecodeError::Eof`], and the position does not move, however often it
    /// is called. With nothing left the length reads as zero (see
    /// [`Reader::take`]).
    pub fn var2(&mut self) -> Result<Vec<u8>, DecodeError> {
        if self.remaining() == 1 {
            return Err(DecodeError::Eof);
        }
        let len = usize::from(self.u16()?);
        Ok(self.take(len)?.to_vec())
    }

    /// Variable block count; a missing count at the end of data means zero
    /// blocks, as the viewer's template reader treats it.
    pub fn block_count(&mut self) -> Result<usize, DecodeError> {
        if self.remaining() == 0 {
            Ok(0)
        } else {
            Ok(usize::from(self.u8()?))
        }
    }
}

/// Reconstruct w from a packed (x, y, z) unit quaternion.
///
/// `Quaternion.FromBytes` with `normalized` true: `1 - x² - y² - z²`,
/// evaluated left to right in `f32`; w is its square root when it is greater
/// than `1e-6`, and zero otherwise.
pub fn unpack_quat(v: Vec3) -> Quat {
    let rest = 1.0f32 - v.x * v.x - v.y * v.y - v.z * v.z;
    let w = if rest > 1e-6 { rest.sqrt() } else { 0.0 };
    Quat::from_xyzw(v.x, v.y, v.z, w)
}

/// Absolute gap allowed on one packed component when a client datagram is
/// compared field by field.
///
/// Ferrobot normalizes with glam, forces `w` non-negative and writes `x`, `y`
/// and `z`; [`pack_quat`] rescales with the OpenMetaverse length rule. On the
/// headings the protocol tests cover, the two stay inside this gap. A larger
/// gap is a different rotation, not packing.
pub const QUAT_PACKING_TOLERANCE: f32 = 2.0e-6;

/// `Quaternion.LengthSquared` as OpenMetaverse computes it on x86-64.
///
/// With SSE4.1 it is `Sse41.DotProduct(q, q, 0xf1)`, and `DPPS` adds the
/// products in pairs: `(x² + y²) + (z² + w²)`. The scalar branch other
/// machines take adds left to right and can differ in the last bit. x86-64 is
/// the reference (D71 in `docs/DECISIONS.md`).
#[inline]
pub fn quat_length_squared(q: Quat) -> f32 {
    (q.x * q.x + q.y * q.y) + (q.z * q.z + q.w * q.w)
}

/// Pack a quaternion the way `Quaternion.ToBytes` does.
///
/// `norm` is [`quat_length_squared`]. When `norm > 1e-6 || norm < 0.9999`,
/// the three floats are `scale * x`, `scale * y` and `scale * z`, with
/// `scale = -1/sqrt(norm)` when `w < 0` and `1/sqrt(norm)` otherwise. Any
/// real `norm` passes one of the two tests, so the other branch, three
/// zeroes, is reached only by a NaN. [`unpack_quat`] rebuilds a `w` that is
/// not the one that was scaled, so packing what was just unpacked does not
/// always give the same bytes.
pub fn pack_quat(q: Quat) -> [f32; 3] {
    let norm = quat_length_squared(q);
    let packed = if norm > 1e-6 || norm < 0.9999 {
        let scale = if q.w < 0.0 {
            -1.0 / norm.sqrt()
        } else {
            1.0 / norm.sqrt()
        };
        [scale * q.x, scale * q.y, scale * q.z]
    } else {
        [0.0; 3]
    };
    x86_nan(packed, q)
}

/// The NaN an x86-64 SSE operation writes when no operand is a NaN, such as
/// `inf * 0`: quiet, with the sign bit set. ARM64 writes it positive
/// (`0x7FC00000`).
pub const X86_DEFAULT_NAN: u32 = 0xFFC0_0000;

/// Give a NaN that [`pack_quat`] made from non-NaN inputs (the zero
/// quaternion's `(1 / sqrt(0)) * 0`) x86-64's bits on every machine (D71).
/// A NaN that came in is left as the hardware passes it on.
fn x86_nan(packed: [f32; 3], q: Quat) -> [f32; 3] {
    if q.is_nan() {
        return packed;
    }
    packed.map(|v| {
        if v.is_nan() {
            f32::from_bits(X86_DEFAULT_NAN)
        } else {
            v
        }
    })
}

/// Little-endian body writer.
#[derive(Default)]
pub struct Writer {
    pub buf: Vec<u8>,
    /// One flag per byte once [`Writer::record_quat_marks`] has been called:
    /// true where [`Writer::quat`] wrote.
    quat_marks: Option<Vec<bool>>,
    /// Set by [`Writer::keep_packed_quats`].
    keep_quats: bool,
    /// The first variable block list past the 255 count byte, as
    /// (`field`, `len`); [`Writer::mark_cut`] sets it, first cut wins.
    cut: Option<(&'static str, usize)>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record which bytes the following [`Writer::quat`] calls write.
    pub(crate) fn record_quat_marks(&mut self) {
        self.quat_marks = Some(Vec::new());
    }

    /// Write each quaternion's x, y and z as they are, with no `ToBytes`
    /// rescale. A packet decoded and encoded this way gives back its own
    /// bytes, so the scrub and the capture check change only identities.
    pub(crate) fn keep_packed_quats(&mut self) {
        self.keep_quats = true;
    }

    /// The flags from [`Writer::record_quat_marks`], one per body byte.
    pub(crate) fn take_quat_marks(&mut self) -> Vec<bool> {
        let mut marks = self.quat_marks.take().unwrap_or_default();
        marks.resize(self.buf.len(), false);
        marks
    }

    /// Record that a generated `encode_body` arm cut a variable block list
    /// to the 255 count byte. The first cut wins; the splitters read it and
    /// the default [`Msg::split_datagrams`] refuses on it, so a cut never
    /// leaves the encoder silently.
    pub(crate) fn mark_cut(&mut self, field: &'static str, len: usize) {
        if self.cut.is_none() {
            self.cut = Some((field, len));
        }
    }

    /// The first variable block list [`Writer::mark_cut`] recorded, as
    /// (`field`, `len`).
    pub(crate) fn cut(&self) -> Option<(&'static str, usize)> {
        self.cut
    }

    #[inline]
    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    #[inline]
    pub fn i8(&mut self, v: i8) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn i16(&mut self, v: i16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// One byte, 1 or 0.
    #[inline]
    pub fn bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    #[inline]
    pub fn vec3(&mut self, v: Vec3) {
        for c in v.to_array() {
            self.f32(c);
        }
    }

    #[inline]
    pub fn dvec3(&mut self, v: DVec3) {
        for c in v.to_array() {
            self.f64(c);
        }
    }

    #[inline]
    pub fn vec4(&mut self, v: Vec4) {
        for c in v.to_array() {
            self.f32(c);
        }
    }

    /// Twelve bytes: [`pack_quat`], or the raw x, y and z after
    /// [`Writer::keep_packed_quats`].
    #[inline]
    pub fn quat(&mut self, q: Quat) {
        let xyz = if self.keep_quats {
            [q.x, q.y, q.z]
        } else {
            pack_quat(q)
        };
        if let Some(marks) = self.quat_marks.as_mut() {
            marks.resize(self.buf.len(), false);
            marks.resize(self.buf.len() + 12, true);
        }
        for c in xyz {
            self.f32(c);
        }
    }

    /// Sixteen bytes in network order.
    #[inline]
    pub fn uuid(&mut self, v: Uuid) {
        self.buf.extend_from_slice(v.as_bytes());
    }

    /// The four wire bytes, unchanged.
    #[inline]
    pub fn ipaddr(&mut self, v: [u8; 4]) {
        self.buf.extend_from_slice(&v);
    }

    /// Network byte order.
    #[inline]
    pub fn ipport(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// Exactly `n` bytes: `v` cut to `n`, or padded with zeroes.
    pub fn fixed(&mut self, v: &[u8], n: usize) {
        let kept = v.len().min(n);
        self.buf.extend_from_slice(&v[..kept]);
        self.buf.resize(self.buf.len() + (n - kept), 0);
    }

    /// A one-byte length and the bytes, cut to 255.
    pub fn var1(&mut self, v: &[u8]) {
        let len = v.len().min(usize::from(u8::MAX));
        self.buf.push(len as u8);
        self.buf.extend_from_slice(&v[..len]);
    }

    /// A little-endian `u16` length and the bytes, cut to 65535.
    pub fn var2(&mut self, v: &[u8]) {
        let len = v.len().min(usize::from(u16::MAX));
        self.u16(len as u16);
        self.buf.extend_from_slice(&v[..len]);
    }
}

/// Helper: build a NUL-terminated string field as SL expects.
pub fn str_field(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() + 1);
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    out
}

/// `OpenMetaverse.Utils.StringToBytes(text, maxlen)` — the bounded field rule
/// the packet senders hand their text to.
///
/// The content stops at the first NUL, keeps whole UTF-8 characters within
/// `maxlen - 1` bytes, and appends one terminator inside the bound; an empty
/// content answers the empty array with no lone terminator ([`str_field`]
/// terminates whatever it is given). `maxlen` counts the terminator. The
/// 255-rule is recorded whole in `fixtures/alert-bytes/str2bytes.txt`, and the
/// 512- and 24-rule bounds the dialog senders use sweep the same shape in
/// `fixtures/dialog-bytes/dialog-bytes.txt` (`str512` and `str24`). The
/// one-argument overload caps nothing: [`string_to_bytes_uncapped`].
pub fn string_to_bytes(text: &str, maxlen: usize) -> Vec<u8> {
    let text = text.split('\0').next().unwrap_or_default();
    let mut end = text.len().min(maxlen.saturating_sub(1));
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if end == 0 {
        return Vec::new();
    }
    let mut bytes = text.as_bytes()[..end].to_vec();
    bytes.push(0);
    bytes
}

/// The byte count `Utils.StringToBytes`'s own `osUTF8GetBytesCount` gives for
/// `text` (`UtilsConversions.cs` 1981 and 2398-2446 at the libopenmetaverse
/// pin `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`): the text's whole UTF-8
/// length, **less one more when its last character is a NUL** (the rule at
/// 2439-2443, which takes the terminator out of both the byte count and the
/// source length). Zero means the overload answers the empty array at 1982-1983,
/// which is what a name of one NUL does and what an empty text does at 1978-1979.
///
/// Exposed because a caller that bounds the field has to measure the array the
/// reference would have allocated before it can report a cut, and that number is
/// not the text's own UTF-8 length for a name ending in a NUL: `a\0` counts 1
/// and not 2, so the array is 2 bytes and not 3.
/// `fixtures/avatar-picker/picker.json`'s `trailing-nul`, `two-nuls` and
/// `trailing-nul-name` rows are the witness, recorded from the pinned assembly.
pub fn string_to_bytes_uncapped_len(text: &str) -> usize {
    text.len().saturating_sub(usize::from(text.ends_with('\0')))
}

/// `OpenMetaverse.Utils.StringToBytes(text)` — the one-argument overload,
/// which caps nothing. `LLClientView.SendScriptTeleportRequest` puts the
/// object and sim names through it (`LLClientView.cs` 3875-3876 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and the recording in
/// `fixtures/dialog-bytes/dialog-bytes.txt` (`str1`) answers what only the
/// assembly knows about it:
///
/// * the empty array is answered when the count is zero, which is an empty
///   input or one that is a single NUL — the two cases `empty` and `nul-only`
///   record — and nothing wider. An input whose *first* character is a NUL and
///   which has characters after it is not among them: `\0a` answers three zero
///   bytes, sized from the whole text with nothing copied into it, because the
///   copy stops at a NUL it has not passed. The recording holds a row for that
///   shape with a NUL for its tail and none with any other character: `two-nuls`
///   answers two bytes and not the empty array, which is the measurement, and
///   the tail's own kind is what the source reading carries and not the
///   measurement -- `UtilsConversions.cs` 1982-1984 at
///   `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b` answers `Array.Empty<byte>()`
///   when `nbytes == 0` and otherwise allocates `new byte[nbytes + 1]`, the
///   count being the whole text's and not what the copy will carry;
/// * otherwise the array is the **whole input's** UTF-8 length plus one,
///   zero-filled, with the input's UTF-8 bytes copied in up to — not
///   including — the first NUL (`a600` is 601 bytes, `nul-mb` 603 where a
///   character count would answer 303, and `embedded-nul-short` is four
///   bytes holding one);
/// * **one less than that when the input's last character is a NUL**, because
///   `osUTF8GetBytesCount` takes the terminator out of the count and out of the
///   source length before the array is sized (`UtilsConversions.cs`
///   2439-2443). `a\0` is two bytes and not three, `ab\0` is three and not
///   four, and `\0\0` is two bytes holding nothing but terminators, because
///   only the trailing one is taken out. The rule fires once however many NULs
///   the text ends with, and [`string_to_bytes_uncapped_len`] is that count.
///   `fixtures/avatar-picker/picker.json`'s `trailing-nul`, `two-nuls` and
///   `trailing-nul-name` rows record it from the pinned assembly; the
///   `fixtures/dialog-bytes` sweep's only trailing-NUL row is `nul-only`,
///   whose input is one NUL and answers the empty array under both the old
///   `content == 0` test and the new `whole == 0` one, so nothing in it
///   moves;
/// * no bound applies at any length the sweep reaches.
///
/// A NUL is the only byte that can stop the copy: every UTF-8 continuation
/// byte is at or above `0x80`, so a multi-byte character never holds one.
///
/// That last bullet is the reason a caller feeding a one-byte template length
/// wants [`string_to_bytes_uncapped_within`] instead: the array it answers is
/// as long as the caller's whole text, and a field that keeps 255 bytes of it
/// on the wire does not need the rest allocated to carry it.
///
/// A caller that narrows the array reads this count and not the input's own
/// length, because the two differ for a name ending in a NUL:
/// `dialog_wire::teleport_name` for the two teleport names and
/// `circuit_avatar_picker::picker_name` for the (28)'s name field both size the
/// cut against [`string_to_bytes_uncapped_len`] plus one, so a readout says what
/// the rule would have allocated and not what the text measured.
pub fn string_to_bytes_uncapped(text: &str) -> Vec<u8> {
    let whole = string_to_bytes_uncapped_len(text);
    if whole == 0 {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let content = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let mut out = vec![0u8; whole + 1];
    out[..content].copy_from_slice(&bytes[..content]);
    out
}

/// [`string_to_bytes_uncapped`]'s rule with the array cut to `max` bytes
/// **before** it is allocated, for a field whose template length is one byte
/// and so carries no more than 255 of them.
///
/// The cut answers the same encoded field for every input, which is what makes
/// it safe on a field the reference does not cut: `Writer::var1` writes
/// `min(len, 255)` as the count and then that many bytes, so an array of 301
/// and the first 255 of it put the same bytes on the wire, and the two agree
/// whole for an array of 255 or less. What the cut changes is the allocation,
/// which the one-argument rule sizes from the caller's whole text and from
/// nothing else — which is where a megabyte of script text can end up
/// allocated to carry 255 bytes of wire.
///
/// The bound is the caller's, not the reference's: the reference caps nothing
/// and this function is the reference's rule narrowed to a width a caller has
/// already decided to enforce. A caller that enforces it reports the cut under
/// its own limit id; this function reports nothing.
pub fn string_to_bytes_uncapped_within(text: &str, max: usize) -> Vec<u8> {
    let whole = string_to_bytes_uncapped_len(text);
    if whole == 0 {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let content = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let length = (whole + 1).min(max);
    let mut out = vec![0u8; length];
    let copy = content.min(length);
    out[..copy].copy_from_slice(&bytes[..copy]);
    out
}

/// The count `OpenMetaverse.Utils.StringToBytes(text)` sizes its array from,
/// read out of the pinned source and not fitted to a recording.
/// `docs/REFERENCES.md` line 14 names `OpenSim-NGC/libopenmetaverse` at
/// `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, and there
/// `OpenMetaverse.Types/UtilsConversions.cs` states it: the one-argument
/// overload at 1976-1988 takes its count from `osUTF8GetBytesCount` 2398-2446,
/// which is the text's whole UTF-8 length **less one when the text's last code
/// unit is a NUL** (2439-2443).
///
/// A NUL is the only byte a code unit can end with and every UTF-8 continuation
/// byte is at or above `0x80`, so the last code unit is a NUL if and only if the
/// last byte is, and the count reads off `ends_with('\0')` and not off a
/// character walk.
///
/// [`string_to_bytes_uncapped`] and [`string_to_bytes_uncapped_within`] answer
/// the empty array for an input whose **first** character is a NUL and size their
/// array from the input's whole length, which is this count plus one when the
/// text carries no trailing NUL and one more than it otherwise. The two rules
/// part on a leading NUL — `"\0after"` allocates seven zero bytes at the pin and
/// nothing in those two — and on a trailing one, where `"abc\0"` allocates five
/// here and four at the pin. Both fixtures that witness the uncapped form,
/// `fixtures/dialog-bytes` and `fixtures/alert-bytes`, record no leading- and no
/// trailing-NUL row, so the difference is unmeasured there and those two helpers
/// are left as they are. The fields whose text a profile service answers go
/// through [`string_to_bytes_utils_within`], which is this rule.
pub fn string_to_bytes_count(text: &str) -> usize {
    let bytes = text.as_bytes();
    bytes.len() - usize::from(text.ends_with('\0'))
}

/// `OpenMetaverse.Utils.StringToBytes(text)` at the pin, cut to `max` bytes
/// **before** it is allocated: [`string_to_bytes_count`]'s rule with a width a
/// caller has decided to enforce, in the shape
/// [`string_to_bytes_uncapped_within`] takes.
///
/// A count of zero allocates nothing (1982-1983), which an empty text and a text
/// of one NUL both reach; the array is `count + 1` (1984); the copy stops at the
/// text's first NUL (`osUTF8Getbytes` 2050-2052) and one zero goes at `[count]`
/// (1986). A text whose first code unit is a NUL is **not** the empty answer
/// 1982-1983 gives — it allocates that array too, all zeros — so it is cut and
/// reported like any other text past the width.
///
/// The cut takes the array's tail and that terminator with it, on a byte
/// boundary: a `Variable 2` count is exact, so no multi-byte sequence is ever
/// split in a way the reader cannot see, which is not true of a `Variable 1`
/// field's 254 bytes.
///
/// The bound is the caller's and not the reference's — the reference caps
/// nothing — and a caller that enforces it reports the cut under its own limit
/// id; this function reports nothing. The two callers are `ferroan-client`'s
/// `EMail` of the (400) and the `Desc` of the (44), both `Variable 2` fields
/// whose text a profile service answers and both past no width a viewer can
/// hold.
pub fn string_to_bytes_utils_within(text: &str, max: usize) -> Vec<u8> {
    let bytes = text.as_bytes();
    let count = string_to_bytes_count(text);
    if count == 0 {
        return Vec::new();
    }
    // `stop` never passes `count`: a text with no NUL counts its whole length
    // and one that ends with a NUL counts one less than the index of that NUL.
    let stop = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(count)
        .min(count);
    let length = (count + 1).min(max);
    let copy = stop.min(length);
    let mut out = vec![0u8; length];
    out[..copy].copy_from_slice(&bytes[..copy]);
    out
}

/// Helper: decode a (possibly NUL-terminated) string field. Bytes after the
/// first NUL are dropped; invalid UTF-8 is replaced.
pub fn field_str(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// Helper: decode a string field the way `Utils.BytesToString` reads one —
/// libopenmetaverse `OpenMetaverse.Types/UtilsConversions.cs` 1894-1902 at
/// `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, the same range
/// `notice/q616-region-info-write.md` and `tools/region-write-oracle`'s
/// `param260` rows already cite, and the assembly the pin links is
/// `UtopiaSkye.OpenMetaverse` 1.2.9 (version 1.2.0.0). It is the reader the
/// packet handlers apply to every text field they hand a module,
/// `HandleCreateGroupRequest` (`LLClientView.cs` 12070-12086 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) among them; TB394 records one
/// such read, the (260) `upload filename` parameter at 11252-11255.
///
/// This is **not** [`field_str`], and the difference is the whole point. The
/// reference drops at most **one trailing** NUL and decodes everything before
/// it, so an embedded NUL stays in the string and the bytes after it survive.
/// [`field_str`] cuts at the **first** NUL, which is `Util.CleanString`'s rule
/// (`OpenSim.Framework/Util.cs` 2323-2331) and a different function answering
/// a different question. A field with no trailing NUL is decoded whole by both.
///
/// Measured, not inferred: `tools/group-bytes-oracle` runs the assembly the pin
/// binds and `fixtures/group-bytes/group-bytes.txt` records its answer at each
/// edge — empty, a lone NUL, `"abc"`, `"abc\0"`, `"a\0bc"`, `"a\0bc\0"` (the
/// interior NUL and the text after it both kept, the trailing one dropped), a
/// multi-byte character with and without its terminator, and two fields whose
/// bytes are not UTF-8. The lossy conversion is the reference's
/// `Encoding.UTF8.GetString`, which replaces each undecodable byte with U+FFFD;
/// `ff fe` therefore decodes to two of them, not to one.
///
/// The rule is not new to the workspace, and this is its first port and not its
/// consolidation. Four other named helpers already carry the same rule —
/// `bytes_to_string` in `ferroan-client`'s `estate_owner_message.rs` and in
/// `ferroan-scene`'s `payloads.rs` and `oar/assets.rs`, and `message_str` in
/// `ferroan-client`'s `circuit.rs` — and several more sites write it inline.
/// What is new here is that the rule is `pub`, that it is documented against the
/// range and that a fixture answers it. Gathering the others into it would mean
/// editing shipped code belonging to other items, which is not this row's, so
/// they are named in the crate README's *String rules* and left alone. The same
/// reasoning is already recorded in `docs/found/Q759.md`, for the
/// character-boundary cut this row made a third copy of.
///
/// One same-named helper is **not** this rule, and it is the confusion this
/// paragraph exists to head off: `ferroan-services`' `asset/fservice.rs`
/// `bytes_to_string` cuts at the **first** NUL, which is [`field_str`]'s rule and
/// `Util.CleanString`'s, while documenting itself as `Utils.BytesToString`.
pub fn bytes_to_string(b: &[u8]) -> String {
    let bytes = b.strip_suffix(&[0]).unwrap_or(b);
    String::from_utf8_lossy(bytes).into_owned()
}

/// Helper: read a variable-length field the way `Util.FieldToString` reads it
/// (`OpenSim.Framework/Util.cs` 1680-1740 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, through the one-argument
/// overload at 1659-1661 that passes an empty field name, so no line
/// carries a prefix).
///
/// A field whose every byte is printable ASCII, tab, CR, LF or NUL decodes as
/// UTF-8 minus its last byte — the terminator the viewer wrote — and then
/// `CleanString` (2323-2331) cuts at the first NUL, CR or LF. A field with any
/// other byte, which includes every non-ASCII UTF-8 name, becomes a hex dump
/// of the whole field, terminator included: rows of sixteen bytes, each a pair
/// of upper-case hex digits and a space with three spaces for a missing tail,
/// then up to sixteen characters — the byte itself when it is in `0x20..0x7E`,
/// a dot otherwise — and rows separated by the host's newline. An empty field
/// decodes to the empty string.
pub fn field_to_string(b: &[u8]) -> String {
    if b.is_empty() {
        return String::new();
    }
    let printable = b
        .iter()
        .all(|&c| (0x20..=0x7E).contains(&c) || matches!(c, 0x09 | 0x0D | 0x0A | 0x00));
    if printable {
        // 1700: `Util.UTF8.GetString(bytes, 0, bytes.Length - 1)`, then
        // `CleanString`. Every byte here is ASCII, so the decode is exact and
        // the lossy conversion cannot replace anything.
        let text = String::from_utf8_lossy(&b[..b.len() - 1]);
        return match text.find(['\0', '\r', '\n']) {
            Some(cut) => text[..cut].to_owned(),
            None => text.into_owned(),
        };
    }
    // 1703-1727: the hex dump. `Environment.NewLine` is the host's newline;
    // the fixture is recorded at the Linux pin, so the port follows its own
    // host the same way.
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(b.len() * 4 + 16);
    let mut row = 0;
    while row < b.len() {
        if row != 0 {
            out.push_str(newline);
        }
        for offset in 0..16 {
            match row + offset {
                index if index < b.len() => {
                    out.push_str(&format!("{:02X} ", b[index]));
                }
                _ => out.push_str("   "),
            }
        }
        for offset in 0..16 {
            let index = row + offset;
            if index >= b.len() {
                break;
            }
            let byte = b[index];
            out.push(if (0x20..0x7E).contains(&byte) {
                byte as char
            } else {
                '.'
            });
        }
        row += 16;
    }
    out
}

/// Read a uuid the way `OpenMetaverse.UUID`'s string constructor reads it, as
/// measured on the `UtopiaSkye.OpenMetaverse` 1.2.9 assembly (1.2.0.0) the pin
/// links, and not the way [`Uuid::parse_str`] reads it. Both of
/// `PresenceModule.OnRequestOnlineNotification`'s walks build a uuid from text —
/// `new UUID(pi.UserID)` at `PresenceModule.cs` 131 from the presence service's
/// answer and `new UUID(s)` at 137 from the parameter the viewer sent — and the
/// two disagree on inputs a viewer can send.
///
/// `fixtures/presence-module/observations.json`'s `uuid-ctor` case records
/// thirty texts and the sixteen bytes each produced, or the word `throws`, and
/// `uuid-ladder` carries the fourteen that went through the handler and the
/// (323) each became. The rule they fit, and the only one any of them leaves:
///
/// 1. skip leading spaces — U+0020 and nothing else. A leading tab, CR, LF,
///    vertical tab, form feed, U+00A0 or sign refuses, and a trailing one is
///    ignored by step 2 or 3 rather than trimmed.
/// 2. when thirty-six or more code units remain and the units at 8, 13, 18 and
///    23 are all `-`, read the thirty-two hex digits at 0-7, 9-12, 14-17,
///    19-22 and 24-35 and ignore everything past 35.
/// 3. otherwise, when thirty-two or more remain, read the thirty-two hex digits
///    at 0-31 and ignore everything past.
/// 4. otherwise refuse. Any pair that is not two hex digits refuses, in either
///    branch, so a `-` inside step 3's window refuses.
///
/// The rows that cut it apart: `0000-0000-0000-4000-8000-000000000861` refuses,
/// which rules out stripping the dashes and reading what is left — that leaves
/// thirty-two valid digits. Thirty-three hex digits are accepted as their first
/// thirty-two and thirty-one are not, so the threshold is thirty-two and the
/// tail is ignored. A thirty-six character all-hex string with no dashes is
/// accepted by step 3, so step 2 needs the dashes and not merely the length.
/// Thirty-five characters with the dashes in the dashed places refuse, so step 2
/// needs the length as well.
///
/// [`Uuid::parse_str`] refuses the space-padded and tail-carrying forms the
/// constructor accepts, and accepts the urn and brace forms it refuses, so
/// neither is a port of this. The byte order is not in question: the recorded
/// `AgentBlock` of a dashed row is `00 00 00 00 00 00 40 00 80 00 00 00 00 00
/// 08 61`, which is [`Uuid::as_bytes`] order and `UUID.GetBytes()` order.
///
/// The constructor indexes UTF-16 code units, and so does this. Indexing `char`
/// would give the same answer for every input, because a character outside ASCII
/// is neither a hex digit nor a dash and therefore refuses wherever it lands in
/// a window, and outside one the two index spaces agree on the window's own
/// contents; the recording's emoji row measures that refusal. Reading the units
/// keeps the equivalence an argument nobody has to make.
pub fn uuid_from_text(text: &str) -> Option<Uuid> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut start = 0;
    while units.get(start) == Some(&SPACE) {
        start += 1;
    }
    let rest = &units[start..];
    let dashed = rest.len() >= DASHED_LEN
        && rest[DASHED_AT[0]] == DASH
        && rest[DASHED_AT[1]] == DASH
        && rest[DASHED_AT[2]] == DASH
        && rest[DASHED_AT[3]] == DASH;
    // The thirty-two hex digits in wire order: four bytes, two, two, two and
    // six. Step 2's spans cover the whole array, so nothing is read unset.
    let mut digits = [0u16; 32];
    if dashed {
        let mut at = 0;
        for (span, len) in [(0usize, 8usize), (9, 4), (14, 4), (19, 4), (24, 12)] {
            for offset in 0..len {
                digits[at + offset] = *rest.get(span + offset)?;
            }
            at += len;
        }
    } else {
        if rest.len() < BARE_LEN {
            return None;
        }
        digits.copy_from_slice(&rest[..BARE_LEN]);
    }
    let mut bytes = [0u8; 16];
    for (index, digit) in digits.iter().enumerate() {
        let value = hex_value(*digit)?;
        bytes[index / 2] |= value << (4 - (index % 2) * 4);
    }
    Some(Uuid::from_bytes(bytes))
}

/// The code unit `UUID`'s string constructor trims from the front and nothing
/// else.
const SPACE: u16 = 0x0020;
/// The code unit the dashed form's four separators are.
const DASH: u16 = 0x002D;
/// The four indices the dashed form's separators sit at.
const DASHED_AT: [usize; 4] = [8, 13, 18, 23];
/// The shortest text the dashed form is read from.
const DASHED_LEN: usize = 36;
/// The shortest text either form is read from.
const BARE_LEN: usize = 32;

/// One hex code unit as its value, or `None` for anything else.
fn hex_value(unit: u16) -> Option<u8> {
    match unit {
        0x30..=0x39 => Some((unit - 0x30) as u8),
        0x41..=0x46 => Some((unit - 0x41 + 10) as u8),
        0x61..=0x66 => Some((unit - 0x61 + 10) as u8),
        _ => None,
    }
}

/// The scrub's agent placeholder.
pub(crate) const SCRUB_AGENT: Uuid = Uuid::from_u128(1);
/// The scrub's session placeholder.
pub(crate) const SCRUB_SESSION: Uuid = Uuid::from_u128(2);
/// `127.0.0.1` as four wire bytes.
pub(crate) const SCRUB_IPADDR: [u8; 4] = [127, 0, 0, 1];
/// The scrub's text placeholder.
pub(crate) const SCRUB_TEXT: &[u8] = b"Redacted";

#[allow(clippy::all, non_snake_case, dead_code, unused_variables)]
pub mod msgs {
    include!(concat!(env!("OUT_DIR"), "/messages.rs"));

    pub use crate::{
        IdCheck, id_check, message_info, reencode_body, reencode_body_keeping_quats,
        reencode_body_quat_marks, scrub_body,
    };
}

pub use packet::{
    client_datagram_within_quat_packing, reencode_datagram, reencode_datagram_keeping_quats,
    scrub_datagram,
};

/// Template facts for a message number, or `None` when the template has no
/// such message.
pub fn message_info(id: MsgId) -> Option<MsgInfo> {
    struct Info;
    impl Visit for Info {
        type Output = MsgInfo;
        fn visit<M: Template>(self) -> MsgInfo {
            MsgInfo {
                name: M::NAME,
                zerocoded: M::ZEROCODED,
                trusted: M::TRUSTED,
                deprecated: M::DEPRECATED,
            }
        }
    }
    msgs::dispatch(id, Info)
}

/// Where a message keeps the ids C# `Packet.ValidIDs` checks.
///
/// `agent` and `session` are the body offsets of `AgentData.AgentID` and
/// `AgentData.SessionID`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdCheck {
    pub agent: usize,
    pub session: usize,
}

/// The id offsets for a message whose `AgentData` block holds both
/// `AgentID` and `SessionID` (the libopenmetaverse classes set
/// `NeedValidateIDs` for exactly those), or `None`.
pub fn id_check(id: MsgId) -> Option<IdCheck> {
    struct Ids;
    impl Visit for Ids {
        type Output = Option<IdCheck>;
        fn visit<M: Template>(self) -> Option<IdCheck> {
            M::ID_CHECK
        }
    }
    msgs::dispatch(id, Ids).flatten()
}

#[derive(Clone, Copy)]
enum Recode {
    Pack,
    KeepQuats,
    QuatMarks,
    Scrub,
}

struct Recoder<'a> {
    body: &'a [u8],
    mode: Recode,
}

impl Visit for Recoder<'_> {
    type Output = Result<(Vec<u8>, Vec<bool>), DecodeError>;
    fn visit<M: Template>(self) -> Self::Output {
        let mut message = M::decode(self.body)?;
        let mut w = Writer::new();
        match self.mode {
            Recode::Pack => {}
            Recode::KeepQuats => w.keep_packed_quats(),
            Recode::QuatMarks => w.record_quat_marks(),
            Recode::Scrub => {
                message.redact();
                w.keep_packed_quats();
            }
        }
        message.encode_body(&mut w);
        let marks = w.take_quat_marks();
        Ok((w.buf, marks))
    }
}

fn recode(id: MsgId, body: &[u8], mode: Recode) -> Result<(Vec<u8>, Vec<bool>), DecodeError> {
    msgs::dispatch(id, Recoder { body, mode }).ok_or(DecodeError::Malformed("unknown message"))?
}

/// Decode a body as message `id` and encode it again. Quaternions go through
/// [`pack_quat`].
pub fn reencode_body(id: MsgId, body: &[u8]) -> Result<Vec<u8>, DecodeError> {
    recode(id, body, Recode::Pack).map(|(bytes, _)| bytes)
}

/// [`reencode_body`], but each packed quaternion keeps the x, y and z it was
/// read with.
pub fn reencode_body_keeping_quats(id: MsgId, body: &[u8]) -> Result<Vec<u8>, DecodeError> {
    recode(id, body, Recode::KeepQuats).map(|(bytes, _)| bytes)
}

/// [`reencode_body`], with one flag per output byte that is true where a
/// quaternion was written.
pub fn reencode_body_quat_marks(
    id: MsgId,
    body: &[u8],
) -> Result<(Vec<u8>, Vec<bool>), DecodeError> {
    recode(id, body, Recode::QuatMarks)
}

/// Decode a body as message `id`, replace its identities (see
/// [`scrub_datagram`]) and encode it again with packed quaternions kept.
pub fn scrub_body(id: MsgId, body: &[u8]) -> Result<Vec<u8>, DecodeError> {
    recode(id, body, Recode::Scrub).map(|(bytes, _)| bytes)
}

#[cfg(test)]
mod tests;
