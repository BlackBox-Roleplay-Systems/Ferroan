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
// Ported to Rust for Ferroan from
//   OpenMetaverse/BitPack.cs (PackBits, PackFloat, PackBitsFromByte, BytePos)
//   libopenmetaverse @ the Tranquillity pin
//   c70fee205f64ee8672a8d607cef6a733931da951
// and, for the particle-system packing Q506 ports, from
//   OpenMetaverse/BitPack.cs 174-181 (PackBitsFromUInt), 208-247 (PackFixed),
//     250-299 (PackUUID, the little-endian host branch), 302-308 (PackColor)
//   OpenMetaverse.Types/UtilsConversions.cs 2750-2758 (FloatZeroOneToByte)
//   libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Safe `BitPack`. The zero-byte fast path keeps `bit_pos`, matching
//! `PackBitsFromByte` when `inbyte == 0`.
//!
//! The particle-system packing (Q506) adds the four methods the pin's
//! `ParticleSystem.GetBytes` runs: whole-integer, fixed-point, UUID and
//! colour packs, all whole-byte on the little-endian hosts Ferroan builds
//! for, so `bit_pos` stays zero and `bytes()` is the packed run.

#[derive(Clone, Debug)]
pub(crate) struct BitPack {
    data: Vec<u8>,
    byte_pos: usize,
    bit_pos: u8,
}

impl BitPack {
    pub(crate) fn new() -> Self {
        Self {
            data: vec![0],
            byte_pos: 0,
            bit_pos: 0,
        }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        let end = if self.byte_pos != 0 && self.bit_pos == 0 {
            self.byte_pos - 1
        } else {
            self.byte_pos
        };
        self.data.get(..=end).unwrap_or(&self.data)
    }

    /// The bits written so far, most significant first.
    #[cfg(test)]
    pub(crate) fn bits(&self) -> Vec<bool> {
        let len = self.byte_pos * 8 + usize::from(self.bit_pos);
        (0..len)
            .map(|bit| {
                let byte = self.data.get(bit / 8).copied().unwrap_or(0);
                byte & (0x80 >> (bit % 8)) != 0
            })
            .collect()
    }

    pub(crate) fn pack_bits(&mut self, mut data: u32, mut total: i32) {
        while total > 8 {
            self.pack_byte(data as u8);
            data >>= 8;
            total -= 8;
        }
        if total > 0 {
            self.pack_counted(data as u8, total);
        }
    }

    pub(crate) fn pack_float(&mut self, value: f32) {
        let bits = value.to_bits();
        self.pack_byte(bits as u8);
        self.pack_byte((bits >> 8) as u8);
        self.pack_byte((bits >> 16) as u8);
        self.pack_byte((bits >> 24) as u8);
    }

    /// `PackBitsFromUInt` — four little-endian bytes, as the pin's
    /// little-endian host branch writes them.
    pub(crate) fn pack_bits_from_uint(&mut self, data: u32) {
        self.pack_byte(data as u8);
        self.pack_byte((data >> 8) as u8);
        self.pack_byte((data >> 16) as u8);
        self.pack_byte((data >> 24) as u8);
    }

    /// `PackUUID` — the pin's little-endian host branch: the first four
    /// bytes reversed, the two two-byte groups swapped, the last eight in
    /// order. `bytes` is `Uuid::as_bytes()`, the same layout the pin's
    /// `Guid` exposes as `Data` (`bytea0`..`bytec1`, then `d`..`k`).
    pub(crate) fn pack_uuid(&mut self, bytes: &[u8; 16]) {
        for &index in &[3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15] {
            self.pack_byte(bytes[index]);
        }
    }

    /// `PackColor` — four bytes through [`float_zero_one_to_byte`], R, G, B
    /// then A, in the pin's field order.
    pub(crate) fn pack_color(&mut self, r: f32, g: f32, b: f32, a: f32) {
        self.pack_byte(float_zero_one_to_byte(r));
        self.pack_byte(float_zero_one_to_byte(g));
        self.pack_byte(float_zero_one_to_byte(b));
        self.pack_byte(float_zero_one_to_byte(a));
    }

    /// `PackFixed` — a fixed-point value in `int_bits` integer bits and
    /// `frac_bits` fraction bits, one extra bit when signed (the sign
    /// offset), packed little-endian across `total_bits / 8` bytes. The
    /// pin's own quirks ride along: a value at or below `1e-6f` packs as
    /// zero — negatives with it — and a value past the maximum clamps to
    /// it before the fraction shift. The shift runs in f32 as C#'s
    /// `float *= int` does, and the `(int)` truncation is Rust's `as`,
    /// which saturates NaN to zero as .NET 9's cast does. The pin throws
    /// past 32 total bits; the call sites in `particles.rs` are fixed at
    /// 8 and 16-bit widths, so the shifts below stay in range and no call
    /// site reaches the pin's throw.
    pub(crate) fn pack_fixed(
        &mut self,
        mut value: f32,
        is_signed: bool,
        int_bits: i32,
        frac_bits: i32,
    ) {
        let mut total_bits = int_bits + frac_bits;
        let mut max = 1i32 << int_bits;
        if is_signed {
            total_bits += 1;
            // C# widens the int `max` to float for both steps, exact at
            // the widths above.
            value += max as f32;
            max += max;
        }
        let packed = if value <= 1e-6f32 {
            0
        } else {
            let mut scaled = value;
            if scaled > max as f32 {
                scaled = max as f32;
            }
            (scaled * (1i32 << frac_bits) as f32) as i32
        };
        self.pack_byte(packed as u8);
        if total_bits > 8 {
            self.pack_byte((packed >> 8) as u8);
            if total_bits > 16 {
                self.pack_byte((packed >> 16) as u8);
                self.pack_byte((packed >> 24) as u8);
            }
        }
    }

    /// `PackBitsFromByte(byte)` — a whole byte, low bits already aligned.
    pub(crate) fn pack_byte(&mut self, inbyte: u8) {
        if self.bit_pos == 0 {
            self.store(inbyte);
            self.byte_pos += 1;
            self.store(0);
            return;
        }
        if inbyte == 0 {
            self.byte_pos += 1;
            self.store(0);
            return;
        }
        let mixed = self.read() | (inbyte >> self.bit_pos);
        self.store(mixed);
        self.byte_pos += 1;
        self.store(inbyte << (8 - self.bit_pos));
    }

    /// `PackBitsFromByte(byte, count)`. `count` above 8 is clamped to 7, as C# does.
    pub(crate) fn pack_counted(&mut self, inbyte: u8, mut count: i32) {
        if count < 1 {
            return;
        }
        if count > 8 {
            count = 7;
        } else {
            count -= 1;
        }
        let mut cur = self.read();
        while count > 0 {
            if inbyte & (1 << count) != 0 {
                cur |= 0x80 >> self.bit_pos;
            }
            count -= 1;
            self.bit_pos += 1;
            if self.bit_pos >= 8 {
                self.store(cur);
                self.byte_pos += 1;
                cur = 0;
                self.bit_pos = 0;
            }
        }
        if inbyte & 0x01 != 0 {
            cur |= 0x80 >> self.bit_pos;
        }
        self.store(cur);
        self.bit_pos += 1;
        if self.bit_pos >= 8 {
            self.bit_pos = 0;
            self.byte_pos += 1;
            self.store(0);
        }
    }

    fn read(&self) -> u8 {
        self.data.get(self.byte_pos).copied().unwrap_or(0)
    }

    fn store(&mut self, value: u8) {
        if self.data.len() <= self.byte_pos {
            self.data.resize(self.byte_pos + 1, 0);
        }
        if let Some(slot) = self.data.get_mut(self.byte_pos) {
            *slot = value;
        }
    }
}

/// `Utils.FloatZeroOneToByte` (UtilsConversions.cs 2750-2758): at or below
/// zero, 0; at or above one, 255; otherwise the truncated `255 * val`. A
/// NaN falls through to the truncation, where .NET 9's cast and Rust's `as`
/// both answer 0.
fn float_zero_one_to_byte(val: f32) -> u8 {
    if val <= 0.0 {
        0
    } else if val >= 1.0 {
        255
    } else {
        (255.0 * val) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stride_packs_as_two_little_endian_bytes() {
        let mut bits = BitPack::new();
        bits.pack_bits(264, 16);
        assert_eq!(bits.bytes(), &[0x08, 0x01]);
    }

    #[test]
    fn group_header_is_stride_patch_and_land() {
        let mut bits = BitPack::new();
        bits.pack_bits(264, 16);
        bits.pack_byte(16);
        bits.pack_byte(0x4c);
        assert_eq!(bits.bytes(), &[0x08, 0x01, 0x10, 0x4c]);
    }

    #[test]
    fn a_uint_packs_as_four_little_endian_bytes() {
        let mut bits = BitPack::new();
        bits.pack_bits_from_uint(0x1234_5678);
        assert_eq!(bits.bytes(), &[0x78, 0x56, 0x34, 0x12]);
    }

    #[test]
    fn a_uuid_packs_in_the_le_host_order() {
        let bytes: [u8; 16] = std::array::from_fn(|index| index as u8);
        let mut bits = BitPack::new();
        bits.pack_uuid(&bytes);
        // bytea3..bytea0, byteb1, byteb0, bytec1, bytec0, then d..k.
        assert_eq!(
            bits.bytes(),
            &[3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15]
        );
    }

    #[test]
    fn a_color_packs_through_the_zero_one_to_byte_map() {
        let mut bits = BitPack::new();
        bits.pack_color(1.0, 0.5, 0.0, 0.25);
        // 0.5 -> 127.5 truncates, 0.25 -> 63.75 truncates.
        assert_eq!(bits.bytes(), &[255, 127, 0, 63]);
    }

    #[test]
    fn the_zero_one_to_byte_map_answers_the_pin_s_boundaries() {
        assert_eq!(float_zero_one_to_byte(0.0), 0);
        assert_eq!(float_zero_one_to_byte(-0.5), 0);
        assert_eq!(float_zero_one_to_byte(f32::NEG_INFINITY), 0);
        assert_eq!(float_zero_one_to_byte(1.0), 255);
        assert_eq!(float_zero_one_to_byte(1.5), 255);
        assert_eq!(float_zero_one_to_byte(f32::INFINITY), 255);
        // A NaN falls through to the truncation, which both .NET 9 and Rust
        // saturate to zero.
        assert_eq!(float_zero_one_to_byte(f32::NAN), 0);
        assert_eq!(float_zero_one_to_byte(0.5), 127);
        assert_eq!(float_zero_one_to_byte(254.0 / 255.0), 254);
    }

    #[test]
    fn fixed_packs_little_endian_across_its_total_bits() {
        // (value, signed, int bits, frac bits, the bytes)
        let cases: [(f32, bool, i32, i32, &[u8]); 7] = [
            // 1.0 * 256 = 256.
            (1.0, false, 8, 8, &[0x00, 0x01]),
            // Signed adds the sign bit and the 256 offset: -1.0 -> 255,
            // 255 * 128 = 32640 = 0x7F80.
            (-1.0, true, 8, 7, &[0x80, 0x7F]),
            // -1000.0 + 256 = -744, at or below 1e-6, packs as zero — the
            // pin's negatives-to-zero quirk.
            (-1000.0, true, 8, 7, &[0x00, 0x00]),
            // One byte at 8 total bits: 7.96875 * 32 = 255.
            (7.96875, false, 3, 5, &[0xFF]),
            (1.0, false, 3, 5, &[0x20]),
            // 30 * 256 = 7680 = 0x1E00.
            (30.0, false, 8, 8, &[0x00, 0x1E]),
            // NaN compares past the zero test, clamps nowhere and truncates
            // to zero as .NET 9's cast does.
            (f32::NAN, false, 8, 8, &[0x00, 0x00]),
        ];
        for (value, is_signed, int_bits, frac_bits, want) in cases {
            let mut bits = BitPack::new();
            bits.pack_fixed(value, is_signed, int_bits, frac_bits);
            assert_eq!(
                bits.bytes(),
                want,
                "pack_fixed({value}, {is_signed}, {int_bits}, {frac_bits})"
            );
        }
    }

    #[test]
    fn fixed_wraps_the_maximum_it_clamps_to() {
        // The pin's quirk at the clamp ceiling: 256.0 clamps to the maximum
        // 256, 256 * 256 = 65536 needs 17 bits, and the two packed bytes
        // carry the low 16 — zero. A script that sets an unbounded field
        // (SRC_MAX_AGE, BURST_RATE, the speeds) to the ceiling packs it as
        // zero, and the recording carries that.
        let mut bits = BitPack::new();
        bits.pack_fixed(300.0, false, 8, 8);
        assert_eq!(bits.bytes(), &[0x00, 0x00]);
        let mut bits = BitPack::new();
        bits.pack_fixed(256.0, false, 8, 8);
        assert_eq!(bits.bytes(), &[0x00, 0x00]);
        let mut bits = BitPack::new();
        bits.pack_fixed(255.0, false, 8, 8);
        assert_eq!(bits.bytes(), &[0x00, 0xFF]);
    }

    #[test]
    fn fixed_past_sixteen_bits_writes_the_pins_four_bytes() {
        // BitPack.cs 208-247 gates the third and the fourth byte behind one
        // `total_bits > 16` test — no `> 24` test exists in the pin — so a
        // 17-to-24-bit width writes four bytes. 12 + 12 = 24 total bits,
        // 1.0 * 4096 = 4096 = 0x00001000 little-endian. No call site in
        // `particles.rs` reaches this width; the test pins the mirror's
        // structure across the band a wrong `> 24` split would drop a byte
        // in.
        let mut bits = BitPack::new();
        bits.pack_fixed(1.0, false, 12, 12);
        assert_eq!(bits.bytes(), &[0x00, 0x10, 0x00, 0x00]);
    }
}
